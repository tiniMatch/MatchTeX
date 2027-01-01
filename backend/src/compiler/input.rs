//! A queued job owns its inputs. Only successfully published builds keep them.
use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::fs_utils::{copy_dir_recursive, workspace_hash, zip_build_source};
use crate::models::CompileJob;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};
use zip::write::SimpleFileOptions;

#[derive(Serialize, Deserialize)]
pub struct BuildInfo {
    pub build_id: String,
    pub source_hash: String,
    pub main_file: String,
    pub compiler: String,
    pub template_code: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_notes: Vec<String>,
    #[serde(default)]
    pub printed: crate::references::Printed,
    #[serde(default)]
    pub inputs: Vec<String>,
    #[serde(default)]
    pub risks: Vec<String>,
    #[serde(default)]
    pub diagnostics: super::log_parser::Diagnostics,
    #[serde(default)]
    pub pdf_hash: Option<String>,
}

pub struct Input {
    pub(crate) path: PathBuf,
    pub info: BuildInfo,
    published: std::sync::atomic::AtomicBool,
}

impl Input {
    pub fn capture(
        cfg: &AppConfig,
        job: &CompileJob,
        template_code: Option<String>,
    ) -> AppResult<Self> {
        Self::create(cfg, job, template_code, None)
    }

    // Build directly under the final immutable source root. SyncTeX embeds
    // absolute paths, so moving this directory after review breaks navigation.
    pub fn create(
        cfg: &AppConfig,
        job: &CompileJob,
        template_code: Option<String>,
        staged: Option<&Path>,
    ) -> AppResult<Self> {
        let path = cfg
            .artifacts_dir()
            .join(&job.project_id)
            .join(format!("{}.input", job.id));
        fs::create_dir_all(path.parent().unwrap())?;
        fs::create_dir(&path)?;
        let mut input = Self {
            path,
            info: BuildInfo {
                build_id: job.id.clone(),
                source_hash: String::new(),
                main_file: job.main_file.clone(),
                compiler: job.compiler.clone(),
                template_code,
                created_at: job.created_at,
                reference_notes: vec![],
                printed: Default::default(),
                inputs: vec![],
                risks: vec![],
                diagnostics: Default::default(),
                pdf_hash: None,
            },
            published: false.into(),
        };
        if let Some(dir) = staged {
            fs::rename(dir, input.source())?;
        } else {
            copy_dir_recursive(&cfg.workspaces_dir().join(&job.project_id), &input.source())?;
        }
        input.info.source_hash = workspace_hash(&input.source())?;
        let bytes = serde_json::to_vec_pretty(&input.info).map_err(anyhow::Error::from)?;
        fs::write(input.path.join("build.json"), bytes)?;
        Ok(input)
    }

    // Pin observations to this edition, never look at the mutable cache during review.
    pub fn record_edition(&mut self, out: &Path, pdf: &Path, job: &CompileJob) -> AppResult<()> {
        self.info.pdf_hash = Some(hex::encode(Sha256::digest(fs::read(pdf)?)));
        let stem = Path::new(&self.info.main_file)
            .file_stem()
            .unwrap()
            .to_string_lossy();
        let mut files = std::collections::BTreeSet::new();
        let root = out.parent().unwrap().join("src");
        let mut record = |name: &str| {
            let path = Path::new(name);
            let path = path.strip_prefix(&root).unwrap_or(path);
            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or_default();
            if path.is_absolute() || !matches!(ext.to_ascii_lowercase().as_str(), "tex"|"bib"|"png"|"jpg"|"jpeg"|"pdf") {
                return;
            }
            let name = path.to_string_lossy().replace('\\', "/");
            if let Ok((rel, file)) = crate::fs_utils::resolve_under_root(&root, name.trim_start_matches("./")) {
                if file.is_file() {
                    files.insert(rel);
                }
            }
        };
        if let Ok(recorder) = fs::read_to_string(out.join(format!("{stem}.fls"))) {
            for line in recorder.lines().filter_map(|l| l.strip_prefix("INPUT ")) {
                record(line);
            }
        }
        if let Some(text) = edition_aux(out, &format!("{stem}.aux")) {
            self.info.printed = crate::references::printed(&text);
            if !text.lines().any(|line| line.trim_start().starts_with(r"\bibstyle{")) {
                self.info.reference_notes = crate::references::numeric_notes(&self.info.printed);
            }
            // Bibliography tools open their own inputs, outside TeX's recorder.
            for db in text.lines().filter_map(|l| l.trim().strip_prefix(r"\bibdata{")?.strip_suffix('}')) {
                for name in db.split(',').map(str::trim) {
                    record(&format!("{}.bib", name.trim_end_matches(".bib")));
                }
            }
            if text.contains(r"\abx@aux@") {
                if let Ok(log) = fs::read_to_string(out.join(format!("{stem}.blg"))) {
                    for line in log.lines() {
                        if let Some((_, name)) = line.split_once("Found BibTeX data source '") {
                            if let Some(name) = name.strip_suffix('\'') {
                                record(name);
                            }
                        }
                    }
                }
            }
        }
        self.info.inputs = files.into_iter().collect();
        self.info.diagnostics = match fs::File::open(out.join(format!("{stem}.log"))) {
            Ok(log) => super::log_parser::diagnostics(std::io::BufReader::new(log))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound =>
                super::log_parser::diagnostics(job.raw_log.as_bytes())?,
            Err(e) => return Err(e.into()),
        };
        for log in &job.parsed_logs {
            if log.message.starts_with("数字后的 %") {
                self.info.risks.push(log.message.clone());
            }
        }
        if let Some(risk) = self.info.diagnostics.layout_risk() {
            self.info.risks.push(risk);
        }
        if !self.info.diagnostics.missing_glyphs.is_empty() {
            self.info.risks.push("PDF 有字符未印出".into());
        }
        if self.info.diagnostics.unresolved_references {
            self.info.risks.push("有引用未解析或编号重复，请核对成稿".into());
        }
        let bytes = serde_json::to_vec_pretty(&self.info).map_err(anyhow::Error::from)?;
        crate::fs_utils::write_bytes_atomic(&self.path.join("build.json"), &bytes)
    }

    pub fn publish(&self) {
        self.published
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn source(&self) -> PathBuf {
        self.path.join("src")
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        if !*self.published.get_mut() {
            let _ = fs::remove_dir_all(&self.path);
            let _ = fs::remove_file(self.path.with_extension("pdf"));
            let _ = fs::remove_file(self.path.with_extension("synctex.gz"));
        }
    }
}

pub fn read_info(pdf: &Path) -> AppResult<Option<BuildInfo>> {
    match fs::read(pdf.with_extension("input").join("build.json")) {
        Ok(data) => Ok(Some(
            serde_json::from_slice(&data).map_err(anyhow::Error::from)?,
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn checked_pdf(pdf: &Path) -> AppResult<Vec<u8>> {
    let bytes = fs::read(pdf)?;
    if let Some(hash) = read_info(pdf)?.and_then(|info| info.pdf_hash) {
        if hex::encode(Sha256::digest(&bytes)) != hash {
            return Err(AppError::Conflict(
                "此版 PDF 与编译结果不符，请重新生成".into(),
            ));
        }
    }
    Ok(bytes)
}

pub fn backup(pdf: &Path) -> AppResult<Vec<u8>> {
    let info = read_info(pdf)?
        .ok_or_else(|| AppError::NotFound("此版没有可用的源文件，请重新编译".into()))?;
    let root = pdf.with_extension("input").join("src");
    if workspace_hash(&root)? != info.source_hash {
        return Err(AppError::Conflict("成稿源文件不完整，无法备份".into()));
    }
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    archive
        .start_file("论文.pdf", options)
        .map_err(anyhow::Error::from)?;
    archive.write_all(&checked_pdf(pdf)?)?;
    archive
        .start_file("源文件.zip", options)
        .map_err(anyhow::Error::from)?;
    archive.write_all(&zip_build_source(
        &root,
        &crate::fs_utils::EntryPoint {
            main_file: info.main_file.clone(),
            compiler: info.compiler.clone(),
        },
    )?)?;
    archive
        .start_file("build.json", options)
        .map_err(anyhow::Error::from)?;
    archive.write_all(&serde_json::to_vec_pretty(&info).map_err(anyhow::Error::from)?)?;
    let bytes = archive.finish().map_err(anyhow::Error::from)?.into_inner();
    // Pruning removes the PDF first. Never return a partially archived tree.
    if !pdf.is_file() {
        return Err(AppError::NotFound("此版刚被清理，请查看当前成稿".into()));
    }
    Ok(bytes)
}

pub fn clean_interrupted(cfg: &AppConfig) -> std::io::Result<()> {
    for project in fs::read_dir(cfg.artifacts_dir())? {
        let project = project?;
        if !project.file_type()?.is_dir() {
            continue;
        }
        for entry in fs::read_dir(project.path())? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "input")
                && !path.with_extension("pdf").is_file()
            {
                fs::remove_dir_all(path)?;
            }
        }
    }
    Ok(())
}

// \include writes one separate .aux per chapter. Only follow the main job's
// direct entries, in document order. A cache may still contain deleted chapters.
fn edition_aux(out: &Path, main: &str) -> Option<String> {
    let root = out.canonicalize().ok()?;
    let mut remaining = 2 * 1024 * 1024;
    let mut read = |name: &str| -> Option<String> {
        let name = crate::fs_utils::normalize_rel_path(name).ok()?;
        let path = root.join(name).canonicalize().ok()?;
        if !path.starts_with(&root) {
            return None;
        }
        let meta = fs::metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > remaining {
            return None;
        }
        remaining -= meta.len();
        fs::read_to_string(path).ok()
    };
    let aux = read(main)?;
    if !aux.contains(r"\@input{") {
        return Some(aux);
    }
    let mut result = String::with_capacity(aux.len());
    let mut seen = std::collections::HashSet::new();
    for line in aux.lines() {
        if let Some(file) = line
            .trim()
            .strip_prefix(r"\@input{")
            .and_then(|s| s.strip_suffix('}'))
        {
            if file.ends_with(".aux") && seen.len() < 512 && seen.insert(file) {
                if let Some(chapter) = read(file) {
                    result.push_str(&chapter);
                }
            }
        } else {
            result.push_str(line);
        }
        result.push('\n');
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn included_observations_use_only_this_editions_chapters_in_order() {
        let dir = std::env::temp_dir().join(format!("matchtex-{}", uuid::Uuid::new_v4()));
        let out = dir.join("out");
        fs::create_dir_all(out.join("chapters")).unwrap();
        fs::write(
            out.join("main.aux"),
            "A\n\\@input{chapters/b.aux}\nC\n\\@input{../x.aux}\n",
        )
        .unwrap();
        fs::write(out.join("chapters/b.aux"), "B").unwrap();
        fs::write(out.join("old.aux"), "old").unwrap();
        fs::write(dir.join("x.aux"), "x").unwrap();
        assert_eq!(edition_aux(&out, "main.aux").unwrap().trim(), "A\nB\nC");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn backup_keeps_the_matching_pdf_and_source_or_fails_closed() {
        let dir = std::env::temp_dir().join(format!("matchtex-{}", uuid::Uuid::new_v4()));
        let pdf = dir.join("sample.pdf");
        let input = pdf.with_extension("input");
        let src = input.join("src");
        fs::create_dir_all(src.join("章节")).unwrap();
        fs::write(&pdf, b"%PDF-test").unwrap();
        assert!(read_info(&pdf).unwrap().is_none());
        assert!(backup(&pdf).is_err());

        fs::write(src.join("章节/main.tex"), "稿件 A").unwrap();
        let info = BuildInfo {
            build_id: "sample".into(),
            source_hash: workspace_hash(&src).unwrap(),
            main_file: "章节/main.tex".into(),
            compiler: "xelatex".into(),
            template_code: None,
            created_at: chrono::Utc::now(),
            reference_notes: vec![],
            printed: Default::default(),
            inputs: vec![],
            risks: vec![],
            diagnostics: Default::default(),
            pdf_hash: None,
        };
        fs::write(input.join("build.json"), serde_json::to_vec(&info).unwrap()).unwrap();
        let mut pack = zip::ZipArchive::new(Cursor::new(backup(&pdf).unwrap())).unwrap();
        assert_eq!(pack.len(), 3);
        let mut bytes = Vec::new();
        pack.by_name("论文.pdf")
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, b"%PDF-test");
        let metadata: BuildInfo =
            serde_json::from_reader(pack.by_name("build.json").unwrap()).unwrap();
        assert_eq!(metadata.source_hash, info.source_hash);
        bytes.clear();
        pack.by_name("源文件.zip")
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        let restored = dir.join("restored");
        crate::fs_utils::extract_zip_safely(
            &bytes,
            &restored,
            1024,
            crate::fs_utils::ZipRoot::Import,
        )
        .unwrap();
        assert_eq!(workspace_hash(&restored).unwrap(), info.source_hash);

        fs::write(src.join("章节/main.tex"), "稿件 B").unwrap();
        assert!(matches!(backup(&pdf), Err(AppError::Conflict(_))));
        fs::remove_dir_all(dir).unwrap();
    }
}
