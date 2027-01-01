use crate::collab::CollabHub;
use crate::compiler::input::Input;
use crate::compiler::log_parser::parse_latex_log;
use crate::compiler::sandbox::SandboxGuard;
use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::fs_utils::sync_dir_incremental;
use crate::models::{CompileJob, ParsedLogEntry};
use crate::store::MetadataStore;
use chrono::Utc;
use dashmap::DashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::{watch, Mutex, Semaphore};

struct ActiveJobHandle {
    job_id: String,
    cancel_tx: watch::Sender<bool>,
}

pub struct CompileQueue {
    cfg: Arc<AppConfig>,
    store: MetadataStore,
    collab: Arc<CollabHub>,
    semaphore: Arc<Semaphore>,
    active_by_project: DashMap<String, ActiveJobHandle>,
    project_locks: DashMap<String, Arc<Mutex<()>>>,
    queued_count: AtomicUsize,
    running_count: AtomicUsize,
}

impl CompileQueue {
    pub fn new(cfg: Arc<AppConfig>, store: MetadataStore, collab: Arc<CollabHub>) -> Arc<Self> {
        let permits = cfg.compiler.max_concurrency.max(1);
        Arc::new(Self {
            cfg,
            store,
            collab,
            semaphore: Arc::new(Semaphore::new(permits)),
            active_by_project: DashMap::new(),
            project_locks: DashMap::new(),
            queued_count: AtomicUsize::new(0),
            running_count: AtomicUsize::new(0),
        })
    }

    pub(crate) fn project_lock(&self, project_id: &str) -> Arc<Mutex<()>> {
        self.project_locks
            .entry(project_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    pub fn stats(&self) -> (usize, usize, usize) {
        (
            self.running_count.load(Ordering::Relaxed),
            self.queued_count.load(Ordering::Relaxed),
            self.cfg.compiler.max_concurrency,
        )
    }

    /// Signal cancellation for any queued or running compile job on a project.
    pub fn cancel_project(&self, project_id: &str) -> bool {
        self.cancel_if_current(project_id, None)
    }

    pub fn cancel_if_current(&self, project_id: &str, id: Option<&str>) -> bool {
        if let Some((_, handle)) = self.active_by_project.remove_if(
            project_id, |_, active| id.is_none_or(|id| id == active.job_id)
        ) {
            let _ = handle.cancel_tx.send(true);
            return true;
        }
        false
    }

    fn compile_src_dir(&self, project_id: &str) -> PathBuf {
        self.cfg.builds_dir().join(project_id).join("src")
    }

    fn reset_build_out_dir(&self, project_id: &str) -> AppResult<()> {
        let build_root = self.cfg.builds_dir().join(project_id);
        let out_dir = build_root.join("out");
        if out_dir.exists() {
            std::fs::remove_dir_all(&out_dir)?;
        }
        // Clean legacy flat build artifacts directly inside `builds/<project_id>` while preserving `src/`.
        if let Ok(entries) = std::fs::read_dir(&build_root) {
            for entry in entries.filter_map(|e| e.ok()) {
                let name = entry.file_name();
                if name == "src" || name == "out" {
                    continue;
                }
                let p = entry.path();
                if p.is_dir() {
                    let _ = std::fs::remove_dir_all(&p);
                } else {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
        std::fs::create_dir_all(&out_dir)?;
        Ok(())
    }

    /// Clear incremental build cache (`builds/<project_id>/out`), serialized per project so it never races a running build.
    pub async fn clear_cache(&self, project_id: &str) -> AppResult<()> {
        self.cancel_project(project_id);
        let lock = self.project_lock(project_id);
        let _guard = lock.lock().await;
        self.reset_build_out_dir(project_id)?;
        Ok(())
    }

    pub(crate) fn new_job(project_id: String, triggered_by: u32, compiler: String, main_file: String) -> AppResult<CompileJob> {
        if main_file.starts_with('-') || !matches!(compiler.as_str(), "xelatex" | "pdflatex" | "lualatex") {
            return Err(AppError::BadRequest("请检查主文件名和编译器".into()));
        }

        let build_id = format!(
            "b_{}_{}",
            Utc::now().format("%Y%m%d%H%M%S"),
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        );
        Ok(CompileJob {
            id: build_id,
            project_id,
            triggered_by,
            status: "queued".into(),
            compiler,
            main_file,
            duration_ms: 0,
            error_count: 0,
            warning_count: 0,
            parsed_logs: vec![],
            raw_log: String::new(),
            pdf_artifact_path: None,
            synctex_artifact_path: None,
            created_at: Utc::now(),
            finished_at: None,
            queue_position: 0,
        })
    }

    /// Freeze the confirmed server state before either queue can delay this job.
    pub async fn enqueue(
        self: &Arc<Self>,
        project_id: String,
        triggered_by: u32,
        compiler: Option<String>,
        main_file: Option<String>,
        clean_first: bool,
        expected_hash: Option<&str>,
    ) -> AppResult<CompileJob> {
        // Serialize admission with edits, settings, other submissions and project replacement.
        let _guard = self.collab.lock_project(&project_id).await;
        let project = self.store.get_project(&project_id).await?
            .ok_or_else(|| AppError::NotFound("项目不存在".into()))?;
        let main_file = main_file.unwrap_or(project.main_file);
        let compiler = compiler.unwrap_or(project.compiler);
        let mut job = Self::new_job(project_id.clone(), triggered_by, compiler, main_file)?;
        let build_id = job.id.clone();
        let cfg = self.cfg.clone();
        let request = job.clone();
        let input = tokio::task::spawn_blocking(move || Input::capture(&cfg, &request, project.template_code))
            .await.map_err(anyhow::Error::from)??;
        self.collab.remember_source_locked(&project_id, &input.info.source_hash);
        if expected_hash.is_some_and(|hash| hash != input.info.source_hash) {
            return Err(AppError::Conflict("同步后项目已有新修改，请重新编译".into()));
        }
        job.queue_position = self.queued_count.load(Ordering::SeqCst) + 1;
        self.store.create_compile_job(&job).await?;
        self.queued_count.fetch_add(1, Ordering::SeqCst);
        self.cancel_project(&project_id);

        let (cancel_tx, cancel_rx) = watch::channel(false);
        self.active_by_project.insert(
            project_id.clone(),
            ActiveJobHandle {
                job_id: build_id.clone(),
                cancel_tx,
            },
        );

        let queue = Arc::clone(self);
        let job_for_task = job.clone();
        tokio::spawn(async move {
            queue.run_job_task(job_for_task, cancel_rx, clean_first, input).await;
        });

        Ok(job)
    }

    async fn run_job_task(
        self: Arc<Self>,
        mut job: CompileJob,
        mut cancel_rx: watch::Receiver<bool>,
        clean_first: bool,
        mut input: Input,
    ) {
        // Wait for the previous build to stop before taking a global slot.
        let lock = self.project_lock(&job.project_id);
        let slot = tokio::select! {
            biased;
            _ = cancel_rx.changed() => None,
            ready = async {
                let project = lock.lock().await;
                self.semaphore.acquire().await.ok().map(|permit| (project, permit))
            } => ready,
        };
        self.queued_count.fetch_sub(1, Ordering::SeqCst);
        let Some((_project, permit)) = slot else {
            job.status = "cancelled".into();
            job.finished_at = Some(Utc::now());
            let _ = self.store.update_compile_job(&job).await;
            self.active_by_project.remove_if(&job.project_id, |_, h| h.job_id == job.id);
            return;
        };

        self.running_count.fetch_add(1, Ordering::SeqCst);

        job.status = "running".into();
        let started = Instant::now();
        let prepare = async {
            self.store.update_compile_job(&job).await?;
            // Two entry files may share a stem (e.g. review/main.tex and
            // final/main.tex). They may never share aux, PDF or recorder state.
            let marker=self.cfg.builds_dir().join(&job.project_id).join("entry");
            let entry=format!("{}\n{}",job.compiler,job.main_file);
            if clean_first || std::fs::read_to_string(&marker).ok().as_ref()!=Some(&entry) {
                self.reset_build_out_dir(&job.project_id)?;
                crate::fs_utils::write_bytes_atomic(&marker,entry.as_bytes())?;
            }
            let src = input.source();
            let dest = self.compile_src_dir(&job.project_id);
            tokio::task::spawn_blocking(move || sync_dir_incremental(&src, &dest))
                .await.map_err(anyhow::Error::from)?
        };
        let mut outcome = match prepare.await {
            Ok(()) => self.execute_latex(&job, &mut cancel_rx).await,
            Err(e) => Err(e),
        };

        // Auto-heal Overleaf-style: if an incremental compile failed due to a truncated/corrupt
        // `.aux`/`.toc` cache file, silently wipe the build cache and retry once automatically.
        if !clean_first && !*cancel_rx.borrow() {
            if let Ok(ref res) = outcome {
                if res.status == "failed" && looks_like_corrupt_aux(&res.raw_log) {
                    tracing::info!(
                        job_id = %job.id,
                        project_id = %job.project_id,
                        "detected corrupted aux/toc cache; cleaning build out dir and retrying once"
                    );
                    let _ = self.reset_build_out_dir(&job.project_id);
                    outcome = self.execute_latex(&job, &mut cancel_rx).await;
                }
            }
        }

        self.running_count.fetch_sub(1, Ordering::SeqCst);
        drop(permit);
        job.duration_ms = started.elapsed().as_millis() as i32;
        job.finished_at = Some(Utc::now());

        // Only the active job may publish. A cancellation supersedes even an
        // engine failure that arrived while its process was being stopped.
        if self.active_by_project.remove_if(&job.project_id, |_, h| h.job_id == job.id).is_none() {
            job.status = "cancelled".into();
        } else {
            match outcome {
                Ok(res) => res.apply_to(&mut job),
                Err(error) => {
                    tracing::error!(job_id = %job.id, ?error, "compile execution error");
                    fail_job(&mut job, "编译过程异常中止，请重试。若持续失败，请联系管理员检查服务日志");
                }
            }
        }
        if job.status == "success" {
            let out=self.cfg.builds_dir().join(&job.project_id).join("out");
            let pdf=self.cfg.artifacts_dir().join(&job.project_id).join(format!("{}.pdf",job.id));
            if let Err(e)=input.record_edition(&out,&pdf,&job) {
                tracing::error!(?e,"failed to seal edition");
                fail_job(&mut job,"成稿版本未能核实，请重新排版。");
            }
        }
        if let Err(error) = self.store.update_compile_job(&job).await {
            tracing::error!(job_id = %job.id, ?error, "cannot publish build");
            fail_job(&mut job, "未能保存编译结果，请重试");
            let _ = self.store.update_compile_job(&job).await;
        } else if job.status == "success" {
            input.publish();
            self.prune_old_artifacts(&job.project_id, &job.id);
        }
    }

    async fn execute_latex(
        &self,
        job: &CompileJob,
        cancel_rx: &mut watch::Receiver<bool>,
    ) -> AppResult<CompileOutcome> {
        let root = self.cfg.builds_dir().join(&job.project_id);
        let artifacts = self.cfg.artifacts_dir().join(&job.project_id);
        self.typeset(job, cancel_rx, &root, &artifacts).await
    }

    /// A proof uses the normal engine, limits and concurrency slot, but never
    /// touches the editor's running job, incremental cache or published builds.
    pub async fn proof(
        &self, mut job: CompileJob, root: &Path,
    ) -> AppResult<CompileJob> {
        let _slot = self.semaphore.acquire().await.map_err(anyhow::Error::from)?;
        let (_sender, mut receiver) = watch::channel(false);
        let started = Instant::now();
        self.running_count.fetch_add(1, Ordering::SeqCst);
        let result = self.typeset(&job, &mut receiver, root, &root.join("result")).await;
        self.running_count.fetch_sub(1, Ordering::SeqCst);
        job.duration_ms = started.elapsed().as_millis() as i32;
        job.finished_at = Some(Utc::now());
        result?.apply_to(&mut job);
        // Proof files are returned in the response and have no persistent paths.
        job.pdf_artifact_path = None;
        job.synctex_artifact_path = None;
        Ok(job)
    }

    async fn typeset(
        &self,
        job: &CompileJob,
        cancel_rx: &mut watch::Receiver<bool>,
        root: &Path,
        artifact_dir: &Path,
    ) -> AppResult<CompileOutcome> {
        let compile_src_dir = root.join("src");
        let build_dir = root.join("out");
        std::fs::create_dir_all(&compile_src_dir)?;
        std::fs::create_dir_all(&build_dir)?;
        std::fs::create_dir_all(artifact_dir)?;

        let main_path = compile_src_dir.join(&job.main_file);
        if !main_path.exists() {
            return Ok(CompileOutcome {
                status: "failed".into(),
                error_count: 1,
                warning_count: 0,
                parsed_logs: vec![ParsedLogEntry {
                    level: "error".into(),
                    file: Some(job.main_file.clone()),
                    line: Some(1),
                    message: format!("找不到主文件: {}", job.main_file),
                    raw: format!("Main file not found: {}", job.main_file),
                }],
                raw_log: format!("找不到主文件: {}", job.main_file),
                pdf_artifact_path: None,
                synctex_artifact_path: None,
            });
        }

        let build_dir_abs = build_dir
            .canonicalize()
            .unwrap_or_else(|_| build_dir.clone());
        let build_dir_raw = build_dir_abs.to_string_lossy().replace('\\', "/");
        let build_dir_slash = build_dir_raw.strip_prefix("//?/").unwrap_or(&build_dir_raw);
        let main_slash = job.main_file.replace('\\', "/");
        if main_slash.starts_with('-') {
            return Err(AppError::BadRequest("主文件名不能以连字符 '-' 开头".into()));
        }

        let engine_flag = match job.compiler.as_str() {
            "pdflatex" => "-pdf",
            "lualatex" => "-lualatex",
            _ => "-xelatex",
        };

        let latexmk_exe = self.cfg.tex_executable("latexmk");
        let texmf_dir_raw = self
            .cfg
            .restricted_texmf_path()
            .to_string_lossy()
            .replace('\\', "/");
        let texmf_dir = texmf_dir_raw.strip_prefix("//?/").unwrap_or(&texmf_dir_raw);
        let path_sep = if cfg!(windows) { ';' } else { ':' };
        let texmfcnf_env = format!("{texmf_dir}{path_sep}");

        let stem = Path::new(&job.main_file)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("main");
        // If no previous PDF exists in build_dir OR the previous build failed, force latexmk
        // to run (`-g`) so system/package/font fixes are never masked by stale `.fdb_latexmk` state.
        let last_failed_marker = build_dir.join(".last_failed");
        let force_rerun =
            !build_dir.join(format!("{stem}.pdf")).exists() || last_failed_marker.exists();

        let mut args: Vec<String> = vec![
            "-norc".into(), // CRITICAL: disable loading user .latexmkrc Perl scripts!
            engine_flag.into(),
            "-interaction=nonstopmode".into(),
            "-file-line-error".into(),
            "-synctex=1".into(),
            "-no-shell-escape".into(),
            "-halt-on-error".into(),
        ];
        if force_rerun {
            args.push("-g".into());
        }
        args.push(format!("-outdir={build_dir_slash}"));
        args.push(main_slash.clone());

        let mut cmd = Command::new(&latexmk_exe);
        cmd.env("TEXMFCNF", &texmfcnf_env);
        // The Windows script wrapper re-discovers its path using the ANSI code
        // page. Use the bundled interpreter and explicit trees after relocation.
        #[cfg(windows)]
        if let Some(tex) = latexmk_exe.ancestors().nth(3).filter(|p| p.join("../MatchTeX.toml").is_file()) {
            let base = tex.to_string_lossy().replace('\\', "/");
            let base = base.strip_prefix("//?/").unwrap_or(&base);
            cmd = Command::new(tex.join("tlpkg/tlperl/bin/perl.exe"));
            cmd.arg(tex.join("texmf-dist/scripts/latexmk/latexmk.pl"))
                .env("PERL5LIB", tex.join("tlpkg/tlperl/lib"))
                .env("TEXMFROOT", base)
                .env("TEXMFLOCAL", format!("{base}/texmf-local"))
                .env("TEXMFCNF", format!("{texmfcnf_env}{base};{base}/texmf-dist/web2c"));
        }
        cmd.current_dir(&compile_src_dir)
            .args(&args)
            .env("LC_ALL", "C.UTF-8")
            .env("LANG", "C.UTF-8")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if !self.cfg.compiler.tex_bin_dir.trim().is_empty() {
            let cur_path = std::env::var("PATH").unwrap_or_default();
            let new_path = format!("{}{}{}", self.cfg.compiler.tex_bin_dir, path_sep, cur_path);
            cmd.env("PATH", new_path);
        }

        // latexmk spawns TeX and bibliography tools. Keep them in one process
        // group so cancellation also stops writers to the incremental cache.
        #[cfg(unix)]
        cmd.process_group(0);

        // On Windows, spawn suspended so we atomically bind Win32 Job Object BEFORE any code runs!
        #[cfg(windows)]
        {
            cmd.creation_flags(crate::compiler::sandbox::spawn_creation_flags());
        }

        let child = cmd.spawn().map_err(|e| {
            tracing::error!(exe = %latexmk_exe.display(), error = ?e, "failed to spawn latexmk");
            AppError::Internal("无法启动 latexmk".into())
        })?;

        let pid = child
            .id()
            .ok_or_else(|| AppError::Internal("未能获取编译进程 PID".into()))?;
        let sandbox = SandboxGuard::attach_and_resume(pid, self.cfg.compiler.max_memory_mb)
            .map_err(|e| {
                tracing::error!(pid, error = %e, "sandbox attach_and_resume failed");
                AppError::Internal(e)
            })?;

        let timeout_dur = Duration::from_secs(self.cfg.compiler.timeout_secs.max(10));
        let wait_fut = child.wait_with_output();

        let (timed_out, cancelled, output_opt) = tokio::select! {
            res = tokio::time::timeout(timeout_dur, wait_fut) => {
                match res {
                    Ok(Ok(out)) => (false, false, Some(out)),
                    Ok(Err(e)) => {
                        sandbox.terminate_tree();
                        return Err(AppError::Internal(format!("等待编译进程失败: {e}")));
                    }
                    Err(_) => (true, false, None),
                }
            }
            _ = cancel_rx.changed() => {
                (false, true, None)
            }
        };

        if timed_out || cancelled {
            sandbox.terminate_tree();
            // Wipe build cache after abrupt termination so half-written `.aux`/`.toc` files
            // cannot poison the next compile.
            tokio::time::sleep(Duration::from_millis(120)).await;
            let _ = std::fs::remove_dir_all(&build_dir);
            let _ = std::fs::create_dir_all(&build_dir);
            let status = if cancelled { "cancelled" } else { "timeout" };
            let msg = if cancelled {
                "编译任务已被取消".to_string()
            } else {
                format!(
                    "编译超过 {} 秒上限，已强制终止进程树（请检查是否存在死循环或超大图片）",
                    self.cfg.compiler.timeout_secs
                )
            };
            return Ok(CompileOutcome {
                status: status.into(),
                error_count: if timed_out { 1 } else { 0 },
                warning_count: 0,
                parsed_logs: if timed_out {
                    vec![ParsedLogEntry {
                        level: "error".into(),
                        file: Some(job.main_file.clone()),
                        line: None,
                        message: msg.clone(),
                        raw: msg.clone(),
                    }]
                } else {
                    vec![]
                },
                raw_log: msg,
                pdf_artifact_path: None,
                synctex_artifact_path: None,
            });
        }

        #[cfg(windows)]
        drop(sandbox);

        let output = output_opt.unwrap();
        let log_file = build_dir.join(format!("{stem}.log"));
        let stdout_str = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr_str = String::from_utf8_lossy(&output.stderr).to_string();

        // Bounded tail read of `.log` (max 512 KiB) so runaway logs never spike RAM!
        let mut raw_log = if log_file.exists() {
            read_file_tail_utf8(&log_file, 512 * 1024).unwrap_or_default()
        } else {
            String::new()
        };
        // A successful final TeX pass is authoritative. stderr also includes
        // failed font probes from helper processes, kept in the raw transcript.
        let engine_log_len = raw_log.len();
        if !stderr_str.trim().is_empty() {
            raw_log.push_str("\n--- stderr ---\n");
            raw_log.push_str(&truncate_tail_str(&stderr_str, 64 * 1024));
        }
        if raw_log.trim().is_empty() {
            raw_log = truncate_tail_str(&stdout_str, 512 * 1024);
        }

        let diagnostic_log = if output.status.success() && engine_log_len > 0 {
            &raw_log[..engine_log_len]
        } else {
            &raw_log
        };
        let (mut parsed_logs, error_count, mut warning_count) = parse_latex_log(diagnostic_log, &job.main_file);

        let built_pdf = build_dir.join(format!("{stem}.pdf"));
        let built_synctex = build_dir.join(format!("{stem}.synctex.gz"));

        if output.status.success() && built_pdf.exists() {
            // Consult only the local TeX inputs actually read by latexmk.
            let mut files = std::collections::BTreeSet::from([main_slash.as_str()]);
            let recorder = std::fs::read_to_string(build_dir.join(format!("{stem}.fls"))).unwrap_or_default();
            for name in recorder.lines().filter_map(|line| line.strip_prefix("INPUT ")) {
                let name = name.strip_prefix("./").unwrap_or(name);
                if name.ends_with(".tex") && !Path::new(name).is_absolute() {
                    files.insert(name);
                }
            }
            for name in files {
                let Ok((file, path)) = crate::fs_utils::resolve_under_root(&compile_src_dir, name) else { continue; };
                let Ok(text) = std::fs::read_to_string(path) else { continue; };
                if let Some(hint) = super::log_parser::percent_warning(&text, &file) {
                    parsed_logs.insert(0, hint);
                    warning_count += 1;
                    if parsed_logs.len() >= 200 { break; }
                }
            }
            let _ = std::fs::remove_file(&last_failed_marker);
            let dest_pdf = artifact_dir.join(format!("{}.pdf", job.id));
            std::fs::copy(&built_pdf, &dest_pdf)?;
            let pdf_rel = format!("{}/{}.pdf", job.project_id, job.id);

            let synctex_rel = if built_synctex.exists() {
                let dest_sync = artifact_dir.join(format!("{}.synctex.gz", job.id));
                match std::fs::copy(&built_synctex, &dest_sync) {
                    Ok(_) => Some(format!("{}/{}.synctex.gz", job.project_id, job.id)),
                    Err(e) => {
                        tracing::warn!(error = ?e, "failed to copy synctex artifact");
                        None
                    }
                }
            } else {
                None
            };

            Ok(CompileOutcome {
                status: "success".into(),
                error_count,
                warning_count,
                parsed_logs,
                raw_log,
                pdf_artifact_path: Some(pdf_rel),
                synctex_artifact_path: synctex_rel,
            })
        } else {
            let _ = std::fs::write(&last_failed_marker, b"1");
            Ok(CompileOutcome {
                status: "failed".into(),
                error_count: error_count.max(1),
                warning_count,
                parsed_logs,
                raw_log,
                pdf_artifact_path: None,
                synctex_artifact_path: None,
            })
        }
    }

    pub(crate) fn prune_old_artifacts(&self, project_id: &str, published: &str) {
        let dir = self.cfg.artifacts_dir().join(project_id);
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            return;
        };
        let mut pdfs: Vec<(std::time::SystemTime, PathBuf)> = read_dir
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("pdf"))
            .map(|p| {
                let mtime = p
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                (mtime, p)
            })
            .collect();
        let current = dir.join(format!("{published}.pdf"));
        pdfs.sort_by_key(|(time, path)| (path != &current, std::cmp::Reverse(*time)));
        let keep = self.cfg.compiler.keep_artifacts.max(1);
        for (_, old_pdf) in pdfs.into_iter().skip(keep) {
            let _ = std::fs::remove_file(&old_pdf);
            let _ = std::fs::remove_dir_all(old_pdf.with_extension("input"));
            let old_sync = old_pdf.with_extension("synctex.gz");
            let _ = std::fs::remove_file(old_sync);
        }
    }
}

fn fail_job(job: &mut CompileJob, message: &str) {
    job.status = "failed".into();
    job.error_count = 1;
    job.warning_count = 0;
    job.raw_log = message.into();
    job.pdf_artifact_path = None;
    job.synctex_artifact_path = None;
    job.parsed_logs = vec![ParsedLogEntry {
        level: "error".into(),
        file: None,
        line: None,
        message: message.into(),
        raw: message.into(),
    }];
}

fn read_file_tail_utf8(path: &Path, max_bytes: u64) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    if len > max_bytes {
        f.seek(SeekFrom::Start(len - max_bytes))?;
    }
    let mut buf = Vec::with_capacity(len.min(max_bytes) as usize);
    f.take(max_bytes).read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).to_string())
}

fn truncate_tail_str(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let start = s.len() - max_bytes;
    s[s.ceil_char_boundary(start)..].to_string()
}

struct CompileOutcome {
    status: String,
    error_count: i32,
    warning_count: i32,
    parsed_logs: Vec<ParsedLogEntry>,
    raw_log: String,
    pdf_artifact_path: Option<String>,
    synctex_artifact_path: Option<String>,
}

impl CompileOutcome {
    fn apply_to(self, job: &mut CompileJob) {
        job.status = self.status;
        job.error_count = self.error_count;
        job.warning_count = self.warning_count;
        job.parsed_logs = self.parsed_logs;
        job.raw_log = self.raw_log;
        job.pdf_artifact_path = self.pdf_artifact_path;
        job.synctex_artifact_path = self.synctex_artifact_path;
    }
}

fn looks_like_corrupt_aux(raw_log: &str) -> bool {
    raw_log.contains("File ended while scanning use of \\@writefile")
        || raw_log.contains("File ended while scanning use of \\@newl@bel")
        || raw_log.contains("File ended while scanning use of \\contentsline")
        || (raw_log.contains(".aux)") && raw_log.contains("Runaway argument?"))
        || (raw_log.contains(".toc)") && raw_log.contains("Runaway argument?"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AuthUser, MemberRole, Project};

    #[tokio::test]
    async fn queued_input_is_immutable_and_cancel_is_scoped_to_one_job() {
        let mut config: AppConfig =
            toml::from_str(include_str!("../../config/config.example.toml")).unwrap();
        let temp = std::env::temp_dir().join(format!("matchtex-build-{}", uuid::Uuid::new_v4()));
        config.server.data_dir = temp.to_string_lossy().into_owned();
        config.compiler.max_concurrency = 1;
        let cfg = Arc::new(config);
        let id = "ptestqueue";
        let root = cfg.workspaces_dir().join(id);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("main.tex"), "version A").unwrap();
        let store = MetadataStore::connect(&cfg).await.unwrap();
        let owner = AuthUser {
            id: 1, email: "test@example.org".into(), display_name: "tester".into(),
            is_admin: false, via_agent: false, token_project_scope: None,
        };
        let project = Project {
            id: id.into(), owner_id: owner.id, title: "Test".into(), description: String::new(),
            compiler: "xelatex".into(), main_file: "main.tex".into(), template_code: None,
            storage_bytes: 0, last_build_id: None, is_archived: false, created_at: Utc::now(),
            updated_at: Utc::now(), role: Some(MemberRole::Owner), member_count: 1,
        };
        store.create_project(&project, &owner).await.unwrap();
        let hub = CollabHub::new(cfg.clone(), store.clone());
        let queue = CompileQueue::new(cfg.clone(), store.clone(), hub.clone());
        let _busy = queue.semaphore.acquire().await.unwrap();
        let job = queue.enqueue(id.into(), owner.id, None, None, false, None).await.unwrap();
        let pdf = cfg.artifacts_dir().join(id).join(format!("{}.pdf", job.id));
        let frozen = pdf.with_extension("input");
        let before = crate::compiler::input::read_info(&pdf).unwrap().unwrap();
        {
            let _guard = hub.lock_workspace_edit(id).await;
            std::fs::write(root.join("main.tex"), "version B").unwrap();
        }
        assert_eq!(std::fs::read_to_string(frozen.join("src/main.tex")).unwrap(), "version A");
        assert!(matches!(
            queue.enqueue(id.into(), owner.id, None, None, false, Some(&before.source_hash)).await,
            Err(AppError::Conflict(_))
        ));
        assert!(!queue.cancel_if_current(id, Some("wrong-build")));
        assert!(queue.cancel_if_current(id, Some(&job.id)));
        tokio::time::timeout(Duration::from_secs(3), async {
            while frozen.exists() { tokio::task::yield_now().await; }
        }).await.unwrap();
        assert_eq!(store.get_compile_job(id, &job.id).await.unwrap().unwrap().status, "cancelled");
        assert_eq!(queue.stats(), (0, 0, 1));
        assert!(store.get_project(id).await.unwrap().unwrap().last_build_id.is_none());
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn detects_truncated_aux_writefile_log() {
        let log = "(C:/texdata/builds/pdfc63e759ed/main.aux)\nRunaway argument?\n{\\contentsline {subsection}{\\nu \n./main.tex:35: File ended while scanning use of \\@writefile.\n";
        assert!(looks_like_corrupt_aux(log));
    }

    #[test]
    fn ignores_regular_latex_syntax_error() {
        let log = "./main.tex:42: Undefined control sequence.\nl.42 \\nonexistentmacro\n";
        assert!(!looks_like_corrupt_aux(log));
    }
}
