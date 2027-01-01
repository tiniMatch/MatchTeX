use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::models::{SyncTexPdfTarget, SyncTexSourceTarget, WordCountResult};
use regex::Regex;
use std::path::Path;
use std::process::Stdio;

fn clean_abs_path(p: &Path) -> String {
    let abs = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let s = abs.to_string_lossy().replace('\\', "/");
    // Strip Windows extended-length path prefix (`//?/C:/...`) that breaks TeX/SyncTeX
    s.strip_prefix("//?/").unwrap_or(&s).to_string()
}

/// Forward SyncTeX: source (file, line, col) -> PDF coordinates.
/// Searches `source_roots` in order (isolated `builds/<id>/src` first, then legacy `workspaces/<id>`).
pub async fn forward_search(
    cfg: &AppConfig,
    source_roots: &[&Path],
    pdf_path: &Path,
    file_rel: &str,
    line: u32,
    column: u32,
) -> AppResult<Vec<SyncTexPdfTarget>> {
    if !pdf_path.exists() {
        return Err(AppError::NotFound("尚未生成可定位的 PDF 产物".into()));
    }
    let synctex_exe = cfg.tex_executable("synctex");
    let output_arg = clean_abs_path(pdf_path);

    for root in source_roots {
        if !root.exists() {
            continue;
        }
        let root_abs = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let src_abs = clean_abs_path(&root_abs.join(file_rel));
        let input_arg = format!("{}:{}:{}", line.max(1), column, src_abs);

        let out = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            super::tool(cfg, &synctex_exe, &[&root_abs, pdf_path.parent().unwrap()], None)
                .args(["view", "-i", &input_arg, "-o", &output_arg])
                .current_dir(&root_abs)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| AppError::BadRequest("SyncTeX 定位超时".into()))?
        .map_err(|e| AppError::BadRequest(format!("调用 synctex 失败（请确认已安装 TeX Live）: {e}")))?;

        if !out.status.success() {
            tracing::warn!(stderr = %String::from_utf8_lossy(&out.stderr), "synctex view non-zero exit");
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        let parsed = parse_synctex_view_output(&stdout);
        if !parsed.is_empty() {
            return Ok(parsed);
        }
    }

    Ok(vec![])
}

/// Inverse SyncTeX: PDF (page, x, y) -> source (file, line, col).
pub async fn inverse_search(
    cfg: &AppConfig,
    source_roots: &[&Path],
    pdf_path: &Path,
    page: u32,
    x: f64,
    y: f64,
) -> AppResult<Option<SyncTexSourceTarget>> {
    if !pdf_path.exists() {
        return Err(AppError::NotFound("尚未生成可定位的 PDF 产物".into()));
    }
    let synctex_exe = cfg.tex_executable("synctex");
    let cwd = source_roots
        .iter()
        .copied()
        .find(|p| p.exists())
        .map(|p| p.canonicalize().unwrap_or_else(|_| p.to_path_buf()))
        .unwrap_or_else(|| std::env::temp_dir());
    let output_arg = format!(
        "{}:{:.2}:{:.2}:{}",
        page.max(1),
        x,
        y,
        clean_abs_path(pdf_path)
    );

    let out = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        super::tool(cfg, &synctex_exe, &[&cwd, pdf_path.parent().unwrap()], None)
            .args(["edit", "-o", &output_arg])
            .current_dir(&cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| AppError::BadRequest("SyncTeX 反向定位超时".into()))?
    .map_err(|e| AppError::BadRequest(format!("调用 synctex 失败: {e}")))?;

    if !out.status.success() {
        tracing::warn!(stderr = %String::from_utf8_lossy(&out.stderr), "synctex edit non-zero exit");
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    Ok(parse_synctex_edit_output(&stdout, source_roots))
}

pub fn parse_synctex_view_output(stdout: &str) -> Vec<SyncTexPdfTarget> {
    let mut results = Vec::new();
    let mut page: Option<u32> = None;
    let mut x = 0.0;
    let mut y = 0.0;
    let mut h = 0.0;
    let mut v = 0.0;
    let mut w = 0.0;
    let mut height = 0.0;

    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if let Some(val) = line.strip_prefix("Page:") {
            if let Some(p) = page.take() {
                results.push(SyncTexPdfTarget {
                    page: p,
                    x,
                    y,
                    h,
                    v,
                    w,
                    height,
                });
            }
            page = val.trim().parse().ok();
            x = 0.0;
            y = 0.0;
            h = 0.0;
            v = 0.0;
            w = 0.0;
            height = 0.0;
        } else if let Some(val) = line.strip_prefix("x:") {
            x = val.trim().parse().unwrap_or(0.0);
        } else if let Some(val) = line.strip_prefix("y:") {
            y = val.trim().parse().unwrap_or(0.0);
        } else if let Some(val) = line.strip_prefix("h:") {
            h = val.trim().parse().unwrap_or(0.0);
        } else if let Some(val) = line.strip_prefix("v:") {
            v = val.trim().parse().unwrap_or(0.0);
        } else if let Some(val) = line.strip_prefix("W:") {
            w = val.trim().parse().unwrap_or(0.0);
        } else if let Some(val) = line.strip_prefix("H:") {
            height = val.trim().parse().unwrap_or(0.0);
        }
    }
    if let Some(p) = page {
        results.push(SyncTexPdfTarget {
            page: p,
            x,
            y,
            h,
            v,
            w,
            height,
        });
    }
    results
}

pub fn parse_synctex_edit_output(stdout: &str, source_roots: &[&Path]) -> Option<SyncTexSourceTarget> {
    let mut input: Option<String> = None;
    let mut line: u32 = 1;
    let mut column: u32 = 0;

    for raw_line in stdout.lines() {
        let l = raw_line.trim();
        if let Some(v) = l.strip_prefix("Input:") {
            input = Some(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("Line:") {
            line = v.trim().parse().unwrap_or(1);
        } else if let Some(v) = l.strip_prefix("Column:") {
            column = v.trim().parse().unwrap_or(0);
        }
    }

    let raw_file = input?;
    let raw_norm = raw_file.replace('\\', "/");
    let raw_clean = raw_norm.strip_prefix("//?/").unwrap_or(&raw_norm);
    let raw_lower = raw_clean.to_lowercase();

    // Enforce path-component boundary against any allowed source root (`builds/<id>/src` or `workspaces/<id>`).
    let mut rel = None;
    for root in source_roots {
        let ws_norm = clean_abs_path(root);
        let ws_prefix = format!("{}/", ws_norm.trim_end_matches('/'));
        if raw_lower.starts_with(&ws_prefix.to_lowercase()) {
            let candidate = raw_clean
                .get(ws_prefix.len()..)
                .unwrap_or("")
                .trim_start_matches("./")
                .to_string();
            if !candidate.is_empty() && !candidate.contains("..") {
                rel = Some(candidate);
                break;
            }
        }
    }

    Some(SyncTexSourceTarget {
        file: rel?,
        line: line.max(1),
        column,
    })
}

/// Word count for a LaTeX project (uses `texcount` when installed, with accurate built-in CJK+EN fallback).
pub async fn count_project_words(
    cfg: &AppConfig,
    workspace_dir: &Path,
    main_file: &str,
) -> AppResult<WordCountResult> {
    // Try texcount first (with 15s timeout so a malformed file cannot stall API)
    let texcount_exe = cfg.tex_executable("texcount");
    let safe_main = main_file.replace('\\', "/");
    if !safe_main.starts_with('-') {
        if let Ok(Ok(out)) = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            super::tool(cfg, &texcount_exe, &[workspace_dir], None)
                .args(["-inc", "-utf8", "-chinese", "-alpha=+Latin", "-total", "-brief", "-stat", &safe_main])
                .current_dir(workspace_dir)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .output(),
        )
        .await
        {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                if let Some(parsed) = parse_texcount_brief(&stdout) {
                    return Ok(parsed);
                }
            }
        }
    }

    // Accurate built-in fallback counting all .tex files in workspace
    Ok(builtin_word_count(workspace_dir))
}

fn parse_texcount_brief(stdout: &str) -> Option<WordCountResult> {
    // Brief format: "<text>+<headers>+<captions> (<hdrs>/<floats>/<inline>/<display>) ..."
    let re = Regex::new(r"(\d+)\+(\d+)\+(\d+)\s+\(\d+/\d+/(\d+)/(\d+)\)").ok()?;
    let cap = re.captures(stdout)?;
    let text: u64 = cap[1].parse().ok()?;
    let headers: u64 = cap[2].parse().ok()?;
    let captions: u64 = cap[3].parse().ok()?;
    let math_inline: u64 = cap[4].parse().ok()?;
    let math_display: u64 = cap[5].parse().ok()?;
    let total_words = text + headers + captions;
    let mut chinese_chars = 0;
    let mut english_words = 0;
    for line in stdout.lines() {
        let Some((class, count)) = line.split_once(':') else { continue };
        if class == "Han" {
            chinese_chars = count.trim().parse().ok()?;
        } else if class.split('+').any(|script| script == "Latin") {
            english_words += count.trim().parse::<u64>().ok()?;
        }
    }
    // TeXcount's token frequency table and section counts can differ. Keep the
    // section total, using the frequency table only for the language breakdown.
    stdout.lines().find_map(|l| l.strip_prefix("All words:"))?.trim().parse::<u64>().ok()?;
    Some(WordCountResult {
        chinese_chars,
        english_words,
        total_words,
        headers_words: headers,
        captions_words: captions,
        math_inline,
        math_display,
        method: "texcount".into(),
    })
}

pub fn builtin_word_count(workspace_dir: &Path) -> WordCountResult {
    let re_comment = Regex::new(r"(?m)(^|[^\\])%.*$").unwrap();
    let re_cmd = Regex::new(r"\\[a-zA-Z@]+\*?(?:\[[^\]]*\])?").unwrap();
    let re_inline_math = Regex::new(r"\$[^$\n]+\$").unwrap();
    let re_display_math = Regex::new(r"(?s)(\$\$[^$]+\$\$|\\\[.*?\\\]|\\begin\{(?:equation|align|gather)\*?\}.*?\\end\{(?:equation|align|gather)\*?\})").unwrap();
    let re_en_word = Regex::new(r"[A-Za-z0-9]+(?:[-'][A-Za-z0-9]+)*").unwrap();

    let mut chinese_chars = 0u64;
    let mut english_words = 0u64;
    let mut math_inline = 0u64;
    let mut math_display = 0u64;

    for entry in walkdir::WalkDir::new(workspace_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        if entry
            .path()
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case("tex"))
            != Some(true)
        {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        // Strip preamble if \begin{document} exists
        let body = content
            .split_once("\\begin{document}")
            .map(|(_, after)| after)
            .unwrap_or(&content);
        let body = body.split_once("\\end{document}").map(|(b, _)| b).unwrap_or(body);

        let no_comments = re_comment.replace_all(body, "$1");
        math_display += re_display_math.find_iter(&no_comments).count() as u64;
        let no_disp = re_display_math.replace_all(&no_comments, " ");
        math_inline += re_inline_math.find_iter(&no_disp).count() as u64;
        let no_math = re_inline_math.replace_all(&no_disp, " ");
        let plain = re_cmd.replace_all(&no_math, " ");

        for ch in plain.chars() {
            if is_cjk(ch) {
                chinese_chars += 1;
            }
        }
        english_words += re_en_word.find_iter(&plain).count() as u64;
    }

    WordCountResult {
        chinese_chars,
        english_words,
        total_words: chinese_chars + english_words,
        headers_words: 0,
        captions_words: 0,
        math_inline,
        math_display,
        method: "builtin".into(),
    }
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texcount_splits_languages_across_body_headings_and_captions() {
        let mixed = "9+3+0 (1/0/1/0) Total\nWord: Freq\n---\nHan: 7\nLatin: 5\nAll words: 12\n";
        let result = parse_texcount_brief(mixed).unwrap();
        assert_eq!((result.chinese_chars, result.english_words, result.total_words), (7, 5, 12));
        assert_eq!((result.headers_words, result.math_inline), (3, 1));
        let english = "2+0+1 (0/1/0/0) Total\nWord: Freq\nLatin: 3\nAll words: 3\n";
        let result = parse_texcount_brief(english).unwrap();
        assert_eq!((result.chinese_chars, result.english_words, result.captions_words), (0, 3, 1));
        let other_scripts = "4+0+0 (0/0/0/0) Total\nHan: 1\nIs_alphabetic+Latin: 1\nIs_alphabetic: 1\nDigit: 1\nAll words: 4\n";
        let result = parse_texcount_brief(other_scripts).unwrap();
        assert_eq!((result.chinese_chars, result.english_words, result.total_words), (1, 1, 4));
        let paper = "13902+821+1135 (45/26/416/14) Total\nHan: 14551\nLatin: 687\nAll words: 15857";
        let stats = parse_texcount_brief(paper).unwrap();
        assert_eq!((stats.total_words, stats.math_display, stats.chinese_chars), (15858, 14, 14551));
        assert!(parse_texcount_brief("4+0+0 (0/0/0/0) Total").is_none());
    }

    #[test]
    fn test_synctex_view_parse() {
        let raw = "SyncTeX result begin\nOutput:main.pdf\nPage:3\nx:102.5\ny:250.0\nh:72.0\nv:240.0\nW:400.0\nH:14.2\nSyncTeX result end\n";
        let res = parse_synctex_view_output(raw);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].page, 3);
        assert!((res[0].y - 250.0).abs() < 0.01);
    }

    #[test]
    fn test_synctex_edit_parse_supports_isolated_src_and_legacy_workspace() {
        let root = std::env::temp_dir().join(format!("matchtex-synctex-{}", uuid::Uuid::new_v4()));
        let compile_src = root.join("builds/p1/src");
        let ws = root.join("workspaces/p1");
        std::fs::create_dir_all(&compile_src).unwrap();
        std::fs::create_dir_all(&ws).unwrap();

        let src_clean = clean_abs_path(&compile_src);
        let ws_clean = clean_abs_path(&ws);

        let from_isolated = format!(
            "SyncTeX result begin\nInput:{src_clean}/./chapters/01.tex\nLine:42\nColumn:5\nSyncTeX result end\n"
        );
        let parsed = parse_synctex_edit_output(&from_isolated, &[&compile_src, &ws]).unwrap();
        assert_eq!(parsed.file, "chapters/01.tex");
        assert_eq!(parsed.line, 42);
        assert_eq!(parsed.column, 5);

        let from_legacy = format!(
            "SyncTeX result begin\nInput:{ws_clean}/./main.tex\nLine:12\nColumn:0\nSyncTeX result end\n"
        );
        let parsed_legacy = parse_synctex_edit_output(&from_legacy, &[&compile_src, &ws]).unwrap();
        assert_eq!(parsed_legacy.file, "main.tex");
        assert_eq!(parsed_legacy.line, 12);

        let outside = "SyncTeX result begin\nInput:/etc/passwd\nLine:1\nColumn:0\nSyncTeX result end\n";
        assert!(parse_synctex_edit_output(outside, &[&compile_src, &ws]).is_none());

        std::fs::remove_dir_all(root).unwrap();
    }
}
