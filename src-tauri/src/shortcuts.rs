//! Горячие клавиши уровня окна. Перехватываются в GTK до того, как событие
//! дойдёт до WebKit, поэтому работают и тогда, когда фокус внутри страницы.
//!
//! Ctrl+T новая вкладка · Ctrl+Shift+N приватная · Ctrl+W закрыть · Ctrl+L / F6 адресная строка
//! Ctrl+R / F5 обновить · Alt+←/→ назад/вперёд · Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+PgUp/PgDn переключение
//! Ctrl+1…9 вкладка по номеру · Ctrl+D закладка · Ctrl+Shift+B закладки · Ctrl+H история
//! Ctrl+J загрузки · F11 полный экран

use crate::tabs;
use gtk::gdk::ModifierType;
use gtk::glib::Propagation;
use gtk::prelude::*;
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy)]
enum Action {
    NewTab,
    NewPrivate,
    Close,
    FocusUrl,
    Reload,
    Back,
    Forward,
    Next,
    Prev,
    Goto(usize),
    Bookmark,
    Page(&'static str),
    Fullscreen,
}

fn decide(ctrl: bool, alt: bool, shift: bool, name: &str, ch: Option<char>) -> Option<Action> {
    use Action::*;
    if alt && !ctrl {
        return match name {
            "Left" => Some(Back),
            "Right" => Some(Forward),
            _ => None,
        };
    }
    if !ctrl {
        return match name {
            "F5" => Some(Reload),
            "F6" => Some(FocusUrl),
            "F11" => Some(Fullscreen),
            _ => None,
        };
    }
    match name {
        "Tab" | "Page_Down" => return Some(Next),
        "ISO_Left_Tab" | "Page_Up" => return Some(Prev),
        "F5" => return Some(Reload),
        _ => {}
    }
    match ch? {
        't' if !shift => Some(NewTab),
        'n' if shift => Some(NewPrivate),
        'w' => Some(Close),
        'l' => Some(FocusUrl),
        'r' => Some(Reload),
        'd' => Some(Bookmark),
        'h' => Some(Page("history")),
        'j' => Some(Page("downloads")),
        'b' if shift => Some(Page("bookmarks")),
        c @ '1'..='9' => Some(Goto(c.to_digit(10).unwrap() as usize)),
        _ => None,
    }
}

fn run(app: &AppHandle, a: Action) {
    match a {
        Action::NewTab => {
            let _ = tabs::open_tab(app, None, false);
            tabs::focus_omnibox(app);
        }
        Action::NewPrivate => {
            let _ = tabs::open_tab(app, None, true);
            tabs::focus_omnibox(app);
        }
        Action::Close => {
            if let Some(id) = tabs::active_id(app) {
                tabs::close_tab(app, &id);
            }
        }
        Action::FocusUrl => tabs::focus_omnibox(app),
        Action::Reload => tabs::eval_active(app, "location.reload()"),
        Action::Back => tabs::eval_active(app, "history.back()"),
        Action::Forward => tabs::eval_active(app, "history.forward()"),
        Action::Next => tabs::cycle(app, 1),
        Action::Prev => tabs::cycle(app, -1),
        Action::Goto(n) => tabs::goto(app, n),
        Action::Bookmark => {
            let _ = tabs::toggle_bookmark(app);
        }
        Action::Page(name) => tabs::open_internal(app, name),
        Action::Fullscreen => {
            if let Some(w) = app.get_window("main") {
                let f = w.is_fullscreen().unwrap_or(false);
                let _ = w.set_fullscreen(!f);
            }
        }
    }
}

pub fn install(window: &tauri::Window, app: AppHandle) {
    let Ok(gw) = window.gtk_window() else { return };
    gw.connect_key_press_event(move |_, ev| {
        let st = ev.state();
        let ctrl = st.contains(ModifierType::CONTROL_MASK);
        let alt = st.contains(ModifierType::MOD1_MASK);
        let shift = st.contains(ModifierType::SHIFT_MASK);
        let key = ev.keyval();
        let name = key.name().map(|s| s.to_string()).unwrap_or_default();
        let ch = key.to_unicode().map(|c| c.to_ascii_lowercase());
        match decide(ctrl, alt, shift, &name, ch) {
            Some(action) => {
                let app = app.clone();
                // выполняем вне главного потока GTK: создание/закрытие webview ждёт его
                tauri::async_runtime::spawn_blocking(move || run(&app, action));
                Propagation::Stop
            }
            None => Propagation::Proceed,
        }
    });
}
