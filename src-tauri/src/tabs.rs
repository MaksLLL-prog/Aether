//! Менеджер вкладок: каждая вкладка — отдельный дочерний webview в общем окне.
//! Верхняя панель (вкладки + адресная строка) — webview "ui" со Svelte-интерфейсом.

use crate::privacy::{self, Verdict};
use crate::store::Store;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::webview::{DownloadEvent, PageLoadEvent, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl};

/// Высота верхней панели интерфейса (вкладки 38 + тулбар 46), px.
pub const CHROME_HEIGHT: f64 = 84.0;

/// Внутренние страницы: (имя, заголовок).
pub const INTERNAL_PAGES: &[(&str, &str)] = &[
    ("history", "История"),
    ("bookmarks", "Закладки"),
    ("downloads", "Загрузки"),
];

#[derive(Clone, Serialize)]
pub struct Tab {
    pub id: String,
    pub title: String,
    pub url: String,
    pub private: bool,
    pub loading: bool,
}

#[derive(Default)]
pub struct Browser {
    pub tabs: Vec<Tab>,
    pub active: Option<String>,
    counter: u64,
    size: Option<(f64, f64)>,
}

pub struct State(pub Mutex<Browser>);

#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub tabs: Vec<Tab>,
    pub active: Option<String>,
    pub bookmarked: bool,
    pub downloading: usize,
}

fn label(id: &str) -> String {
    format!("tab-{id}")
}

fn is_web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

pub fn snapshot(app: &AppHandle) -> Snapshot {
    let (tabs, active) = {
        let st = app.state::<State>();
        let b = st.0.lock().unwrap();
        (b.tabs.clone(), b.active.clone())
    };
    let (mut bookmarked, mut downloading) = (false, 0);
    if let Some(store) = app.try_state::<Store>() {
        if let Some(t) = active.as_ref().and_then(|id| tabs.iter().find(|t| &t.id == id)) {
            bookmarked = is_web(&t.url) && store.is_bookmarked(&t.url);
        }
        downloading = store.active_downloads();
    }
    Snapshot {
        tabs,
        active,
        bookmarked,
        downloading,
    }
}

pub fn emit(app: &AppHandle) {
    let _ = app.emit("browser-state", snapshot(app));
}

fn find_tab(app: &AppHandle, webview_label: &str) -> Option<Tab> {
    let id = webview_label.strip_prefix("tab-")?;
    let st = app.state::<State>();
    let b = st.0.lock().unwrap();
    b.tabs.iter().find(|t| t.id == id).cloned()
}

pub fn active_tab(app: &AppHandle) -> Option<Tab> {
    let st = app.state::<State>();
    let b = st.0.lock().unwrap();
    let id = b.active.as_ref()?;
    b.tabs.iter().find(|t| &t.id == id).cloned()
}

pub fn active_id(app: &AppHandle) -> Option<String> {
    app.state::<State>().0.lock().unwrap().active.clone()
}

fn update<F: FnOnce(&mut Tab)>(app: &AppHandle, webview_label: &str, f: F) {
    let Some(id) = webview_label.strip_prefix("tab-") else {
        return;
    };
    {
        let st = app.state::<State>();
        let mut b = st.0.lock().unwrap();
        if let Some(t) = b.tabs.iter_mut().find(|t| t.id == id) {
            f(t);
        }
    }
    emit(app);
}

fn display_url(url: &Url) -> String {
    if privacy::is_internal(url) {
        let name = url.path().trim_start_matches('/').trim_end_matches(".html");
        if INTERNAL_PAGES.iter().any(|(n, _)| *n == name) {
            return format!("aether://{name}");
        }
        return String::new();
    }
    url.to_string()
}

// ——— раскладка ———

/// Запоминает размер окна (из события Resized) и переразмещает всё.
pub fn set_size(app: &AppHandle, w: f64, h: f64) {
    {
        let st = app.state::<State>();
        st.0.lock().unwrap().size = Some((w, h));
    }
    layout(app);
}

/// Расставляет UI и вкладки по размеру окна; показывает только активную.
pub fn layout(app: &AppHandle) {
    let stored = app.state::<State>().0.lock().unwrap().size;
    let (w, h) = match stored {
        Some(s) => s,
        None => {
            let Some(win) = app.get_window("main") else { return };
            let Ok(size) = win.inner_size() else { return };
            let sf = win.scale_factor().unwrap_or(1.0);
            (size.width as f64 / sf, size.height as f64 / sf)
        }
    };

    if let Some(ui) = app.get_webview("ui") {
        let _ = ui.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = ui.set_size(LogicalSize::new(w, CHROME_HEIGHT));
    }

    let snap_tabs = {
        let st = app.state::<State>();
        let b = st.0.lock().unwrap();
        (b.tabs.clone(), b.active.clone())
    };
    for t in &snap_tabs.0 {
        if let Some(wv) = app.get_webview(&label(&t.id)) {
            let _ = wv.set_position(LogicalPosition::new(0.0, CHROME_HEIGHT));
            let _ = wv.set_size(LogicalSize::new(w, (h - CHROME_HEIGHT).max(1.0)));
            if snap_tabs.1.as_deref() == Some(t.id.as_str()) {
                let _ = wv.show();
            } else {
                let _ = wv.hide();
            }
        }
    }
}

// ——— цели навигации ———

enum Target {
    Blank,
    Internal(&'static str, &'static str),
    External(Url),
}

fn target(input: Option<&str>) -> Target {
    let s = input.map(str::trim).unwrap_or("");
    if s.is_empty() {
        return Target::Blank;
    }
    if let Some(name) = s.strip_prefix("aether://") {
        let name = name.trim_end_matches('/');
        return match INTERNAL_PAGES.iter().find(|(n, _)| *n == name) {
            Some((n, t)) => Target::Internal(n, t),
            None => Target::Blank,
        };
    }
    Target::External(privacy::resolve_input(s))
}

// ——— загрузки ———

fn sanitize_filename(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c == '/' || c == '\\' || c.is_control() { '_' } else { c })
        .collect();
    let s = s.trim().trim_start_matches('.').to_string();
    if s.is_empty() {
        "download".into()
    } else {
        s
    }
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1..1000 {
        let c = dir.join(format!("{stem} ({n}){ext}"));
        if !c.exists() {
            return c;
        }
    }
    p
}

// ——— вкладки ———

pub fn open_tab(app: &AppHandle, input: Option<String>, private: bool) -> Result<String, String> {
    let window = app.get_window("main").ok_or("главное окно не найдено")?;

    let id = {
        let st = app.state::<State>();
        let mut b = st.0.lock().unwrap();
        b.counter += 1;
        b.counter.to_string()
    };
    let lbl = label(&id);

    let (webview_url, shown_url, title, private) = match target(input.as_deref()) {
        Target::Blank => (
            WebviewUrl::App("newtab.html".into()),
            String::new(),
            "Новая вкладка".to_string(),
            private,
        ),
        Target::Internal(name, title) => (
            WebviewUrl::App(format!("{name}.html").into()),
            format!("aether://{name}"),
            title.to_string(),
            false,
        ),
        Target::External(u) => (
            WebviewUrl::External(u.clone()),
            u.to_string(),
            "Загрузка…".to_string(),
            private,
        ),
    };

    let app_nav = app.clone();
    let lbl_nav = lbl.clone();
    let app_load = app.clone();
    let lbl_load = lbl.clone();
    let app_title = app.clone();
    let lbl_title = lbl.clone();
    let app_dl = app.clone();

    let builder = WebviewBuilder::new(&lbl, webview_url)
        .incognito(private)
        .initialization_script(privacy::init_script())
        .on_navigation(move |url| match privacy::check_navigation(url) {
            Verdict::Allow => true,
            Verdict::Block => false,
            Verdict::Redirect(target) => {
                let app = app_nav.clone();
                let lbl = lbl_nav.clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(wv) = app.get_webview(&lbl) {
                        let _ = wv.navigate(target);
                    }
                });
                false
            }
        })
        .on_page_load(move |_wv, payload| {
            let loading = matches!(payload.event(), PageLoadEvent::Started);
            let url = payload.url().clone();
            let shown = display_url(&url);
            update(&app_load, &lbl_load, |t| {
                t.loading = loading;
                t.url = shown;
            });
            // история — только для обычных вкладок и только http(s)
            if !loading && !private && matches!(url.scheme(), "http" | "https") {
                if let (Some(store), Some(tab)) =
                    (app_load.try_state::<Store>(), find_tab(&app_load, &lbl_load))
                {
                    let _ = store.add_visit(url.as_str(), &tab.title);
                }
            }
        })
        .on_document_title_changed(move |_wv, title| {
            update(&app_title, &lbl_title, |t| t.title = title.clone());
            if !private {
                if let (Some(store), Some(tab)) =
                    (app_title.try_state::<Store>(), find_tab(&app_title, &lbl_title))
                {
                    if is_web(&tab.url) {
                        let _ = store.set_title(&tab.url, &title);
                    }
                }
            }
        })
        .on_download(move |_wv, event| {
            match event {
                DownloadEvent::Requested { url, destination } => {
                    let dir = app_dl
                        .path()
                        .download_dir()
                        .unwrap_or_else(|_| std::env::temp_dir());
                    let _ = std::fs::create_dir_all(&dir);
                    let suggested = destination
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            url.path_segments()
                                .and_then(|s| s.last().map(str::to_string))
                                .filter(|s| !s.is_empty())
                        })
                        .unwrap_or_else(|| "download".into());
                    let name = sanitize_filename(&suggested);
                    let path = unique_path(&dir, &name);
                    *destination = path.clone();
                    if !private {
                        if let Some(store) = app_dl.try_state::<Store>() {
                            let fname = path
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or(name);
                            let _ = store.add_download(url.as_str(), &path.to_string_lossy(), &fname);
                        }
                        let _ = app_dl.emit("downloads-changed", ());
                        emit(&app_dl);
                    }
                }
                DownloadEvent::Finished { url, path, success } => {
                    if !private {
                        if let Some(store) = app_dl.try_state::<Store>() {
                            let p = path.as_ref().map(|p| p.to_string_lossy().to_string());
                            let _ = store.finish_download(url.as_str(), p.as_deref(), success);
                        }
                        let _ = app_dl.emit("downloads-changed", ());
                        emit(&app_dl);
                    }
                }
                _ => {}
            }
            true
        });

    window
        .add_child(
            builder,
            LogicalPosition::new(0.0, CHROME_HEIGHT),
            LogicalSize::new(800.0, 600.0),
        )
        .map_err(|e| e.to_string())?;

    {
        let st = app.state::<State>();
        let mut b = st.0.lock().unwrap();
        b.tabs.push(Tab {
            id: id.clone(),
            title,
            url: shown_url,
            private,
            loading: false,
        });
        b.active = Some(id.clone());
    }
    layout(app);
    emit(app);
    if let Some(wv) = app.get_webview(&lbl) {
        let _ = wv.set_focus();
    }
    Ok(id)
}

/// Открывает внутреннюю страницу (или переключается на уже открытую).
pub fn open_internal(app: &AppHandle, name: &str) {
    let Some((n, _)) = INTERNAL_PAGES.iter().find(|(n, _)| *n == name) else {
        return;
    };
    let url = format!("aether://{n}");
    let existing = {
        let st = app.state::<State>();
        let b = st.0.lock().unwrap();
        b.tabs.iter().find(|t| t.url == url).map(|t| t.id.clone())
    };
    match existing {
        Some(id) => switch_tab(app, &id),
        None => {
            let _ = open_tab(app, Some(url), false);
        }
    }
}

pub fn close_tab(app: &AppHandle, id: &str) {
    let next_active = {
        let st = app.state::<State>();
        let mut b = st.0.lock().unwrap();
        let Some(pos) = b.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        b.tabs.remove(pos);
        if b.active.as_deref() == Some(id) {
            let idx = pos.min(b.tabs.len().saturating_sub(1));
            b.active = b.tabs.get(idx).map(|t| t.id.clone());
        }
        b.active.clone()
    };
    if let Some(wv) = app.get_webview(&label(id)) {
        let _ = wv.close();
    }
    if next_active.is_none() {
        let _ = open_tab(app, None, false);
        focus_omnibox(app);
    } else {
        layout(app);
        emit(app);
        focus_active(app);
    }
}

pub fn switch_tab(app: &AppHandle, id: &str) {
    {
        let st = app.state::<State>();
        let mut b = st.0.lock().unwrap();
        if b.tabs.iter().any(|t| t.id == id) {
            b.active = Some(id.to_string());
        }
    }
    layout(app);
    emit(app);
    focus_active(app);
}

pub fn cycle(app: &AppHandle, delta: i32) {
    let next = {
        let st = app.state::<State>();
        let b = st.0.lock().unwrap();
        let n = b.tabs.len() as i32;
        if n < 2 {
            return;
        }
        let cur = b
            .active
            .as_ref()
            .and_then(|id| b.tabs.iter().position(|t| &t.id == id))
            .unwrap_or(0) as i32;
        b.tabs[(cur + delta).rem_euclid(n) as usize].id.clone()
    };
    switch_tab(app, &next);
}

/// Ctrl+1…8 — вкладка по номеру, Ctrl+9 — последняя.
pub fn goto(app: &AppHandle, n: usize) {
    let id = {
        let st = app.state::<State>();
        let b = st.0.lock().unwrap();
        if b.tabs.is_empty() {
            return;
        }
        let idx = if n >= 9 { b.tabs.len() - 1 } else { n - 1 };
        b.tabs.get(idx).map(|t| t.id.clone())
    };
    if let Some(id) = id {
        switch_tab(app, &id);
    }
}

pub fn active_webview(app: &AppHandle) -> Option<tauri::Webview> {
    let id = active_id(app)?;
    app.get_webview(&label(&id))
}

fn focus_active(app: &AppHandle) {
    if let Some(wv) = active_webview(app) {
        let _ = wv.set_focus();
    }
}

/// Переводит фокус в адресную строку интерфейса.
pub fn focus_omnibox(app: &AppHandle) {
    if let Some(ui) = app.get_webview("ui") {
        let _ = ui.set_focus();
    }
    let _ = app.emit("focus-omnibox", ());
}

pub fn navigate(app: &AppHandle, input: &str) {
    match target(Some(input)) {
        Target::Internal(name, _) => open_internal(app, name),
        Target::Blank => {}
        Target::External(url) => {
            if let Some(wv) = active_webview(app) {
                let _ = wv.navigate(url);
                let _ = wv.set_focus();
            }
        }
    }
}

pub fn eval_active(app: &AppHandle, js: &str) {
    if let Some(wv) = active_webview(app) {
        let _ = wv.eval(js);
    }
}

pub fn toggle_bookmark(app: &AppHandle) -> Result<bool, String> {
    let tab = active_tab(app).ok_or("нет открытой вкладки")?;
    if !is_web(&tab.url) {
        return Err("эту страницу нельзя добавить в закладки".into());
    }
    let store = app.try_state::<Store>().ok_or("хранилище недоступно")?;
    let added = store
        .toggle_bookmark(&tab.url, &tab.title)
        .map_err(|e| e.to_string())?;
    emit(app);
    Ok(added)
}
