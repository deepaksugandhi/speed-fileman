//! Favourites: the links on the Favourites page (`Location::Favourites`), the files and folders the user stored for quick navigation.
//! They live in `Settings::favourites`, so every tab and pane shows the same list. The functions here are the list's rules (no duplicates,
//! moves, names); the page and the menus call them and then `settings::update` writes the list and refreshes the windows.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// One stored link: a file or a folder, and the name the user gave it (none: the file name stands in).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Favourite {
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The form two paths are compared in: no trailing separator, and case ignored (Windows' file system ignores case too).
fn key(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase()
}

/// Whether `path` is already in the list.
pub fn contains(list: &[Favourite], path: &Path) -> bool {
    list.iter().any(|f| key(&f.path) == key(path))
}

/// Adds `path` at the end of the list. `false` when it was there already (nothing changes then).
pub fn add(list: &mut Vec<Favourite>, path: PathBuf) -> bool {
    if path.as_os_str().is_empty() || contains(list, &path) {
        return false;
    }
    list.push(Favourite { path, name: None });
    true
}

/// Takes `path` off the list. `false` when it was not there.
pub fn remove(list: &mut Vec<Favourite>, path: &Path) -> bool {
    let before = list.len();
    list.retain(|f| key(&f.path) != key(path));
    list.len() != before
}

/// Swaps the item at `index` with the one above it. `false` at the top or out of range.
pub fn move_up(list: &mut [Favourite], index: usize) -> bool {
    if index == 0 || index >= list.len() {
        return false;
    }
    list.swap(index, index - 1);
    true
}

/// Swaps the item at `index` with the one below it. `false` at the bottom or out of range.
pub fn move_down(list: &mut [Favourite], index: usize) -> bool {
    if index + 1 >= list.len() {
        return false;
    }
    list.swap(index, index + 1);
    true
}

/// What the page shows for an item: its own name when it has one, else the last part of its path (a drive root shows the path).
pub fn display_name(f: &Favourite) -> String {
    if let Some(n) = f.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        return n.to_string();
    }
    f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| f.path.to_string_lossy().into_owned())
}

/// Sets the name of the item at 'path'. A blank name (or none) takes the file's own name back. false when it is not in the list.
pub fn rename(list: &mut [Favourite], path: &Path, name: Option<&str>) -> bool {
    let name = name.map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
    match list.iter_mut().find(|f| key(&f.path) == key(path)) {
        Some(f) => {
            f.name = name;
            true
        }
        None => false,
    }
}

/// What the page knows about one stored item's file. A file that is missing (or cannot be read) is exists: false.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Presence {
    pub exists: bool,
    pub is_dir: bool,
}

/// Reads the presence of 'path' from the file system. This can block for a long time on a dead network path: call it off the UI thread.
pub fn presence_of(path: &Path) -> Presence {
    match std::fs::metadata(path) {
        Ok(m) => Presence { exists: true, is_dir: m.is_dir() },
        Err(_) => Presence { exists: false, is_dir: false },
    }
}

/// How long the page's presence results stay fresh while the page is shown.
pub const RECHECK_EVERY: Duration = Duration::from_secs(10);

/// The Favourites page's cache of its items' presence: the last check's results by stored path, when it finished, and whether a check
/// is running now. The page only reads it while drawing (an item without a result is unknown, and drawn as present).
#[derive(Debug, Default)]
pub struct PresenceCache {
    results: HashMap<PathBuf, Presence>,
    checked: Option<Instant>,
    in_flight: bool,
}

impl PresenceCache {
    /// The last known presence of 'path', None while it is unknown.
    pub fn get(&self, path: &Path) -> Option<Presence> {
        self.results.get(path).copied()
    }

    /// Whether a check should start now: none is running, and either there was none yet or the last one is older than RECHECK_EVERY,
    /// or an item of 'list' has no result yet (it was just added).
    pub fn wants_check(&self, list: &[Favourite], now: Instant) -> bool {
        if self.in_flight {
            return false;
        }
        let stale = self.checked.is_none_or(|t| now.saturating_duration_since(t) >= RECHECK_EVERY);
        stale || list.iter().any(|f| !self.results.contains_key(&f.path))
    }

    /// A check has started (wants_check said so).
    pub fn begin(&mut self) {
        self.in_flight = true;
    }

    /// The check finished with 'results' (one per path it was given).
    pub fn finish(&mut self, results: HashMap<PathBuf, Presence>, now: Instant) {
        self.results = results;
        self.checked = Some(now);
        self.in_flight = false;
    }
}

/// The folder an item is in, as the page shows it dimmed under the name (empty for a drive root or a bare name).
pub fn parent_text(f: &Favourite) -> String {
    f.path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    fn fav(p: &str) -> Favourite {
        Favourite { path: PathBuf::from(p), name: None }
    }

    #[test]
    fn rename_sets_trims_and_blank_resets_to_the_file_name() {
        let mut l = vec![fav(r"C:\Work\Plan.docx")];
        assert!(rename(&mut l, Path::new(r"c:\work\plan.docx"), Some("  Budget  ")));
        assert_eq!(display_name(&l[0]), "Budget");
        assert!(rename(&mut l, Path::new(r"C:\Work\Plan.docx"), Some("   ")));
        assert_eq!(l[0].name, None, "a blank name is the file's own name again");
        assert_eq!(display_name(&l[0]), "Plan.docx");
        assert!(!rename(&mut l, Path::new(r"C:\Other"), Some("x")), "not in the list");
    }

    #[test]
    fn a_new_item_or_a_stale_check_asks_for_a_check_and_a_running_one_does_not() {
        let t0 = Instant::now();
        let list = vec![fav(r"C:\a")];
        let mut c = PresenceCache::default();
        assert!(c.wants_check(&list, t0), "never checked");
        c.begin();
        assert!(!c.wants_check(&list, t0), "one is running");
        c.finish(HashMap::from([(PathBuf::from(r"C:\a"), Presence { exists: true, is_dir: true })]), t0);
        assert!(!c.wants_check(&list, t0), "fresh");
        assert!(c.wants_check(&list, t0 + RECHECK_EVERY), "every RECHECK_EVERY while shown");
        let grown = vec![fav(r"C:\a"), fav(r"C:\b")];
        assert!(c.wants_check(&grown, t0), "an item without a result yet");
        assert_eq!(c.get(Path::new(r"C:\a")), Some(Presence { exists: true, is_dir: true }));
        assert_eq!(c.get(Path::new(r"C:\b")), None, "unknown until checked");
    }

    #[test]
    fn presence_of_a_missing_path_is_missing() {
        let dir = std::env::temp_dir();
        assert!(presence_of(&dir).is_dir && presence_of(&dir).exists);
        assert_eq!(presence_of(&dir.join("rf-no-such-file-7f3a9c")), Presence { exists: false, is_dir: false });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fav(p: &str) -> Favourite {
        Favourite { path: PathBuf::from(p), name: None }
    }

    #[test]
    fn add_skips_duplicates_ignoring_case_and_a_trailing_separator() {
        let mut l = Vec::new();
        assert!(add(&mut l, PathBuf::from(r"C:\Work\Plan.docx")));
        assert!(!add(&mut l, PathBuf::from(r"c:\work\plan.DOCX")), "the same file, other case");
        assert!(add(&mut l, PathBuf::from(r"C:\Work")));
        assert!(!add(&mut l, PathBuf::from(r"C:\Work\")), "a trailing separator is the same folder");
        assert!(!add(&mut l, PathBuf::new()), "an empty path is not stored");
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].path, PathBuf::from(r"C:\Work"), "new items go to the end");
    }

    #[test]
    fn remove_takes_out_only_the_named_item() {
        let mut l = vec![fav(r"C:\a"), fav(r"C:\b")];
        assert!(remove(&mut l, Path::new(r"C:\A")));
        assert!(!remove(&mut l, Path::new(r"C:\a")), "already gone");
        assert_eq!(l, vec![fav(r"C:\b")]);
    }

    #[test]
    fn moves_stop_at_the_ends() {
        let mut l = vec![fav("1"), fav("2"), fav("3")];
        assert!(!move_up(&mut l, 0));
        assert!(!move_down(&mut l, 2));
        assert!(!move_up(&mut l, 9));
        assert!(move_down(&mut l, 0));
        assert_eq!(l.iter().map(|f| f.path.to_string_lossy().into_owned()).collect::<Vec<_>>(), ["2", "1", "3"]);
        assert!(move_up(&mut l, 2));
        assert_eq!(l[1].path, PathBuf::from("3"));
    }

    #[test]
    fn display_name_uses_the_own_name_when_there_is_one() {
        let mut l = vec![fav(r"C:\Work\Plan.docx"), fav(r"D:\")];
        assert_eq!(display_name(&l[0]), "Plan.docx");
        assert_eq!(display_name(&l[1]), r"D:\", "a drive root has no file name: the page shows its path instead");
        l[0].name = Some("  Budget  ".into());
        assert_eq!(display_name(&l[0]), "Budget");
        l[0].name = Some("   ".into());
        assert_eq!(display_name(&l[0]), "Plan.docx", "a blank name counts as no name");
    }

    #[test]
    fn parent_text_is_the_folder_of_the_item() {
        assert_eq!(parent_text(&fav(r"C:\Work\Plan.docx")), r"C:\Work");
        assert_eq!(parent_text(&fav(r"C:\")), "", "a drive root has no folder above it");
    }

    #[test]
    fn stored_items_round_trip_and_old_settings_load_empty() {
        let mut named = fav(r"C:\Work");
        named.name = Some("Work".into());
        let json = serde_json::to_string(&named).unwrap();
        assert_eq!(serde_json::from_str::<Favourite>(&json).unwrap(), named);
        assert_eq!(serde_json::from_str::<Favourite>(r#"{"path":"C:\\x"}"#).unwrap(), fav(r"C:\x"));
        let s: crate::settings::Settings = serde_json::from_str("{}").unwrap();
        assert!(s.favourites.is_empty(), "a settings file from before favourites loads with none");
    }
}
