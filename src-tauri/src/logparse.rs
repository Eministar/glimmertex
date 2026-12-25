//! Liest TeX-, BibTeX- und Biber-Logs und macht daraus anklickbare Meldungen.

use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Serialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Diagnostic {
    /// "error", "warning" oder "box"
    pub severity: &'static str,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub message: String,
}

const SOURCE_EXTS: [&str; 10] = [
    "tex", "ltx", "sty", "cls", "bib", "def", "cfg", "bbl", "aux", "toc",
];

fn resolve(base: &Path, file: &str) -> String {
    let file = file.trim().trim_matches('"');
    let path = Path::new(file);
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(file)
    };
    // "./" entfernen, damit die Oberfläche dieselbe Datei wiedererkennt.
    joined
        .components()
        .filter(|c| !matches!(c, std::path::Component::CurDir))
        .collect::<PathBuf>()
        .to_string_lossy()
        .into_owned()
}

/// Zerlegt "datei.tex:12: Meldung" (Option -file-line-error).
fn file_line(line: &str) -> Option<(&str, u32, &str)> {
    let mut from = 0;
    while let Some(pos) = line[from..].find(':') {
        let colon = from + pos;
        from = colon + 1;
        let file = &line[..colon];
        let is_source = Path::new(file)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SOURCE_EXTS.contains(&e));
        if !is_source {
            continue;
        }
        let rest = &line[colon + 1..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Some(message) = rest[digits.len()..].strip_prefix(": ") {
            if let Ok(number) = digits.parse() {
                return Some((file, number, message));
            }
        }
    }
    None
}

/// Verfolgt über die Klammern im Log, welche Datei TeX gerade liest.
fn track_files(line: &str, stack: &mut Vec<Option<String>>) {
    let mut rest = line;
    while let Some(pos) = rest.find(['(', ')']) {
        let open = rest.as_bytes()[pos] == b'(';
        rest = &rest[pos + 1..];
        if open {
            let quoted = rest.starts_with('"');
            let token = if quoted {
                rest[1..].split('"').next().unwrap_or("")
            } else {
                rest.split([' ', '(', ')', '[', '{']).next().unwrap_or("")
            };
            let looks_like_file = Path::new(token)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| {
                    !e.is_empty() && e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphabetic())
                })
                && (token.contains('/') || token.contains('\\'));
            stack.push(looks_like_file.then(|| token.to_string()));
        } else {
            stack.pop();
        }
    }
}

/// Zahl nach einem Stichwort, z. B. "on input line 12".
fn number_after(text: &str, key: &str) -> Option<u32> {
    let rest = &text[text.find(key)? + key.len()..];
    rest.chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()
}

fn warning_start(line: &str) -> Option<&str> {
    for prefix in ["LaTeX Warning: ", "LaTeX Font Warning: ", "pdfTeX warning"] {
        if line.starts_with(prefix) {
            return Some(prefix);
        }
    }
    if (line.starts_with("Package ") || line.starts_with("Class ")) && line.contains(" Warning: ") {
        return Some("");
    }
    None
}

/// Gehört `next` noch zur Warnung in `previous`? Nur dann darf die Zeile
/// verschluckt werden, sonst gehen Fehler und Dateiwechsel verloren.
fn continues(previous: &str, next: &str) -> bool {
    if next.trim().is_empty() || next.starts_with("! ") || file_line(next).is_some() {
        return false;
    }
    // Eingerückt, "(paketname) …" oder von TeX nach 79 Zeichen hart umbrochen.
    let package = next
        .strip_prefix('(')
        .and_then(|r| r.split_once(')'))
        .is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    package || next.starts_with(' ') || previous.chars().count() == 79
}

fn hint(message: &str) -> String {
    if message.contains("LaTeX Error: File `") && message.contains("' not found") {
        format!("{message} (Paket fehlt: in der TeX-Distribution nachinstallieren.)")
    } else if message.contains("fontspec") && message.contains("requires") {
        format!("{message} (Dafür XeLaTeX oder LuaLaTeX wählen.)")
    } else {
        message.to_string()
    }
}

pub fn parse_tex(log: &str, base: &Path, root_file: &str) -> Vec<Diagnostic> {
    let lines: Vec<&str> = log.lines().collect();
    let mut out: Vec<Diagnostic> = Vec::new();
    let mut stack: Vec<Option<String>> = Vec::new();
    let current = |stack: &[Option<String>]| {
        let file = stack.iter().rev().flatten().next().map(String::as_str);
        Some(resolve(base, file.unwrap_or(root_file)))
    };

    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];

        // Fehler: mit Datei und Zeile oder in der alten Form "! ...".
        let error = file_line(line)
            .map(|(f, n, m)| (Some(resolve(base, f)), Some(n), m.to_string()))
            .or_else(|| {
                line.strip_prefix("! ")
                    .map(|m| (current(&stack), None, m.to_string()))
            });
        if let Some((file, mut number, mut message)) = error {
            // Der Kontext "l.12 ..." folgt wenige Zeilen später.
            let mut j = i + 1;
            while j < lines.len() && j <= i + 12 {
                let next = lines[j];
                if next.starts_with("! ") || file_line(next).is_some() {
                    break;
                }
                if let Some(rest) = next.strip_prefix("l.") {
                    if number.is_none() {
                        number = number_after(next, "l.");
                    }
                    if message.starts_with("Undefined control sequence") {
                        let before = rest.trim_start_matches(|c: char| c.is_ascii_digit()).trim();
                        if let Some(command) = before.rfind('\\').map(|p| &before[p..]) {
                            message = format!("Unbekannter Befehl: {command}");
                        }
                    }
                    break;
                }
                j += 1;
            }
            // "Emergency stop" und Ähnliches nur zeigen, wenn es sonst nichts gibt.
            let follow_up = message.starts_with("Emergency stop")
                || message.starts_with(" ==> Fatal error")
                || message.starts_with("==> Fatal error");
            if !(follow_up && out.iter().any(|d| d.severity == "error")) {
                out.push(Diagnostic {
                    severity: "error",
                    file,
                    line: number,
                    message: hint(&message),
                });
            }
            // Kontextzeilen enthalten Quelltext; dessen Klammern nicht mitzählen.
            if j < lines.len() && lines[j].starts_with("l.") {
                i = j + 2;
            } else {
                i += 1;
            }
            continue;
        }

        if warning_start(line).is_some() {
            let mut message = line.to_string();
            let mut j = i + 1;
            while j < lines.len() && continues(lines[j - 1], lines[j]) {
                let next = lines[j];
                // Fortsetzungen tragen "(paketname)" am Anfang.
                let text = match (next.starts_with('('), next.find(')')) {
                    (true, Some(p)) => &next[p + 1..],
                    _ => next,
                };
                message.push(' ');
                message.push_str(text.trim());
                j += 1;
            }
            if !message.contains("There were undefined references")
                && !message.contains("Label(s) may have changed")
            {
                out.push(Diagnostic {
                    severity: "warning",
                    file: current(&stack),
                    line: number_after(&message, "on input line "),
                    message: message
                        .trim_start_matches("LaTeX Warning: ")
                        .trim()
                        .to_string(),
                });
            }
            i = j;
            continue;
        }

        if line.starts_with("Overfull \\") || line.starts_with("Underfull \\") {
            let number = number_after(line, "at lines ").or_else(|| number_after(line, "at line "));
            out.push(Diagnostic {
                severity: "box",
                file: current(&stack),
                line: number,
                message: line.to_string(),
            });
            // Die folgenden Zeilen zeigen den gesetzten Text.
            i += 1;
            while i < lines.len() && !lines[i].trim().is_empty() {
                i += 1;
            }
            continue;
        }

        track_files(line, &mut stack);
        i += 1;
    }
    dedupe(out)
}

/// Meldungen aus .blg-Dateien von BibTeX und Biber.
pub fn parse_blg(log: &str, base: &Path) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut push = |severity, file: Option<String>, line, message: &str| {
        out.push(Diagnostic {
            severity,
            file,
            line,
            message: format!("Literatur: {}", message.trim()),
        })
    };
    let lines: Vec<&str> = log.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if let Some(message) = line.strip_prefix("Warning--") {
            push("warning", None, None, message);
        } else if let Some(pos) = line.find("---line ") {
            // BibTeX: "Meldung---line 5 of file x.bib", Meldung oft in der Zeile davor.
            let number = number_after(line, "---line ");
            let file = line.split(" of file ").nth(1).map(|f| resolve(base, f));
            let mut message = &line[..pos];
            if message.is_empty() && i > 0 {
                message = lines[i - 1];
            }
            push("error", file, number, message);
        } else if line.starts_with("I couldn't open") || line.starts_with("I found no ") {
            push("error", None, None, line);
        } else if let Some(pos) = line.find("ERROR - ") {
            let message = &line[pos + 8..];
            push("error", None, number_after(message, "line "), message);
        } else if let Some(pos) = line.find("WARN - ") {
            push("warning", None, None, &line[pos + 7..]);
        }
    }
    dedupe(out)
}

pub fn dedupe(list: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut seen = HashSet::new();
    list.into_iter()
        .filter(|d| seen.insert(d.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Als Pfad vergleichen: Windows schreibt "\\" statt "/".
    fn path(d: &Diagnostic) -> Option<&Path> {
        d.file.as_deref().map(Path::new)
    }

    #[test]
    fn errors_warnings_and_boxes() {
        let log = "\
(./main.tex
LaTeX2e <2024>
(/usr/share/texmf/tex/latex/base/article.cls
Document Class: article
) (./kapitel/eins.tex
./kapitel/eins.tex:3: Undefined control sequence.
l.3 Hallo \\gibtsnicht
                      {}
LaTeX Warning: Reference `fig:x' on page 1 undefined on input line 7.

Overfull \\hbox (12.0pt too wide) in paragraph at lines 9--11
[]\\OT1/cmr/m/n/10 (text)

)
Package hyperref Warning: Token not allowed in a PDF string (Unicode):
(hyperref)                removing `math shift' on input line 20.

";
        let found = parse_tex(log, Path::new("/p"), "main.tex");
        assert_eq!(found.len(), 4, "{found:#?}");
        assert_eq!(found[0].severity, "error");
        assert_eq!(path(&found[0]), Some(Path::new("/p/kapitel/eins.tex")));
        assert_eq!(found[0].line, Some(3));
        assert_eq!(found[0].message, "Unbekannter Befehl: \\gibtsnicht");
        assert_eq!(found[1].line, Some(7));
        assert_eq!(path(&found[1]), Some(Path::new("/p/kapitel/eins.tex")));
        assert_eq!(found[2].severity, "box");
        assert_eq!(found[2].line, Some(9));
        assert_eq!(path(&found[3]), Some(Path::new("/p/main.tex")));
        assert_eq!(found[3].line, Some(20));
    }

    #[test]
    fn warning_does_not_swallow_following_error() {
        // So steht es in einem echten Log: keine Leerzeile, kein Punkt am Ende.
        let log = "\
(./main.tex
pdfTeX warning (ext4): destination with the same identifier (name{page.1}) has been already used, duplicate ignored
<to be read again>
                   \\relax
l.36 \\newpage
 [1] (./kapitel/eins.tex
./kapitel/eins.tex:1: Undefined control sequence.
l.1 \\gibtsnicht
";
        let found = parse_tex(log, Path::new("/p"), "main.tex");
        assert_eq!(found.len(), 2, "{found:#?}");
        assert_eq!(found[1].severity, "error");
        assert_eq!(found[1].line, Some(1));
    }

    #[test]
    fn bibliography_messages() {
        let bibtex = "Warning--I didn't find a database entry for \"x\"\nI was expecting a `,' or a `}'---line 4 of file lit.bib\n";
        let found = parse_blg(bibtex, Path::new("/p"));
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].line, Some(4));
        assert_eq!(path(&found[1]), Some(Path::new("/p/lit.bib")));
        let biber = "[1] Biber.pm:1> WARN - I didn't find a database entry for 'y' (section 0)\n";
        assert_eq!(parse_blg(biber, Path::new("/p"))[0].severity, "warning");
    }
}
