//! A paper title is derived from the manuscript and its preamble inputs. Never rename a user's project
//! or rewrite TeX while guessing a title, especially when opening an old PDF.
use crate::{fs_utils::normalize_rel_path, models::Project};
use regex::Regex;
use std::{fs, io::Read, path::Path, sync::LazyLock};

static TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\\(?:(?:title|timu)|(?:re)?newcommand\s*\{\\(?:paper|thesis)?title\})\s*\{((?:[^\\{}%]|\\[%&#_$\\]|\\text(?:backslash|asciitilde|asciicircum)\{\})*)\}").unwrap()
});

static SETTING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^title\s*=\s*\{((?:[^\\{}%]|\\[%&#_$\\]|\\text(?:backslash|asciitilde|asciicircum)\{\})*)\}\s*,?\s*%\s*填写[：:]\s*\S").unwrap()
});
// The explicit field label can designate the main title even when an
// unfamiliar class uses an unrelated setter. Do not pick a translated title.
static MARKED_TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:\\(?:(?:re)?newcommand\*?\s*(?:\{\\[a-z]+\}|\\[a-z]+)|def\\[a-z]+|[a-z]+\*?)|[a-z][\w*/-]*\s*=)\s*\{((?:[^\\{}%]|\\[%&#_$\\]|\\text(?:backslash|asciitilde|asciicircum)\{\})*)\}\s*,?\s*%\s*填写[：:]\s*(?:(?:论文|报告|中文)?(?:标题|题目)|title)\s*$").unwrap()
});
static INPUT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^[ \t]*\\input\s*\{([^{}\\%\n]+)\}").unwrap());

// Plain labels and filenames cannot display script positioning. Preserve the
// grouping, including multi-character exponents, without interpreting TeX.
static SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\text(super|sub)script\{([^{}\\%]+)\}").unwrap());

static TRANSLATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:\\(?:entitle|etitle|title\*|(?:re)?newcommand\s*\{\\englishtitle\})|title\*\s*=)\s*\{([^{}%]+)\}").unwrap()
});

fn parse(source: &str) -> Option<String> {
    parse_as(source, false)
}

fn parse_as(source: &str, translated: bool) -> Option<String> {
    let mut preamble = true;
    for line in source.lines().map(str::trim) {
        if line.starts_with(r"\begin{document}") {
            preamble = false;
        }
        if line.starts_with(r"\end{document}") {
            break;
        }
        let flattened;
        let line = if line.contains(r"\textsu") {
            flattened = SCRIPT.replace_all(line, |caps: &regex::Captures| {
                let op = if &caps[1] == "super" { "^" } else { "_" };
                format!("{op}({})", &caps[2])
            });
            flattened.as_ref()
        } else {
            line
        };
        let Some(caps) = (if translated {
            TRANSLATION.captures(line)
        } else {
            TITLE.captures(line).or_else(|| {
                if preamble {
                    SETTING
                        .captures(line)
                        .or_else(|| MARKED_TITLE.captures(line))
                } else {
                    None
                }
            })
        }) else {
            continue;
        };
        let raw = &caps[1];
        if raw.trim().is_empty() || raw.starts_with("待填") {
            continue;
        }
        let mut name = String::new();
        let mut rest = raw;
        while let Some((part, tail)) = rest.split_once('\\') {
            name.push_str(part);
            if let Some(after) = tail.strip_prefix("textbackslash{}") {
                name.push('\\');
                rest = after;
            } else if let Some(after) = tail.strip_prefix("textasciitilde{}") {
                name.push('~');
                rest = after;
            } else if let Some(after) = tail.strip_prefix("textasciicircum{}") {
                name.push('^');
                rest = after;
            } else {
                let mut chars = tail.chars();
                let ch = chars.next().unwrap_or_default();
                name.push(if ch == '\\' { ' ' } else { ch });
                rest = chars.as_str();
            }
        }
        name.push_str(rest);
        return Some(name.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    None
}

fn read_source(root: &Path, main: &str) -> Option<String> {
    let mut path = root.to_owned();
    for part in normalize_rel_path(main).ok()?.split('/') {
        path.push(part);
        if fs::symlink_metadata(&path).ok()?.is_symlink() {
            return None;
        }
    }
    if !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(65536)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn read(root: &Path, main: &str) -> Option<String> {
    titles(root, main).0
}

fn titles(root: &Path, main: &str) -> (Option<String>, Option<String>) {
    let (mut title, mut translation) = (None, None);
    let mut files = vec![main.to_string()];
    let mut i = 0;
    // This also runs when listing projects. Bound disk reads and stop at the
    // document body so chapter titles and unrelated examples never win.
    while i < files.len() {
        let file = &files[i];
        i += 1;
        let Some(source) = read_source(root, file) else {
            continue;
        };
        title = title.or_else(|| parse(&source));
        translation = translation.or_else(|| parse_as(&source, true));
        if title.is_some() && translation.is_some() {
            break;
        }
        let preamble = source.split(r"\begin{document}").next().unwrap_or_default();
        for input in INPUT.captures_iter(preamble) {
            if files.len() >= 16 {
                break;
            }
            let mut child = input[1].trim_start_matches("./").to_string();
            if !child.ends_with(".tex") {
                child.push_str(".tex");
            }
            if !files.contains(&child) {
                files.push(child);
            }
        }
    }
    (title, translation)
}

pub fn describe(root: &Path, project: &Project) -> serde_json::Value {
    let mut data = serde_json::json!(project);
    let (title, translated) = titles(&root.join(&project.id), &project.main_file);
    if let Some(other) = translated {
        data["translated_title"] = other.into();
    }
    if let Some(title) = title {
        data["paper_title"] = title.into();
    }
    data
}

pub fn filename(title: &str) -> String {
    let value: String = title
        .chars()
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut result = String::new();
    for c in value.trim_matches([' ', '.']).chars() {
        if result.len() + c.len_utf8() > 195 {
            break;
        }
        result.push(c);
    }
    if result.is_empty() {
        "论文".into()
    } else {
        result
    }
}

pub fn edition(pdf: &Path, fallback: &str) -> String {
    let name = crate::compiler::input::read_info(pdf)
        .ok()
        .flatten()
        .and_then(|info| read(&pdf.with_extension("input").join("src"), &info.main_file));
    filename(name.as_deref().unwrap_or(fallback))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_title_works_with_an_unknown_setter() {
        assert_eq!(parse("\\newcommand{\\Other}{Sample} % 填写：外文题目\n\\newcommand{\\Work}{低醇啤酒} % 填写：报告题目").as_deref(), Some("低醇啤酒"));
        assert!(parse("\\newcommand{\\Work}{样例} % 填写：副标题").is_none());
    }

    #[test]
    fn title_follows_only_preamble_inputs() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        fs::write(
            root.join("main.tex"),
            "\\input{setup}\n\\begin{document}\n\\input{chapter}",
        )
        .unwrap();
        fs::write(
            root.join("setup.tex"),
            "\\input{setup}\n\\input{./info.tex}",
        )
        .unwrap();
        fs::write(root.join("chapter.tex"), r"\title{章节}").unwrap();
        fs::write(
            root.join("info.tex"),
            "title = {样例},\ntitle* = {Test}, % 填写：英文标题",
        )
        .unwrap();
        assert_eq!(titles(&root, "main.tex"), (None, Some("Test".into())));
        fs::write(
            root.join("info.tex"),
            r"  title = {实验 R\&D}, % 填写：题目",
        )
        .unwrap();
        assert_eq!(read(&root, "main.tex").as_deref(), Some("实验 R&D"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn title_is_data_and_unknown_commands_are_left_alone() {
        assert_eq!(
            parse(r"\title{A\textsubscript{t} · 10\textsuperscript{-3}}").as_deref(),
            Some("A_(t) · 10^(-3)")
        );
        assert_eq!(
            parse("\\title{R\\&D 50\\%\\_A}").as_deref(),
            Some("R&D 50%_A")
        );
        assert_eq!(
            parse("% \\title{old}\n\\newcommand{\\PaperTitle}{毕业论文}").as_deref(),
            Some("毕业论文")
        );
        assert_eq!(
            parse(r"\title{A\textbackslash{}B\textasciitilde{}\textasciicircum{}}").as_deref(),
            Some("A\\B~^")
        );
        assert!(parse(r"\title{\MyTitle}").is_none());
        assert_eq!(filename("../甲:乙"), "甲 乙");
    }
}
