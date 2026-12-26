//! Tests mit echter TeX-Installation: `cargo test -- --ignored`

use crate::testutil::TempDir;
use crate::{outline, project, templates, tex};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn build(dir: &TempDir, engine: &str) -> tex::CompileResult {
    let main = dir.path().join("main.tex");
    tex::compile(&main, engine, false, &AtomicBool::new(false)).unwrap()
}

fn errors(r: &tex::CompileResult) -> Vec<&crate::logparse::Diagnostic> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == "error")
        .collect()
}

#[test]
#[ignore = "braucht TeX"]
fn templates_compile() {
    for id in ["artikel", "seminararbeit", "jugend-forscht"] {
        let dir = TempDir::new(id);
        templates::create(id, dir.path()).unwrap();
        assert!(
            templates::create(id, dir.path()).is_err(),
            "nie überschreiben"
        );
        let result = build(&dir, "pdflatex");
        assert!(result.ok, "{id}: {:#?}\n{}", result.diagnostics, result.log);
        assert!(result.pdf.is_some());
        assert!(errors(&result).is_empty());
        let undefined: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|d| d.message.contains("undefined"))
            .collect();
        assert!(undefined.is_empty(), "{id}: {undefined:?}");
        assert!(!outline::outline(&dir.path().join("main.tex"), dir.path()).is_empty());
    }
}

#[test]
#[ignore = "braucht TeX"]
fn all_engines() {
    for engine in ["xelatex", "lualatex"] {
        let dir = TempDir::new(engine);
        templates::create("seminararbeit", dir.path()).unwrap();
        let result = build(&dir, engine);
        assert!(result.ok, "{engine}: {:#?}", result.diagnostics);
        assert_eq!(result.engine, engine);
    }
}

#[test]
#[ignore = "braucht TeX"]
fn bibtex() {
    let dir = TempDir::new("bibtex");
    fs::write(
        dir.path().join("main.tex"),
        "\\documentclass{article}\\begin{document}\\cite{a}\\bibliographystyle{plain}\\bibliography{l}\\end{document}\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("l.bib"),
        "@book{a, author={A B}, title={T}, publisher={P}, year={2000}}\n",
    )
    .unwrap();
    let result = build(&dir, "pdflatex");
    assert!(result.ok, "{}", result.log);
    assert!(dir.path().join("build/main.bbl").is_file());
}

#[test]
#[ignore = "braucht TeX"]
fn error_points_to_line_in_included_file() {
    let dir = TempDir::new("fehler mit leerzeichen");
    fs::create_dir(dir.path().join("kapitel")).unwrap();
    fs::write(
        dir.path().join("main.tex"),
        "\\documentclass{article}\n\\begin{document}\n\\include{kapitel/eins}\n\\ref{nix}\n\\end{document}\n",
    )
    .unwrap();
    let chapter = dir.path().join("kapitel").join("eins.tex");
    fs::write(&chapter, "Text (mit Klammer)\n\n\\gibtsnicht\n").unwrap();

    let result = build(&dir, "pdflatex");
    assert!(!result.ok);
    let found = errors(&result);
    assert_eq!(found[0].file.as_deref(), chapter.to_str(), "{found:#?}");
    assert_eq!(found[0].line, Some(3));
    assert!(found[0].message.contains("\\gibtsnicht"));
    let warning = result
        .diagnostics
        .iter()
        .find(|d| d.message.contains("`nix'"))
        .unwrap();
    assert_eq!(warning.line, Some(4));
    assert_eq!(
        warning.file.as_deref(),
        dir.path().join("main.tex").to_str()
    );

    // Nach der Korrektur muss derselbe Ordner wieder sauber bauen.
    fs::write(&chapter, "Gut.\n").unwrap();
    assert!(build(&dir, "pdflatex").ok);
}

#[test]
#[ignore = "braucht TeX"]
fn cancel_stops_endless_loop() {
    let dir = TempDir::new("cancel");
    fs::write(
        dir.path().join("main.tex"),
        "\\documentclass{article}\\begin{document}\\loop\\iftrue\\repeat\\end{document}\n",
    )
    .unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let trigger = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        trigger.store(true, Ordering::SeqCst);
    });
    let started = Instant::now();
    let result = tex::compile(&dir.path().join("main.tex"), "pdflatex", false, &cancel).unwrap();
    assert!(result.cancelled && !result.ok);
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[test]
#[ignore = "braucht TeX"]
fn shell_escape_is_off_and_rc_files_are_ignored() {
    let dir = TempDir::new("escape");
    fs::write(
        dir.path().join("main.tex"),
        "\\documentclass{article}\\begin{document}\\immediate\\write18{echo x > gehackt}x\\end{document}\n",
    )
    .unwrap();
    fs::write(
        dir.path().join(".latexmkrc"),
        "open(F, '>', 'rc-gehackt'); close(F);\n",
    )
    .unwrap();
    assert!(build(&dir, "pdflatex").ok);
    assert!(!dir.path().join("gehackt").exists());
    assert!(!dir.path().join("rc-gehackt").exists());

    // Gegenprobe: ausdrücklich erlaubt, läuft der Befehl.
    let main = dir.path().join("main.tex");
    assert!(
        tex::compile(&main, "pdflatex", true, &AtomicBool::new(false))
            .unwrap()
            .ok
    );
    assert!(dir.path().join("gehackt").exists());
}

#[test]
#[ignore = "braucht TeX"]
fn synctex_both_directions() {
    let dir = TempDir::new("sync");
    templates::create("artikel", dir.path()).unwrap();
    let main = dir.path().join("main.tex");
    let result = build(&dir, "pdflatex");
    let pdf = std::path::PathBuf::from(result.pdf.unwrap());
    let line = project::read(&main)
        .unwrap()
        .content
        .lines()
        .position(|l| l.starts_with("Hier beginnt"))
        .unwrap() as u32
        + 1;
    let at = tex::forward(&main, line, 1, &pdf).unwrap();
    assert_eq!(at.page, 1);
    assert!(at.y > 0.0 && at.y < 842.0);
    let back = tex::inverse(&pdf, at.page, at.x + 20.0, at.y + at.height / 2.0).unwrap();
    assert_eq!(back.file, main.to_string_lossy());
    assert!(back.line.abs_diff(line) <= 1, "{} statt {line}", back.line);
}

/// Lädt wirklich herunter. Nur gezielt und mit leerem HOME ausführen:
/// `HOME=$(mktemp -d) cargo test installs_tinytex -- --ignored`
#[test]
#[ignore = "lädt mehrere hundert MB"]
fn installs_tinytex() {
    if std::env::var_os("GLIMMERTEX_TEST_INSTALL").is_none() {
        return;
    }
    let cancel = AtomicBool::new(false);
    crate::install::install(&cancel, &|line| println!("{line}")).unwrap();
    for id in ["artikel", "seminararbeit", "jugend-forscht"] {
        let dir = TempDir::new(id);
        templates::create(id, dir.path()).unwrap();
        for engine in ["pdflatex", "xelatex", "lualatex"] {
            let result = build(&dir, engine);
            assert!(result.ok, "{id} {engine}: {:#?}", result.diagnostics);
        }
    }
    assert!(tex::detect().managed);
    // Fehlendes Paket nachinstallieren.
    let dir = TempDir::new("nachinstallieren");
    fs::write(dir.path().join("main.tex"), "\\documentclass{article}\\usepackage{siunitx}\\begin{document}\\qty{1}{m}\\end{document}\n").unwrap();
    assert!(!build(&dir, "pdflatex").ok);
    crate::install::install_files(&["siunitx.sty".into()], &cancel, &|_| {}).unwrap();
    assert!(build(&dir, "pdflatex").ok);
}

/// Ein echtes Dokument wie in der App übersetzen und Pakete nachladen:
/// `GLIMMERTEX_DOC=/pfad/main.tex cargo test builds_document -- --ignored`
#[test]
#[ignore = "braucht ein Dokument und das eigene TinyTeX"]
fn builds_document() {
    let Some(main) = std::env::var_os("GLIMMERTEX_DOC") else {
        return;
    };
    let main = std::path::PathBuf::from(main);
    let cancel = AtomicBool::new(false);
    let mut tried = std::collections::BTreeSet::new();
    loop {
        let result = tex::compile(&main, "auto", false, &cancel).unwrap();
        println!("{} ok={}", result.engine, result.ok);
        let missing: Vec<String> = tex::missing_files(&result.log)
            .into_iter()
            .filter(|f| tried.insert(f.clone()))
            .collect();
        if result.ok {
            break;
        }
        println!("fehlt: {missing:?}");
        assert!(!missing.is_empty(), "{:#?}", result.diagnostics);
        crate::install::install_files(&missing, &cancel, &|l| println!("{l}")).unwrap();
    }
}
