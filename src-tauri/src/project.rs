//! Projektordner: Dateibaum, sicheres Lesen und Schreiben.

use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

const MAX_ENTRIES: usize = 3000;
const MAX_DEPTH: usize = 8;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Serialize, Debug, Clone)]
pub struct Node {
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub children: Vec<Node>,
}

#[derive(Serialize, Debug)]
pub struct FileContent {
    pub content: String,
    pub mtime: u64,
    pub crlf: bool,
    pub bom: bool,
}

/// Hilfsdateien von TeX werden im Baum nicht angezeigt.
fn is_noise(name: &str) -> bool {
    const SUFFIXES: [&str; 14] = [
        ".aux",
        ".bbl",
        ".bcf",
        ".blg",
        ".fdb_latexmk",
        ".fls",
        ".lof",
        ".lot",
        ".out",
        ".toc",
        ".synctex.gz",
        ".run.xml",
        ".xdv",
        ".nav",
    ];
    name.starts_with('.')
        || name == "node_modules"
        || name == "target"
        || SUFFIXES.iter().any(|s| name.ends_with(s))
}

fn is_build_dir(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n == "build")
        && fs::read_dir(path).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                let n = e.file_name();
                let n = n.to_string_lossy();
                n.ends_with(".fdb_latexmk") || n.ends_with(".aux")
            })
        })
}

pub fn tree(root: &Path) -> Vec<Node> {
    let mut count = 0;
    read_level(root, 0, &mut count)
}

fn read_level(dir: &Path, depth: usize, count: &mut usize) -> Vec<Node> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| {
        let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
        (!is_dir, e.file_name().to_string_lossy().to_lowercase())
    });
    let mut nodes = Vec::new();
    for entry in entries {
        if *count >= MAX_ENTRIES {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let dir = entry.file_type().is_ok_and(|t| t.is_dir());
        if is_noise(&name) || (dir && is_build_dir(&path)) {
            continue;
        }
        *count += 1;
        let children = if dir && depth < MAX_DEPTH {
            read_level(&path, depth + 1, count)
        } else {
            Vec::new()
        };
        nodes.push(Node {
            name,
            path: path.to_string_lossy().into_owned(),
            dir,
            children,
        });
    }
    nodes
}

/// Alle Dateien des Projekts mit einer der Endungen.
pub fn files_with_ext(root: &Path, exts: &[&str]) -> Vec<PathBuf> {
    fn walk(nodes: &[Node], exts: &[&str], out: &mut Vec<PathBuf>) {
        for n in nodes {
            if n.dir {
                walk(&n.children, exts, out);
            } else if Path::new(&n.name)
                .extension()
                .is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
            {
                out.push(PathBuf::from(&n.path));
            }
        }
    }
    let mut out = Vec::new();
    walk(&tree(root), exts, &mut out);
    out
}

/// Stellt sicher, dass `path` innerhalb von `root` liegt (auch über Symlinks).
pub fn inside(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let outside = || format!("Die Datei liegt außerhalb des Projekts: {}", path.display());
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(outside());
    }
    let root = dunce::canonicalize(root).map_err(|e| e.to_string())?;
    // Die Datei darf noch nicht existieren; dann zählt der nächste vorhandene Ordner.
    let mut existing = path;
    while !existing.exists() {
        existing = existing.parent().ok_or_else(outside)?;
    }
    let real = dunce::canonicalize(existing).map_err(|e| e.to_string())?;
    if real.starts_with(&root) {
        Ok(path.to_path_buf())
    } else {
        Err(outside())
    }
}

fn mtime(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn read(path: &Path) -> Result<FileContent, String> {
    let meta = fs::metadata(path).map_err(|e| format!("Datei nicht lesbar: {e}"))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err("Die Datei ist zu groß für den Editor (über 8 MB).".into());
    }
    let stamp = mtime(path);
    let bytes = fs::read(path).map_err(|e| format!("Datei nicht lesbar: {e}"))?;
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let body = if bom { &bytes[3..] } else { &bytes[..] };
    if body.contains(&0) {
        return Err("Das ist keine Textdatei.".into());
    }
    let text = std::str::from_utf8(body).map_err(|_| {
        "Die Datei ist nicht in UTF-8 gespeichert. Bitte zuerst nach UTF-8 umwandeln, \
         damit beim Speichern keine Zeichen verloren gehen."
            .to_string()
    })?;
    let crlf = text.contains("\r\n");
    Ok(FileContent {
        content: text.replace("\r\n", "\n"),
        mtime: stamp,
        crlf,
        bom,
    })
}

/// Fehlertext, an dem die Oberfläche einen Konflikt erkennt.
pub const CONFLICT: &str = "CONFLICT";

/// Schreibt atomar. `expected` ist der Änderungszeitpunkt beim letzten Lesen.
pub fn write(
    path: &Path,
    content: &str,
    crlf: bool,
    bom: bool,
    expected: Option<u64>,
) -> Result<u64, String> {
    if let Some(expected) = expected {
        if path.exists() && mtime(path) != expected {
            return Err(CONFLICT.into());
        }
    }
    let fail = |e: std::io::Error| format!("Speichern fehlgeschlagen: {e}");
    // Symlinks folgen, damit der Link erhalten bleibt.
    let target = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".glimmer-tmp");
    let tmp = target.with_file_name(format!(".{}", name.to_string_lossy()));

    let mut file = fs::File::create(&tmp).map_err(fail)?;
    if bom {
        file.write_all(&[0xEF, 0xBB, 0xBF]).map_err(fail)?;
    }
    if crlf {
        file.write_all(content.replace('\n', "\r\n").as_bytes())
            .map_err(fail)?;
    } else {
        file.write_all(content.as_bytes()).map_err(fail)?;
    }
    file.sync_all().map_err(fail)?;
    drop(file);
    if let Ok(meta) = fs::metadata(&target) {
        let _ = fs::set_permissions(&tmp, meta.permissions());
    }
    fs::rename(&tmp, &target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        fail(e)
    })?;
    Ok(mtime(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn keeps_crlf_and_detects_conflicts() {
        let dir = TempDir::new("project");
        let file = dir.path().join("a.tex");
        fs::write(&file, "eins\r\nzwei\r\n").unwrap();
        let read1 = read(&file).unwrap();
        assert_eq!(read1.content, "eins\nzwei\n");
        assert!(read1.crlf);

        write(&file, "drei\n", read1.crlf, false, Some(read1.mtime)).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"drei\r\n");

        assert_eq!(
            write(&file, "vier\n", false, false, Some(1)).unwrap_err(),
            CONFLICT
        );
    }

    #[test]
    fn hides_aux_files_and_rejects_outside_paths() {
        let dir = TempDir::new("tree");
        fs::write(dir.path().join("main.tex"), "").unwrap();
        fs::write(dir.path().join("main.aux"), "").unwrap();
        fs::create_dir(dir.path().join("build")).unwrap();
        fs::write(dir.path().join("build/main.aux"), "").unwrap();
        let names: Vec<_> = tree(dir.path()).into_iter().map(|n| n.name).collect();
        assert_eq!(names, ["main.tex"]);

        assert!(inside(dir.path(), &dir.path().join("neu.tex")).is_ok());
        assert!(inside(dir.path(), &dir.path().join("../x.tex")).is_err());
        assert!(inside(dir.path(), Path::new("/etc/hosts")).is_err());
    }
}
