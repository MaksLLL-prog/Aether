mod privacy;
mod shortcuts;
mod store;
mod tabs;

use std::process::{Command, Stdio};
use std::sync::Mutex;
use store::Store;
use tauri::webview::WebviewBuilder;
use tauri::window::WindowBuilder;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, State, WebviewUrl, WindowEvent};

fn err<E: ToString>(e: E) -> String {
    e.to_string()
}

fn xdg_open(path: &std::path::Path) {
    if let Ok(mut child) = Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

// ——— интерфейс браузера ———

#[tauri::command]
fn get_state(app: AppHandle) -> tabs::Snapshot {
    tabs::snapshot(&app)
}

#[tauri::command]
fn new_tab(app: AppHandle, url: Option<String>, private: Option<bool>) -> Result<String, String> {
    let blank = url.as_deref().map(str::trim).unwrap_or("").is_empty();
    let id = tabs::open_tab(&app, url, private.unwrap_or(false))?;
    if blank {
        tabs::focus_omnibox(&app);
    }
    Ok(id)
}

#[tauri::command]
fn close_tab(app: AppHandle, id: String) {
    tabs::close_tab(&app, &id);
}

#[tauri::command]
fn switch_tab(app: AppHandle, id: String) {
    tabs::switch_tab(&app, &id);
}

#[tauri::command]
fn navigate(app: AppHandle, input: String) {
    tabs::navigate(&app, &input);
}

#[tauri::command]
fn go_back(app: AppHandle) {
    tabs::eval_active(&app, "history.back()");
}

#[tauri::command]
fn go_forward(app: AppHandle) {
    tabs::eval_active(&app, "history.forward()");
}

#[tauri::command]
fn reload(app: AppHandle) {
    tabs::eval_active(&app, "location.reload()");
}

#[tauri::command]
fn toggle_bookmark(app: AppHandle) -> Result<bool, String> {
    tabs::toggle_bookmark(&app)
}

#[tauri::command]
fn open_page(app: AppHandle, name: String) {
    tabs::open_internal(&app, &name);
}

// ——— внутренние страницы: закладки, история, загрузки ———

#[tauri::command]
fn list_bookmarks(store: State<Store>, q: Option<String>) -> Result<Vec<store::Bookmark>, String> {
    store.list_bookmarks(q.as_deref().unwrap_or("")).map_err(err)
}

#[tauri::command]
fn delete_bookmark(app: AppHandle, store: State<Store>, id: i64) -> Result<(), String> {
    store.delete_bookmark(id).map_err(err)?;
    tabs::emit(&app);
    Ok(())
}

#[tauri::command]
fn list_history(store: State<Store>, q: Option<String>) -> Result<Vec<store::HistoryItem>, String> {
    store.list_history(q.as_deref().unwrap_or(""), 1000).map_err(err)
}

#[tauri::command]
fn delete_history(store: State<Store>, url: String) -> Result<(), String> {
    store.delete_history(&url).map_err(err)
}

#[tauri::command]
fn clear_history(store: State<Store>) -> Result<(), String> {
    store.clear_history().map_err(err)
}

#[tauri::command]
fn list_downloads(store: State<Store>) -> Result<Vec<store::DownloadItem>, String> {
    store.list_downloads().map_err(err)
}

#[tauri::command]
fn open_download(store: State<Store>, id: i64) -> Result<(), String> {
    let path = store.download_path(id).ok_or("запись не найдена")?;
    let p = std::path::PathBuf::from(path);
    if !p.exists() {
        return Err("файл не найден — возможно, он перемещён или удалён".into());
    }
    xdg_open(&p);
    Ok(())
}

#[tauri::command]
fn reveal_download(store: State<Store>, id: i64) -> Result<(), String> {
    let path = store.download_path(id).ok_or("запись не найдена")?;
    let p = std::path::PathBuf::from(path);
    let dir = p.parent().ok_or("нет каталога")?;
    xdg_open(dir);
    Ok(())
}

#[tauri::command]
fn delete_download(app: AppHandle, store: State<Store>, id: i64) -> Result<(), String> {
    store.delete_download(id).map_err(err)?;
    tabs::emit(&app);
    Ok(())
}

#[tauri::command]
fn clear_downloads(app: AppHandle, store: State<Store>) -> Result<(), String> {
    store.clear_downloads().map_err(err)?;
    tabs::emit(&app);
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .manage(tabs::State(Mutex::new(tabs::Browser::default())))
        .invoke_handler(tauri::generate_handler![
            get_state,
            new_tab,
            close_tab,
            switch_tab,
            navigate,
            go_back,
            go_forward,
            reload,
            toggle_bookmark,
            open_page,
            list_bookmarks,
            delete_bookmark,
            list_history,
            delete_history,
            clear_history,
            list_downloads,
            open_download,
            reveal_download,
            delete_download,
            clear_downloads
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // локальное хранилище (~/.local/share/app.aether.browser/aether.db)
            let data_dir = app.path().app_data_dir()?;
            app.manage(Store::open(&data_dir)?);

            let window = WindowBuilder::new(app, "main")
                .title("Aether")
                .inner_size(1280.0, 820.0)
                .min_inner_size(640.0, 420.0)
                .build()?;

            // Интерфейс браузера: вкладки + адресная строка (Svelte).
            window.add_child(
                WebviewBuilder::new("ui", WebviewUrl::App("index.html".into())),
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(1280.0, tabs::CHROME_HEIGHT),
            )?;

            // Размер берём из самого события — inner_size() в этот момент может быть устаревшим.
            let h = handle.clone();
            window.on_window_event(move |event| match event {
                WindowEvent::Resized(size) => {
                    let sf = h
                        .get_window("main")
                        .and_then(|w| w.scale_factor().ok())
                        .unwrap_or(1.0);
                    tabs::set_size(&h, size.width as f64 / sf, size.height as f64 / sf);
                }
                WindowEvent::ScaleFactorChanged {
                    scale_factor,
                    new_inner_size,
                    ..
                } => {
                    tabs::set_size(
                        &h,
                        new_inner_size.width as f64 / scale_factor,
                        new_inner_size.height as f64 / scale_factor,
                    );
                }
                _ => {}
            });

            shortcuts::install(&window, handle.clone());

            tabs::open_tab(&handle, None, false).map_err(|e| e.to_string())?;
            tabs::focus_omnibox(&handle);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("ошибка запуска Aether");
}
