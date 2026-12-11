//! Локальное хранилище: закладки, история, загрузки (SQLite).
//! Файл и каталог доступны только владельцу (0600 / 0700), удалённые записи затираются (secure_delete).

use rusqlite::{params, Connection, Result as R};
use serde::Serialize;
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Store(Mutex<Connection>);

#[derive(Serialize)]
pub struct Bookmark {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub created: i64,
}

#[derive(Serialize)]
pub struct HistoryItem {
    pub url: String,
    pub title: String,
    pub visits: i64,
    pub last_visit: i64,
}

#[derive(Serialize)]
pub struct DownloadItem {
    pub id: i64,
    pub url: String,
    pub path: String,
    pub filename: String,
    pub state: String,
    pub size: i64,
    pub started: i64,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn like(q: &str) -> String {
    let e = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{e}%")
}

#[cfg(unix)]
fn chmod(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}
#[cfg(not(unix))]
fn chmod(_: &Path, _: u32) {}

impl Store {
    pub fn open(dir: &Path) -> R<Self> {
        let _ = std::fs::create_dir_all(dir);
        chmod(dir, 0o700);
        let db = dir.join("aether.db");
        let c = Connection::open(&db)?;
        chmod(&db, 0o600);
        c.execute_batch(
            r"PRAGMA journal_mode = WAL;
              PRAGMA secure_delete = ON;
              CREATE TABLE IF NOT EXISTS bookmarks (
                id INTEGER PRIMARY KEY,
                url TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                created INTEGER NOT NULL
              );
              CREATE TABLE IF NOT EXISTS history (
                url TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                visits INTEGER NOT NULL,
                last_visit INTEGER NOT NULL
              );
              CREATE INDEX IF NOT EXISTS history_last ON history(last_visit DESC);
              CREATE TABLE IF NOT EXISTS downloads (
                id INTEGER PRIMARY KEY,
                url TEXT NOT NULL,
                path TEXT NOT NULL,
                filename TEXT NOT NULL,
                state TEXT NOT NULL,
                size INTEGER NOT NULL DEFAULT 0,
                started INTEGER NOT NULL
              );
              UPDATE downloads SET state = 'failed' WHERE state = 'progress';",
        )?;
        Ok(Store(Mutex::new(c)))
    }

    fn c(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ——— история ———
    pub fn add_visit(&self, url: &str, title: &str) -> R<()> {
        self.c().execute(
            "INSERT INTO history(url, title, visits, last_visit) VALUES (?1, ?2, 1, ?3)
             ON CONFLICT(url) DO UPDATE SET visits = visits + 1, last_visit = ?3,
               title = CASE WHEN ?2 <> '' THEN ?2 ELSE title END",
            params![url, title, now()],
        )?;
        Ok(())
    }

    pub fn set_title(&self, url: &str, title: &str) -> R<()> {
        self.c()
            .execute("UPDATE history SET title = ?2 WHERE url = ?1", params![url, title])?;
        Ok(())
    }

    pub fn list_history(&self, q: &str, limit: i64) -> R<Vec<HistoryItem>> {
        let c = self.c();
        let mut st = c.prepare(
            r"SELECT url, title, visits, last_visit FROM history
              WHERE url LIKE ?1 ESCAPE '\' OR title LIKE ?1 ESCAPE '\'
              ORDER BY last_visit DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![like(q), limit], |r| {
            Ok(HistoryItem {
                url: r.get(0)?,
                title: r.get(1)?,
                visits: r.get(2)?,
                last_visit: r.get(3)?,
            })
        })?;
        rows.collect()
    }

    pub fn delete_history(&self, url: &str) -> R<()> {
        self.c().execute("DELETE FROM history WHERE url = ?1", params![url])?;
        Ok(())
    }

    pub fn clear_history(&self) -> R<()> {
        let c = self.c();
        c.execute("DELETE FROM history", [])?;
        let _ = c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        Ok(())
    }

    // ——— закладки ———
    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.c()
            .query_row("SELECT 1 FROM bookmarks WHERE url = ?1", params![url], |_| Ok(()))
            .is_ok()
    }

    /// true — закладка добавлена, false — удалена.
    pub fn toggle_bookmark(&self, url: &str, title: &str) -> R<bool> {
        let c = self.c();
        let n = c.execute("DELETE FROM bookmarks WHERE url = ?1", params![url])?;
        if n > 0 {
            return Ok(false);
        }
        c.execute(
            "INSERT INTO bookmarks(url, title, created) VALUES (?1, ?2, ?3)",
            params![url, title, now()],
        )?;
        Ok(true)
    }

    pub fn list_bookmarks(&self, q: &str) -> R<Vec<Bookmark>> {
        let c = self.c();
        let mut st = c.prepare(
            r"SELECT id, url, title, created FROM bookmarks
              WHERE url LIKE ?1 ESCAPE '\' OR title LIKE ?1 ESCAPE '\'
              ORDER BY created DESC",
        )?;
        let rows = st.query_map(params![like(q)], |r| {
            Ok(Bookmark {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                created: r.get(3)?,
            })
        })?;
        rows.collect()
    }

    pub fn delete_bookmark(&self, id: i64) -> R<()> {
        self.c().execute("DELETE FROM bookmarks WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ——— загрузки ———
    pub fn add_download(&self, url: &str, path: &str, filename: &str) -> R<()> {
        self.c().execute(
            "INSERT INTO downloads(url, path, filename, state, started) VALUES (?1, ?2, ?3, 'progress', ?4)",
            params![url, path, filename, now()],
        )?;
        Ok(())
    }

    pub fn finish_download(&self, url: &str, path: Option<&str>, ok: bool) -> R<()> {
        let c = self.c();
        let id: Option<(i64, String)> = c
            .query_row(
                "SELECT id, path FROM downloads WHERE state = 'progress' AND url = ?1
                 AND (?2 IS NULL OR path = ?2) ORDER BY id DESC LIMIT 1",
                params![url, path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((id, p)) = id {
            let size = std::fs::metadata(&p).map(|m| m.len() as i64).unwrap_or(0);
            c.execute(
                "UPDATE downloads SET state = ?2, size = ?3 WHERE id = ?1",
                params![id, if ok { "done" } else { "failed" }, size],
            )?;
        }
        Ok(())
    }

    pub fn active_downloads(&self) -> usize {
        self.c()
            .query_row("SELECT COUNT(*) FROM downloads WHERE state = 'progress'", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap_or(0) as usize
    }

    pub fn list_downloads(&self) -> R<Vec<DownloadItem>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT id, url, path, filename, state, size, started FROM downloads ORDER BY id DESC LIMIT 500",
        )?;
        let rows = st.query_map([], |r| {
            Ok(DownloadItem {
                id: r.get(0)?,
                url: r.get(1)?,
                path: r.get(2)?,
                filename: r.get(3)?,
                state: r.get(4)?,
                size: r.get(5)?,
                started: r.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn download_path(&self, id: i64) -> Option<String> {
        self.c()
            .query_row("SELECT path FROM downloads WHERE id = ?1", params![id], |r| r.get(0))
            .ok()
    }

    pub fn delete_download(&self, id: i64) -> R<()> {
        self.c().execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Убирает из списка завершённые и неудавшиеся записи (сами файлы не трогает).
    pub fn clear_downloads(&self) -> R<()> {
        self.c().execute("DELETE FROM downloads WHERE state <> 'progress'", [])?;
        Ok(())
    }
}
