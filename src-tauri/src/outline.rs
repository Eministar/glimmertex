//! Gliederung sowie Labels und Literaturschlüssel für die Vervollständigung.

use crate::project;
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Debug)]
pub struct Heading {
    pub level: u8,
    pub title: String,
    pub file: String,
    pub line: u32,
}

#[derive(Serialize, Debug, Default)]
pub struct Symbols {
    pub labels: Vec<String>,
    pub citations: Vec<String>,
}

const LEVELS: [&str; 6] = [
    "part",
    "chapter",
    "section",
    "subsection",
    "subsubsection",
    "paragraph",
];

/// Zeile ohne Kommentar.
fn code(line: &str) -> &str {
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if c == '%' && !escaped {
            return &line[..i];
        }
        escaped = c == '\\' && !escaped;
    }
    line
}

/// Inhalt der ersten {…}-Gruppe, mit verschachtelten Klammern.
fn braced(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let mut depth = 0;
    for (i, c) in text[start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start + 1..start + i]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Argument direkt nach dem Befehl; überspringt "*" und "[…]".
fn argument(rest: &str) -> Option<&str> {
    let mut rest = rest.strip_prefix('*').unwrap_or(rest).trim_start();
    if rest.starts_with('[') {
        rest = rest[rest.find(']')? + 1..].trim_start();
    }
    rest.starts_with('{').then(|| braced(rest)).flatten()
}

pub fn outline(root_file: &Path, project_root: &Path) -> Vec<Heading> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    walk(root_file, root_file, project_root, &mut seen, &mut out);
    out
}

fn walk(
    file: &Path,
    root_file: &Path,
    project_root: &Path,
    seen: &mut BTreeSet<PathBuf>,
    out: &mut Vec<Heading>,
) {
    if !seen.insert(file.to_path_buf()) {
        return;
    }
    let Ok(content) = fs::read_to_string(file) else {
        return;
    };
    for (number, line) in content.lines().enumerate() {
        let mut rest = code(line);
        while let Some(pos) = rest.find('\\') {
            rest = &rest[pos + 1..];
            let name: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
            let after = &rest[name.len()..];
            if let Some(level) = LEVELS.iter().position(|l| *l == name) {
                if let Some(title) = argument(after) {
                    out.push(Heading {
                        level: level as u8,
                        title: title.to_string(),
                        file: file.to_string_lossy().into_owned(),
                        line: number as u32 + 1,
                    });
                }
            } else if name == "input" || name == "include" {
                if let Some(target) = argument(after) {
                    // TeX löst Pfade vom Ordner der Hauptdatei aus auf.
                    if let Some(dir) = root_file.parent() {
                        let mut path = dir.join(target);
                        if !path.is_file() {
                            path = dir.join(format!("{target}.tex"));
                        }
                        if let Ok(real) = dunce::canonicalize(&path) {
                            if project::inside(project_root, &real).is_ok() {
                                walk(&real, root_file, project_root, seen, out);
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn symbols(project_root: &Path) -> Symbols {
    let mut labels = BTreeSet::new();
    let mut citations = BTreeSet::new();
    for file in project::files_with_ext(project_root, &["tex", "bib"]) {
        let Ok(content) = fs::read_to_string(&file) else {
            continue;
        };
        if file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("bib"))
        {
            for line in content.lines() {
                let line = line.trim_start();
                let Some(entry) = line.strip_prefix('@') else {
                    continue;
                };
                let Some((kind, rest)) = entry.split_once('{') else {
                    continue;
                };
                if ["comment", "string", "preamble"]
                    .iter()
                    .any(|k| kind.trim().eq_ignore_ascii_case(k))
                {
                    continue;
                }
                if let Some((key, _)) = rest.split_once(',') {
                    citations.insert(key.trim().to_string());
                }
            }
        } else {
            for line in content.lines() {
                for part in code(line).split("\\label").skip(1) {
                    if let Some(label) = argument(part) {
                        labels.insert(label.to_string());
                    }
                }
                for part in code(line).split("\\bibitem").skip(1) {
                    if let Some(key) = argument(part) {
                        citations.insert(key.to_string());
                    }
                }
            }
        }
    }
    Symbols {
        labels: labels.into_iter().collect(),
        citations: citations.into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn follows_includes() {
        let dir = TempDir::new("outline");
        let main = dir.path().join("main.tex");
        fs::write(
            &main,
            "\\section{Ein \\emph{Titel}}\\label{sec:a}\n% \\section{nein}\n\\input{teil}\n",
        )
        .unwrap();
        fs::write(dir.path().join("teil.tex"), "\\subsection*[kurz]{Unten}\n").unwrap();
        fs::write(dir.path().join("l.bib"), "@book{knuth84,\n title={x}}\n").unwrap();
        let found = outline(&main, dir.path());
        let titles: Vec<_> = found.iter().map(|h| (h.level, h.title.as_str())).collect();
        assert_eq!(titles, [(2, "Ein \\emph{Titel}"), (3, "Unten")]);
        let s = symbols(dir.path());
        assert_eq!(s.labels, ["sec:a"]);
        assert_eq!(s.citations, ["knuth84"]);
    }
}
