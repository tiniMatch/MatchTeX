use crate::models::ParsedLogEntry;
use regex::Regex;
use std::sync::OnceLock;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io::BufRead};

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct MissingGlyph {
    pub character: Option<char>,
    pub font: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Diagnostics {
    pub missing_glyphs: BTreeSet<MissingGlyph>,
    pub unresolved_references: bool,
    pub overflow: bool,
    #[serde(default)]
    pub oversized_float: bool,
    #[serde(default)]
    pub max_overflow_pt: f64,
}

// Scan the final engine pass, independently of the bounded debugging tail and UI rows.
// TeX names the font, but a missing glyph is not a source location or a page number.
pub fn diagnostics(mut log: impl BufRead) -> std::io::Result<Diagnostics> {
    let mut result = Diagnostics::default();
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if log.read_until(b'\n', &mut bytes)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&bytes);
        let line = line.trim_end();
        if let Some(detail) = line.strip_prefix("Missing character:") {
            let character = detail.split_once("(U+")
                .and_then(|(_, code)| code.split_once(')'))
                .and_then(|(hex, _)| u32::from_str_radix(hex, 16).ok())
                .and_then(char::from_u32)
                .or_else(|| detail.trim_start().strip_prefix("There is no ")?.chars().next());
            // XeTeX wraps long lines, usually in the middle of font feature options.
            let font = detail.split_once(" in font ").map(|(_, s)| {
                s.trim_start_matches('[').split([']', ':', '!']).next().unwrap().to_owned()
            }).filter(|s| !s.is_empty());
            result.missing_glyphs.insert(MissingGlyph { character, font });
        }
        if line.starts_with("LaTeX Warning: Float too large for page") {
            result.oversized_float = true;
            result.overflow = true;
        } else if line.starts_with(r"Overfull \hbox") || line.starts_with(r"Overfull \vbox") {
            result.overflow = true;
            if let Some(pt) = overflow_pt(line) {
                result.max_overflow_pt = result.max_overflow_pt.max(pt);
            }
        }
        result.unresolved_references |= reference_issue(line);
    }
    Ok(result)
}

fn overflow_pt(message: &str) -> Option<f64> {
    let (_, value) = message.split_once("page by ").or_else(|| message.split_once('('))?;
    value.split_once("pt")?.0.parse().ok()
}

impl Diagnostics {
    pub fn layout_risk(&self) -> Option<String> {
        if self.oversized_float {
            Some("图表高度超过一页，末尾可能缺失，请拆分或改用跨页表格".into())
        } else if self.max_overflow_pt >= 10.0 {
            // Ignore sub-character protrusions in the delivery prompt.
            Some(format!("内容超出版心约 {:.0} 磅，请检查是否重叠或被裁切", self.max_overflow_pt))
        } else {
            None
        }
    }
}

fn reference_issue(line: &str) -> bool {
    line.contains("undefined references") || line.contains("undefined citations")
        || (line.contains("undefined") && (line.contains("Citation ") || line.contains("Reference ")))
        || line.contains("multiply defined") || line.contains("multiply-defined labels")
}

/// Parse LaTeX compilation logs (supports `-file-line-error`, classic `! Error`, warnings & badboxes).
pub fn parse_latex_log(raw_log: &str, default_main: &str) -> (Vec<ParsedLogEntry>, i32, i32) {
    static RE_FILE_LINE_ERR: OnceLock<Regex> = OnceLock::new();
    static RE_LINE_NUM: OnceLock<Regex> = OnceLock::new();
    static RE_WARN_LINE: OnceLock<Regex> = OnceLock::new();
    static RE_BADBOX: OnceLock<Regex> = OnceLock::new();
    static RE_TEX_FILE_OPEN: OnceLock<Regex> = OnceLock::new();

    let re_file_line_err = RE_FILE_LINE_ERR.get_or_init(|| {
        Regex::new(r"^(?:\./)?((?:[A-Za-z]:)?[^:\r\n]+\.(?:tex|sty|cls|bib|ltx)):(\d+):\s*(.+)$").unwrap()
    });
    let re_line_num = RE_LINE_NUM.get_or_init(|| Regex::new(r"^l\.(\d+)\s*(.*)$").unwrap());
    let re_warn_line = RE_WARN_LINE.get_or_init(|| Regex::new(r"input line (\d+)").unwrap());
    let re_badbox = RE_BADBOX.get_or_init(|| {
        Regex::new(r"^(Overfull|Underfull)\s+\\[hv]box\s+(?:.*lines?\s+(\d+))?").unwrap()
    });
    let re_tex_open = RE_TEX_FILE_OPEN
        .get_or_init(|| Regex::new(r"\((?:\./([^()\r\n]+\.(?:tex|sty|cls|bib)))?|\)").unwrap());

    let lines: Vec<&str> = raw_log.lines().collect();
    let error_message = |msg: &str, raw: &str| {
        let source = raw.lines().skip(1).find_map(|l| re_line_num.captures(l))
            .and_then(|cap| cap.get(2)).map(|m| m.as_str().trim()).unwrap_or("");
        if source.is_empty() { msg.to_owned() } else { format!("{msg}  {source}") }
    };
    let mut entries: Vec<ParsedLogEntry> = Vec::new();
    let mut inputs = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i].trim_end();

        // TeX nests inputs in parentheses, often opening several on one line.
        // Count other parentheses as well so e.g. a class warning doesn't
        // make all subsequent body warnings point at the class file.
        for cap in re_tex_open.captures_iter(line) {
            if &cap[0] == ")" {
                inputs.pop();
            } else {
                inputs.push(cap.get(1).map(|m| m.as_str()));
            }
        }
        let current_file = || inputs.iter().rev().flatten().next()
            .copied().unwrap_or(default_main).replace('\\', "/");

        // 1. `-file-line-error` format: ./chapters/01.tex:42: Undefined control sequence.
        if let Some(cap) = re_file_line_err.captures(line) {
            let file = normalize_log_file(&cap[1]);
            let line_no = cap[2].parse::<u32>().ok();
            let msg = cap[3].trim().to_string();
            let mut raw = line.to_string();
            for next in lines.iter().skip(i + 1).take(6) {
                if re_file_line_err.is_match(next) || next.starts_with("! ") { break; }
                raw.push('\n');
                raw.push_str(next.trim_end());
                if re_line_num.is_match(next) { break; }
            }
            entries.push(ParsedLogEntry {
                level: "error".into(),
                file: Some(file),
                line: line_no,
                message: error_message(&msg, &raw),
                raw,
            });
            i += 1;
            continue;
        }

        // 2. Classic TeX error starting with `! `
        if let Some(rest) = line.strip_prefix("! ") {
            let mut raw = line.to_string();
            let mut line_no: Option<u32> = None;
            let mut lookahead = 1;
            while i + lookahead < lines.len() && lookahead <= 6 {
                let next = lines[i + lookahead].trim_end();
                if next.is_empty() {
                    break;
                }
                raw.push('\n');
                raw.push_str(next);
                if line_no.is_none() {
                    if let Some(lcap) = re_line_num.captures(next) {
                        line_no = lcap[1].parse::<u32>().ok();
                    }
                }
                lookahead += 1;
            }
            // Avoid duplicating if `-file-line-error` already captured this exact message
            let msg = error_message(rest.trim(), &raw);
            let already = entries.last().map(|e| e.message == msg).unwrap_or(false);
            if !already {
                entries.push(ParsedLogEntry {
                    level: "error".into(),
                    file: Some(current_file()),
                    line: line_no,
                    message: msg,
                    raw,
                });
            }
            i += lookahead;
            continue;
        }

        // 3. LaTeX / Package / Class / Bib / xdvipdfmx warnings
        if line.starts_with("LaTeX Warning:")
            || line.starts_with("LaTeX Font Warning:")
            || (line.starts_with("Package ") && line.contains("Warning:"))
            || (line.starts_with("Class ") && line.contains("Warning:"))
            || line.starts_with("Warning--")
            || line.starts_with("Missing character:")
            || line.starts_with("xdvipdfmx:warning:")
        {
            let mut msg = line.to_string();
            let mut lookahead = 1;
            while i + lookahead < lines.len() && lookahead <= 3 {
                let next = lines[i + lookahead];
                if next.starts_with('(') || next.starts_with("               ") {
                    msg.push(' ');
                    msg.push_str(next.trim());
                    lookahead += 1;
                } else {
                    break;
                }
            }
            let line_no = re_warn_line
                .captures(&msg)
                .and_then(|c| c[1].parse::<u32>().ok());
            entries.push(ParsedLogEntry {
                level: "warning".into(),
                file: (!line.starts_with("Missing character:")).then(current_file),
                line: line_no,
                message: msg.clone(),
                raw: msg,
            });
            i += lookahead;
            continue;
        }

        // 4. Overfull / Underfull badboxes
        if let Some(cap) = re_badbox.captures(line) {
            let line_no = cap.get(2).and_then(|n| n.as_str().parse().ok());
            entries.push(ParsedLogEntry {
                level: "badbox".into(),
                file: Some(current_file()),
                line: line_no,
                message: line.to_string(),
                raw: line.to_string(),
            });
        }

        i += 1;
    }

    // Count true totals BEFORE truncating displayed entries to 200
    let error_count = entries.iter().filter(|e| e.level == "error").count() as i32;
    let warning_count = entries
        .iter()
        .filter(|e| e.level == "warning" || e.level == "badbox")
        .count() as i32;
    // Preserve actionable diagnostics even after hundreds of package warnings.
    entries.sort_by_key(|e| {
        if e.level == "error" { 0 }
        else if e.message.starts_with("Missing character:") || e.message.contains("undefined") { 1 }
        else if e.message.starts_with("LaTeX Warning: Float too large for page") { 1 }
        else if e.message.starts_with("Overfull") { 2 }
        else { 3 }
    });
    entries.truncate(200);

    (entries, error_count, warning_count)
}

/// Actionable locations. A TeX input line is not a physical page. Use the
/// retained SyncTeX sidecar for page coordinates when the caller needs them.
pub fn proof_issues(log: &[ParsedLogEntry], report: &Diagnostics) -> Vec<serde_json::Value> {
    let mut rows: Vec<_> = log.iter().filter_map(|entry| {
        let m = entry.message.as_str();
        let kind = if m.contains("not found") && [".sty", ".cls", ".bst"].iter().any(|ext| m.contains(ext)) {
            "dependency"
        } else if m.contains("fontspec") && (m.contains("cannot be found") || m.contains("not found")) {
            "font"
        } else if entry.level == "error" {
            "error"
        } else if m.starts_with("Overfull ") || m.starts_with("LaTeX Warning: Float too large for page") {
            "overflow"
        } else if reference_issue(m) {
            "reference"
        } else { return None };
        let mut issue = serde_json::json!({
            "kind": kind, "message": m, "file": entry.file, "line": entry.line,
        });
        if kind == "overflow" {
            if let Some(amount) = overflow_pt(m) {
                issue["pt"] = serde_json::json!(amount);
            }
        }
        Some(issue)
    }).collect();
    if let Some(risk) = report.layout_risk() {
        if !rows.iter().any(|r| r["kind"] == "overflow" && if report.oversized_float {
            r["message"].as_str().is_some_and(|s| s.contains("Float too large"))
        } else { r["pt"].as_f64() == Some(report.max_overflow_pt) }) {
            rows.push(serde_json::json!({"kind":"overflow", "message":risk, "file":null, "line":null}));
        }
    }
    if report.unresolved_references && !rows.iter().any(|r| r["kind"] == "reference") {
        rows.push(serde_json::json!({
            "kind":"reference", "message":"有引用未解析或编号重复，请核对成稿", "file":null, "line":null,
        }));
    }
    for glyph in &report.missing_glyphs {
        let character = glyph.character.map(|c| c.to_string()).unwrap_or_else(|| "未知字符".into());
        let font = glyph.font.as_ref().map(|s| format!(" · {s}")).unwrap_or_default();
        rows.push(serde_json::json!({
            "kind": "missing_glyph", "character":glyph.character, "font":glyph.font,
            "message":format!("PDF 未印出「{character}」{font}"), "file":null, "line":null,
        }));
    }
    rows
}

/// A bare percent silently comments out the rest of a line. Restrict hints to
/// likely numeric prose, leaving intentional comments and literal blocks alone.
pub fn percent_warning(source: &str, file: &str) -> Option<ParsedLogEntry> {
    let mut literal_end = None;
    for (i, line) in source.lines().enumerate() {
        let line = line.trim_start();
        if let Some(end) = literal_end {
            if line.contains(end) { literal_end = None; }
            continue;
        }
        if line.starts_with(r"\begin{verbatim}") {
            literal_end = Some(r"\end{verbatim}");
        } else if line.starts_with(r"\begin{lstlisting}") {
            literal_end = Some(r"\end{lstlisting}");
        }
        if literal_end.is_some() || line.contains(r"\verb") { continue; }
        let Some((before, _)) = line.split_once('%') else { continue; };
        if before.ends_with(|c: char| c.is_ascii_digit()) {
            return Some(ParsedLogEntry {
                level: "warning".into(),
                file: Some(file.into()),
                line: Some(i as u32 + 1),
                message: r"数字后的 % 会注释本行剩余内容。要显示百分号，请写成 \%。".into(),
                raw: line.chars().take(120).collect(),
            });
        }
    }
    None
}

fn normalize_log_file(raw: &str) -> String {
    let s = raw.replace('\\', "/");
    s.trim_start_matches("./").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_pass_overflow() {
        let log = "LaTeX Warning: Float too large for page by 259.27263pt on input line 129.";
        let d = diagnostics(log.as_bytes()).unwrap();
        assert!(d.overflow && d.layout_risk().is_some());
        let issues = proof_issues(&parse_latex_log(log, "main.tex").0, &d);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0]["line"], 129);
        assert_eq!(issues[0]["pt"], 259.27263);
        for (n, warn) in [(0.8, false), (18.3, true)] {
            let d = diagnostics(format!("Overfull \\hbox ({n}pt too wide)").as_bytes()).unwrap();
            assert_eq!(d.layout_risk().is_some(), warn);
        }
    }

    #[test]
    fn warns_about_truncated_percent_but_not_literal_text() {
        let text = r"% 12% 示例
\begin{lstlisting}
12% raw
\end{lstlisting}
通勤时间缩短了 12\%，共 8 人。";
        assert!(percent_warning(text, "a.tex").is_none());
        let hint = percent_warning("正文\n通勤时间缩短了 12%，共 8 人。", "a.tex").unwrap();
        assert_eq!(hint.line, Some(2));
        assert_eq!(hint.file.as_deref(), Some("a.tex"));
    }

    #[test]
    fn warning_follows_last_input_on_a_packed_log_line() {
        let (entries, _, _) = parse_latex_log(
            "] (./a.tex [1]) (./b.tex [2]) (./ch/c.tex\nUnderfull \\hbox (badness 1661) in paragraph at lines 5--6",
            "main.tex",
        );
        assert_eq!(entries[0].file.as_deref(), Some("ch/c.tex"));
    }

    #[test]
    fn closing_class_restores_main_warning_context() {
        let (entries, _, _) = parse_latex_log(
            "(./main.tex (./paper.cls (other))\nLaTeX Warning: test on input line 230.", "main.tex",
        );
        assert_eq!(entries[0].file.as_deref(), Some("main.tex"));
    }

    #[test]
    fn delivery_checks_the_complete_pass_without_confusing_fonts_with_references() {
        let mut log = String::from("LaTeX Font Warning: Font shape 'x' undefined\n");
        for n in 0..230 {
            log.push_str(&format!("Missing character: There is no ? (U+{:X}) in font [Body]/OT:mapping=t\nex-text;!\n", 0x20000 + n));
        }
        log.push_str("Missing character: There is no 𠀀 in font Bold!\n".repeat(5).as_str());
        log.push_str(&"filler\n".repeat(90000));
        let d = diagnostics(log.as_bytes()).unwrap();
        assert_eq!(d.missing_glyphs.len(), 231);
        assert_eq!(d.missing_glyphs.first().unwrap().font.as_deref(), Some("Body"));
        assert_eq!(d.missing_glyphs.iter().filter(|g| g.character == Some('𠀀')).count(), 2);
        let issues = proof_issues(&[], &d);
        assert_eq!(issues.len(), 231);
        assert_eq!(issues[0]["character"], "𠀀");
        assert!(issues[0]["file"].is_null());
        assert!(!d.unresolved_references);
        assert!(reference_issue("LaTeX Warning: Label 'fig:test' multiply defined."));
        assert!(reference_issue("Package biblatex Warning: Citation 'x' on page 1 undefined"));
        assert!(reference_issue("LaTeX Warning: There were undefined references."));
    }

    #[test]
    fn missing_glyph_is_not_a_clean_build() {
        let (entries, errors, warnings) = parse_latex_log(
            "Missing character: There is no 𠮷 (U+20BB7) in font Example!", "main.tex",
        );
        assert_eq!((errors, warnings), (0, 1));
        assert!(entries[0].message.contains("U+20BB7"));
    }

    #[test]
    fn test_parse_latex_errors_and_warnings() {
        let sample = r#"
This is XeTeX, Version 3.141592653
(./main.tex
(./chapters/01.tex
./chapters/01.tex:42: Undefined control sequence.
l.42 \badcommand
                {hello}
LaTeX Warning: Reference `fig:missing' on page 2 undefined on input line 58.
Overfull \hbox (12.5pt too wide) in paragraph at lines 64--68
! Missing $ inserted.
l.71 x_1 + x_2
"#;
        let (entries, errs, warns) = parse_latex_log(sample, "main.tex");
        assert_eq!(errs, 2);
        assert_eq!(warns, 2);
        assert_eq!(entries[0].file.as_deref(), Some("chapters/01.tex"));
        assert_eq!(entries[0].line, Some(42));
        assert!(entries[0].message.contains(r"\badcommand"));
        assert_eq!(entries[1].level, "error");
        assert_eq!(entries[1].line, Some(71));
        assert_eq!(entries[2].line, Some(58));
        assert_eq!(entries[3].line, Some(64));
    }

    #[test]
    fn keeps_error_context_and_the_actual_overflow_measurement() {
        let log = r"./chapters/intro.tex:13: Undefined control sequence.
<argument> \someMacro
l.13 \someMacro
Overfull \hbox (0.8pt too wide) in paragraph at lines 42--43
./main.tex:3: LaTeX Error: File 'titletoc.sty' not found.";
        let (entries, ..) = parse_latex_log(log, "main.tex");
        let issues = proof_issues(&entries, &diagnostics(log.as_bytes()).unwrap());
        assert!(entries[0].message.contains(r"\someMacro"));
        assert_eq!(issues[1]["kind"], "dependency");
        assert_eq!(issues[2]["pt"], 0.8);
        assert_eq!(issues[2]["line"], 42);
    }

    #[test]
    fn errors_and_missing_characters_survive_warning_flood() {
        let log = "LaTeX Warning: test\n".repeat(220)
            + "Overfull \\vbox (1pt too high) while \\output is active\n"
            + "Missing character: There is no ₂\n./a.tex:45: Undefined control sequence.\nl.45 \\badcmd";
        let (entries, errors, warnings) = parse_latex_log(&log, "main.tex");
        assert_eq!((entries.len(), errors, warnings), (200, 1, 222));
        assert!(entries[0].message.contains(r"\badcmd"));
        assert!(entries[1].message.contains('₂'));
        assert_eq!(entries[2].level, "badbox");
        assert!(entries[2].line.is_none());
    }
}
