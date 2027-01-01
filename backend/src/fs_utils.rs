use crate::error::{AppError, AppResult};
use crate::models::FileNode;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const FORBIDDEN_TEX_CONFIG_FILES: &[&str] = &[
    "latexmkrc", ".latexmkrc", "texmf.cnf", ".texmf.cnf",
];

/// Validate a build_id or snapshot_id token strictly (`[A-Za-z0-9_-]{4,48}`).
pub fn validate_safe_id(id: &str) -> AppResult<&str> {
    if id.len() < 4 || id.len() > 48 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return Err(AppError::BadRequest("非法的任务或产物标识".into()));
    }
    Ok(id)
}

/// Validate and normalize a project-relative path (forward slashes, no traversal, Windows-safe).
pub fn normalize_rel_path(input: &str) -> AppResult<String> {
    let trimmed = input.trim().replace('\\', "/");
    let trimmed = trimmed.trim_start_matches('/').trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("文件路径不能为空".into()));
    }
    if trimmed.contains(char::is_control) || trimmed.len() > 240 {
        return Err(AppError::BadRequest("文件路径非法或过长".into()));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(AppError::BadRequest(format!("不允许的路径片段: {seg}")));
        }
        if seg.ends_with('.') || seg.ends_with(' ') {
            return Err(AppError::BadRequest(format!("Windows 不允许以点或空格结尾的名称: {seg}")));
        }
        if seg.contains(':') || seg.contains('*') || seg.contains('?') || seg.contains('"')
            || seg.contains('<') || seg.contains('>') || seg.contains('|')
        {
            return Err(AppError::BadRequest(format!("文件名包含非法字符: {seg}")));
        }
        let lower = seg.to_lowercase();
        if FORBIDDEN_TEX_CONFIG_FILES.contains(&lower.as_str()) {
            return Err(AppError::BadRequest(format!("出于安全策略，不允许上传或创建 {seg}")));
        }
        let stem = seg.split('.').next().unwrap_or(seg).to_uppercase();
        if RESERVED_WINDOWS_NAMES.contains(&stem.as_str()) {
            return Err(AppError::BadRequest(format!("文件名使用了 Windows 保留字: {seg}")));
        }
        parts.push(seg);
    }
    Ok(parts.join("/"))
}

/// Resolve a validated relative path under a workspace root, guaranteeing containment.
pub fn resolve_under_root(root: &Path, rel: &str) -> AppResult<(String, PathBuf)> {
    let norm = normalize_rel_path(rel)?;
    let mut full = root.to_path_buf();
    for component in Path::new(&norm).components() {
        let Component::Normal(part) = component else {
            return Err(AppError::BadRequest("检测到非法路径穿越".into()));
        };
        let child = full.join(part);
        // A native lookup may resolve NOTES.TXT to notes.txt (or a Windows short name).
        // Only exact directory entries can be used as disk paths and Yjs document keys.
        match fs::symlink_metadata(&child) {
            Ok(_) => {
                let mut exact = false;
                for entry in fs::read_dir(&full)? {
                    if entry?.file_name() == part {
                        exact = true;
                        break;
                    }
                }
                if !exact {
                    return Err(AppError::Conflict(format!("路径拼写与磁盘上的名称不同：{norm}")));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
        full = child;
    }
    Ok((norm, full))
}

pub fn is_text_file(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(
        ext.as_str(),
        "tex" | "sty" | "cls" | "bib" | "bst" | "txt" | "md" | "json" | "csv" | "py" | "m"
            | "c" | "cpp" | "h" | "rs" | "js" | "ts" | "yaml" | "yml" | "toml" | "cfg"
            | "cnf" | "def" | "ltx" | "tikz" | "gnuplot" | "r" | "sh" | "bat" | "ps1"
            | "latexmkrc" | "gitignore"
    ) || Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .map(|n| n.eq_ignore_ascii_case("latexmkrc") || n.eq_ignore_ascii_case(".latexmkrc"))
        .unwrap_or(false)
}

pub fn is_safe_inline_raster(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
}

pub fn is_image_file(path: &str) -> bool {
    is_safe_inline_raster(path)
}

/// Check if filename contains spaces, Chinese characters, or parentheses that may trouble LaTeX.
pub fn filename_latex_warning(rel_path: &str) -> Option<String> {
    let has_space = rel_path.contains(' ');
    let has_parens = rel_path.contains('(')
        || rel_path.contains(')')
        || rel_path.contains('（')
        || rel_path.contains('）');
    let has_non_ascii = !rel_path.is_ascii();
    if has_space || has_parens {
        Some("文件名包含空格或括号，在 \\includegraphics 中容易报错，建议改为英文/数字与下划线".into())
    } else if has_non_ascii && is_image_file(rel_path) {
        Some("图片文件名包含中文字符，建议改为英文文件名以提升 XeLaTeX 跨平台兼容性".into())
    } else {
        None
    }
}

/// Build a sorted recursive FileNode tree for a workspace directory.
pub fn build_file_tree(root: &Path) -> AppResult<Vec<FileNode>> {
    if !root.exists() {
        return Ok(vec![]);
    }
    build_dir_children(root, root)
}

fn build_dir_children(root: &Path, dir: &Path) -> AppResult<Vec<FileNode>> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(".matchtex") || name == ".DS_Store" || name == "Thumbs.db" {
            continue;
        }
        let path = entry.path();
        let meta = entry.metadata()?;
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        if meta.is_dir() {
            let children = build_dir_children(root, &path)?;
            dirs.push(FileNode {
                name,
                path: rel,
                kind: "dir".into(),
                size: 0,
                is_text: false,
                is_image: false,
                modified_at,
                children,
            });
        } else if meta.is_file() {
            files.push(FileNode {
                name,
                path: rel.clone(),
                kind: "file".into(),
                size: meta.len(),
                is_text: is_text_file(&rel),
                is_image: is_image_file(&rel),
                modified_at,
                children: vec![],
            });
        }
    }

    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    dirs.extend(files);
    Ok(dirs)
}

/// Compute total bytes inside a directory.
pub fn dir_size_bytes(root: &Path) -> u64 {
    if !root.exists() {
        return 0;
    }
    WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// Stable across ZIP wrapper names, mtimes and host directory iteration order.
pub fn file_manifest(root: &Path) -> AppResult<BTreeMap<String, [u8; 32]>> {
    let mut map = BTreeMap::new();
    for entry in walkdir::WalkDir::new(root).min_depth(1) {
        let entry = entry.map_err(|e| AppError::Internal(format!("项目目录读取失败: {e}")))?;
        let rel = entry.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        if entry.file_type().is_dir() {
            map.insert(format!("{rel}/"), [0; 32]);
        } else if entry.file_type().is_file() {
            let mut digest = Sha256::new();
            std::io::copy(&mut std::fs::File::open(entry.path())?, &mut digest)?;
            map.insert(rel, digest.finalize().into());
        }
    }
    Ok(map)
}

pub fn manifest_hash(files: &BTreeMap<String, [u8; 32]>) -> String {
    let mut digest = Sha256::new();
    for (path, hash) in files {
        digest.update(path.as_bytes());
        digest.update([0]);
        digest.update(hash);
    }
    hex::encode(digest.finalize())
}

pub fn workspace_hash(root: &Path) -> AppResult<String> {
    Ok(manifest_hash(&file_manifest(root)?))
}

/// Pack a workspace directory into a ZIP file.
// ZIP comments keep build settings outside the user's native source tree.
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub struct EntryPoint {
    pub main_file:String,
    pub compiler:String,
}
impl EntryPoint {
    pub fn project(p:&crate::models::Project)->Self {
        Self{main_file:p.main_file.clone(),compiler:p.compiler.clone()}
    }
    pub fn validate(&self,root:&Path)->AppResult<()> {
        let (name,path)=resolve_under_root(root,&self.main_file)?;
        if name!=self.main_file || name.starts_with('-') || !path.is_file() ||
           !matches!(self.compiler.as_str(),"xelatex"|"pdflatex"|"lualatex") {
            return Err(AppError::BadRequest("原版本的排版入口或编译器无效，未切换文稿".into()));
        }
        Ok(())
    }
}
const SETTINGS:&[u8]=b"MatchTeX workspace v2\n";
pub fn archive_entry(bytes:&[u8])->AppResult<Option<EntryPoint>> {
    let zip=zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_|AppError::BadRequest("无法读取工程压缩包".into()))?;
    zip.comment().strip_prefix(SETTINGS).map(|b|serde_json::from_slice(b)
        .map_err(|_|AppError::BadRequest("工程排版设置已损坏".into()))).transpose()
}

// Also accept a full edition backup made before source ZIPs carried settings.
pub fn import_source(bytes:&[u8],limit:u64)->AppResult<(std::borrow::Cow<'_,[u8]>,Option<EntryPoint>,Option<String>)> {
    let mut zip=zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_|AppError::BadRequest("无法读取 ZIP".into()))?;
    if zip.len()==3 && ["build.json","源文件.zip","论文.pdf"].iter().all(|s|zip.index_for_name(s).is_some()) {
        let read=|name:&str,cap:u64,zip:&mut zip::ZipArchive<Cursor<&[u8]>>|->AppResult<Vec<u8>>{
            let mut out=Vec::new();
            zip.by_name(name).map_err(anyhow::Error::from)?.take(cap+1).read_to_end(&mut out)?;
            if out.len() as u64>cap { return Err(AppError::QuotaExceeded("备份文件过大".into())) }
            Ok(out)
        };
        let info:crate::compiler::input::BuildInfo=serde_json::from_slice(&read("build.json",8*1024*1024,&mut zip)?)
            .map_err(|_|AppError::BadRequest("无法读取备份设置".into()))?;
        let source=read("源文件.zip",limit,&mut zip)?;
        let entry=EntryPoint{main_file:info.main_file,compiler:info.compiler};
        if archive_entry(&source)?.is_some_and(|s|s.main_file!=entry.main_file || s.compiler!=entry.compiler) {
            return Err(AppError::Conflict("备份中的主稿或编译器与排版记录不符".into()));
        }
        return Ok((source.into(),Some(entry),Some(info.source_hash)))
    }
    Ok((bytes.into(),archive_entry(bytes)?,None))
}

pub fn zip_directory(src_dir: &Path, dest_zip: &Path, settings:&EntryPoint) -> AppResult<u64> {
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = fs::File::create(dest_zip)?;
    write_workspace_zip(src_dir, file, true,Some(settings))?.sync_all()?;
    Ok(fs::metadata(dest_zip)?.len())
}

/// Pack a workspace directory into an in-memory ZIP buffer.
pub fn zip_directory_to_bytes(src_dir: &Path) -> AppResult<Vec<u8>> {
    Ok(write_workspace_zip(src_dir, Cursor::new(Vec::new()), false,None)?.into_inner())
}

// Files in our archive are already relative to the project root. This distinguishes
// a real sole project subdirectory from the wrapper commonly used in external ZIPs.
const WORKSPACE_ZIP_COMMENT: &str = "MatchTeX workspace v1";

pub fn zip_build_source(src_dir: &Path,settings:&EntryPoint) -> AppResult<Vec<u8>> {
    Ok(write_workspace_zip(src_dir, Cursor::new(Vec::new()), true,Some(settings))?.into_inner())
}

fn write_workspace_zip<W: Write + Seek>(src_dir: &Path, writer: W, exact: bool, settings:Option<&EntryPoint>) -> AppResult<W> {
    let mut zip = zip::ZipWriter::new(writer);
    if let Some(s)=settings {
        zip.set_comment(format!("{}{}",std::str::from_utf8(SETTINGS).unwrap(),serde_json::to_string(s).map_err(anyhow::Error::from)?));
    } else { zip.set_comment(WORKSPACE_ZIP_COMMENT); }
    let file_options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);

    for entry in WalkDir::new(src_dir).min_depth(1).sort_by_file_name() {
        let entry = entry.map_err(|err| AppError::Internal(format!("读取归档目录失败: {err}")))?;
        let rel = entry.path().strip_prefix(src_dir)
            .map_err(|err| AppError::Internal(format!("获取归档相对路径失败: {err}")))?
            .to_string_lossy().replace('\\', "/");
        if !exact && (rel.starts_with(".matchtex") || rel.ends_with(".DS_Store")) {
            continue;
        }
        if entry.file_type().is_dir() {
            zip.add_directory(rel, SimpleFileOptions::default().unix_permissions(0o755))
                .map_err(|err| AppError::Internal(format!("写入 ZIP 目录失败: {err}")))?;
        } else if entry.file_type().is_file() {
            zip.start_file(rel, file_options)
                .map_err(|err| AppError::Internal(format!("写入 ZIP 文件失败: {err}")))?;
            std::io::copy(&mut fs::File::open(entry.path())?, &mut zip)?;
        }
    }
    zip.finish().map_err(|err| AppError::Internal(format!("完成 ZIP 归档失败: {err}")))
}

/// Safely extract a ZIP archive into `dest_dir` with zip-slip, entry-count & zip-bomb limits.
pub enum ZipRoot {
    Import,
    Exact,
}

// Info-ZIP on macOS may write UTF-8 paths without the UTF-8 flag.
// Decode before both root detection and validation, never after joining paths.
fn zip_path_name(entry: &zip::read::ZipFile<'_, impl std::io::Read>) -> String {
    std::str::from_utf8(entry.name_raw()).unwrap_or_else(|_| entry.name()).replace('\\', "/")
}

pub fn extract_zip_safely(
    zip_bytes: &[u8],
    dest_dir: &Path,
    max_total_bytes: u64,
    root: ZipRoot,
) -> AppResult<Vec<String>> {
    const MAX_ZIP_ENTRIES: usize = 2000;
    let reader = std::io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| AppError::BadRequest(format!("无法解析 ZIP 压缩包: {e}")))?;

    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(AppError::QuotaExceeded(format!(
            "压缩包条目数超过安全上限（最多 {MAX_ZIP_ENTRIES} 项）"
        )));
    }

    let external_import = !matches!(root, ZipRoot::Exact) && archive.comment() != WORKSPACE_ZIP_COMMENT.as_bytes() && !archive.comment().starts_with(SETTINGS);
    let strip_prefix: Option<String> = if external_import {
        let mut raw_paths = Vec::new();
        for i in 0..archive.len() {
            let entry = archive
                .by_index(i)
                .map_err(|e| AppError::BadRequest(format!("读取 ZIP 条目失败: {e}")))?;
            let name = zip_path_name(&entry);
            if name.starts_with("__MACOSX/") || name.ends_with(".DS_Store") {
                continue;
            }
            raw_paths.push(name);
        }
        if !raw_paths.is_empty() {
            let first_root = raw_paths[0].split('/').next().unwrap_or("");
            let wrapped = match root {
                ZipRoot::Import => true,
                ZipRoot::Exact => false,
            };
            if wrapped && !first_root.is_empty()
                && raw_paths
                    .iter()
                    .all(|p| p.starts_with(&format!("{first_root}/")))
            {
                Some(format!("{first_root}/"))
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    fs::create_dir_all(dest_dir)?;
    let mut total_written: u64 = 0;
    let mut extracted_files = Vec::new();
    let mut chunk = [0u8; 32 * 1024];

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::BadRequest(format!("读取 ZIP 条目失败: {e}")))?;
        let raw_name = zip_path_name(&entry);
        if external_import && (raw_name.starts_with("__MACOSX/") || raw_name.ends_with(".DS_Store")) {
            continue;
        }
        let stripped = match &strip_prefix {
            Some(pfx) => raw_name.strip_prefix(pfx).unwrap_or(&raw_name),
            None => &raw_name,
        };
        let trimmed_dir = stripped.trim_end_matches('/');
        if trimmed_dir.is_empty() && external_import {
            continue;
        }
        let (norm, target_path) = match resolve_under_root(dest_dir, trimmed_dir) {
            Err(AppError::BadRequest(_)) if external_import && matches!(root, ZipRoot::Import) => continue,
            result => result?,
        };
        if (!external_import || !matches!(root, ZipRoot::Import)) && norm != trimmed_dir {
            return Err(AppError::BadRequest(format!("归档条目无法按原路径还原：{raw_name}")));
        }

        if !entry.is_dir() && target_path.exists() {
            return Err(AppError::BadRequest(format!("ZIP 包含重复路径：{norm}")));
        }
        if entry.is_dir() {
            fs::create_dir_all(&target_path)?;
            continue;
        }

        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = fs::File::create(&target_path)?;
        loop {
            let n = entry.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            total_written += n as u64;
            if total_written > max_total_bytes {
                let _ = fs::remove_file(&target_path);
                return Err(AppError::QuotaExceeded(format!(
                    "压缩包解压后超过项目配额上限（{} MB）",
                    max_total_bytes / 1024 / 1024
                )));
            }
            out.write_all(&chunk[..n])?;
        }
        extracted_files.push(norm);
    }

    Ok(extracted_files)
}

/// Read all text files from a snapshot ZIP archive into a map (rel_path -> content).
pub fn read_text_files_from_zip(zip_path: &Path) -> AppResult<BTreeMap<String, String>> {
    let file = fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| AppError::Internal(format!("无法打开快照归档: {e}")))?;
    let mut map = BTreeMap::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::Internal(format!("读取快照条目失败: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let name = zip_path_name(&entry);
        if is_text_file(&name) && entry.size() <= 2 * 1024 * 1024 {
            let mut s = String::new();
            if entry.read_to_string(&mut s).is_ok() {
                map.insert(name, s);
            }
        }
    }
    Ok(map)
}

/// Copy a directory recursively.
pub fn copy_dir_recursive(src: &Path, dst: &Path) -> AppResult<()> {
    copy_dir_filtered(src, dst, |_| true)
}

pub fn copy_dir_filtered(src: &Path, dst: &Path, include: impl Fn(&Path) -> bool) -> AppResult<()> {
    fs::create_dir_all(dst)?;
    for entry in WalkDir::new(src) {
        let entry = entry.map_err(std::io::Error::from)?;
        let rel = entry.path().strip_prefix(src).unwrap_or(entry.path());
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target)?;
        } else if entry.file_type().is_file() && include(rel) {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Incrementally mirror `src` into an isolated directory `dst` (e.g. `workspaces/<id>` -> `builds/<id>/src`).
/// Keeps `xelatex.exe` completely off live collaborative workspace files on Windows while staying fast
/// Compare bytes even for large binaries: overwrites can preserve size and mtime.
pub fn sync_dir_incremental(src: &Path, dst: &Path) -> AppResult<()> {
    fs::create_dir_all(dst)?;

    for entry in WalkDir::new(src) {
        let entry = entry.map_err(std::io::Error::from)?;
        let rel = entry.path().strip_prefix(src).unwrap_or(entry.path());
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dst.join(rel);

        if entry.file_type().is_dir() {
            if target.is_file() {
                fs::remove_file(&target)?;
            }
            fs::create_dir_all(&target)?;
        } else if entry.file_type().is_file() {
            if target.is_dir() {
                fs::remove_dir_all(&target)?;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }

            if !target.is_file() || !files_equal(entry.path(), &target)? {
                fs::copy(entry.path(), &target)?;
            }
        }
    }

    // Remove stale files and directories in `dst` that no longer exist in `src` (bottom-up).
    // Querying `src.join(rel)` directly is safe on both case-sensitive (Linux) and case-insensitive (Windows/macOS) filesystems.
    let mut stale_paths: Vec<(PathBuf, bool)> = Vec::new();
    for entry in WalkDir::new(dst).contents_first(true) {
        let entry = entry.map_err(std::io::Error::from)?;
        let rel = entry.path().strip_prefix(dst).unwrap_or(entry.path());
        if rel.as_os_str().is_empty() {
            continue;
        }
        let src_equiv = src.join(rel);
        if entry.file_type().is_dir() {
            if !src_equiv.is_dir() {
                stale_paths.push((entry.path().to_path_buf(), true));
            }
        } else if !src_equiv.is_file() {
            stale_paths.push((entry.path().to_path_buf(), false));
        }
    }
    for (p, is_dir) in stale_paths {
        if is_dir {
            fs::remove_dir_all(&p)?;
        } else {
            fs::remove_file(&p)?;
        }
    }

    Ok(())
}

fn files_equal(src: &Path, dst: &Path) -> std::io::Result<bool> {
    let mut a = fs::File::open(src)?;
    let mut b = fs::File::open(dst)?;
    if a.metadata()?.len() != b.metadata()?.len() { return Ok(false); }
    let (mut left, mut right) = ([0u8; 16384], [0u8; 16384]);
    loop {
        let n = a.read(&mut left)?;
        if n == 0 { return Ok(true); }
        b.read_exact(&mut right[..n])?;
        if left[..n] != right[..n] { return Ok(false); }
    }
}

/// Write a file atomically via temp file + OS atomic replace (NEVER deletes target before replace!).
pub fn write_bytes_atomic(path: &Path, content: &[u8]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!(
        "tmp.{}",
        uuid::Uuid::new_v4().simple()
    ));
    {
        use std::io::Write;
        let mut file=fs::File::create(&tmp)?;
        if let Err(e)=file.write_all(content).and_then(|_|file.sync_all()) {
            drop(file);
            let _=fs::remove_file(&tmp);
            return Err(e.into());
        }
    }

    let mut last_err = None;
    let backoffs_ms = [25u64, 50, 75, 100, 150, 200];
    for delay_ms in backoffs_ms {
        match atomic_replace_file(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    tracing::error!(path = %path.display(), error = ?last_err, "atomic write failed");
    Err(AppError::Internal("保存文件失败，请稍后重试".into()))
}

#[cfg(windows)]
fn atomic_replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let src_w: Vec<u16> = src.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst_w: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
fn atomic_replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::rename(src, dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_rel_path_blocks_traversal() {
        assert_eq!(normalize_rel_path("chapters/01.tex").unwrap(), "chapters/01.tex");
        assert_eq!(normalize_rel_path("\\figures\\plot.png").unwrap(), "figures/plot.png");
        assert!(normalize_rel_path("../secret.txt").is_err());
        assert!(normalize_rel_path("a/../../etc/passwd").is_err());
        assert!(normalize_rel_path("C:/Windows/win.ini").is_err());
        assert!(normalize_rel_path("CON.tex").is_err());
        assert!(normalize_rel_path(".latexmkrc").is_err());
        assert!(normalize_rel_path("sub/latexmkrc").is_err());
        assert!(normalize_rel_path("texmf.cnf").is_err());
        assert!(normalize_rel_path("bad. ").is_err());
        assert!(normalize_rel_path("").is_err());
        assert!(validate_safe_id("b_20261205_abcd1234").is_ok());
        assert!(validate_safe_id("../other/b_1").is_err());
    }

    #[test]
    fn existing_components_must_use_the_spelling_of_the_directory_entry() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(root.join("Drafts")).unwrap();
        fs::write(root.join("Drafts/notes.txt"), b"one").unwrap();
        assert!(resolve_under_root(&root, "Drafts/notes.txt").is_ok());
        assert!(resolve_under_root(&root, "Drafts/new/second.tex").is_ok());

        if root.join("drafts").exists() {
            assert!(matches!(resolve_under_root(&root, "drafts/new.tex"), Err(AppError::Conflict(_))));
            assert!(matches!(resolve_under_root(&root, "Drafts/NOTES.TXT"), Err(AppError::Conflict(_))));
        } else {
            fs::create_dir(root.join("drafts")).unwrap();
            fs::write(root.join("Drafts/NOTES.TXT"), b"two").unwrap();
            assert!(resolve_under_root(&root, "drafts/new.tex").is_ok());
            for (rel, expected) in [("Drafts/notes.txt", b"one"), ("Drafts/NOTES.TXT", b"two")] {
                let (_, full) = resolve_under_root(&root, rel).unwrap();
                assert_eq!(fs::read(full).unwrap(), expected);
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn import_preserves_utf8_names_without_the_language_flag() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("原稿/资料/章节.tex", SimpleFileOptions::default()).unwrap();
        zip.write_all(b"chapter").unwrap();
        let mut bytes = zip.finish().unwrap().into_inner();
        for (header, offset) in [(b"PK\x03\x04", 6), (b"PK\x01\x02", 8)] {
            let i = bytes.windows(4).position(|b| b == header).unwrap();
            bytes[i + offset + 1] &= !0x08;
        }
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let paths = extract_zip_safely(&bytes, &dir, 1000, ZipRoot::Import).unwrap();
        assert_eq!(paths, ["资料/章节.tex"]);
        assert_eq!(fs::read(dir.join(&paths[0])).unwrap(), b"chapter");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn exact_snapshot_restore_rejects_an_unrestorable_entry() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = SimpleFileOptions::default();
        zip.start_file("main.tex", opts).unwrap();
        zip.write_all(b"main").unwrap();
        let long_path = format!("{}/{}.tex", "a".repeat(120), "b".repeat(120));
        zip.start_file(long_path, opts).unwrap();
        zip.write_all(b"keep me").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let staging = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        assert!(matches!(extract_zip_safely(&bytes, &staging, 1000, ZipRoot::Exact), Err(AppError::BadRequest(_))));
        fs::remove_dir_all(staging).unwrap();
    }

    #[test]
    fn workspace_export_import_preserves_single_root_and_empty_directories() {
        let temp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let workspace = temp.join("project");
        fs::create_dir_all(workspace.join("章节/空目录/草稿")).unwrap();
        fs::write(workspace.join("章节/main.tex"), b"one").unwrap();
        let bytes = zip_directory_to_bytes(&workspace).unwrap();
        let restored = temp.join("restored");
        let paths = extract_zip_safely(&bytes, &restored, 1000, ZipRoot::Import).unwrap();
        assert_eq!(paths, ["章节/main.tex"]);
        assert!(restored.join("章节/空目录/草稿").is_dir());
        assert_eq!(fs::read(restored.join("章节/main.tex")).unwrap(), b"one");
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn proof_preserves_real_and_new_directories_in_one_file_archives() {
        let root = std::env::temp_dir().join(format!("matchtex-{}", uuid::Uuid::new_v4()));
        for (i, name) in ["code/plot.py", "新图/x.pdf", "paper/code/plot.py", "paper/main.tex"].iter().enumerate() {
            let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
            writer.start_file(*name, SimpleFileOptions::default()).unwrap();
            writer.write_all(b"v2").unwrap();
            let data = writer.finish().unwrap().into_inner();
            let dir = root.join(i.to_string());
            assert_eq!(extract_zip_safely(&data,&dir,100,ZipRoot::Exact).unwrap(), [*name]);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn imports_strip_external_wrapper_but_retain_empty_sibling_directory() {
        for wrapped in [false, true] {
            let prefix = if wrapped { "external/" } else { "" };
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let opts = SimpleFileOptions::default();
            zip.add_directory(format!("{prefix}empty/"), opts).unwrap();
            zip.start_file(format!("{prefix}src/main.tex"), opts).unwrap();
            zip.write_all(b"test").unwrap();
            let bytes = zip.finish().unwrap().into_inner();
            let dest = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
            assert_eq!(extract_zip_safely(&bytes, &dest, 1000, ZipRoot::Import).unwrap(), ["src/main.tex"]);
            assert!(dest.join("empty").is_dir());
            fs::remove_dir_all(dest).unwrap();
        }
    }

    #[test]
    fn test_filename_latex_warning() {
        assert!(filename_latex_warning("figures/plot_1.png").is_none());
        assert!(filename_latex_warning("figures/图 1(终版).png").is_some());
        assert!(filename_latex_warning("figures/拟合图.png").is_some());
    }

    #[test]
    fn same_length_and_timestamp_do_not_hide_a_replaced_large_image() {
        let root = std::env::temp_dir().join(format!("matchtex-image-{}", uuid::Uuid::new_v4()));
        let (src, dst) = (root.join("src"), root.join("dst"));
        fs::create_dir_all(&src).unwrap();
        let file = src.join("a.png");
        let mut bytes = vec![1u8; 2 * 1024 * 1024 + 1];
        fs::write(&file, &bytes).unwrap();
        sync_dir_incremental(&src, &dst).unwrap();
        let image = dst.join("a.png");
        let time = image.metadata().unwrap().modified().unwrap();
        *bytes.last_mut().unwrap() = 2;
        fs::write(&file, &bytes).unwrap();
        fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
        sync_dir_incremental(&src, &dst).unwrap();
        assert!(fs::read(image).unwrap() == bytes);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sync_dir_incremental_updates_changed_files_and_prunes_stale_entries() {
        let root = std::env::temp_dir().join(format!("matchtex-sync-test-{}", uuid::Uuid::new_v4()));
        let src = root.join("ws");
        let dst = root.join("src_mirror");
        fs::create_dir_all(src.join("figures")).unwrap();
        fs::write(src.join("main.tex"), b"v1").unwrap();
        fs::write(src.join("figures/a.png"), b"img1").unwrap();

        sync_dir_incremental(&src, &dst).unwrap();
        assert_eq!(fs::read(dst.join("main.tex")).unwrap(), b"v1");
        assert_eq!(fs::read(dst.join("figures/a.png")).unwrap(), b"img1");

        // Same-length modification must still be copied (byte compare, not just len/mtime)
        fs::write(src.join("main.tex"), b"v2").unwrap();
        fs::remove_file(src.join("figures/a.png")).unwrap();
        fs::create_dir_all(src.join("sections")).unwrap();
        fs::write(src.join("sections/intro.tex"), b"hello").unwrap();

        sync_dir_incremental(&src, &dst).unwrap();
        assert_eq!(fs::read(dst.join("main.tex")).unwrap(), b"v2");
        assert!(!dst.join("figures/a.png").exists());
        assert_eq!(fs::read(dst.join("sections/intro.tex")).unwrap(), b"hello");

        fs::remove_dir_all(root).unwrap();
    }
}
