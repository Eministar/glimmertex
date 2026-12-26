//! GlimmerTeX: die gesamte Logik; die Oberfläche ruft nur diese Befehle auf.

mod git;
mod install;
mod logparse;
#[cfg(target_os = "macos")]
mod menu;
mod outline;
mod project;
mod system;
mod templates;
#[cfg(test)]
mod testutil;
mod tex;
#[cfg(test)]
mod tex_tests;

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{Manager, State, Theme, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_updater::UpdaterExt;

#[derive(Default)]
struct AppState {
    root: Mutex<Option<PathBuf>>,
    compiling: AtomicBool,
    cancel: Arc<AtomicBool>,
    installing: AtomicBool,
    cancel_install: AtomicBool,
    /// Datei aus der Kommandozeile oder vom Doppelklick.
    pending: Mutex<Option<PathBuf>>,
    material: AtomicBool,
}

#[derive(Serialize)]
struct ProjectInfo {
    root: String,
    name: String,
    tree: Vec<project::Node>,
    /// Datei, die sofort geöffnet werden soll.
    open_file: Option<String>,
}

#[derive(Serialize)]
struct SystemInfo {
    platform: &'static str,
    accent: Option<String>,
    material: bool,
}

fn root(state: &AppState) -> Result<PathBuf, String> {
    state
        .root
        .lock()
        .map_err(|e| e.to_string())?
        .clone()
        .ok_or_else(|| "Kein Projekt geöffnet.".into())
}

fn checked(state: &AppState, path: &str) -> Result<PathBuf, String> {
    project::inside(&root(state)?, Path::new(path))
}

/// Dateisystem- und Prozessarbeit nie auf dem UI-Thread.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

fn load(state: &AppState, path: &Path) -> Result<ProjectInfo, String> {
    let path = dunce::canonicalize(path)
        .map_err(|e| format!("„{}“ lässt sich nicht öffnen: {e}", path.display()))?;
    let (dir, file) = if path.is_dir() {
        let main = tex::root_file(&path, None);
        (path, main)
    } else {
        let dir = path.parent().ok_or("Ungültiger Pfad")?.to_path_buf();
        (dir, Some(path))
    };
    *state.root.lock().map_err(|e| e.to_string())? = Some(dir.clone());
    Ok(ProjectInfo {
        name: dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| dir.display().to_string()),
        tree: project::tree(&dir),
        root: dir.to_string_lossy().into_owned(),
        open_file: file.map(|f| f.to_string_lossy().into_owned()),
    })
}

/// Liegt in Rust, damit die Oberfläche keine beliebigen Pfade öffnen kann.
fn last_file(app: &tauri::AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("zuletzt.txt"))
}

fn remember(app: &tauri::AppHandle, path: &Path) {
    let Some(file) = last_file(app) else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, path.to_string_lossy().as_bytes());
}

fn last_opened(app: &tauri::AppHandle) -> Option<PathBuf> {
    let text = std::fs::read_to_string(last_file(app)?).ok()?;
    Some(PathBuf::from(text)).filter(|p| p.exists())
}

#[tauri::command]
async fn open_dialog(app: tauri::AppHandle, folder: bool) -> Result<Option<ProjectInfo>, String> {
    blocking(move || {
        let dialog = app.dialog().file();
        let picked = if folder {
            dialog.blocking_pick_folder()
        } else {
            dialog
                .add_filter("LaTeX", &["tex", "bib", "sty", "cls"])
                .blocking_pick_file()
        };
        match picked {
            Some(p) => {
                let p = p.into_path().map_err(|e| e.to_string())?;
                let info = load(&app.state(), &p)?;
                remember(&app, &p);
                Ok(Some(info))
            }
            None => Ok(None),
        }
    })
    .await
}

#[tauri::command]
async fn open_initial(app: tauri::AppHandle) -> Result<Option<ProjectInfo>, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let pending = state.pending.lock().map_err(|e| e.to_string())?.take();
        match pending {
            Some(path) => {
                let info = load(&state, &path)?;
                remember(&app, &path);
                Ok(Some(info))
            }
            // Sonst das zuletzt geöffnete Projekt, falls es noch da ist.
            None => Ok(last_opened(&app).and_then(|p| load(&state, &p).ok())),
        }
    })
    .await
}

#[tauri::command]
async fn new_from_template(
    app: tauri::AppHandle,
    template: String,
) -> Result<Option<ProjectInfo>, String> {
    blocking(move || {
        let Some(dir) = app
            .dialog()
            .file()
            .set_title("Ordner für das neue Projekt wählen")
            .blocking_pick_folder()
        else {
            return Ok(None);
        };
        let dir = dir.into_path().map_err(|e| e.to_string())?;
        templates::create(&template, &dir)?;
        let info = load(&app.state(), &dir.join("main.tex"))?;
        remember(&app, &dir);
        Ok(Some(info))
    })
    .await
}

#[tauri::command]
async fn list_tree(state: State<'_, AppState>) -> Result<Vec<project::Node>, String> {
    let root = root(&state)?;
    blocking(move || Ok(project::tree(&root))).await
}

#[tauri::command]
async fn read_file(
    state: State<'_, AppState>,
    path: String,
) -> Result<project::FileContent, String> {
    let path = checked(&state, &path)?;
    blocking(move || project::read(&path)).await
}

#[tauri::command]
async fn write_file(
    state: State<'_, AppState>,
    path: String,
    content: String,
    crlf: bool,
    bom: bool,
    expected: Option<u64>,
) -> Result<u64, String> {
    let path = checked(&state, &path)?;
    blocking(move || project::write(&path, &content, crlf, bom, expected)).await
}

#[tauri::command]
async fn create_file(state: State<'_, AppState>, name: String) -> Result<String, String> {
    let root = root(&state)?;
    let path = project::inside(&root, &root.join(name.trim()))?;
    // "kapitel/a.tex" unter Windows mit "\" schreiben, wie im Dateibaum.
    let path: PathBuf = path.components().collect();
    blocking(move || {
        if path.exists() {
            return Err("Die Datei gibt es schon.".into());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, "").map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
}

#[derive(Serialize)]
struct Structure {
    main: Option<String>,
    /// Vorhandenes PDF eines früheren Laufs.
    pdf: Option<String>,
    headings: Vec<outline::Heading>,
    symbols: outline::Symbols,
}

#[tauri::command]
async fn structure(
    state: State<'_, AppState>,
    active: Option<String>,
) -> Result<Structure, String> {
    let root = root(&state)?;
    let active = active.map(|a| checked(&state, &a)).transpose()?;
    blocking(move || {
        let main = tex::root_file(&root, active.as_deref());
        let pdf = main
            .as_deref()
            .and_then(|m| {
                let mut name = m.file_stem()?.to_os_string();
                name.push(".pdf");
                Some(m.parent()?.join(tex::BUILD_DIR).join(name))
            })
            .filter(|p| p.is_file())
            .map(|p| p.to_string_lossy().into_owned());
        Ok(Structure {
            pdf,
            headings: main
                .as_deref()
                .map(|m| outline::outline(m, &root))
                .unwrap_or_default(),
            symbols: outline::symbols(&root),
            main: main.map(|m| m.to_string_lossy().into_owned()),
        })
    })
    .await
}

#[tauri::command]
async fn detect_tex() -> Result<tex::TexInfo, String> {
    blocking(|| Ok(tex::detect())).await
}

/// Installiert TeX (ohne `files`) oder die Pakete zu fehlenden Dateien.
/// Fortschritt kommt als Ereignis "tex-progress".
#[tauri::command]
async fn install_tex(app: tauri::AppHandle, files: Vec<String>) -> Result<(), String> {
    blocking(move || {
        use tauri::Emitter;
        let state = app.state::<AppState>();
        if state.installing.swap(true, Ordering::SeqCst) {
            return Err("Es läuft bereits eine Installation.".into());
        }
        state.cancel_install.store(false, Ordering::SeqCst);
        let progress = |line: &str| {
            let _ = app.emit("tex-progress", line);
        };
        let result = if files.is_empty() {
            install::install(&state.cancel_install, &progress)
        } else {
            install::install_files(&files, &state.cancel_install, &progress)
        };
        state.installing.store(false, Ordering::SeqCst);
        result
    })
    .await
}

#[tauri::command]
fn cancel_install(state: State<'_, AppState>) {
    state.cancel_install.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn compile(
    app: tauri::AppHandle,
    active: Option<String>,
    engine: String,
    shell_escape: bool,
) -> Result<tex::CompileResult, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let root = root(&state)?;
        let active = active.map(|a| checked(&state, &a)).transpose()?;
        let main = tex::root_file(&root, active.as_deref())
            .ok_or("Keine .tex-Datei mit \\documentclass gefunden.")?;
        if state.compiling.swap(true, Ordering::SeqCst) {
            return Err("Es wird bereits kompiliert.".into());
        }
        state.cancel.store(false, Ordering::SeqCst);
        let result = compile_with_packages(&app, &state, &main, &engine, shell_escape);
        state.compiling.store(false, Ordering::SeqCst);
        result
    })
    .await
}

/// Übersetzt und lädt beim eigenen TinyTeX fehlende Pakete nach, bis es passt.
fn compile_with_packages(
    app: &tauri::AppHandle,
    state: &AppState,
    main: &Path,
    engine: &str,
    shell_escape: bool,
) -> Result<tex::CompileResult, String> {
    use tauri::Emitter;
    let progress = |line: &str| {
        let _ = app.emit("compile-progress", line);
    };
    let managed = tex::detect().managed;
    let mut tried = std::collections::BTreeSet::new();
    loop {
        let result = tex::compile(main, engine, shell_escape, &state.cancel)?;
        if result.ok || result.cancelled || !managed {
            return Ok(result);
        }
        // TeX bricht beim ersten fehlenden Paket ab, deshalb Runde für Runde.
        let missing: Vec<String> = tex::missing_files(&result.log)
            .into_iter()
            .filter(|f| tried.insert(f.clone()))
            .collect();
        if missing.is_empty() || tried.len() > 60 {
            return Ok(result);
        }
        if install::install_files(&missing, &state.cancel, &progress).is_err() {
            return Ok(result);
        }
        progress("Kompiliere erneut …");
    }
}

#[tauri::command]
fn cancel_compile(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn read_pdf(
    state: State<'_, AppState>,
    path: String,
) -> Result<tauri::ipc::Response, String> {
    let path = checked(&state, &path)?;
    blocking(move || {
        std::fs::read(path)
            .map(tauri::ipc::Response::new)
            .map_err(|e| format!("PDF nicht lesbar: {e}"))
    })
    .await
}

#[tauri::command]
async fn export_pdf(app: tauri::AppHandle, pdf: String) -> Result<Option<String>, String> {
    blocking(move || {
        let source = checked(&app.state(), &pdf)?;
        let name = source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "dokument.pdf".into());
        let Some(target) = app
            .dialog()
            .file()
            .set_file_name(name)
            .add_filter("PDF", &["pdf"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let target = target.into_path().map_err(|e| e.to_string())?;
        // Kopieren auf sich selbst würde die Datei leeren.
        if dunce::canonicalize(&target).ok() != dunce::canonicalize(&source).ok() {
            std::fs::copy(&source, &target).map_err(|e| format!("Export fehlgeschlagen: {e}"))?;
        }
        Ok(Some(target.to_string_lossy().into_owned()))
    })
    .await
}

#[tauri::command]
async fn synctex_forward(
    state: State<'_, AppState>,
    source: String,
    line: u32,
    column: u32,
    pdf: String,
) -> Result<tex::PdfPosition, String> {
    let source = checked(&state, &source)?;
    let pdf = checked(&state, &pdf)?;
    blocking(move || tex::forward(&source, line, column, &pdf)).await
}

#[tauri::command]
async fn synctex_inverse(
    state: State<'_, AppState>,
    pdf: String,
    page: u32,
    x: f64,
    y: f64,
) -> Result<tex::SourcePosition, String> {
    let pdf = checked(&state, &pdf)?;
    blocking(move || tex::inverse(&pdf, page, x, y)).await
}

/// Git-Befehle arbeiten immer im geöffneten Projekt.
async fn in_project<T: Send + 'static>(
    state: &AppState,
    work: impl FnOnce(&Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let root = root(state)?;
    blocking(move || work(&root)).await
}

#[tauri::command]
async fn git_status(state: State<'_, AppState>) -> Result<git::Status, String> {
    in_project(&state, git::status).await
}

#[tauri::command]
async fn git_diff(
    state: State<'_, AppState>,
    path: String,
    commit: Option<String>,
) -> Result<git::Diff, String> {
    in_project(&state, move |d| git::diff(d, &path, commit.as_deref())).await
}

#[tauri::command]
async fn git_commit(
    state: State<'_, AppState>,
    paths: Vec<String>,
    message: String,
    amend: bool,
) -> Result<(), String> {
    in_project(&state, move |d| git::commit(d, &paths, &message, amend)).await
}

#[tauri::command]
async fn git_rollback(state: State<'_, AppState>, paths: Vec<String>) -> Result<(), String> {
    in_project(&state, move |d| git::rollback(d, &paths)).await
}

#[tauri::command]
async fn git_resolve(state: State<'_, AppState>, path: String, side: String) -> Result<(), String> {
    in_project(&state, move |d| git::resolve(d, &path, &side)).await
}

#[tauri::command]
async fn git_branches(state: State<'_, AppState>) -> Result<git::Branches, String> {
    in_project(&state, git::branches).await
}

#[tauri::command]
async fn git_branch(
    state: State<'_, AppState>,
    action: String,
    name: String,
) -> Result<(), String> {
    in_project(&state, move |d| git::branch(d, &action, &name)).await
}

/// "fetch", "pull", "push" oder "init".
#[tauri::command]
async fn git_sync(state: State<'_, AppState>, action: String) -> Result<(), String> {
    in_project(&state, move |d| match action.as_str() {
        "fetch" => git::fetch(d),
        "pull" => git::pull(d),
        "push" => git::push(d),
        "init" => git::init(d),
        _ => Err("Unbekannte Aktion.".into()),
    })
    .await
}

#[tauri::command]
async fn git_log(state: State<'_, AppState>) -> Result<Vec<git::Commit>, String> {
    in_project(&state, git::log).await
}

#[tauri::command]
async fn git_commit_files(
    state: State<'_, AppState>,
    commit: String,
) -> Result<Vec<String>, String> {
    in_project(&state, move |d| git::commit_files(d, &commit)).await
}

/// Fragt nach dem Zielordner und öffnet das geklonte Projekt.
#[tauri::command]
async fn git_clone(app: tauri::AppHandle, url: String) -> Result<Option<ProjectInfo>, String> {
    blocking(move || {
        let Some(parent) = app
            .dialog()
            .file()
            .set_title("Ordner wählen, in den geklont wird")
            .blocking_pick_folder()
        else {
            return Ok(None);
        };
        let parent = parent.into_path().map_err(|e| e.to_string())?;
        let dir = git::clone(&url, &parent)?;
        let info = load(&app.state(), &dir)?;
        remember(&app, &dir);
        Ok(Some(info))
    })
    .await
}

/// macOS bringt Git mit den Entwicklerwerkzeugen; sonst hilft die Webseite.
#[tauri::command]
fn git_setup() -> Result<String, String> {
    if cfg!(target_os = "macos") {
        tex::command(Path::new("/usr/bin/xcode-select"))
            .arg("--install")
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok("Folge dem Fenster von macOS und suche danach erneut.".into())
    } else {
        Ok("Lade Git von https://git-scm.com/downloads, installiere es und suche erneut.".into())
    }
}

#[derive(Serialize)]
struct UpdateInfo {
    version: String,
    current: String,
}

async fn find_update(
    app: &tauri::AppHandle,
) -> Result<Option<tauri_plugin_updater::Update>, String> {
    let fail = |e| format!("Updates sind gerade nicht erreichbar: {e}");
    app.updater().map_err(fail)?.check().await.map_err(fail)
}

/// Fragt die GitHub-Releases ab. Es werden keine Daten über den Nutzer gesendet.
#[tauri::command]
async fn check_update(app: tauri::AppHandle) -> Result<Option<UpdateInfo>, String> {
    Ok(find_update(&app).await?.map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
    }))
}

/// Lädt, prüft die Signatur, installiert und startet neu.
#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    let update = find_update(&app).await?.ok_or("Kein Update vorhanden.")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Update fehlgeschlagen: {e}"))?;
    app.restart()
}

#[tauri::command]
async fn system_info(state: State<'_, AppState>) -> Result<SystemInfo, String> {
    let material = state.material.load(Ordering::SeqCst);
    blocking(move || {
        Ok(SystemInfo {
            platform: std::env::consts::OS,
            accent: system::accent_color(),
            material,
        })
    })
    .await
}

/// "light", "dark" oder "system" für Titelleiste und Fenstermaterial.
#[tauri::command]
fn set_window_theme(window: WebviewWindow, theme: String) -> Result<(), String> {
    let theme = match theme.as_str() {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    };
    window.set_theme(theme).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    system::apply_material(&window, theme);
    Ok(())
}

pub fn run() {
    let initial = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.exists());

    let builder = tauri::Builder::default()
        // Muss das erste Plugin sein: ein zweiter Start reicht seine Datei an das offene Fenster.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            use tauri::Emitter;
            if let Some(path) = args.get(1).map(|a| Path::new(&cwd).join(a)) {
                if path.exists() {
                    if let Ok(mut pending) = app.state::<AppState>().pending.lock() {
                        *pending = Some(path);
                    }
                    let _ = app.emit("open-pending", ());
                }
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(
            // Nur Größe und Lage merken; Rahmen und Sichtbarkeit bestimmt die Konfiguration.
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState {
            pending: Mutex::new(initial),
            ..AppState::default()
        })
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let applied = system::apply_material(&window, None);
                app.state::<AppState>()
                    .material
                    .store(applied, Ordering::SeqCst);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_dialog,
            open_initial,
            new_from_template,
            list_tree,
            read_file,
            write_file,
            create_file,
            structure,
            detect_tex,
            install_tex,
            cancel_install,
            compile,
            cancel_compile,
            read_pdf,
            export_pdf,
            synctex_forward,
            synctex_inverse,
            system_info,
            set_window_theme,
            check_update,
            install_update,
            git_status,
            git_diff,
            git_commit,
            git_rollback,
            git_resolve,
            git_branches,
            git_branch,
            git_sync,
            git_log,
            git_commit_files,
            git_clone,
            git_setup
        ]);

    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::build).on_menu_event(menu::handle);

    let app = builder
        .build(tauri::generate_context!())
        .expect("GlimmerTeX konnte nicht starten");

    app.run(|_app, _event| {
        // macOS liefert per Doppelklick geöffnete Dateien als Ereignis.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = &_event {
            use tauri::Emitter;
            if let Some(path) = urls.iter().find_map(|u| u.to_file_path().ok()) {
                if let Ok(mut pending) = _app.state::<AppState>().pending.lock() {
                    *pending = Some(path);
                }
                let _ = _app.emit("open-pending", ());
            }
        }
    });
}
