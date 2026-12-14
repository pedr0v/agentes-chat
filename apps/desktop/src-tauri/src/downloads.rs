//! A download of the site's page that finished (main_window.rs `on_download`): the page says it in a toast, "Saved in
//! Downloads" with the file's name and two buttons, Open (the file in its app) and Show in Finder (its folder, the
//! file selected; Explorer on Windows, the file manager on Linux). The app keeps each file's path under a number and
//! hands the page only that number, the file's name and its folder's name, so the page opens or shows one of its own
//! downloads and never names a path.
//!
//! A page that never said it shows them (`this_mac` `downloads`, a site from before) gets the system's notification,
//! as before, and so does a window out of sight: the toast would go by unseen.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde_json::json;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::main_window::LABEL;

/// How many finished downloads the page may still open or show; the oldest goes first.
const KEPT: usize = 32;

struct Kept {
    next: u64,
    files: VecDeque<(u64, PathBuf)>,
}

static KEPT_FILES: Mutex<Kept> = Mutex::new(Kept { next: 1, files: VecDeque::new() });
/// The page now loaded said it shows downloads; a new page says it again.
static SHOWN: AtomicBool = AtomicBool::new(false);

/// A page starts loading: it hasn't said it shows them yet.
pub fn page_loaded() {
    SHOWN.store(false, Ordering::Relaxed);
}

/// The page shows the app's downloads in a toast (`this_mac` `downloads`).
pub fn site_shows() {
    SHOWN.store(true, Ordering::Relaxed);
}

fn keep(path: PathBuf) -> u64 {
    let mut kept = KEPT_FILES.lock().unwrap_or_else(|e| e.into_inner());
    let id = kept.next;
    kept.next += 1;
    kept.files.push_back((id, path));
    while kept.files.len() > KEPT {
        kept.files.pop_front();
    }
    id
}

fn path_of(id: u64) -> Option<PathBuf> {
    let kept = KEPT_FILES.lock().unwrap_or_else(|e| e.into_inner());
    kept.files.iter().find(|(n, _)| *n == id).map(|(_, p)| p.clone())
}

/// What the page is told of a finished download: its number, the file's name and its folder's.
fn told(id: u64, path: &Path) -> Option<serde_json::Value> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let folder = path.parent().and_then(Path::file_name).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    Some(json!({ "id": id, "name": name, "folder": folder }))
}

/// A download finished at `path`: the page's toast, or the system's notification (see the module's notes).
pub fn finished(app: &AppHandle, path: &Path) {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return;
    };
    let page = app.get_webview(LABEL);
    let in_front = page.as_ref().and_then(|p| p.window().is_focused().ok()).unwrap_or(false);
    if SHOWN.load(Ordering::Relaxed) {
        let id = keep(path.to_path_buf());
        let shown = told(id, path)
            .map(|d| format!("window.__agentesDownloaded?.({d})"))
            .is_some_and(|script| page.as_ref().is_some_and(|p| p.eval(script).is_ok()));
        if shown && in_front {
            return;
        }
    }
    crate::menus::downloaded(app, &name);
}

/// The page's Open (`reveal` false) or Show in Finder (`reveal` true) on one of its downloads. Off the main thread: a
/// file on a drive that went away keeps `is_file` waiting.
pub async fn act(app: AppHandle, id: u64, reveal: bool) -> Result<(), String> {
    let path = path_of(id).ok_or("not a download of this window")?;
    tauri::async_runtime::spawn_blocking(move || {
        if !path.is_file() {
            return Err("gone".to_string());
        }
        let opener = app.opener();
        let done = if reveal {
            opener.reveal_item_in_dir(&path)
        } else {
            opener.open_path(path.to_string_lossy(), None::<&str>)
        };
        done.map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_gets_a_number_and_names_never_the_path() {
        let d = told(7, Path::new("/Users/someone/Downloads/report.pdf")).unwrap();
        assert_eq!(d, json!({ "id": 7, "name": "report.pdf", "folder": "Downloads" }));
        assert!(told(1, Path::new("/")).is_none());
    }

    #[test]
    fn only_the_last_downloads_are_kept_and_found_by_their_number() {
        let first = keep(PathBuf::from("/tmp/first.txt"));
        assert_eq!(path_of(first), Some(PathBuf::from("/tmp/first.txt")));
        for i in 0..KEPT {
            keep(PathBuf::from(format!("/tmp/{i}.txt")));
        }
        assert_eq!(path_of(first), None);
        assert_eq!(path_of(u64::MAX), None);
    }
}
