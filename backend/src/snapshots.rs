use crate::compiler::{input::Input, CompileQueue};
use crate::models::CompileJob;
use crate::fs_utils::{ZipRoot,EntryPoint,archive_entry,write_bytes_atomic};
use std::sync::Arc;
use crate::error::{AppError, AppResult};
use crate::fs_utils::{
    file_manifest, manifest_hash, workspace_hash,
    dir_size_bytes, extract_zip_safely, filename_latex_warning, is_text_file,
    read_text_files_from_zip, resolve_under_root, zip_directory,
};
use crate::models::{AuthUser, Snapshot};
use axum::body::Bytes;
use crate::state::AppState;
use chrono::{FixedOffset, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use similar::{ChangeTag, TextDiff};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

fn now_beijing_formatted(fmt: &str) -> String {
    let cst = FixedOffset::east_opt(8 * 3600).unwrap();
    Utc::now().with_timezone(&cst).format(fmt).to_string()
}

#[derive(Debug, Serialize)]
pub struct DiffLine {
    pub tag: String, // "equal" | "insert" | "delete"
    pub content: String,
}

#[derive(Debug, Serialize)]
pub struct FileDiff {
    pub path: String,
    pub status: String, // "modified" | "added" | "deleted" | "unchanged"
    pub additions: usize,
    pub deletions: usize,
    pub lines: Vec<DiffLine>,
}

/// Capture the committed workspace and its entry point under the same project gate.
pub async fn create_project_snapshot(
    state: &AppState,
    project_id: &str,
    user_id: u32,
    creator_name: &str,
    label: String,
    trigger_type: &str,
) -> AppResult<Snapshot> {
    let _guard = state.collab.lock_project(project_id).await;
    create_snapshot_locked(state, project_id, user_id, creator_name, label, trigger_type).await
}

pub(crate) async fn create_snapshot_locked(
    state: &AppState,
    project_id: &str,
    user_id: u32,
    creator_name: &str,
    label: String,
    trigger_type: &str,
) -> AppResult<Snapshot> {

    // UUIDv7 orders snapshots made in the same second.
    let snap_id = uuid::Uuid::now_v7().simple().to_string();
    let workspace_dir = state.cfg.workspaces_dir().join(project_id);
    let rel_archive = format!("{project_id}/{snap_id}.zip");
    let dest_zip = state.cfg.snapshots_dir().join(&rel_archive);

    let project=state.store.get_project(project_id).await?.ok_or_else(||AppError::NotFound("项目不存在".into()))?;
    let size_bytes = zip_directory(&workspace_dir, &dest_zip,&EntryPoint::project(&project))? as i64;
    let snap = Snapshot {
        id: snap_id,
        project_id: project_id.to_string(),
        created_by: user_id,
        creator_name: creator_name.to_string(),
        label: if label.trim().is_empty() {
            format!("快照 {}", now_beijing_formatted("%m-%d %H:%M"))
        } else {
            label.trim().chars().take(128).collect()
        },
        trigger_type: trigger_type.to_string(),
        archive_path: rel_archive,
        size_bytes,
        created_at: Utc::now(),
    };
    state.store.create_snapshot(&snap).await?;
    if trigger_type == "auto_compile" {
        if let Ok(pruned) = state.store.prune_auto_snapshots(project_id).await {
            remove_snapshot_archives(state, &pruned);
        }
    }
    Ok(snap)
}

fn remove_snapshot_archives(state: &AppState, snaps: &[Snapshot]) {
    for snap in snaps {
        if let Ok((_, zip_path)) = resolve_under_root(&state.cfg.snapshots_dir(), &snap.archive_path) {
            if let Err(e) = std::fs::remove_file(&zip_path) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(path = %zip_path.display(), error = ?e, "failed to delete snapshot archive");
                }
            }
        }
    }
}

/// Compute file-by-file diff between a historical snapshot and the current workspace.
pub async fn diff_snapshot_vs_current(
    state: &AppState,
    project_id: &str,
    snap_id: &str,
) -> AppResult<Vec<FileDiff>> {
    let _guard=state.collab.lock_project(project_id).await;

    let snap = state
        .store
        .get_snapshot(project_id, snap_id)
        .await?
        .ok_or_else(|| AppError::NotFound("快照不存在".into()))?;
    let zip_path = state.cfg.snapshots_dir().join(&snap.archive_path);
    if !zip_path.exists() {
        return Err(AppError::NotFound("快照归档文件已丢失".into()));
    }

    let old_files = read_text_files_from_zip(&zip_path)?;
    let ws_dir = state.cfg.workspaces_dir().join(project_id);
    let mut cur_files = BTreeMap::new();
    for entry in walkdir::WalkDir::new(&ws_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let rel = entry
            .path()
            .strip_prefix(&ws_dir)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        if is_text_file(&rel) {
            if let Ok(s) = std::fs::read_to_string(entry.path()) {
                cur_files.insert(rel, s);
            }
        }
    }

    let mut all_paths = BTreeSet::new();
    for k in old_files.keys() {
        all_paths.insert(k.clone());
    }
    for k in cur_files.keys() {
        all_paths.insert(k.clone());
    }

    let mut diffs = Vec::new();
    for path in all_paths {
        let old_str = old_files.get(&path).map(|s| s.as_str()).unwrap_or("");
        let cur_str = cur_files.get(&path).map(|s| s.as_str()).unwrap_or("");
        if old_str == cur_str {
            continue;
        }
        let status = match (old_files.contains_key(&path), cur_files.contains_key(&path)) {
            (false, true) => "added",
            (true, false) => "deleted",
            _ => "modified",
        };
        let diff = TextDiff::from_lines(old_str, cur_str);
        let mut additions = 0;
        let mut deletions = 0;
        let mut lines = Vec::new();
        for change in diff.iter_all_changes() {
            let tag = match change.tag() {
                ChangeTag::Equal => "equal",
                ChangeTag::Insert => {
                    additions += 1;
                    "insert"
                }
                ChangeTag::Delete => {
                    deletions += 1;
                    "delete"
                }
            };
            lines.push(DiffLine {
                tag: tag.into(),
                content: change.to_string(),
            });
        }
        diffs.push(FileDiff {
            path,
            status: status.into(),
            additions,
            deletions,
            lines,
        });
    }

    Ok(diffs)
}

/// Safe transactional snapshot restore:
/// 1. Validate & extract archive into sibling staging dir FIRST (exact paths, no top-level strip!).
/// 2. Require safety auto-backup snapshot to succeed before touching live workspace.
/// 3. Swap directories before discarding collaboration state. Roll back on failure.
pub async fn restore_project_snapshot(
    state: &AppState,
    project_id: &str,
    snap_id: &str,
    user_id: u32,
    creator_name: &str,
) -> AppResult<()> {
    let snap = state
        .store
        .get_snapshot(project_id, snap_id)
        .await?
        .ok_or_else(|| AppError::NotFound("快照不存在".into()))?;
    let zip_path = state.cfg.snapshots_dir().join(&snap.archive_path);
    if !zip_path.exists() {
        return Err(AppError::NotFound("快照归档文件缺失".into()));
    }

    let zip_bytes = std::fs::read(&zip_path)?;
    let max_bytes = state.cfg.compiler.max_project_mb * 1024 * 1024;
    let rand_tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let staging_dir = state
        .cfg
        .workspaces_dir()
        .join(format!("{project_id}.restore.{rand_tag}"));

    let _cleanup = TempDirGuard(staging_dir.clone());
    let files=extract_zip_safely(&zip_bytes, &staging_dir, max_bytes, ZipRoot::Exact)?;
    let mut settings=archive_entry(&zip_bytes)?;
    if let Some(entry)=&settings {entry.validate(&staging_dir)?;}

    let _guard = state.collab.lock_project(project_id).await;
    if settings.is_none() {
        let project=state.store.get_project(project_id).await?.ok_or_else(||AppError::NotFound("项目不存在".into()))?;
        let roots:Vec<_>=files.iter().filter(|s|s.ends_with(".tex") && std::fs::read_to_string(staging_dir.join(s))
            .is_ok_and(|t|t.lines().any(|l|l.trim_start().starts_with("\\documentclass")))).collect();
        if roots.len()>1 {
            return Err(AppError::Conflict("旧版本包含多个主稿，未记录使用哪一份，无法确定排版入口".into()));
        }
        let entry=EntryPoint{main_file:roots.first().map(|s|(*s).clone()).unwrap_or(project.main_file),compiler:project.compiler};
        entry.validate(&staging_dir)?;
        settings=Some(entry);
    }
    create_snapshot_locked(
        state,
        project_id,
        user_id,
        creator_name,
        format!("回滚前自动备份（目标：{}）", snap.label),
        "auto_compile",
    ).await?;

    let size = dir_size_bytes(&staging_dir) as i64;
    install_staged_locked(state, project_id, &staging_dir, size, None,settings).await
}

pub async fn resume_swaps(state:&AppState)->AppResult<()> {
    let root=state.cfg.workspaces_dir();
    for item in std::fs::read_dir(&root)? {
        let marker=item?.path();
        if marker.extension().and_then(|s|s.to_str())!=Some("swap") {continue;}
        let id=marker.file_stem().unwrap().to_string_lossy();
        let (tag,settings):(String,Option<EntryPoint>)=serde_json::from_slice(&std::fs::read(&marker)?).map_err(anyhow::Error::from)?;
        let tag=uuid::Uuid::parse_str(&tag).map_err(anyhow::Error::from)?;
        let backup=root.join(format!("{id}.old.{}",tag.simple()));
        let live=root.join(id.as_ref());
        if backup.is_dir() {
            if !live.exists() {
                rename_workspace(&backup,&live)?;
            } else {
                state.store.delete_all_yjs_states(&id).await?;
                if let Some(s)=settings {
                    s.validate(&live)?;
                    state.store.update_project(&id,None,None,Some(s.compiler),Some(s.main_file),None).await?;
                }
                state.store.touch_project(&id,Some(dir_size_bytes(&live) as i64)).await?;
                std::fs::remove_dir_all(backup)?;
            }
        }
        std::fs::remove_file(marker)?;
    }
    Ok(())
}

fn rename_workspace(src: &Path, dst: &Path) -> std::io::Result<()> {
    // Windows scanners may briefly hold an open handle without FILE_SHARE_DELETE.
    #[cfg(windows)]
    for ms in [25, 50, 100, 200] {
        match std::fs::rename(src, dst) {
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) =>
                std::thread::sleep(std::time::Duration::from_millis(ms)),
            result => return result,
        }
    }
    std::fs::rename(src, dst)
}

/// The caller holds the workspace gate. Workers now use frozen inputs and
/// never take that gate, so waiting for the old compiler here is safe.
pub(crate) async fn install_staged_locked(
    state: &AppState, project_id: &str, staging: &Path, size: i64,
    replaced: Option<(&[String], &[String])>,settings:Option<EntryPoint>,
) -> AppResult<()> {
    state.compiler.clear_cache(project_id).await?;
    let workspace = state.cfg.workspaces_dir().join(project_id);
    let tag=uuid::Uuid::new_v4().simple().to_string();
    let backup = staging.with_file_name(format!("{project_id}.old.{tag}"));
    // Write intent first. A restart between the two directory renames must
    // restore the old tree, or finish the settings switch on the new tree.
    let marker=staging.with_file_name(format!("{project_id}.swap"));
    write_bytes_atomic(&marker,&serde_json::to_vec(&(&tag,&settings)).map_err(anyhow::Error::from)?)?;
    let had_workspace = workspace.exists();
    if had_workspace {
        rename_workspace(&workspace, &backup)?;
    }
    let rollback = || -> AppResult<()> {
        if workspace.exists() {
            rename_workspace(&workspace, staging)?;
        }
        if had_workspace {
            rename_workspace(&backup, &workspace)?;
        }
        Ok(())
    };
    if let Err(error) = rename_workspace(staging, &workspace) {
        tracing::error!(?error, "cannot activate staged workspace");
        rollback()?;
        return Err(AppError::Internal("切换工作区失败，原文件未受影响".into()));
    }

    // Keep untouched rooms, selection and undo history across a successful swap.
    let files = replaced.map(|(updated, deleted)| {
        updated.iter().chain(deleted).map(String::as_str)
            .filter(|p| !p.ends_with('/') && is_text_file(p)).collect::<Vec<_>>()
    });
    let cleared = match &files {
        Some(files) => state.store.delete_yjs_files(project_id, files).await,
        None => state.store.delete_all_yjs_states(project_id).await,
    };
    let cleared=match (cleared,settings) {
        (Ok(()),Some(s))=>state.store.update_project(project_id,None,None,Some(s.compiler),Some(s.main_file),None).await,
        (result,_)=>result,
    };
    if let Err(error) = cleared {
        rollback()?;
        return Err(error);
    }
    if let Some(files) = files {
        for path in files {
            state.collab.invalidate_file(project_id, path);
        }
    } else {
        state.collab.invalidate_project(project_id);
    }
    state.collab.notify(project_id,None,None);
    let _=std::fs::remove_file(marker);
    if had_workspace {
        let _ = std::fs::remove_dir_all(backup);
    }
    state.store.touch_project(project_id, Some(size)).await?;
    Ok(())
}

/// Permanently delete a snapshot record and its archive zip from disk.
pub async fn delete_project_snapshot(
    state: &AppState,
    project_id: &str,
    snap_id: &str,
) -> AppResult<()> {
    let _guard = state.collab.lock_project(project_id).await;
    let Some(snap) = state.store.delete_snapshot(project_id, snap_id).await? else {
        return Err(AppError::NotFound("快照不存在".into()));
    };
    if let Ok((_, zip_path)) = resolve_under_root(&state.cfg.snapshots_dir(), &snap.archive_path) {
        if let Err(e) = std::fs::remove_file(&zip_path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(path = %zip_path.display(), error = ?e, "failed to delete snapshot archive");
            }
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct ProofOptions {
    pub path: Option<String>,
    pub compiler: Option<String>,
    pub main_file: Option<String>,
    pub base_hash: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProofWarning {
    pub path: String,
    pub warning: String,
}

#[derive(Debug, Serialize)]
pub struct ProofPreview {
    pub base_hash: String,
    pub added: Vec<String>,
    pub updated: Vec<String>,
    pub unchanged_count: usize,
    pub missing_in_zip: Vec<String>,
    pub warnings: Vec<ProofWarning>,
    pub zip_file_count: usize,
}

pub(crate) struct TempDirGuard(pub(crate) PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

type Manifest = BTreeMap<String, [u8; 32]>;

fn sync_entries(files: &mut Manifest, workspace: &mut Manifest) {
    // A non-empty folder is implicit in the paths below it. Empty folders
    // must appear in the diff or a merge can silently discard them.
    fn parents(map: &Manifest) -> BTreeSet<String> {
        map.keys().filter_map(|path| {
            let end = path.trim_end_matches('/').rfind('/')?;
            Some(path[..=end].to_owned())
        }).collect()
    }
    for path in parents(workspace) {
        workspace.remove(&path);
    }
    for path in parents(files) {
        files.remove(&path);
        workspace.remove(&path);
    }
}

// Extract outside the workspace gate. Preview and apply use the same comparison,
// but apply always reads the live workspace again under the gate.
async fn stage_zip(
    state: &AppState,
    project_id: &str,
    bytes: Option<Bytes>,
    file: Option<String>,
) -> AppResult<(TempDirGuard, Manifest)> {
    let max = state.cfg.compiler.max_project_mb * 1024 * 1024;
    let path = state.cfg.workspaces_dir().join(format!("{project_id}.sync.{}", uuid::Uuid::new_v4().simple()));
    tokio::task::spawn_blocking(move || {
        let staging = TempDirGuard(path);
        let Some(bytes) = bytes else {
            // A proof can compile the existing tree without a round trip of its sources.
            std::fs::create_dir(&staging.0)?;
            return Ok((staging, Manifest::new()));
        };
        if let Some(rel) = file {
            let (_, target) = resolve_under_root(&staging.0, &rel)?;
            std::fs::create_dir_all(target.parent().unwrap())?;
            std::fs::write(target, &bytes)?;
        } else {
            extract_zip_safely(&bytes, &staging.0, max, ZipRoot::Exact)?;
        }
        let files = file_manifest(&staging.0)?;
        Ok((staging, files))
    }).await.map_err(anyhow::Error::from)?
}

async fn compare_locked(
    state: &AppState,
    project_id: &str,
    zip_files: Manifest,
) -> AppResult<ProofPreview> {
    let root = state.cfg.workspaces_dir().join(project_id);
    let ws_files = tokio::task::spawn_blocking(move || file_manifest(&root))
        .await.map_err(anyhow::Error::from)??;
    let base_hash = manifest_hash(&ws_files);
    state.collab.remember_source_locked(project_id, &base_hash);
    Ok(compare_files(zip_files, ws_files, base_hash))
}

fn compare_files(mut zip_files: Manifest, mut ws_files: Manifest, base_hash: String) -> ProofPreview {
    sync_entries(&mut zip_files, &mut ws_files);

    let mut added = Vec::new();
    let mut updated = Vec::new();
    let mut unchanged_count = 0usize;
    let mut warnings = Vec::new();

    for (path, z_hash) in &zip_files {
        if let Some(w) = filename_latex_warning(path) {
            warnings.push(ProofWarning {
                path: path.clone(),
                warning: w,
            });
        }
        match ws_files.get(path) {
            None => added.push(path.clone()),
            Some(w_hash) if w_hash != z_hash => updated.push(path.clone()),
            Some(_) => unchanged_count += 1,
        }
    }

    let missing_in_zip: Vec<String> = ws_files
        .keys()
        .filter(|p| !zip_files.contains_key(*p))
        .cloned()
        .collect();

    ProofPreview {
        base_hash,
        added,
        updated,
        unchanged_count,
        missing_in_zip,
        warnings,
        zip_file_count: zip_files.len(),
    }
}

fn summarize_zip_changes(updated: &[String], added: &[String]) -> String {
    let basename = |p: &str| p.trim_end_matches('/').rsplit('/').next().unwrap_or(p).to_string();
    let mut parts = Vec::new();
    let total = updated.len() + added.len();
    if !updated.is_empty() {
        let names: Vec<String> = updated.iter().take(2).map(|p| basename(p)).collect();
        parts.push(format!("改 {}", names.join("、")));
    }
    if !added.is_empty() && parts.len() < 2 {
        let names: Vec<String> = added.iter().take(2).map(|p| basename(p)).collect();
        parts.push(format!("增 {}", names.join("、")));
    }
    let summary = if parts.is_empty() {
        "同步备份".to_string()
    } else if total > 2 {
        format!("{} 等 {} 处", parts.join(" / "), total)
    } else {
        parts.join(" / ")
    };
    summary.chars().take(90).collect()
}

fn complete_staging(ws_dir: &Path, staging_dir: &Path, to_keep: &[String], max_bytes: u64) -> AppResult<u64> {
    for path in to_keep {
        let (_, dst) = resolve_under_root(staging_dir, path)?;
        if path.ends_with('/') {
            std::fs::create_dir_all(dst)?;
        } else {
            let (_, src) = resolve_under_root(ws_dir, path)?;
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(src, dst)?;
        }
    }
    let final_size = dir_size_bytes(staging_dir);
    if final_size > max_bytes {
        return Err(AppError::QuotaExceeded(format!(
            "合并后的项目总大小超过 {} MB 配额上限",
            max_bytes / (1024 * 1024)
        )));
    }
    Ok(final_size)
}

// Comparisons require the same base as the review PDF, including the entry point.
fn matching_build(state: &AppState, project: &crate::models::Project, hash: &str, main: &str, engine: &str)
    -> Option<crate::compiler::input::BuildInfo>
{
    let build = project.last_build_id.as_ref()?;
    let pdf = state.cfg.artifacts_dir().join(&project.id).join(format!("{build}.pdf"));
    let info = crate::compiler::input::read_info(&pdf).ok()??;
    (pdf.is_file() && info.build_id == *build && info.source_hash == hash
        && info.main_file == main && info.compiler == engine).then_some(info)
}

/// Merge only in the temporary tree. Release the editing gate before waiting
/// for TeX and keep the guard alive until the engine exits, even on disconnect.
pub(crate) async fn proof_project_zip(
    state: AppState, project: crate::models::Project, user_id: u32, bytes: Option<Bytes>, options: ProofOptions, retain: bool,
) -> AppResult<Vec<u8>> {
    let id = &project.id;
    if options.base_hash.is_empty() {
        return Err(AppError::BadRequest("请先读取 /files 的 base_hash 或 /file/raw 的 X-MatchTeX-Base".into()));
    }
    let expected = options.base_hash;
    let main = options.main_file.unwrap_or_else(|| project.main_file.clone());
    let engine = options.compiler.unwrap_or_else(|| project.compiler.clone());
    let (staging, files) = stage_zip(&state, id, bytes, options.path).await?;
    // A secondary deliverable must never replace the editor's main PDF.
    let keep = retain && main == project.main_file && engine == project.compiler;
    let (preview, original) = {
        let _gate = state.collab.lock_project(id).await;
        let diff = compare_locked(&state, id, files).await?;
        if diff.base_hash != expected {
            return Err(AppError::Conflict("项目已修改，请先合并后再试排".into()));
        }
        complete_staging(&state.cfg.workspaces_dir().join(id), &staging.0, &diff.missing_in_zip,
            state.cfg.compiler.max_project_mb * 1024 * 1024)?;
        let original = matching_build(&state, &project, &diff.base_hash, &main, &engine)
            .map(|info| crate::references::References::read(&state.cfg.workspaces_dir().join(id), &info.inputs, &info.printed))
            .unwrap_or_default();
        (diff, original)
    };
    tokio::spawn(async move {
        let job = CompileQueue::new_job(project.id, user_id, engine, main)?;
        let mut input = Input::create(&state.cfg, &job, project.template_code, Some(&staging.0))?;
        let key = (job.project_id.clone(), user_id);
        if keep {
            *state.proofs.running.entry(key.clone()).or_default() += 1;
        }
        let result = state.compiler.proof(job, &input.path).await;
        if keep {
            state.proofs.running.remove_if_mut(&key, |_, count| {
                *count -= 1;
                *count == 0
            });
        }
        let job = result?;
        let result = input.path.join("result");
        let success = job.status == "success";
        if success {
            std::fs::rename(result.join(format!("{}.pdf", job.id)), result.join("proof.pdf"))?;
            let sync = result.join(format!("{}.synctex.gz", job.id));
            if sync.exists() {
                std::fs::rename(sync, input.path.join("proof.synctex.gz"))?;
            }
        }
        let pages = job.raw_log.lines().rev()
            .find(|line| line.starts_with("Output written on "))
            .and_then(|line| line.rsplit_once('('))
            .and_then(|(_, tail)| tail.split_once(" page"))
            .and_then(|(n, _)| n.parse::<u32>().ok())
            .filter(|_| success);
        let mut reference_notes = Vec::new();
        if success {
            input.record_edition(&input.path.join("out"),&result.join("proof.pdf"),&job)?;
            if input.info.inputs.contains(&job.main_file) {
                reference_notes = original.compare(&crate::references::References::read(&input.source(), &input.info.inputs, &input.info.printed));
            }
            reference_notes.extend_from_slice(&input.info.reference_notes);
        }
        let fallback;
        let diagnostics = if success {
            &input.info.diagnostics
        } else {
            fallback = crate::compiler::log_parser::diagnostics(job.raw_log.as_bytes())?;
            &fallback
        };
        let mut report = serde_json::json!({
            "pages": pages, "job": job, "preview": preview,
            "diagnostics": {
                "reference_notes": reference_notes,
                "issues": crate::compiler::log_parser::proof_issues(&job.parsed_logs, diagnostics),
                "missing_glyphs": !diagnostics.missing_glyphs.is_empty(),
                "overflow": diagnostics.overflow,
                "unresolved_references": diagnostics.unresolved_references,
            },
        });
        if keep && success {
            report["proof_id"] = serde_json::json!(job.id);
            report["review_url"] = serde_json::json!(format!("{}/p/{}/review/{}",
                state.cfg.server.base_url.trim_end_matches('/'), job.project_id, job.id));
        }
        std::fs::write(result.join("proof.json"), serde_json::to_vec(&report).map_err(anyhow::Error::from)?)?;
        let archive = crate::fs_utils::zip_directory_to_bytes(&result)?;
        if keep && success {
            std::fs::remove_dir_all(input.path.join("out"))?;
            std::fs::remove_file(result.join("proof.json"))?;
            std::fs::rename(result.join("proof.pdf"), input.path.join("proof.pdf"))?;
            std::fs::remove_dir_all(result)?;
            state.proofs.remember(Proof { job, input, preview, reference_notes });
        }
        Ok(archive)
    }).await.map_err(anyhow::Error::from)?
}

// Keep independent proposals from overlapping conversations. Each immutable
// input owns its temporary files until adoption, expiry or eviction.
#[derive(Default)]
pub struct Proofs {
    recent: dashmap::DashMap<(String, u32), VecDeque<Arc<Proof>>>,
    running: dashmap::DashMap<(String, u32), usize>,
}

pub struct Proof {
    job: CompileJob,
    input: Input,
    preview: ProofPreview,
    reference_notes: Vec<String>,
}

impl Proofs {
    // A connection is not a task. Report only work observed by the compiler,
    // and only offer proposals that still match this author's current source.
    pub async fn status(&self, state: &AppState, project: &crate::models::Project, user: u32) -> AppResult<serde_json::Value> {
        let key = (project.id.clone(), user);
        let running = self.running.contains_key(&key);
        let recent = self.recent.get(&key).map(|v| v.clone()).unwrap_or_default();
        let mut latest = None;
        if !recent.is_empty() {
            let _gate = state.collab.lock_project(&project.id).await;
            let hash = state.collab.source_hash_locked(&project.id).await?;
            latest = recent.iter().find(|p| p.preview.base_hash == hash
                && p.job.main_file == project.main_file && p.job.compiler == project.compiler
                && (!p.preview.updated.is_empty() || !p.preview.added.is_empty()))
                .map(|p| &p.job.id);
        }
        Ok(serde_json::json!({ "running": running, "latest": latest }))
    }

    fn remember(self: &std::sync::Arc<Self>, proof: Proof) {
        let key = (proof.job.project_id.clone(), proof.job.triggered_by);
        let id = proof.job.id.clone();
        {
            let mut recent = self.recent.entry(key.clone()).or_default();
            recent.push_front(Arc::new(proof));
            recent.truncate(3);
        }
        let weak = std::sync::Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(7200)).await;
            if let Some(proofs) = weak.upgrade() {
                proofs.remove(&key, &id);
            }
        });
    }

    fn remove(&self, key: &(String, u32), id: &str) {
        self.recent.remove_if_mut(key, |_, recent| {
            recent.retain(|p| p.job.id != id);
            recent.is_empty()
        });
    }

    pub fn get(&self, project: &str, user: u32, id: &str) -> AppResult<Arc<Proof>> {
        self.recent.get(&(project.into(), user))
            .and_then(|recent| recent.iter().find(|p| p.job.id == id).cloned())
            .ok_or_else(|| AppError::Conflict("校样已过期、被替换或已采用，请查看当前版本".into()))
    }

    pub fn pdf(&self, project: &str, user: u32, id: &str) -> AppResult<Vec<u8>> {
        let proof = self.get(project, user, id)?;
        Ok(std::fs::read(proof.input.path.join("proof.pdf"))?)
    }
}

impl Proof {
    pub fn pdf_path(&self) -> PathBuf {
        self.input.path.join("proof.pdf")
    }

    async fn check_base(&self, state: &AppState, project: &crate::models::Project) -> AppResult<()> {
        let id = &self.job.project_id;
        let root = state.cfg.workspaces_dir().join(id);
        let hash = tokio::task::spawn_blocking(move || workspace_hash(&root))
            .await.map_err(anyhow::Error::from)??;
        state.collab.remember_source_locked(id, &hash);
        if project.main_file != self.job.main_file || project.compiler != self.job.compiler
            || hash != self.preview.base_hash
        {
            return Err(AppError::Conflict("试排后原稿或编译设置已变化。请合并后重新试排，未覆盖任何文件".into()));
        }
        Ok(())
    }

    // Compare with the original base only. Never present a collaborator's later
    // changes as deletions proposed by the agent.
    pub async fn review(&self, state: &AppState, project: &crate::models::Project) -> AppResult<serde_json::Value> {
        let id = &project.id;
        let base = state.cfg.workspaces_dir().join(id);
        let src = self.input.source();
        let mut files = Vec::new();
        {
            let _guard = state.collab.lock_project(id).await;
            self.check_base(state, project).await?;
            // Avoid loading binary or very large inputs into the web diff.
            let mut remaining = 2 * 1024 * 1024;
            let mut read = |file: PathBuf| -> Option<String> {
                let bytes = file.metadata().ok()?.len();
                if bytes > remaining { return None; }
                remaining -= bytes;
                std::fs::read_to_string(file).ok()
            };
            for path in self.preview.updated.iter().chain(&self.preview.added) {
                let added = self.preview.added.contains(path);
                let pair = if is_text_file(path) {
                    let old = if added { Some(String::new()) } else { read(base.join(path)) };
                    old.zip(read(src.join(path)))
                } else { None };
                files.push((path.clone(), added, pair));
            }
        }
        let changes = tokio::task::spawn_blocking(move || {
            files.into_iter().map(|(path, added, pair)| {
                let lines = pair.map(|(old, new)| {
                    let diff = TextDiff::configure().timeout(std::time::Duration::from_millis(200))
                        .diff_lines(&old, &new);
                    diff.iter_all_changes().filter(|c| c.tag() != ChangeTag::Equal).map(|c| {
                        serde_json::json!({
                            "before": c.old_index().map(|i| i+1),
                            "after": c.new_index().map(|i| i+1),
                            "text": c.value().trim_end_matches(['\r', '\n']),
                        })
                    }).collect::<Vec<_>>()
                });
                serde_json::json!({ "path": path, "added": added, "lines": lines })
            }).collect::<Vec<_>>()
        }).await.map_err(anyhow::Error::from)?;
        let original = matching_build(state, project, &self.preview.base_hash, &self.job.main_file, &self.job.compiler)
            .map(|info| info.build_id);
        // The author and the download confirmation use the same delivery
        // risks. The full log and point measurements stay available to agents.
        let info = &self.input.info;
        let mut issues = crate::compiler::log_parser::proof_issues(&[], &info.diagnostics);
        for risk in &info.risks {
            if risk.starts_with("数字后的 %") {
                issues.push(serde_json::json!({"message":risk, "file":null, "line":null}));
            }
        }
        Ok(serde_json::json!({
            "original_build": original,
            "title": project.title,
            "changes": changes, "reference_notes": self.reference_notes,
            "issues": issues,
            "warnings": self.job.warning_count,
            "messages": self.job.parsed_logs.iter().map(|e| &e.message).collect::<Vec<_>>(),
        }))
    }

    pub async fn apply(&self, state: &AppState, user: &AuthUser) -> AppResult<serde_json::Value> {
        let mut job = self.job.clone();
        let input = &self.input;
        let preview = &self.preview;
        let id = &job.project_id;
        let staging = TempDirGuard(state.cfg.workspaces_dir()
            .join(format!("{id}.sync.{}", uuid::Uuid::new_v4().simple())));
        let src = input.source();
        let dest = staging.0.clone();
        let hash = tokio::task::spawn_blocking(move || {
            crate::fs_utils::copy_dir_recursive(&src, &dest)?;
            workspace_hash(&dest)
        }).await.map_err(anyhow::Error::from)??;
        if hash != input.info.source_hash {
            return Err(AppError::Conflict("试排时源文件发生变化，未写回".into()));
        }

        let _guard = state.collab.lock_project(id).await;
        // A concurrent apply, replacement or expiry may have won while we copied.
        state.proofs.get(id, user.id, &job.id)?;
        let project = state.store.get_project(id).await?
            .ok_or_else(|| AppError::NotFound("项目不存在".into()))?;
        if !state.store.get_member_role(id, user.id).await?.is_some_and(|role| role.can_edit()) {
            return Err(AppError::Forbidden("已失去编辑权限，未写回校样".into()));
        }
        self.check_base(state, &project).await?;

        // Drain a previous build (including artifact pruning) before exposing
        // the reviewed path. The workspace gate prevents new admissions.
        state.compiler.cancel_project(id);
        let lock = state.compiler.project_lock(id);
        let _slot = lock.lock().await;
        // Reserve the reviewed bytes before changing the workspace. They are
        // inaccessible to readers until the job is published in the store.
        let stem = state.cfg.artifacts_dir().join(id).join(&job.id);
        let reviewed=std::fs::read(input.path.join("proof.pdf"))?;
        if input.info.pdf_hash.as_ref().is_some_and(|hash|*hash!=hex::encode(Sha256::digest(&reviewed))) {
            return Err(AppError::Conflict("校样文件已变化，请重新试排".into()))
        }
        write_bytes_atomic(&stem.with_extension("pdf"),&reviewed)?;
        let sync = input.path.join("proof.synctex.gz");
        if sync.exists() {
            std::fs::copy(&sync, stem.with_extension("synctex.gz"))?;
            job.synctex_artifact_path = Some(format!("{id}/{}.synctex.gz", job.id));
        }
        job.pdf_artifact_path = Some(format!("{id}/{}.pdf", job.id));
        drop(_slot);
        let backup = if hash == preview.base_hash {
            None
        } else {
            let label = format!("采用 AI 修改前 · {}", summarize_zip_changes(&preview.updated, &preview.added));
            let snap = create_snapshot_locked(state, id, user.id, &user.display_name, label, "auto_compile").await?;
            let size = dir_size_bytes(&staging.0);
            if let Err(e) = install_staged_locked(state, id, &staging.0, size as i64, Some((&preview.updated, &[])),None).await {
                let _ = std::fs::remove_file(stem.with_extension("pdf"));
                return Err(e);
            }
            state.collab.remember_source_locked(id, &hash);
            Some(snap.id)
        };

        job.created_at = Utc::now();
        job.finished_at = Some(job.created_at);
        if let Err(e) = state.store.create_compile_job(&job).await {
            tracing::error!(?e, "cannot register reviewed PDF");
            return Err(AppError::Internal("源文件已同步，但成稿登记失败。请核对当前版本，勿重复写回".into()));
        }
        input.publish();
        state.proofs.remove(&(id.clone(), user.id), &job.id);
        let _ = std::fs::remove_file(input.path.join("proof.pdf"));
        let _ = std::fs::remove_file(sync);
        state.compiler.prune_old_artifacts(&job.project_id, &job.id);
        Ok(serde_json::json!({
            "build_id":job.id, "backup_snapshot_id":backup, "added":preview.added,
            "updated":preview.updated, "source_hash":hash,
        }))
    }
}


#[tokio::test]
async fn proof_inputs_keep_relative_paths_without_modifying_the_workspace() {
    use crate::routes::tests::test_state;
    let (state, dir) = test_state(true).await;
    let id = "pabc12345678";
    let root = state.cfg.workspaces_dir().join(id);
    std::fs::create_dir_all(root.join("code")).unwrap();
    std::fs::write(root.join("main.tex"), "paper").unwrap();
    std::fs::write(root.join("code/figure.py"), "old").unwrap();
    for file in [Some("code/figure.py".to_string()), None] {
        let data = file.as_ref().map(|_| Bytes::from_static(b"new"));
        let (stage, files) = stage_zip(&state, id, data, file.clone()).await.unwrap();
        let _gate = state.collab.lock_project(id).await;
        let preview = compare_locked(&state, id, files).await.unwrap();
        assert_eq!(preview.updated, file.iter().cloned().collect::<Vec<_>>());
        assert!(preview.added.is_empty());
        complete_staging(&root, &stage.0, &preview.missing_in_zip, 1024).unwrap();
        assert_eq!(std::fs::read(stage.0.join("main.tex")).unwrap(), b"paper");
        let expected = if file.is_some() { b"new" } else { b"old" };
        assert_eq!(std::fs::read(stage.0.join("code/figure.py")).unwrap(), expected);
        assert_eq!(std::fs::read(root.join("code/figure.py")).unwrap(), b"old");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn failed_directory_switch_preserves_original_and_collaboration_state() {
    use crate::routes::{require_browser_auth, tests::{make_project, test_state}};
    let (state, dir) = test_state(true).await;
    let user = require_browser_auth(&Default::default(), &state).await.unwrap();
    let id = "pabc12345678";
    state.store.create_project(&make_project(id, user.id), &user).await.unwrap();
    let root = state.cfg.workspaces_dir().join(id);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.tex"), "before").unwrap();
    state.store.save_yjs_state(id, "main.tex", b"state").await.unwrap();
    let _guard = state.collab.lock_project(id).await;
    assert!(install_staged_locked(&state, id, &dir.join("missing"), 10, None,None).await.is_err());
    assert_eq!(std::fs::read(root.join("main.tex")).unwrap(), b"before");
    assert_eq!(state.store.load_yjs_state(id, "main.tex").await.unwrap().unwrap(), b"state");
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn reviewed_pdf_is_bound_to_the_author_and_unchanged_workspace() {
    use crate::routes::{require_browser_auth, tests::{make_project, test_state}};
    use std::fs;

    let (state, dir) = test_state(true).await;
    let user = require_browser_auth(&Default::default(), &state).await.unwrap();
    let project = make_project("pabc12345678", user.id);
    let id = &project.id;
    state.store.create_project(&project, &user).await.unwrap();
    let root = state.cfg.workspaces_dir().join(id);
    fs::create_dir_all(&root).unwrap();
    let text = root.join("main.tex");
    fs::write(&text, "before").unwrap();
    let mut earlier = None;
    for conflict in [true, false] {
        let mut job = CompileQueue::new_job(id.clone(), user.id, project.compiler.clone(), project.main_file.clone()).unwrap();
        job.status = "success".into();
        let build = job.id.clone();
        let staged = dir.join("proposal");
        fs::create_dir(&staged).unwrap();
        fs::write(staged.join("main.tex"), "agent").unwrap();
        let preview = compare_locked(&state, id, file_manifest(&staged).unwrap()).await.unwrap();
        let input = Input::create(&state.cfg, &job, None, Some(&staged)).unwrap();
        fs::write(input.path.join("proof.pdf"), b"reviewed bytes").unwrap();
        state.proofs.remember(Proof { job, input, preview, reference_notes: vec![] });
        assert!(state.proofs.get(id, user.id + 1, &build).is_err());
        assert!(state.proofs.status(&state, &project, user.id + 1).await.unwrap()["latest"].is_null());
        assert_eq!(state.proofs.status(&state, &project, user.id).await.unwrap()["latest"], build);
        let proof = state.proofs.get(id, user.id, &build).unwrap();
        assert_eq!(state.proofs.pdf(id, user.id, &build).unwrap(), b"reviewed bytes");
        let review = proof.review(&state, &project).await.unwrap();
        let lines = &review["changes"][0]["lines"];
        assert_eq!(lines[0]["before"], 1);
        assert_eq!(lines[1]["after"], 1);
        assert_eq!(lines[1]["text"], "agent");
        if conflict {
            earlier = Some(build.clone());
            fs::write(&text, "manual").unwrap();
            assert!(matches!(proof.review(&state, &project).await, Err(AppError::Conflict(_))));
            assert!(state.proofs.status(&state, &project, user.id).await.unwrap()["latest"].is_null());
            assert!(matches!(proof.apply(&state, &user).await, Err(AppError::Conflict(_))));
            assert_eq!(fs::read_to_string(&text).unwrap(), "manual");
            assert!(state.store.get_compile_job(id, &build).await.unwrap().is_none());
        } else {
            let other = earlier.as_deref().unwrap();
            assert!(state.proofs.get(id, user.id, other).is_ok());
            let result = proof.apply(&state, &user).await.unwrap();
            assert!(state.proofs.get(id, user.id, other).is_ok());
            assert!(result["backup_snapshot_id"].is_string());
            assert!(state.proofs.get(id, user.id, &build).is_err());
            assert_eq!(fs::read_to_string(&text).unwrap(), "agent");
            assert!(state.proofs.status(&state, &project, user.id).await.unwrap()["latest"].is_null());
            assert_eq!(state.store.get_project(id).await.unwrap().unwrap().last_build_id.as_ref(), Some(&build));
            let pdf = state.cfg.artifacts_dir().join(id).join(format!("{build}.pdf"));
            assert_eq!(fs::read(pdf).unwrap(), b"reviewed bytes");
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn rolling_history_keeps_manual_and_latest_fifteen_files() {
    use crate::routes::{require_browser_auth, tests::{make_project, test_state}};
    let (state, dir) = test_state(true).await;
    let owner = require_browser_auth(&Default::default(), &state).await.unwrap();
    let project = make_project("pabc12345678", owner.id);
    let id = &project.id;
    state.store.create_project(&project, &owner).await.unwrap();
    let root = state.cfg.workspaces_dir().join(id);
    std::fs::create_dir_all(&root).unwrap();
    for n in 0..=17 {
        std::fs::write(root.join("main.tex"), n.to_string()).unwrap();
        let trigger = if n == 0 { "manual" } else { "auto_compile" };
        create_project_snapshot(&state, id, owner.id, "Writer", n.to_string(), trigger).await.unwrap();
    }
    let versions = state.store.list_snapshots(id).await.unwrap();
    let labels: Vec<u32> = versions.iter().map(|v| v.label.parse().unwrap()).collect();
    assert_eq!(labels, (3..=17).rev().chain([0]).collect::<Vec<_>>());
    // Snapshots in the same second are ordered by ID.
    assert!(versions.windows(2).all(|pair| pair[0].id > pair[1].id));
    let folder = state.cfg.snapshots_dir();
    assert_eq!(std::fs::read_dir(folder.join(id)).unwrap().count(), 16);
    assert!(versions.iter().all(|v| folder.join(&v.archive_path).is_file()));
    std::fs::remove_dir_all(dir).unwrap();
}
