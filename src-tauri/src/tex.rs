//! TeX-Distribution finden, mit latexmk übersetzen (abbrechbar), SyncTeX.

use crate::logparse::{self, Diagnostic};
use crate::project;
use serde::Serialize;
use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

pub const BUILD_DIR: &str = "build";

pub fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Ordner, in denen TeX üblicherweise liegt. Grafische Programme erben unter
/// macOS den PATH der Shell nicht, deshalb wird zusätzlich dort gesucht.
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = env::var_os("PATH")
        .map(|p| env::split_paths(&p).collect())
        .unwrap_or_default();

    let add_years = |base: PathBuf, rest: &str, dirs: &mut Vec<PathBuf>| {
        if let Ok(entries) = fs::read_dir(&base) {
            let mut years: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            years.sort();
            for year in years.into_iter().rev() {
                let bin = year.join(rest);
                // Unter Unix liegt noch ein Ordner je Plattform darunter.
                match fs::read_dir(&bin) {
                    Ok(inner) if cfg!(unix) => dirs.extend(inner.flatten().map(|e| e.path())),
                    _ => dirs.push(bin),
                }
            }
        }
    };

    if cfg!(windows) {
        for var in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = env::var_os(var) {
                let base = PathBuf::from(base);
                dirs.push(base.join(r"Programs\MiKTeX\miktex\bin\x64"));
                dirs.push(base.join(r"MiKTeX\miktex\bin\x64"));
            }
        }
        add_years(PathBuf::from(r"C:\texlive"), r"bin\windows", &mut dirs);
    } else {
        dirs.push("/Library/TeX/texbin".into());
        dirs.push("/opt/homebrew/bin".into());
        dirs.push("/usr/local/bin".into());
        dirs.push("/usr/bin".into());
        add_years(PathBuf::from("/usr/local/texlive"), "bin", &mut dirs);
    }
    // Zuletzt: das von GlimmerTeX installierte TinyTeX.
    dirs.extend(crate::install::bin_dir());
    dirs
}

pub fn find_tool(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    search_dirs()
        .into_iter()
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}

/// PATH für TeX-Prozesse: der Ordner des Werkzeugs steht vorne.
pub fn path_with(tool: &Path) -> OsString {
    let mut dirs: Vec<PathBuf> = tool.parent().map(Path::to_path_buf).into_iter().collect();
    if let Some(path) = env::var_os("PATH") {
        dirs.extend(env::split_paths(&path));
    }
    env::join_paths(dirs).unwrap_or_default()
}

#[derive(Serialize, Clone, Debug)]
pub struct TexInfo {
    pub ready: bool,
    pub latexmk: Option<String>,
    pub distribution: Option<String>,
    pub engines: Vec<&'static str>,
    pub biber: bool,
    pub synctex: bool,
    /// Verständliche Erklärung, falls nicht übersetzt werden kann.
    pub problem: Option<String>,
    /// Die App kann das Problem selbst lösen (TinyTeX installieren).
    pub installable: bool,
    /// Fehlende Pakete lassen sich nachinstallieren.
    pub managed: bool,
}

pub fn detect() -> TexInfo {
    let latexmk = find_tool("latexmk");
    let engines: Vec<&'static str> = ["pdflatex", "xelatex", "lualatex"]
        .into_iter()
        .filter(|e| find_tool(e).is_some())
        .collect();

    let distribution = find_tool("pdflatex")
        .or_else(|| find_tool("lualatex"))
        .and_then(|p| {
            let out = command(&p).arg("--version").output().ok()?;
            let text = String::from_utf8_lossy(&out.stdout);
            let first = text.lines().next()?;
            let inner = first.split_once('(').map(|(_, r)| r.trim_end_matches(')'));
            Some(inner.unwrap_or(first).to_string())
        });

    let install = if cfg!(target_os = "macos") {
        "Installiere MacTeX (https://tug.org/mactex/) und starte GlimmerTeX neu."
    } else if cfg!(windows) {
        "Installiere MiKTeX (https://miktex.org/download) oder TeX Live \
         (https://tug.org/texlive/) und starte GlimmerTeX neu."
    } else {
        "Installiere TeX Live samt latexmk über deine Paketverwaltung und starte GlimmerTeX neu."
    };

    let problem = if engines.is_empty() {
        Some(format!(
            "Es wurde keine TeX-Distribution gefunden. {install}"
        ))
    } else if let Some(latexmk) = &latexmk {
        // MiKTeX bringt latexmk mit, braucht dafür aber zusätzlich Perl.
        match command(latexmk)
            .arg("-version")
            .env("PATH", path_with(latexmk))
            .output()
        {
            Ok(out) if out.status.success() => None,
            _ => Some(
                "latexmk wurde gefunden, startet aber nicht. Unter Windows mit MiKTeX \
                 fehlt meist Perl: Installiere Strawberry Perl (https://strawberryperl.com) \
                 und starte GlimmerTeX neu."
                    .to_string(),
            ),
        }
    } else {
        Some(
            "TeX ist installiert, aber latexmk fehlt. Installiere das Paket „latexmk“ über \
             die MiKTeX Console bzw. mit „tlmgr install latexmk“."
                .to_string(),
        )
    };

    let managed = latexmk
        .as_ref()
        .zip(crate::install::bin_dir())
        .is_some_and(|(tool, bin)| tool.starts_with(bin));
    TexInfo {
        ready: problem.is_none(),
        // Ohne jedes TeX, oder eine eigene Installation blieb unvollständig.
        installable: engines.is_empty()
            || (problem.is_some() && crate::install::bin_dir().is_some()),
        managed,
        latexmk: latexmk.map(|p| p.to_string_lossy().into_owned()),
        distribution,
        engines,
        biber: find_tool("biber").is_some(),
        synctex: find_tool("synctex").is_some(),
        problem,
    }
}

/// Liest "% !TeX key = value" aus den ersten Zeilen.
fn magic(content: &str, key: &str) -> Option<String> {
    content.lines().take(20).find_map(|line| {
        let rest = line.trim().strip_prefix('%')?.trim();
        let rest = rest
            .strip_prefix("!TeX")
            .or_else(|| rest.strip_prefix("!TEX"))?;
        let (k, v) = rest.split_once('=')?;
        let k = k.trim().to_ascii_lowercase();
        (k == key || k == format!("ts-{key}")).then(|| v.trim().to_string())
    })
}

fn has_documentclass(content: &str) -> bool {
    content.lines().any(|l| {
        let code = l.split('%').next().unwrap_or("");
        code.contains("\\documentclass")
    })
}

/// Pakete und Befehle, die nur mit XeTeX bzw. LuaTeX gehen.
const XE_ONLY: [&str; 3] = ["{xeCJK}", "{xltxtra}", "\\XeTeX"];
const UNICODE: [&str; 5] = [
    "{fontspec}",
    "{unicode-math}",
    "{polyglossia}",
    "{luacode}",
    "\\directlua",
];

/// Quelltext der Hauptdatei samt eingebundener eigener Dateien, ohne Kommentare.
fn sources(root: &Path) -> String {
    let dir = root.parent().unwrap_or_else(|| Path::new("."));
    let mut queue = vec![root.to_path_buf()];
    let mut seen = BTreeSet::new();
    let mut text = String::new();
    while let Some(file) = queue.pop() {
        if seen.len() > 200 || !seen.insert(file.clone()) {
            continue;
        }
        let Ok(content) = fs::read_to_string(&file) else {
            continue;
        };
        for line in content.lines() {
            let code = strip_comment(line);
            for (command, ext) in [
                ("\\input{", "tex"),
                ("\\include{", "tex"),
                ("\\usepackage{", "sty"),
                ("\\documentclass{", "cls"),
            ] {
                for rest in code.split(command).skip(1) {
                    let name = rest.split('}').next().unwrap_or("");
                    let mut path = dir.join(name);
                    if path.extension().is_none() {
                        path.set_extension(ext);
                    }
                    queue.push(path);
                }
            }
            text.push_str(code);
            text.push('\n');
        }
    }
    text
}

fn strip_comment(line: &str) -> &str {
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if c == '%' && !escaped {
            return &line[..i];
        }
        escaped = c == '\\' && !escaped;
    }
    line
}

/// Welches Programm übersetzt? Ein "% !TeX program" gewinnt immer. Braucht das
/// Dokument Unicode-Schriften, wird pdfLaTeX durch LuaLaTeX ersetzt.
pub fn choose_engine(root: &Path, selected: &str) -> &'static str {
    let content = fs::read_to_string(root).unwrap_or_default();
    let wanted = magic(&content, "program").map(|p| p.to_ascii_lowercase());
    match wanted.as_deref().unwrap_or(selected) {
        "xelatex" => return "xelatex",
        "lualatex" => return "lualatex",
        "pdflatex" if wanted.is_some() => return "pdflatex",
        _ => {}
    }
    let text = sources(root);
    if XE_ONLY.iter().any(|m| text.contains(m)) {
        "xelatex"
    } else if UNICODE.iter().any(|m| text.contains(m)) {
        "lualatex"
    } else {
        "pdflatex"
    }
}

/// Dateien und Schriften ("font:Name"), die TeX im letzten Lauf vermisst hat.
pub fn missing_files(log: &str) -> Vec<String> {
    let between = |line: &str, start: &str, end: char| -> Option<String> {
        let rest = &line[line.find(start)? + start.len()..];
        Some(rest[..rest.find(end)?].to_string())
    };
    let mut found = BTreeSet::new();
    for line in log.lines() {
        if let Some(file) = between(line, "File `", '\'')
            .filter(|_| line.contains("not found"))
            .or_else(|| between(line, "I can't find file `", '\''))
            .or_else(|| {
                line.split("I couldn't open style file ")
                    .nth(1)?
                    .split_whitespace()
                    .next()
                    .map(str::to_string)
            })
        {
            found.insert(file);
        }
        if let Some(font) = between(line, "The font \"", '"').filter(|_| line.contains("cannot")) {
            found.insert(format!("font:{font}"));
        }
        if line.contains("mktextfm ") {
            if let Some(name) = line
                .split("mktextfm ")
                .nth(1)
                .and_then(|r| r.split_whitespace().next())
            {
                found.insert(format!("{name}.tfm"));
            }
        }
        if let Some(language) =
            between(line, "Unknown option '", '\'').filter(|_| line.contains("babel"))
        {
            found.insert(format!("{language}.ldf"));
        }
    }
    found.into_iter().collect()
}

/// Welche Datei wird übersetzt, wenn `active` im Editor offen ist?
pub fn root_file(project_root: &Path, active: Option<&Path>) -> Option<PathBuf> {
    if let Some(active) = active {
        if let Ok(content) = fs::read_to_string(active) {
            if let Some(target) = magic(&content, "root") {
                let path = active.parent()?.join(target);
                if path.is_file() && project::inside(project_root, &path).is_ok() {
                    return Some(path);
                }
                // Pfade mit ".." werden aufgelöst und erneut geprüft.
                if let Ok(real) = dunce::canonicalize(&path) {
                    if project::inside(project_root, &real).is_ok() {
                        return Some(real);
                    }
                }
            }
            if active.extension().is_some_and(|e| e == "tex") && has_documentclass(&content) {
                return Some(active.to_path_buf());
            }
        }
        // Ein Kapitel: die nächste Hauptdatei in den Ordnern darüber.
        for dir in active.ancestors().skip(1) {
            if project::inside(project_root, dir).is_err() {
                break;
            }
            let mut here: Vec<PathBuf> = fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "tex"))
                .filter(|p| fs::read_to_string(p).is_ok_and(|c| has_documentclass(&c)))
                .collect();
            here.sort_by_key(|p| (p.file_name().is_none_or(|n| n != "main.tex"), p.clone()));
            if let Some(found) = here.into_iter().next() {
                return Some(found);
            }
        }
    }
    let mut candidates: Vec<PathBuf> = project::files_with_ext(project_root, &["tex"])
        .into_iter()
        .filter(|p| fs::read_to_string(p).is_ok_and(|c| has_documentclass(&c)))
        .collect();
    candidates.sort_by_key(|p| {
        (
            p.file_name().is_none_or(|n| n != "main.tex"),
            p.components().count(),
            p.clone(),
        )
    });
    candidates.into_iter().next()
}

#[derive(Serialize, Debug)]
pub struct CompileResult {
    pub ok: bool,
    pub cancelled: bool,
    pub root_file: String,
    pub engine: String,
    pub pdf: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub log: String,
}

pub fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    unsafe {
        // Der Prozess führt seine eigene Gruppe an (siehe process_group unten).
        libc::killpg(child.id() as libc::pid_t, libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        let _ = command(Path::new("taskkill"))
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .output();
    }
    let _ = child.kill();
}

fn drain(pipe: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut pipe = pipe;
        let mut buffer = Vec::new();
        let _ = pipe.read_to_end(&mut buffer);
        buffer
    })
}

/// TeX legt Unterordner im Ausgabeordner nicht selbst an (\include{kapitel/a}).
fn mirror_subdirs(dir: &Path, out: &Path) {
    let dirs: BTreeSet<PathBuf> = project::files_with_ext(dir, &["tex"])
        .into_iter()
        .filter_map(|f| Some(f.parent()?.strip_prefix(dir).ok()?.to_path_buf()))
        .collect();
    for sub in dirs {
        let _ = fs::create_dir_all(out.join(sub));
    }
}

fn read_lossy(path: &Path, since: SystemTime) -> Option<String> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    // Alte Logs eines früheren Laufs nicht noch einmal melden.
    if modified + Duration::from_secs(2) < since {
        return None;
    }
    Some(String::from_utf8_lossy(&fs::read(path).ok()?).into_owned())
}

pub fn compile(
    root: &Path,
    engine: &str,
    shell_escape: bool,
    cancel: &AtomicBool,
) -> Result<CompileResult, String> {
    let latexmk = find_tool("latexmk").ok_or_else(|| {
        detect()
            .problem
            .unwrap_or_else(|| "latexmk wurde nicht gefunden.".into())
    })?;
    let dir = root.parent().ok_or("Ungültiger Pfad")?;
    let file = root
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Ungültiger Dateiname")?;
    let stem = root
        .file_stem()
        .and_then(|n| n.to_str())
        .ok_or("Ungültiger Dateiname")?;

    let engine = choose_engine(root, engine);
    let mode = match engine {
        "xelatex" => "-pdfxe",
        "lualatex" => "-pdflua",
        _ => "-pdf",
    };

    let out_dir = dir.join(BUILD_DIR);
    fs::create_dir_all(&out_dir).map_err(|e| format!("Ausgabeordner: {e}"))?;
    mirror_subdirs(dir, &out_dir);
    let pdf = out_dir.join(format!("{stem}.pdf"));

    let mut cmd = command(&latexmk);
    cmd.current_dir(dir)
        // Keine .latexmkrc laden: sie könnte aus einem fremden Projekt beliebigen Code ausführen.
        .arg("-norc")
        .arg(mode)
        .args(["-interaction=nonstopmode", "-file-line-error", "-synctex=1"])
        .args(["-bibtex", &format!("-outdir={BUILD_DIR}")])
        .arg(if shell_escape {
            "-shell-escape"
        } else {
            "-no-shell-escape"
        })
        // Nach einem Fehler sonst: "nichts zu tun".
        .arg("-g")
        .arg(format!("./{file}"))
        .env("PATH", path_with(&latexmk))
        .env("max_print_line", "10000")
        .env("error_line", "254")
        .env("half_error_line", "238")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let started = SystemTime::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("latexmk ließ sich nicht starten: {e}"))?;
    let stdout = drain(child.stdout.take().ok_or("Keine Ausgabe")?);
    let stderr = drain(child.stderr.take().ok_or("Keine Ausgabe")?);

    let mut cancelled = false;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if cancel.load(Ordering::SeqCst) {
            cancelled = true;
            kill_tree(&mut child);
            break child.wait().map_err(|e| e.to_string())?;
        }
        thread::sleep(Duration::from_millis(50));
    };
    let mut output = String::from_utf8_lossy(&stdout.join().unwrap_or_default()).into_owned();
    output.push_str(&String::from_utf8_lossy(&stderr.join().unwrap_or_default()));

    let tex_log = read_lossy(&out_dir.join(format!("{stem}.log")), started);
    let mut diagnostics = Vec::new();
    if !cancelled {
        if let Some(log) = &tex_log {
            diagnostics = logparse::parse_tex(log, dir, file);
        }
        if let Some(blg) = read_lossy(&out_dir.join(format!("{stem}.blg")), started) {
            diagnostics.extend(logparse::parse_blg(&blg, dir));
        }
    }
    let ok = status.success() && !cancelled;
    if !ok && !cancelled && !diagnostics.iter().any(|d| d.severity == "error") {
        let last = output
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("unbekannter Fehler");
        diagnostics.insert(
            0,
            Diagnostic {
                severity: "error",
                file: None,
                line: None,
                message: format!("latexmk ist fehlgeschlagen: {last}"),
            },
        );
    }

    let log = match tex_log {
        Some(tex) => format!("{output}\n\n----- {stem}.log -----\n{tex}"),
        None => output,
    };
    Ok(CompileResult {
        ok,
        cancelled,
        root_file: root.to_string_lossy().into_owned(),
        engine: engine.to_string(),
        pdf: pdf.is_file().then(|| pdf.to_string_lossy().into_owned()),
        diagnostics,
        log,
    })
}

#[derive(Serialize, Debug, PartialEq)]
pub struct PdfPosition {
    pub page: u32,
    /// Alle Werte in PDF-Punkten, gemessen von der linken oberen Seitenecke.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Serialize, Debug)]
pub struct SourcePosition {
    pub file: String,
    pub line: u32,
}

fn field<'a>(output: &'a str, name: &str) -> Option<&'a str> {
    output
        .lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
}

fn run_synctex(args: &[&str], dir: &Path) -> Result<String, String> {
    let tool =
        find_tool("synctex").ok_or("synctex wurde in der TeX-Distribution nicht gefunden.")?;
    let out = command(&tool)
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("synctex: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Quelltext -> PDF
pub fn forward(source: &Path, line: u32, column: u32, pdf: &Path) -> Result<PdfPosition, String> {
    // PDF liegt in <Ordner der Hauptdatei>/build.
    let dir = pdf
        .parent()
        .and_then(Path::parent)
        .ok_or("Ungültiger Pfad")?;
    let pdf_text = pdf.to_string_lossy();
    // TeX vermerkt Eingaben als "<Ordner>/./datei.tex".
    let mut inputs = Vec::new();
    if let Ok(relative) = source.strip_prefix(dir) {
        inputs.push(format!("{}/./{}", dir.display(), relative.display()));
    }
    inputs.push(source.display().to_string());
    for input in inputs {
        let spec = format!("{line}:{column}:{input}");
        let out = run_synctex(&["view", "-i", &spec, "-o", &pdf_text], dir)?;
        let number = |name: &str| field(&out, name).and_then(|v| v.trim().parse::<f64>().ok());
        if let (Some(page), Some(h), Some(v)) = (number("Page"), number("h"), number("v")) {
            let height = number("H").unwrap_or(10.0);
            return Ok(PdfPosition {
                page: page as u32,
                x: h,
                y: v - height,
                width: number("W").unwrap_or(0.0),
                height,
            });
        }
    }
    Err("Keine passende Stelle im PDF. Bitte zuerst neu kompilieren.".into())
}

/// PDF -> Quelltext
pub fn inverse(pdf: &Path, page: u32, x: f64, y: f64) -> Result<SourcePosition, String> {
    let dir = pdf
        .parent()
        .and_then(Path::parent)
        .ok_or("Ungültiger Pfad")?;
    let spec = format!("{page}:{x:.2}:{y:.2}:{}", pdf.to_string_lossy());
    let out = run_synctex(&["edit", "-o", &spec], dir)?;
    let file = field(&out, "Input").ok_or("Keine Quellstelle gefunden.")?;
    let line = field(&out, "Line")
        .and_then(|v| v.trim().parse().ok())
        .ok_or("Keine Quellstelle gefunden.")?;
    let path = dir.join(file.trim());
    let real = dunce::canonicalize(&path).unwrap_or(path);
    Ok(SourcePosition {
        file: real.to_string_lossy().into_owned(),
        line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn finds_root_file() {
        let dir = TempDir::new("root");
        fs::create_dir(dir.path().join("kapitel")).unwrap();
        fs::write(dir.path().join("main.tex"), "\\documentclass{article}").unwrap();
        let chapter = dir.path().join("kapitel/eins.tex");
        fs::write(&chapter, "% !TeX root = ../main.tex\n").unwrap();
        assert_eq!(
            root_file(dir.path(), Some(&chapter))
                .unwrap()
                .file_name()
                .unwrap(),
            "main.tex"
        );
        fs::write(&chapter, "nur Text").unwrap();
        assert_eq!(
            root_file(dir.path(), Some(&chapter)).unwrap(),
            dir.path().join("main.tex")
        );
        // Mehrere Dokumente in einem Repository: das nächstgelegene gewinnt.
        fs::create_dir_all(dir.path().join("docs/arbeit/kapitel")).unwrap();
        fs::write(
            dir.path().join("docs/arbeit/main.tex"),
            "\\documentclass{article}",
        )
        .unwrap();
        let nested = dir.path().join("docs/arbeit/kapitel/a.tex");
        fs::write(&nested, "Text").unwrap();
        assert_eq!(
            root_file(dir.path(), Some(&nested)).unwrap(),
            dir.path().join("docs/arbeit/main.tex")
        );
    }

    #[test]
    fn picks_engine_and_finds_missing_files() {
        let dir = TempDir::new("engine");
        let main = dir.path().join("main.tex");
        fs::write(&main, "\\documentclass{article}\n\\input{preamble}\n").unwrap();
        fs::write(
            dir.path().join("preamble.tex"),
            "% \\usepackage{xeCJK}\n\\usepackage{fontspec}\n",
        )
        .unwrap();
        assert_eq!(choose_engine(&main, "auto"), "lualatex");
        assert_eq!(choose_engine(&main, "pdflatex"), "lualatex");
        assert_eq!(choose_engine(&main, "xelatex"), "xelatex");
        fs::write(dir.path().join("preamble.tex"), "").unwrap();
        assert_eq!(choose_engine(&main, "auto"), "pdflatex");

        let log = "! LaTeX Error: File `xurl.sty' not found.\n(fontspec) The font \"Liberation Sans\" cannot be found.\nI couldn't open style file unsrtdin.bst\n";
        assert_eq!(
            missing_files(log),
            ["font:Liberation Sans", "unsrtdin.bst", "xurl.sty"]
        );
    }

    #[test]
    fn magic_comments() {
        assert_eq!(
            magic("% !TeX program = xelatex\n", "program").unwrap(),
            "xelatex"
        );
        assert_eq!(
            magic("%!TEX TS-program = lualatex\n", "program").unwrap(),
            "lualatex"
        );
        assert_eq!(magic("Text", "program"), None);
    }
}
