// Команды приложения объявлены в манифесте — тогда Tauri проверяет права (ACL)
// для каждого вызова, и страницы из интернета не могут вызвать ни одну из них.
const COMMANDS: &[&str] = &[
    // интерфейс браузера (webview "ui")
    "get_state",
    "new_tab",
    "close_tab",
    "switch_tab",
    "navigate",
    "go_back",
    "go_forward",
    "reload",
    "toggle_bookmark",
    "open_page",
    // внутренние страницы aether://history|bookmarks|downloads
    "list_bookmarks",
    "delete_bookmark",
    "list_history",
    "delete_history",
    "clear_history",
    "list_downloads",
    "open_download",
    "reveal_download",
    "delete_download",
    "clear_downloads",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("ошибка tauri-build");
}
