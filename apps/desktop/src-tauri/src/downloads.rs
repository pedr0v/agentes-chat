//! A download of the site's page that finished (main_window.rs `on_download`): the page says it in a toast, "Saved in
//! Downloads" with the file's name and two buttons, Open (the file in its app) and Show in Finder (its folder, the
//! file selected; Explorer on Windows, the file manager on Linux). The app keeps each file's path under a number and
//! hands the page only that number, the file's name and its folder's name, so the page opens or shows one of its own
//! downloads and never names a path.
//!
//! A page that never said it shows them (`this_mac` `downloads`, a site from before) gets the system's notification,
//! as before, and so does a window out of sight: the toast would go by unseen.
//!
//! The page may press Open by itself (any script there can start a download and read its number), so Open never
//! launches a program, a script or an installer (download_kinds.rs): the toast offers only Show in Finder for those,
//! and the app refuses Open if asked anyway. On macOS the file is marked as downloaded (quarantine, main_window.rs)
//! before the page hears of it, so Gatekeeper asks before anything it opens runs. And a page opens or shows only what
//! was initiated by a page of its own server.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

use serde_json::json;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::main_window::LABEL;

/// How many finished downloads the page may still open or show; the oldest goes first.
const KEPT: usize = 32;

/// A finished download: its number, the server that initiated it, and where it is.
struct File {
    id: u64,
    origin: String,
    path: PathBuf,
}

struct Kept {
    next: u64,
    files: VecDeque<File>,
}

impl Kept {
    const fn new() -> Self {
        Kept { next: 1, files: VecDeque::new() }
    }

    fn keep(&mut self, origin: &str, path: PathBuf) -> u64 {
        let id = self.next;
        self.next += 1;
        self.files.push_back(File { id, origin: origin.to_string(), path });
        while self.files.len() > KEPT {
            self.files.pop_front();
        }
        id
    }

    fn notice(
        &mut self,
        owner: Option<&str>,
        ready: Option<&str>,
        path: &Path,
        opens: bool,
    ) -> Option<serde_json::Value> {
        let owner = owner.filter(|origin| Some(*origin) == ready)?;
        let id = self.keep(owner, path.to_path_buf());
        told(id, path, opens)
    }

    /// One of the downloads of `origin`'s pages, by its number.
    fn path_of(&self, origin: &str, id: u64) -> Option<PathBuf> {
        self.files.iter().find(|f| f.id == id && f.origin == origin).map(|f| f.path.clone())
    }
}

static KEPT_FILES: Mutex<Kept> = Mutex::new(Kept::new());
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

fn kept() -> std::sync::MutexGuard<'static, Kept> {
    KEPT_FILES.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the page is told of a finished download: its number, the file's name and its folder's, and whether Open may
/// launch it (download_kinds.rs).
fn told(id: u64, path: &Path, opens: bool) -> Option<serde_json::Value> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let folder = path.parent().and_then(Path::file_name).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    Some(json!({ "id": id, "name": name, "folder": folder, "open": opens }))
}

/// A download finished at `path`: marked as downloaded first (`mark`, the quarantine), then said. Off the main thread:
/// marking runs a program the app waits on.
pub fn saved(app: AppHandle, path: PathBuf, owner: Option<String>, mark: fn(&Path)) {
    std::thread::spawn(move || marked_first(&path, mark, |p| finished(&app, p, owner.as_deref())));
}

/// The file is marked before the page hears of it, so an Open sent at once finds it marked.
fn marked_first<T>(path: &Path, mark: impl FnOnce(&Path), say: impl FnOnce(&Path) -> T) -> T {
    mark(path);
    say(path)
}

/// A download finished at `path`: the page's toast, or the system's notification (see the module's notes).
fn finished(app: &AppHandle, path: &Path, owner: Option<&str>) {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return;
    };
    if let Some(owner) = owner {
        if let Some(page) = app.get_webview(LABEL) {
            let current = page.url().ok().map(|u| u.origin().ascii_serialization());
            let ready = current.as_deref().filter(|_| SHOWN.load(Ordering::Relaxed));
            let opens = crate::download_kinds::opens(path);
            let notice = kept().notice(Some(owner), ready, path, opens);
            if let Some(notice) = notice {
                // Webview evaluation is asynchronous. Check the document again within the evaluation,
                // before passing any data to it. Queuing the script is not delivery.
                let origin = json!(owner);
                let script = format!(
                    "(() => {{ if (this.location.origin !== {origin} || typeof this.__agentesDownloaded !== 'function') return false; this.__agentesDownloaded({notice}); return true; }})()"
                );
                let (sent, received) = mpsc::sync_channel(1);
                if page
                    .eval_with_callback(script, move |result| {
                        let _ = sent.try_send(result == "true");
                    })
                    .is_ok()
                    && received.recv_timeout(Duration::from_secs(2)) == Ok(true)
                    && page.window().is_focused().unwrap_or(false)
                {
                    return;
                }
            }
        }
    }
    crate::menus::downloaded(app, &name);
}

/// The page's Open (`reveal` false) or Show in Finder (`reveal` true) on one of its server's downloads. Open refuses a
/// program, a script or an installer (see the module's notes). Off the main thread: a file on a drive that went away
/// keeps `is_file` waiting.
pub async fn act(app: AppHandle, origin: &str, id: u64, reveal: bool) -> Result<(), String> {
    let path = kept().path_of(origin, id).ok_or("not a download of this window")?;
    tauri::async_runtime::spawn_blocking(move || {
        if !path.is_file() {
            return Err("gone".to_string());
        }
        if !reveal && !crate::download_kinds::opens(&path) {
            return Err("not_opened".to_string());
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

    const SITE: &str = "https://chat.example.com";

    #[test]
    fn the_page_gets_a_number_and_names_never_the_path() {
        let d = told(7, Path::new("/Users/someone/Downloads/report.pdf"), true).unwrap();
        assert_eq!(d, json!({ "id": 7, "name": "report.pdf", "folder": "Downloads", "open": true }));
        let d = told(8, Path::new("/Users/someone/Downloads/setup.exe"), false).unwrap();
        assert_eq!(d["open"], json!(false));
        assert!(told(1, Path::new("/"), true).is_none());
    }

    #[test]
    fn only_the_last_downloads_are_kept_and_found_by_their_number() {
        let mut kept = Kept::new();
        let first = kept.keep(SITE, PathBuf::from("/tmp/first.txt"));
        assert_eq!(kept.path_of(SITE, first), Some(PathBuf::from("/tmp/first.txt")));
        for i in 0..KEPT {
            kept.keep(SITE, PathBuf::from(format!("/tmp/{i}.txt")));
        }
        assert_eq!(kept.path_of(SITE, first), None);
        assert_eq!(kept.path_of(SITE, u64::MAX), None);
    }

    #[test]
    fn a_page_finds_only_its_own_servers_downloads() {
        let mut kept = Kept::new();
        let id = kept.keep(SITE, PathBuf::from("/tmp/mine.txt"));
        assert_eq!(kept.path_of("https://other.example.com", id), None);
        assert_eq!(kept.path_of(SITE, id), Some(PathBuf::from("/tmp/mine.txt")));
    }

    #[test]
    fn a_switch_while_marking_uses_the_system_notification_not_the_new_page() {
        const OTHER: &str = "https://other.example.com";
        let current = std::cell::Cell::new(SITE);
        let mut kept = Kept::new();
        let path = Path::new("/tmp/report.pdf");

        let notice =
            marked_first(path, |_| current.set(OTHER), |p| kept.notice(Some(SITE), Some(current.get()), p, true));
        assert!(notice.is_none());
        assert!(kept.files.is_empty());

        // The same completed download on the originating server still gives it a usable action.
        let notice = kept.notice(Some(SITE), Some(SITE), path, true).unwrap();
        assert_eq!(kept.path_of(SITE, notice["id"].as_u64().unwrap()).as_deref(), Some(path));
        assert_eq!(kept.path_of(OTHER, notice["id"].as_u64().unwrap()), None);
    }

    #[test]
    fn unknown_initiator_is_never_inferred_from_the_current_page() {
        let mut kept = Kept::new();
        assert!(kept.notice(None, Some(SITE), Path::new("/tmp/report.pdf"), true).is_none());
        assert!(kept.files.is_empty());
    }

    #[test]
    fn the_file_is_marked_before_the_page_hears_of_it() {
        let order = std::cell::RefCell::new(Vec::new());
        marked_first(Path::new("/tmp/x.pdf"), |_| order.borrow_mut().push("mark"), |_| order.borrow_mut().push("say"));
        assert_eq!(*order.borrow(), ["mark", "say"]);
    }
}
