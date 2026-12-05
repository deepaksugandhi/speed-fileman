//! The To Do list's file and its place in the app: one global [Store], read at start, written after every change (a small file, so the
//! write is on the calling thread: no two writes can race).

use std::path::PathBuf;

use gpui_kit::{App, Global};

use crate::todo::Store;

struct TodoGlobal(Store);
impl Global for TodoGlobal {}

/// todo.json next to settings.toml, in the active profile's folder.
fn path() -> Option<PathBuf> {
    let dir = crate::settings::app_dir()?;
    Some(crate::profiles::dir_for(&dir, &crate::profiles::active_id()).join("todo.json"))
}

/// Reads the file (a missing or broken one gives an empty list). Call once at start-up.
pub fn init(cx: &mut App) {
    let store = path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Store::from_json(&t))
        // no file yet: a fresh install gets a sample list that shows the tree and the columns
        .unwrap_or_else(|| Store::sample(chrono::Local::now().date_naive()));
    cx.set_global(TodoGlobal(store));
}

pub fn read<R>(cx: &App, f: impl FnOnce(&Store) -> R) -> R {
    f(&cx.global::<TodoGlobal>().0)
}

/// Changes the list, writes it (temp file, then rename, so a crash cannot leave half a file) and redraws every window.
pub fn update(cx: &mut App, f: impl FnOnce(&mut Store)) {
    f(&mut cx.global_mut::<TodoGlobal>().0);
    if let Some(p) = path() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, cx.global::<TodoGlobal>().0.to_json()).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
    cx.refresh_windows();
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
