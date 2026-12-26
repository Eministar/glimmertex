//! TeX mit einem Klick: lädt TinyTeX (eine schlanke TeX-Live-Ausgabe) in den
//! Benutzerordner. Ohne Administratorrechte, nur auf ausdrücklichen Wunsch.

use crate::tex;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const RELEASE: &str = "https://github.com/rstudio/tinytex-releases/releases/download/daily";

/// Alles, was die mitgelieferten Vorlagen und die üblichen Programme brauchen.
const PACKAGES: [&str; 19] = [
    "collection-latex",
    "collection-latexrecommended",
    "collection-fontsrecommended",
    "latexmk",
    "biber",
    "biblatex",
    "csquotes",
    "babel-german",
    "hyphen-german",
    "geometry",
    "setspace",
    "booktabs",
    "hyperref",
    "psnfss",
    "helvetic",
    "iftex",
    "xetex",
    "luatex",
    "synctex",
];

/// Ort der von GlimmerTeX installierten Distribution (wie bei TinyTeX üblich).
pub fn root() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    if cfg!(windows) {
        // TeX verträgt keine Sonderzeichen im Pfad, etwa aus dem Benutzernamen.
        let simple = |p: &PathBuf| {
            p.to_str()
                .is_some_and(|s| s.chars().all(|c| c.is_ascii_graphic()))
        };
        var("APPDATA")
            .filter(simple)
            .or_else(|| var("ProgramData"))
            .map(|p| p.join("TinyTeX"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|p| p.join("Library").join("TinyTeX"))
    } else {
        var("HOME").map(|p| p.join(".TinyTeX"))
    }
}

/// `bin/<Plattform>` innerhalb der Distribution.
pub fn bin_dir() -> Option<PathBuf> {
    let entries = fs::read_dir(root()?.join("bin")).ok()?;
    entries.flatten().map(|e| e.path()).find(|p| p.is_dir())
}

fn tlmgr() -> Option<PathBuf> {
    let name = if cfg!(windows) { "tlmgr.bat" } else { "tlmgr" };
    Some(bin_dir()?.join(name)).filter(|p| p.exists())
}

/// Systemwerkzeug mit festem Pfad, damit nichts Untergeschobenes läuft.
fn system_tool(name: &str) -> PathBuf {
    if cfg!(windows) {
        let windir = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(windir)
            .join("System32")
            .join(format!("{name}.exe"))
    } else {
        Path::new("/usr/bin").join(name)
    }
}

/// Führt einen Schritt aus, meldet jede Ausgabezeile und bricht auf Wunsch ab.
fn run(
    mut cmd: Command,
    what: &str,
    cancel: &AtomicBool,
    progress: &dyn Fn(&str),
) -> Result<(), String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| format!("{what}: {e}"))?;
    let (send, lines) = mpsc::channel::<String>();
    let forward = |pipe: Box<dyn Read + Send>, send: mpsc::Sender<String>| {
        thread::spawn(move || {
            for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                let _ = send.send(String::from_utf8_lossy(&line).trim().to_string());
            }
        });
    };
    if let Some(out) = child.stdout.take() {
        forward(Box::new(out), send.clone());
    }
    if let Some(err) = child.stderr.take() {
        forward(Box::new(err), send);
    }

    let mut last = String::new();
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            tex::kill_tree(&mut child);
            let _ = child.wait();
            return Err("Installation abgebrochen.".into());
        }
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(line) if !line.is_empty() => {
                progress(&line);
                last = line;
            }
            Ok(_) => {}
            Err(_) => {
                if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                    break status;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    };
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} ist fehlgeschlagen: {last}"))
    }
}

fn run_tlmgr(args: &[&str], cancel: &AtomicBool, progress: &dyn Fn(&str)) -> Result<(), String> {
    let tool = tlmgr().ok_or("tlmgr wurde nicht gefunden.")?;
    let mut cmd = tex::command(&tool);
    cmd.args(args).env("PATH", tex::path_with(&tool));
    run(cmd, "Paketverwaltung (tlmgr)", cancel, progress)
}

fn download_and_unpack(
    target: &Path,
    cancel: &AtomicBool,
    progress: &dyn Fn(&str),
) -> Result<(), String> {
    let file = if cfg!(windows) {
        "TinyTeX-1-windows.exe"
    } else if cfg!(target_os = "macos") {
        "TinyTeX-1-darwin.tar.xz"
    } else if cfg!(target_arch = "aarch64") {
        "TinyTeX-1-linux-arm64.tar.xz"
    } else {
        "TinyTeX-1-linux-x86_64.tar.xz"
    };
    let parent = target.parent().ok_or("Ungültiger Pfad")?;
    // Neben dem Ziel entpacken, damit das Umbenennen am Ende sofort geht.
    let staging = parent.join(".glimmertex-tex-download");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| format!("Ordner anlegen: {e}"))?;

    let result = (|| {
        let archive = staging.join(file);
        progress("Lade TinyTeX herunter …");
        let mut curl = tex::command(&system_tool("curl"));
        curl.args(["-fL", "--retry", "3", "--proto", "=https", "-sS", "-o"])
            .arg(&archive)
            .arg(format!("{RELEASE}/{file}"));
        run(curl, "Download", cancel, progress)?;

        progress("Entpacke …");
        let unpack = if cfg!(windows) {
            // Selbstentpackendes Archiv.
            let mut cmd = tex::command(&archive);
            cmd.arg("-y").current_dir(&staging);
            cmd
        } else {
            let mut cmd = tex::command(&system_tool("tar"));
            cmd.arg("-xf").arg(&archive).arg("-C").arg(&staging);
            cmd
        };
        run(unpack, "Entpacken", cancel, progress)?;

        let unpacked = fs::read_dir(&staging)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.is_dir())
            .ok_or("Das Archiv enthält keine Distribution.")?;
        fs::rename(unpacked, target).map_err(|e| format!("Installieren: {e}"))
    })();
    let _ = fs::remove_dir_all(&staging);
    result
}

/// Installiert TinyTeX bzw. vervollständigt eine angefangene Installation.
pub fn install(cancel: &AtomicBool, progress: &dyn Fn(&str)) -> Result<(), String> {
    let target = root().ok_or("Der Benutzerordner wurde nicht gefunden.")?;
    if tlmgr().is_none() {
        // Nie etwas Vorhandenes überschreiben.
        if target.exists() {
            return Err(format!(
                "Den Ordner „{}“ gibt es schon, er enthält aber kein TeX. Bitte lösche ihn zuerst.",
                target.display()
            ));
        }
        download_and_unpack(&target, cancel, progress)?;
    }
    progress("Aktualisiere die Paketverwaltung …");
    run_tlmgr(&["update", "--self"], cancel, progress)?;
    progress("Installiere Pakete (das dauert einige Minuten) …");
    let mut args = vec!["install"];
    args.extend(PACKAGES);
    run_tlmgr(&args, cancel, progress)?;
    run_tlmgr(
        &["postaction", "install", "script", "xetex"],
        cancel,
        progress,
    )
}

/// Dateiname, der sicher an tlmgr weitergegeben werden kann.
fn valid_file(name: &str) -> bool {
    !name.starts_with('-')
        && name.contains('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// Suchmuster für `tlmgr search --file`; None bei verdächtigen Namen.
fn pattern(missing: &str) -> Option<String> {
    if let Some(font) = missing.strip_prefix("font:") {
        let name: String = font.chars().filter(|c| *c != ' ').collect();
        let ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        return ok.then(|| format!("/{name}(-Regular)?\\.(otf|ttf)$"));
    }
    valid_file(missing).then(|| format!("/{}$", missing.replace('.', "\\.")))
}

/// Liest aus der Ausgabe von `tlmgr search --file` die Paketnamen.
fn packages_in(output: &str) -> impl Iterator<Item = String> + '_ {
    output.lines().filter_map(|line| {
        let name = line.strip_suffix(':')?;
        (!name.starts_with(char::is_whitespace) && name != "tlmgr").then(|| name.to_string())
    })
}

/// Sucht die Pakete zu fehlenden Dateien (z. B. "tikz.sty") und installiert sie.
pub fn install_files(
    files: &[String],
    cancel: &AtomicBool,
    progress: &dyn Fn(&str),
) -> Result<(), String> {
    let tool =
        tlmgr().ok_or("Nachinstallieren geht nur mit dem TeX, das GlimmerTeX eingerichtet hat.")?;
    let mut packages = Vec::new();
    for (file, pattern) in files.iter().filter_map(|f| Some((f, pattern(f)?))) {
        if cancel.load(Ordering::SeqCst) {
            return Err("Installation abgebrochen.".into());
        }
        progress(&format!(
            "Suche das Paket zu {} …",
            file.trim_start_matches("font:")
        ));
        let out = tex::command(&tool)
            .args(["search", "--global", "--file", &pattern])
            .env("PATH", tex::path_with(&tool))
            .output()
            .map_err(|e| format!("tlmgr: {e}"))?;
        packages.extend(packages_in(&String::from_utf8_lossy(&out.stdout)));
    }
    packages.sort();
    packages.dedup();
    if packages.is_empty() {
        return Err("Zu den fehlenden Dateien gibt es kein TeX-Paket.".into());
    }
    let mut args = vec!["install"];
    args.extend(packages.iter().map(String::as_str));
    run_tlmgr(&args, cancel, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tlmgr_search_and_rejects_odd_names() {
        let out = "tlmgr: package repository https://example/tlnet\npgf:\n\ttexmf-dist/tex/latex/pgf/tikz.sty\n";
        assert_eq!(packages_in(out).collect::<Vec<_>>(), ["pgf"]);
        assert!(valid_file("tikz.sty"));
        for bad in [
            "--repository.x",
            "a b.sty",
            "../x.sty",
            "x;rm.sty",
            "ohneendung",
        ] {
            assert!(!valid_file(bad), "{bad}");
        }
    }
}
