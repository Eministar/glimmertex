//! Mitgelieferte Vorlagen.

use std::fs;
use std::path::Path;

type Files = &'static [(&'static str, &'static str)];

fn files(id: &str) -> Option<Files> {
    Some(match id {
        "artikel" => &[("main.tex", include_str!("../templates/artikel/main.tex"))],
        "seminararbeit" => &[
            (
                "main.tex",
                include_str!("../templates/seminararbeit/main.tex"),
            ),
            (
                "literatur.bib",
                include_str!("../templates/seminararbeit/literatur.bib"),
            ),
        ],
        "jugend-forscht" => &[
            ("main.tex", include_str!("../templates/jufo/main.tex")),
            (
                "literatur.bib",
                include_str!("../templates/jufo/literatur.bib"),
            ),
        ],
        _ => return None,
    })
}

/// Schreibt die Vorlage in `dir`. Vorhandene Dateien werden nie überschrieben.
pub fn create(id: &str, dir: &Path) -> Result<(), String> {
    let files = files(id).ok_or("Unbekannte Vorlage")?;
    if let Some((name, _)) = files.iter().find(|(name, _)| dir.join(name).exists()) {
        return Err(format!(
            "Im Ordner gibt es schon „{name}“. Bitte wähle einen leeren Ordner."
        ));
    }
    for (name, content) in files {
        fs::write(dir.join(name), content).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}
