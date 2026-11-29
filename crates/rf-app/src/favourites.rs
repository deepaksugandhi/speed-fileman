//! Favourites: the links on the Favourites page (`Location::Favourites`), the files and folders the user stored for quick navigation.
//! They live in `Settings::favourites`, so every tab and pane shows the same list. The functions here are the list's rules (no duplicates,
//! moves, names); the page and the menus call them and then `settings::update` writes the list and refreshes the windows.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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

/// The folder an item is in, as the page shows it dimmed under the name (empty for a drive root or a bare name).
pub fn parent_text(f: &Favourite) -> String {
    f.path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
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
