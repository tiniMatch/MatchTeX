//! Observations for proof review. Never renumber a literal or infer its intended author.
use regex::Regex;
use std::{collections::BTreeMap, path::Path, sync::LazyLock};

fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

#[derive(Default)]
pub struct References {
    items: BTreeMap<String, Option<String>>,
    manual: Vec<String>,
}

impl References {
    pub fn read(root: &Path, inputs: &[String], printed: &Printed) -> Self {
        let mut index = Self::default();
        for name in inputs {
            let ext = Path::new(name).extension().and_then(|s| s.to_str()).unwrap_or_default();
            if !ext.eq_ignore_ascii_case("tex") && !ext.eq_ignore_ascii_case("bib") {
                continue;
            }
            let Ok((_, file)) = crate::fs_utils::resolve_under_root(root, name) else { continue };
            if let Ok(text) = std::fs::read_to_string(file) {
                if ext.eq_ignore_ascii_case("bib") {
                    index.bibliography(&text);
                } else {
                    index.scan(name, &text);
                }
            }
        }
        if let Some(cites) = &printed.citations {
            index.items.retain(|key, _| cites.labels.contains_key(key));
        }
        index
    }

    // Multiple definitions have no unique before/after pairing.
    fn define(&mut self, key: &str, body: &str) {
        self.items.entry(key.to_owned()).and_modify(|v| *v = None)
            .or_insert_with(|| Some(compact(body)));
    }

    fn bibliography(&mut self, text: &str) {
        static RECORD: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?im)^[ \t]*@([a-z]+)\s*[{(]\s*([^,{}()\s]+)\s*,").unwrap()
        });
        let mut records = RECORD.captures_iter(text).peekable();
        while let Some(m) = records.next() {
            if matches!(
                m[1].to_ascii_lowercase().as_str(),
                "string" | "comment" | "preamble"
            ) {
                continue;
            }
            let end = records
                .peek()
                .map_or(text.len(), |next| next.get(0).unwrap().start());
            let body = &text[m.get(0).unwrap().end()..end];
            self.define(&m[2], body);
        }
    }

    fn scan(&mut self, file: &str, text: &str) {
        static ITEM: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\\bibitem(?:\[[^]]*\])?\{([^{}]+)\}(.*)").unwrap());
        static LITERAL: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"[\[［【][1-9]\d{0,2}(?:\s*[,，、–-]\s*[1-9]\d{0,2})*[\]］】]").unwrap()
        });
        static SKIP: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\\begin\{([vV]erbatim\*?|lstlisting|minted|comment|thebibliography|align\*?|equation\*?)\}").unwrap()
        });
        static INLINE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\$[^$]*\$|\\\(.*?\\\)|\\[a-zA-Z@]+\*?\s*\[[^]]*\]").unwrap()
        });
        let mut end = String::new();
        let mut current = None;
        for (line, raw) in text.lines().enumerate() {
            let raw = raw.trim_start();
            if !end.is_empty() && !end.contains("thebibliography") {
                let finished = match end.as_str() {
                    r"\fi" => matches!(raw.split('%').next().unwrap().trim(), r"\else" | r"\fi"),
                    _ => raw.contains(&end),
                };
                if finished {
                    end.clear();
                }
                continue;
            }
            let code = raw
                .split_once('%')
                .map_or(raw, |(s, _)| if s.ends_with('\\') { raw } else { s });
            if code.trim_end() == r"\iffalse" {
                end = r"\fi".into();
                continue;
            }
            if let Some(caps) = SKIP.captures(code) {
                end = format!("\\end{{{}}}", &caps[1]);
            }
            let entry = code.split(r"\end{thebibliography}").next().unwrap();
            if let Some(item) = ITEM.captures(entry) {
                self.define(&item[1], &item[2]);
                current = Some(item[1].to_owned());
            } else if end.contains("thebibliography") {
                if let Some(Some(value)) = current.as_ref().and_then(|k| self.items.get_mut(k)) {
                    value.push_str(&compact(entry));
                }
            }
            if !end.is_empty() {
                if code.contains(&end) {
                    current = None;
                    end.clear();
                }
                continue;
            }
            if !code.contains(['[', '［', '【'])
                || ["\\newcommand", "\\renewcommand", "\\providecommand"]
                    .iter()
                    .any(|s| code.starts_with(*s))
            {
                continue;
            }
            let stripped = INLINE.replace_all(code, " ");
            if let Some(marker) = LITERAL.find(&stripped) {
                if self.manual.len() < 8 {
                    self.manual
                        .push(format!("{file}:{} {}", line + 1, marker.as_str()));
                }
            }
        }
    }

    pub fn compare(&self, new: &Self) -> Vec<String> {
        let mut notes = Vec::new();
        if !new.manual.is_empty() {
            notes.push(format!(
                "发现疑似手写编号，换序后不会跟随文献。请按原文核对，例如 {}",
                new.manual.join("、")
            ));
        } else if !self.manual.is_empty() {
            notes.push(format!(
                "原稿有疑似手写编号，请确认转换后仍指向同一出处，例如 {}",
                self.manual.join("、")
            ));
        }
        let changed: Vec<_> = self
            .items
            .iter()
            .filter_map(|(key, old)| {
                let before = old.as_ref()?;
                let after = new.items.get(key)?.as_ref()?;
                (before != after).then_some(key.as_str())
            })
            .take(8)
            .collect();
        if !changed.is_empty() {
            notes.push(format!(
                "相同引用键下的文献文字有变化，请对照原出处核实：{}",
                changed.join("、")
            ));
        }
        notes
    }
}

// These are observations from the successful, pinned build. The writer can
// show chapter and object numbers without implementing a second TeX counter.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Printed {
    labels: BTreeMap<String, String>,
    #[serde(default)]
    pub citations: Option<CitationNumbers>,
    headings: Vec<(String, String)>,
    #[serde(default)]
    captions: Vec<(String, String, String)>,
}

pub fn printed(aux: &str) -> Printed {
    static LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\\newlabel\{([^{}\\\s]+)\}\{\{([^{}\\]{1,40})\}\{").unwrap()
    });
    static HEADING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\\@writefile\{toc\}\{\\contentsline\s*\{(?:chapter|(?:sub){0,2}section)\}\{\\numberline\s*\{([^{}\\]{1,40})\}(.{1,600}?)\}\{[^{}]*\}(?:\{[^{}]*\})?(?:\\protected@file@percent\s*)?\}").unwrap()
    });
    // The lists of figures/tables are written even for floats without \label.
    static CAPTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\\@writefile\{lo[ft]\}\{\\contentsline\s*\{(figure|table)\}\{\\numberline\s*\{([^{}\\]{1,40})\}(.+?)\}\{[^{}]*\}(?:\{[^{}]*\})?(?:\\protected@file@percent\s*)?\}$").unwrap()
    });
    let mut out = Printed { citations: citation_numbers(aux), ..Default::default() };
    for line in aux.lines().map(str::trim) {
        if let Some(c) = LABEL.captures(line) {
            out.labels.insert(c[1].into(), c[2].into());
        } else if let Some(c) = HEADING.captures(line) {
            out.headings.push((c[1].into(), c[2].trim().into()));
        } else if let Some(c) = CAPTION.captures(line) {
            let title = c[3].trim();
            let title = title.strip_prefix('{').and_then(|t| t.strip_suffix('}')).unwrap_or(title);
            let text = title.trim_start_matches(r"\ignorespaces").trim();
            if !text.is_empty() {
                out.captions.push((c[1].into(), c[2].trim().into(), text.into()));
            }
        }
    }
    out
}

#[test]
fn unlabelled_captions_use_the_list_number_and_preserve_math() {
    let records = printed(r"\@writefile{lof}{\contentsline {figure}{\numberline {A-1}{\ignorespaces 误差 $x_{i}$}}{9}{figure.caption.4}\protected@file@percent }
\@writefile{lot}{\contentsline {table}{\numberline {II}结果}{vi}}
\@writefile{lot}{\contentsline {table}{手写标题}{vi}}");
    assert_eq!(records.captions.len(), 2);
    assert_eq!(records.captions[0], ("figure".into(), "A-1".into(), "误差 $x_{i}$".into()));
    assert_eq!(records.captions[1], ("table".into(), "II".into(), "结果".into()));
}

#[test]
fn printed_titles_keep_inline_formatting() {
    let result = printed(
        r"\@writefile{toc}{\contentsline {subsection}{\numberline {4.5}复核 \texttt  {\#223} 结果}{15}{subsection.4.5}\protected@file@percent }",
    );
    assert_eq!(result.headings, vec![("4.5".into(), r"复核 \texttt  {\#223} 结果".into())]);
}

#[test]
fn numbers_are_taken_verbatim_from_the_compiler() {
    let records = printed("\\newlabel{eq:first}{{A-2}{1}{Title}{equation.1.2}{}}\n\\@writefile{toc}{\\contentsline {section}{\\numberline {3.2}评测}{4}{section.3.2}}\n\\newlabel{broken}{{\\relax }{12}}");
    assert_eq!(records.labels.len(), 1);
    assert_eq!(records.labels["eq:first"], "A-2");
    assert_eq!(
        records.headings,
        vec![("3.2".to_owned(), "评测".to_owned())]
    );
}

// A number in a natbib author/year record is not a printed number.
// Accept nested numbers only for the forced numeric form with empty author and year.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct CitationNumbers {
    labels: BTreeMap<String, usize>,
    order: Vec<String>,
}

fn citation_numbers(aux: &str) -> Option<CitationNumbers> {
    let forced = aux.contains(r"\providecommand\NAT@force@numbers{}\NAT@force@numbers");
    let mut order = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut labels = BTreeMap::new();
    for line in aux.lines().map(str::trim) {
        // A partial .aux would give false positives for missing citations.
        if line.starts_with(r"\@input{") {
            return None;
        }
        if let Some(keys) = line
            .strip_prefix(r"\citation{")
            .and_then(|v| v.strip_suffix('}'))
        {
            for key in keys.split(',').map(str::trim) {
                if key == "*" {
                    return None;
                }
                if seen.insert(key) {
                    order.push(key.to_owned());
                }
            }
        }
        if let Some((key, label)) = line
            .strip_prefix(r"\bibcite{")
            .and_then(|v| v.strip_suffix('}'))
            .and_then(|v| v.split_once("}{"))
        {
            let label = if forced {
                label.strip_prefix('{').and_then(|s| s.strip_suffix("}{}{{}}{{}}")).unwrap_or(label)
            } else { label };
            let Ok(number) = label.parse::<usize>() else {
                return None;
            };
            if number == 0 || labels.insert(key.to_owned(), number).is_some() {
                return None;
            }
        }
    }
    if labels.is_empty() || order.iter().any(|key| !labels.contains_key(key)) {
        return None;
    }
    Some(CitationNumbers { labels, order })
}

pub fn numeric_notes(printed: &Printed) -> Vec<String> {
    let Some(CitationNumbers { labels, order }) = &printed.citations else {
        return vec![];
    };
    let mut notes = vec![];
    if let Some((i, key)) = order.iter().enumerate().find(|(i, k)| labels[*k] != i + 1) {
        notes.push(format!(
            "按首次出现顺序，第 {} 条引用在成稿中标为 [{}]。",
            i + 1,
            labels[key]
        ));
    }
    let cited: std::collections::HashSet<_> = order.iter().collect();
    let unused: Vec<_> = labels
        .iter()
        .filter(|(k, _)| !cited.contains(*k))
        .map(|(_, n)| format!("[{n}]"))
        .take(6)
        .collect();
    if !unused.is_empty() {
        notes.push(format!(
            "没有找到 {} 对应的引用命令。若有手写编号，请核对出处。",
            unused.join("、")
        ));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proof_reads_each_editions_inputs_and_only_printed_keys() {
        let root = std::env::temp_dir().join(format!("mt-review-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let active = vec!["main.tex".into(), "data.bib".into()];
        let refs = printed(r"\bibcite{q}{1}");
        let read = |inputs: &[String]| References::read(&root, inputs, &refs);
        std::fs::write(root.join("main.tex"), r"See \cite{q}").unwrap();
        std::fs::write(root.join("old.tex"), "Draft [12]").unwrap();
        std::fs::write(root.join("old.bib"), "@book{q,author={Unused}}").unwrap();
        std::fs::write(root.join("data.bib"), "@book{q,author={Smith}}").unwrap();
        let before = read(&active);
        std::fs::write(root.join("old.tex"), "Draft [33]").unwrap();
        std::fs::write(root.join("old.bib"), "@book{q,author={Unused2}}").unwrap();
        assert!(before.compare(&read(&active)).is_empty());
        std::fs::write(root.join("next.bib"), "@book{q,author={Jones}}\n@book{b,year=1999}").unwrap();
        let after = read(&["main.tex".into(), "next.bib".into()]);
        assert_eq!(after.items.len(), 1);
        assert!(before.compare(&after)[0].ends_with('q'));
        assert!(read(&[]).compare(&after).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_definitions_do_not_pick_a_winner_by_directory_order() {
        let mut original = References::default();
        original.scan("paper.tex", r"\bibitem{a} Smith");
        for entries in [["Jones", "Smith"], ["Smith", "Jones"]] {
            let mut changed = References::default();
            for author in entries {
                changed.scan("trial.tex", &format!(r"\bibitem{{a}} {author}"));
            }
            assert!(original.compare(&changed).is_empty());
            assert!(changed.compare(&original).is_empty());
        }
    }

    #[test]
    fn compare_multiline_bibliographies_by_key_not_file_order() {
        let mut old = References::default();
        let mut new = References::default();
        old.bibliography("@article{a,\n title={Old}}\n@book{b,year=2023}");
        new.bibliography("@book{b, year=2023}\n@Article{a,\ntitle={New}}");
        let text = "\\begin{thebibliography}{99}\n\\bibitem{c}\nWu 2001.\n\\end{thebibliography}";
        old.scan("main.tex", text);
        new.scan("main.tex", &text.replace("Wu", "Li"));
        assert!(old.compare(&new)[0].ends_with("a、c"));
    }
    #[test]
    fn review_literals_and_reassigned_keys_without_counting_math_or_code() {
        let mut old = References::default();
        old.scan("a.tex", "\\newcommand{\\abc}[1]{x}\n$x\\in[1,2]$ % [1]\n\\cite[1]{a}\n\\begin{verbatim}\nx[1]\n\\end{verbatim}\n\\begin{Verbatim}[breaklines]\na[1]\n\\end{Verbatim}\n\\bibitem{a} Li 2020.");
        assert!(old.compare(&old).is_empty());
        let mut new = References::default();
        new.scan("b.tex", "结果见[2, 3]。\n\\bibitem{a} Wu 2021.");
        let notes = old.compare(&new);
        assert_eq!(notes.len(), 2);
        assert!(notes[0].contains("b.tex:1"));
        assert!(new.compare(&old)[0].contains("原稿"));
    }
}

#[test]
fn distinguish_real_numbers_from_author_date_and_incomplete_inputs() {
    let aux =
        "\\citation{li}\n\\citation{li,wu}\n\\bibcite{li}{2}\n\\bibcite{wu}{1}\n\\bibcite{fan}{3}";
    assert_eq!(numeric_notes(&printed(aux)).len(), 2);
    for other in [
        "\\@input{chapter.aux}",
        "\\citation{*}",
        "\\bibcite{x}{{4}{2025}{Wu}{Wu}}",
    ] {
        assert!(numeric_notes(&printed(&format!("{aux}\n{other}"))).is_empty());
    }
}

#[test]
fn natbib_needs_unambiguous_numeric_evidence() {
    let aux = r"\citation{b,a}
\bibcite{a}{{1}{}{{}}{{}}}
\bibcite{b}{{2}{}{{}}{{}}}";
    assert!(printed(aux).citations.is_none());
    let doc = printed(&format!("{aux}\n{}",r"\providecommand\NAT@force@numbers{}\NAT@force@numbers"));
    let refs = doc.citations.unwrap();
    assert_eq!(refs.order, ["b", "a"]);
    assert_eq!(refs.labels["a"], 1);
}
