//! Git über das installierte `git`, im Stil von IntelliJ: Commit mit Auswahl,
//! Diff, Zweige, Log mit Graph, Aktualisieren und Push.

use crate::tex::{command, path_with};
use serde::Serialize;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

pub fn find_git() -> Option<PathBuf> {
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let mut dirs: Vec<PathBuf> = env::var_os("PATH")
        .map(|p| env::split_paths(&p).collect())
        .unwrap_or_default();
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(base) = env::var_os(var) {
                dirs.push(PathBuf::from(&base).join(r"Git\cmd"));
                dirs.push(PathBuf::from(base).join(r"Programs\Git\cmd"));
            }
        }
    } else {
        for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
            dirs.push(dir.into());
        }
    }
    let found = dirs
        .into_iter()
        .map(|d| d.join(name))
        .find(|p| p.is_file())?;
    // macOS legt ohne Entwicklerwerkzeuge nur einen Platzhalter nach /usr/bin.
    if cfg!(target_os = "macos")
        && found == Path::new("/usr/bin/git")
        && !command(Path::new("/usr/bin/xcode-select"))
            .arg("-p")
            .output()
            .is_ok_and(|o| o.status.success())
    {
        return None;
    }
    Some(found)
}

fn run_with(dir: &Path, args: &[&str], input: Option<&str>) -> Result<Vec<u8>, String> {
    let git = find_git().ok_or("Git ist nicht installiert.")?;
    let mut cmd = command(&git);
    cmd.current_dir(dir)
        // Ein fremdes Repository darf beim bloßen Ansehen nichts ausführen.
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .args(args)
        .env("PATH", path_with(&git))
        // Nie unsichtbar auf eine Eingabe warten.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("GIT_ALLOW_PROTOCOL", "https:ssh:git:file")
        .env("LC_ALL", "C.UTF-8")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if env::var_os("GIT_SSH_COMMAND").is_none() {
        cmd.env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes");
    }
    let mut child = cmd.spawn().map_err(|e| format!("git: {e}"))?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let mut message = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if message.is_empty() {
        message = String::from_utf8_lossy(&out.stdout).trim().to_string();
    }
    if message.contains("could not read Username")
        || message.contains("Authentication failed")
        || message.contains("Permission denied (publickey)")
    {
        message = "Der Server verlangt eine Anmeldung. Melde dich einmal außerhalb an, \
                   z. B. mit GitHub Desktop oder „gh auth login“, und versuche es erneut."
            .into();
    }
    Err(message)
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    run_with(dir, args, None).map(|o| String::from_utf8_lossy(&o).into_owned())
}

/// Wurzel des Repositorys, zu dem `dir` gehört.
pub fn toplevel(dir: &Path) -> Option<PathBuf> {
    let out = git(dir, &["rev-parse", "--show-toplevel"]).ok()?;
    dunce::canonicalize(out.trim()).ok()
}

fn repo(dir: &Path) -> Result<PathBuf, String> {
    toplevel(dir).ok_or_else(|| "Dieser Ordner ist kein Git-Repository.".into())
}

/// Namen, die git nicht als Option missverstehen kann.
fn name(value: &str) -> Result<&str, String> {
    if value.is_empty() || value.starts_with('-') || value.contains(char::is_whitespace) {
        Err(format!("Ungültiger Name: „{value}“"))
    } else {
        Ok(value)
    }
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Change {
    /// Relativ zur Wurzel des Repositorys.
    pub path: String,
    pub old: Option<String>,
    /// "neu", "geändert", "gelöscht", "umbenannt", "Konflikt" oder "unversioniert".
    pub kind: &'static str,
}

#[derive(Serialize, Default, Debug)]
pub struct Status {
    pub installed: bool,
    pub root: Option<String>,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub merging: bool,
    pub changes: Vec<Change>,
}

fn kind(xy: &str) -> &'static str {
    if xy.contains('D') {
        "gelöscht"
    } else if xy.starts_with('A') {
        "neu"
    } else if xy.starts_with('R') {
        "umbenannt"
    } else {
        "geändert"
    }
}

fn parse_status(out: &str, status: &mut Status) {
    let mut records = out.split('\0');
    while let Some(record) = records.next() {
        if let Some(head) = record.strip_prefix("# branch.") {
            match head.split_once(' ') {
                Some(("head", v)) => status.branch = Some(v.to_string()),
                Some(("upstream", v)) => status.upstream = Some(v.to_string()),
                Some(("ab", v)) => {
                    let mut parts = v.split(' ').map(|p| p[1..].parse().unwrap_or(0));
                    status.ahead = parts.next().unwrap_or(0);
                    status.behind = parts.next().unwrap_or(0);
                }
                _ => {}
            }
            continue;
        }
        let (fields, kind_of): (usize, Option<&'static str>) = match record.chars().next() {
            Some('1') => (9, None),
            Some('2') => (10, None),
            Some('u') => (11, Some("Konflikt")),
            Some('?') => (2, Some("unversioniert")),
            _ => continue,
        };
        let parts: Vec<&str> = record.splitn(fields, ' ').collect();
        let Some(path) = parts.get(fields - 1) else {
            continue;
        };
        // Bei Umbenennungen folgt der alte Name als eigener Eintrag.
        let old = record
            .starts_with('2')
            .then(|| records.next().map(str::to_string))
            .flatten();
        status.changes.push(Change {
            path: path.to_string(),
            old,
            kind: kind_of.unwrap_or_else(|| kind(parts[1])),
        });
    }
}

/// Ergebnisse der TeX-Läufe gehören nicht in die Versionsverwaltung.
fn is_build_output(root: &Path, change: &Change) -> bool {
    change.kind == "unversioniert"
        && Path::new(&change.path).ancestors().any(|a| {
            a.file_name().is_some_and(|n| n == "build")
                && fs::read_dir(root.join(a)).is_ok_and(|e| {
                    e.flatten().any(|f| {
                        let n = f.file_name();
                        let n = n.to_string_lossy();
                        n.ends_with(".fdb_latexmk") || n.ends_with(".aux")
                    })
                })
        })
}

pub fn status(dir: &Path) -> Result<Status, String> {
    let mut status = Status {
        installed: find_git().is_some(),
        ..Status::default()
    };
    let Some(root) = status.installed.then(|| toplevel(dir)).flatten() else {
        return Ok(status);
    };
    let out = git(
        &root,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
        ],
    )?;
    parse_status(&out, &mut status);
    status.changes.retain(|c| !is_build_output(&root, c));
    status.merging = git(&root, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok();
    status.root = Some(root.to_string_lossy().into_owned());
    Ok(status)
}

#[derive(Serialize)]
pub struct Diff {
    pub before: String,
    pub after: String,
}

fn hash(value: &str) -> Result<&str, String> {
    if !value.is_empty() && value.len() <= 64 && value.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(value)
    } else {
        Err("Ungültiger Commit.".into())
    }
}

fn blob(root: &Path, rev: &str, path: &str) -> Result<String, String> {
    let Ok(bytes) = run_with(root, &["show", &format!("{rev}:{path}")], None) else {
        return Ok(String::new());
    };
    text(bytes)
}

fn text(bytes: Vec<u8>) -> Result<String, String> {
    if bytes.len() > 4 * 1024 * 1024 || bytes.contains(&0) {
        return Err("Für diese Datei gibt es keinen Textvergleich.".into());
    }
    Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

/// Ohne `commit`: letzter Stand gegen die Datei auf der Festplatte.
pub fn diff(dir: &Path, path: &str, commit: Option<&str>) -> Result<Diff, String> {
    let root = repo(dir)?;
    if Path::new(path)
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err("Ungültiger Pfad.".into());
    }
    match commit {
        Some(c) => {
            let c = hash(c)?;
            Ok(Diff {
                before: blob(&root, &format!("{c}^"), path)?,
                after: blob(&root, c, path)?,
            })
        }
        None => {
            let file = root.join(path);
            // Symlinks nicht folgen: sie könnten aus dem Repository zeigen.
            let regular = fs::symlink_metadata(&file).is_ok_and(|m| m.is_file());
            let after = if regular {
                text(fs::read(&file).map_err(|e| e.to_string())?)?
            } else {
                String::new()
            };
            Ok(Diff {
                before: blob(&root, "HEAD", path)?,
                after,
            })
        }
    }
}

fn pathspecs<'a>(start: &[&'a str], paths: &'a [String]) -> Vec<&'a str> {
    let mut args = vec!["--literal-pathspecs"];
    args.extend_from_slice(start);
    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    args
}

/// Commit genau der ausgewählten Dateien.
pub fn commit(dir: &Path, paths: &[String], message: &str, amend: bool) -> Result<(), String> {
    let root = repo(dir)?;
    if message.trim().is_empty() {
        return Err("Bitte eine Commit-Nachricht eingeben.".into());
    }
    if paths.is_empty() && !amend {
        return Err("Keine Dateien ausgewählt.".into());
    }
    if !paths.is_empty() {
        git(&root, &pathspecs(&["add", "-A"], paths))?;
    }
    let merging = git(&root, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok();
    let mut args = vec!["commit", "-F", "-"];
    if amend {
        args.push("--amend");
    }
    // Ein Merge lässt sich nur als Ganzes abschließen.
    let args = if merging {
        args
    } else {
        let mut only = vec!["--literal-pathspecs"];
        only.extend(args);
        only.push("--only");
        only.push("--");
        only.extend(paths.iter().map(String::as_str));
        only
    };
    run_with(&root, &args, Some(message)).map(|_| ())
}

/// Änderungen verwerfen.
pub fn rollback(dir: &Path, paths: &[String]) -> Result<(), String> {
    let root = repo(dir)?;
    let status = status(&root)?;
    for change in status.changes.iter().filter(|c| paths.contains(&c.path)) {
        let one = [change.path.clone()];
        match change.kind {
            "unversioniert" => {
                git(&root, &pathspecs(&["clean", "-f"], &one))?;
            }
            "neu" => {
                git(&root, &pathspecs(&["rm", "-f", "--cached"], &one))?;
                let _ = fs::remove_file(root.join(&change.path));
            }
            _ => {
                if let Some(old) = &change.old {
                    git(&root, &pathspecs(&["rm", "-f", "--cached"], &one))?;
                    let _ = fs::remove_file(root.join(&change.path));
                    git(
                        &root,
                        &pathspecs(&["checkout", "HEAD"], std::slice::from_ref(old)),
                    )?;
                } else {
                    git(&root, &pathspecs(&["checkout", "HEAD"], &one))?;
                }
            }
        }
    }
    Ok(())
}

/// Konflikt lösen: "ours", "theirs" oder "done" (selbst bearbeitet).
pub fn resolve(dir: &Path, path: &str, side: &str) -> Result<(), String> {
    let root = repo(dir)?;
    let one = [path.to_string()];
    match side {
        "ours" => git(&root, &pathspecs(&["checkout", "--ours"], &one))?,
        "theirs" => git(&root, &pathspecs(&["checkout", "--theirs"], &one))?,
        _ => String::new(),
    };
    git(&root, &pathspecs(&["add", "-A"], &one)).map(|_| ())
}

#[derive(Serialize, Debug)]
pub struct Branches {
    pub local: Vec<String>,
    pub remote: Vec<String>,
}

pub fn branches(dir: &Path) -> Result<Branches, String> {
    let root = repo(dir)?;
    let list = |prefix: &str| -> Result<Vec<String>, String> {
        Ok(
            git(&root, &["for-each-ref", "--format=%(refname)", prefix])?
                .lines()
                .filter_map(|l| l.strip_prefix(prefix))
                .filter(|n| !n.ends_with("/HEAD"))
                .map(str::to_string)
                .collect(),
        )
    };
    Ok(Branches {
        local: list("refs/heads/")?,
        remote: list("refs/remotes/")?,
    })
}

/// Zweig wechseln, anlegen, zusammenführen oder löschen.
pub fn branch(dir: &Path, action: &str, target: &str) -> Result<(), String> {
    let root = repo(dir)?;
    let target = name(target)?;
    match action {
        "create" => git(&root, &["switch", "-c", target])?,
        "checkout" => git(&root, &["switch", target])?,
        "track" => {
            // "origin/thema" -> lokaler Zweig "thema".
            let local = target.split_once('/').map_or(target, |(_, l)| l);
            if branches(&root)?.local.iter().any(|b| b == local) {
                git(&root, &["switch", local])?
            } else {
                git(&root, &["switch", "--track", target])?
            }
        }
        "merge" => git(&root, &["merge", "--no-edit", target])?,
        "abort" => git(&root, &["merge", "--abort"])?,
        "delete" => git(&root, &["branch", "-d", target])?,
        _ => return Err("Unbekannte Aktion.".into()),
    };
    Ok(())
}

pub fn fetch(dir: &Path) -> Result<(), String> {
    git(&repo(dir)?, &["fetch", "--all", "--prune"]).map(|_| ())
}

/// "Projekt aktualisieren": holen und zusammenführen.
pub fn pull(dir: &Path) -> Result<(), String> {
    git(
        &repo(dir)?,
        &["pull", "--no-rebase", "--no-edit", "--autostash"],
    )
    .map(|_| ())
}

pub fn push(dir: &Path) -> Result<(), String> {
    let root = repo(dir)?;
    if git(
        &root,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .is_ok()
    {
        return git(&root, &["push"]).map(|_| ());
    }
    let remotes = git(&root, &["remote"])?;
    let remote = remotes
        .lines()
        .find(|r| *r == "origin")
        .or_else(|| remotes.lines().next())
        .ok_or("Es ist kein Remote eingerichtet.")?;
    git(&root, &["push", "-u", remote, "HEAD"]).map(|_| ())
}

#[derive(Serialize, Debug)]
pub struct Commit {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub subject: String,
    pub refs: String,
    pub graph: Row,
}

/// Eine Zeile des Graphen: Spalte des Commits und die Linien nach unten.
#[derive(Serialize, Debug, PartialEq)]
pub struct Row {
    pub column: usize,
    /// (Spalte in dieser Zeile, Spalte in der nächsten Zeile)
    pub lines: Vec<(usize, usize)>,
}

fn layout(commits: &[(String, Vec<String>)]) -> Vec<Row> {
    // Je Spalte der Commit, auf den die Linie zuläuft.
    let mut lanes: Vec<Option<&str>> = Vec::new();
    let free = |lanes: &mut Vec<Option<&str>>| {
        lanes.iter().position(Option::is_none).unwrap_or_else(|| {
            lanes.push(None);
            lanes.len() - 1
        })
    };
    let mut rows = Vec::new();
    for (hash, parents) in commits {
        let column = match lanes.iter().position(|l| *l == Some(hash.as_str())) {
            Some(c) => c,
            None => {
                let c = free(&mut lanes);
                lanes[c] = Some(hash);
                c
            }
        };
        // Alle Linien, die auf diesen Commit warten, enden hier.
        for lane in lanes.iter_mut() {
            if *lane == Some(hash.as_str()) {
                *lane = None;
            }
        }
        let mut lines: Vec<(usize, usize)> = lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.is_some())
            .map(|(i, _)| (i, i))
            .collect();
        for (n, parent) in parents.iter().enumerate() {
            let target = match lanes.iter().position(|l| *l == Some(parent.as_str())) {
                Some(t) => t,
                None => {
                    let t = if n == 0 { column } else { free(&mut lanes) };
                    lanes[t] = Some(parent);
                    t
                }
            };
            lines.push((column, target));
        }
        rows.push(Row { column, lines });
    }
    rows
}

pub fn log(dir: &Path) -> Result<Vec<Commit>, String> {
    let root = repo(dir)?;
    let out = git(
        &root,
        &[
            "log",
            "--all",
            "--topo-order",
            "-n",
            "300",
            "--date=format:%d.%m.%Y %H:%M",
            "--pretty=format:%H%x1f%P%x1f%an%x1f%ad%x1f%D%x1f%s%x1e",
        ],
    );
    // Ein neues Repository hat noch keine Commits.
    let out = match out {
        Ok(out) => out,
        Err(_) if git(&root, &["rev-parse", "-q", "--verify", "HEAD"]).is_err() => {
            return Ok(vec![])
        }
        Err(e) => return Err(e),
    };
    let records: Vec<Vec<&str>> = out
        .split('\x1e')
        .map(|r| r.trim_start_matches('\n').split('\x1f').collect::<Vec<_>>())
        .filter(|r| r.len() == 6)
        .collect();
    let links: Vec<(String, Vec<String>)> = records
        .iter()
        .map(|r| {
            (
                r[0].to_string(),
                r[1].split_whitespace().map(str::to_string).collect(),
            )
        })
        .collect();
    Ok(records
        .iter()
        .zip(layout(&links))
        .map(|(r, graph)| Commit {
            hash: r[0].into(),
            author: r[2].into(),
            date: r[3].into(),
            refs: r[4].into(),
            subject: r[5].into(),
            graph,
        })
        .collect())
}

pub fn commit_files(dir: &Path, commit: &str) -> Result<Vec<String>, String> {
    let out = git(
        &repo(dir)?,
        &[
            "show",
            "--pretty=format:",
            "--name-only",
            "-z",
            "--first-parent",
            hash(commit)?,
        ],
    )?;
    Ok(out
        .split('\0')
        .map(|p| p.trim_start_matches('\n'))
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect())
}

pub fn init(dir: &Path) -> Result<(), String> {
    git(dir, &["init"])?;
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        fs::write(ignore, "build/\n").map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Klont in einen neuen Unterordner von `parent` und gibt ihn zurück.
pub fn clone(url: &str, parent: &Path) -> Result<PathBuf, String> {
    let url = name(url.trim())?;
    let folder = url
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit(['/', ':', '\\'])
        .next()
        .filter(|f| !f.is_empty() && *f != "." && *f != "..")
        .ok_or("Aus der Adresse lässt sich kein Ordnername ableiten.")?;
    let target = parent.join(folder);
    if target.exists() {
        return Err(format!("Den Ordner „{folder}“ gibt es dort schon."));
    }
    git(parent, &["clone", "--", url, folder])?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn setup(dir: &Path) {
        git(dir, &["init", "-q", "-b", "main"]).unwrap();
        for (k, v) in [
            ("user.name", "Test"),
            ("user.email", "t@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(dir, &["config", k, v]).unwrap();
        }
    }

    fn write(dir: &Path, file: &str, content: &str) {
        fs::write(dir.join(file), content).unwrap();
    }

    fn kinds(dir: &Path) -> Vec<(String, &'static str)> {
        let mut list: Vec<_> = status(dir)
            .unwrap()
            .changes
            .into_iter()
            .map(|c| (c.path, c.kind))
            .collect();
        list.sort();
        list
    }

    #[test]
    fn commits_only_selected_files_and_rolls_back() {
        let tmp = TempDir::new("git");
        let dir = tmp.path();
        setup(dir);
        write(dir, "a.tex", "eins\n");
        write(dir, "b mit leer.tex", "zwei\n");
        commit(dir, &["a.tex".into()], "Erster Stand", false).unwrap();
        assert_eq!(kinds(dir), [("b mit leer.tex".into(), "unversioniert")]);
        assert_eq!(log(dir).unwrap()[0].subject, "Erster Stand");

        write(dir, "a.tex", "geändert\n");
        let d = diff(dir, "a.tex", None).unwrap();
        assert_eq!(
            (d.before.as_str(), d.after.as_str()),
            ("eins\n", "geändert\n")
        );
        rollback(dir, &["a.tex".into(), "b mit leer.tex".into()]).unwrap();
        assert!(kinds(dir).is_empty());
        assert_eq!(fs::read_to_string(dir.join("a.tex")).unwrap(), "eins\n");
        assert!(diff(dir, "../x", None).is_err());
        assert!(branch(dir, "checkout", "--force").is_err());
    }

    #[test]
    fn branches_merge_conflict_push_clone() {
        let tmp = TempDir::new("gitflow");
        let server = tmp.path().join("server.git");
        fs::create_dir(&server).unwrap();
        git(&server, &["init", "-q", "--bare", "-b", "main"]).unwrap();
        let dir = tmp.path().join("arbeit");
        fs::create_dir(&dir).unwrap();
        setup(&dir);
        git(&dir, &["remote", "add", "origin", server.to_str().unwrap()]).unwrap();
        write(&dir, "a.tex", "Basis\n");
        commit(&dir, &["a.tex".into()], "Basis", false).unwrap();
        push(&dir).unwrap();
        assert_eq!(
            status(&dir).unwrap().upstream.as_deref(),
            Some("origin/main")
        );

        branch(&dir, "create", "thema").unwrap();
        write(&dir, "a.tex", "Thema\n");
        commit(&dir, &["a.tex".into()], "Thema", false).unwrap();
        branch(&dir, "checkout", "main").unwrap();
        write(&dir, "a.tex", "Haupt\n");
        commit(&dir, &["a.tex".into()], "Haupt", false).unwrap();
        assert_eq!(status(&dir).unwrap().ahead, 1);

        assert!(branch(&dir, "merge", "thema").is_err());
        let s = status(&dir).unwrap();
        assert!(s.merging);
        assert_eq!(s.changes[0].kind, "Konflikt");
        resolve(&dir, "a.tex", "theirs").unwrap();
        commit(&dir, &["a.tex".into()], "Merge", false).unwrap();
        assert_eq!(fs::read_to_string(dir.join("a.tex")).unwrap(), "Thema\n");

        let commits = log(&dir).unwrap();
        assert_eq!(commits[0].graph.lines.len(), 2, "Merge hat zwei Eltern");
        assert_eq!(commit_files(&dir, &commits[1].hash).unwrap(), ["a.tex"]);
        push(&dir).unwrap();

        let target = tmp.path().join("klon");
        fs::create_dir(&target).unwrap();
        let cloned = clone(server.to_str().unwrap(), &target).unwrap();
        assert!(cloned.join("a.tex").is_file());
        assert!(
            clone(server.to_str().unwrap(), &target).is_err(),
            "Ordner gibt es schon"
        );
    }

    #[test]
    fn lays_out_a_merge() {
        let c = |h: &str, p: &[&str]| (h.to_string(), p.iter().map(|s| s.to_string()).collect());
        let rows = layout(&[
            c("m", &["a", "b"]),
            c("a", &["base"]),
            c("b", &["base"]),
            c("base", &[]),
        ]);
        let columns: Vec<_> = rows.iter().map(|r| r.column).collect();
        assert_eq!(columns, [0, 0, 1, 0]);
        assert_eq!(rows[0].lines, [(0, 0), (0, 1)]);
        assert_eq!(rows[2].lines, [(0, 0), (1, 0)]);
    }
}
