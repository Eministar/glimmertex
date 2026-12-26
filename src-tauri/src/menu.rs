//! Native Menüleiste unter macOS. Eigene Einträge werden an die Oberfläche gemeldet.

use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Wry};

pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item =
        |id: &str, text: &str, accel: &str| MenuItem::with_id(app, id, text, true, Some(accel));
    let name = Submenu::with_items(
        app,
        "GlimmerTeX",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            // Eigener Eintrag, damit vor dem Beenden gespeichert wird.
            &item("quit", "GlimmerTeX beenden", "CmdOrCtrl+Q")?,
        ],
    )?;
    let file = Submenu::with_items(
        app,
        "Ablage",
        true,
        &[
            &item("open-file", "Datei öffnen …", "CmdOrCtrl+O")?,
            &item("open-folder", "Ordner öffnen …", "CmdOrCtrl+Shift+O")?,
            &PredefinedMenuItem::separator(app)?,
            &item("save", "Speichern", "CmdOrCtrl+S")?,
            &item("export", "PDF exportieren …", "CmdOrCtrl+E")?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Bearbeiten",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let tex = Submenu::with_items(
        app,
        "LaTeX",
        true,
        &[
            &item("compile", "Kompilieren", "CmdOrCtrl+Enter")?,
            &item("sync", "Im PDF zeigen", "CmdOrCtrl+Alt+J")?,
        ],
    )?;
    let git = Submenu::with_items(
        app,
        "Git",
        true,
        &[
            &item("commit", "Commit …", "CmdOrCtrl+K")?,
            &item("push", "Push", "CmdOrCtrl+Shift+K")?,
            &item("pull", "Projekt aktualisieren", "CmdOrCtrl+T")?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Fenster",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;
    Menu::with_items(app, &[&name, &file, &edit, &tex, &git, &window])
}

pub fn handle(app: &AppHandle, event: MenuEvent) {
    let _ = app.emit("menu", event.id().0.as_str());
}
