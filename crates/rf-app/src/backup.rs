//! Backup: one file (.sfbackup, JSON) with everything the app keeps for a user, and an import that lets the user pick which parts
//! to take. The settings travel as a TOML text; each settings key belongs to one [`Part`] (`part_of`), so a part can be imported
//! on its own. The data files (To Do, tags, folder layouts, histories) and the other profiles travel inside the same file.
//! A bare settings.toml (what older builds exported) is still accepted: it holds the settings parts only.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;

use gpui_kit::App;
use serde::{Deserialize, Serialize};

use crate::settings::Settings;

const FORMAT: &str = "speedfileman-backup";

/// What the user chooses between when importing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Appearance,
    Tabs,
    Toolbar,
    Places,
    Dock,
    General,
    Todo,
    Tags,
    Layouts,
    History,
    Profiles,
}

impl Part {
    pub const ALL: [Part; 11] = [
        Part::Appearance,
        Part::Tabs,
        Part::Toolbar,
        Part::Places,
        Part::Dock,
        Part::General,
        Part::Todo,
        Part::Tags,
        Part::Layouts,
        Part::History,
        Part::Profiles,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Part::Appearance => "Appearance and colours",
            Part::Tabs => "Windows, tabs, groups and separators",
            Part::Toolbar => "Toolbar, commands and shortcuts",
            Part::Places => "Sidebar, favourites and pinned places",
            Part::Dock => "Dock, desktop and Ferry",
            Part::General => "Other settings",
            Part::Todo => "To Do list",
            Part::Tags => "Tags",
            Part::Layouts => "Folder views (sort, columns, grid per folder)",
            Part::History => "Search and folder history",
            Part::Profiles => "Other profiles",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Part::Appearance => "Theme, accent, background, list / tab / folder-tree colours, fonts, icons, glass look",
            Part::Tabs => "Open tabs and panes, tab names, groups and their colours, separators, saved windows and their place",
            Part::Toolbar => "Toolbar layout and buttons, address-bar commands, keyboard shortcuts, open-with rules, menus",
            Part::Places => "Favourites, pinned folders, aliases, hidden drives and places, sidebar layout",
            Part::Dock => "Dock, desktop icons, shell and Ferry options",
            Part::General => "Everything else in Settings (behaviour, file operations, search, quick look ...)",
            Part::Todo => "All tasks and the archive",
            Part::Tags => "Tag names, colours and the files carrying them",
            Part::Layouts => "The view each folder was last given",
            Part::History => "Quick-search usage, folders visited, Quick Look settings (applied on the next start)",
            Part::Profiles => "Profiles that do not exist here yet, with their settings and To Do (added, never overwritten)",
        }
    }

    fn is_settings(self) -> bool {
        matches!(self, Part::Appearance | Part::Tabs | Part::Toolbar | Part::Places | Part::Dock | Part::General | Part::History)
    }
}

/// Which part a settings key belongs to. Keys not named here are "Other settings", so a setting added later is exported and
/// imported without being listed anywhere.
pub fn part_of(key: &str) -> Part {
    const APPEARANCE: &[&str] = &[
        "theme", "accent_color", "area_colors", "app_icon", "icon_theme", "icon_theme_pack", "animations", "windows_file_explorer_theme",
        "menu_material", "menu_windows_icons", "compact_window", "compact_items", "backdrop", "tint", "background_image",
        "background_opacity", "font", "text_percent", "theme_folder", "smooth_scroll", "show_scrollbar", "renderer",
    ];
    const TABS: &[&str] = &[
        "window", "window_display", "restore_session", "saved_sessions", "window_slots", "startup", "startup_pages", "focus_new_tab",
        "new_tab_opens", "new_tab_address", "pages_in_new_tab", "launch_in_new_window", "sessions_in_this_window", "tabs_fit_names",
        "tab_layout", "tab_strip_width", "list_columns_first", "tab_shows_path", "tab_terminal_button", "open_folders_in_new_tab",
    ];
    const TOOLBAR: &[&str] = &["address_commands", "keybindings", "open_rules", "menu", "show_toolbar"];
    const PLACES: &[&str] = &[
        "favourites", "pinned", "folder_aliases", "hidden_drives", "hidden_places", "drive_places", "home_hidden", "explorer_sidebar_width",
        "show_libraries",
    ];
    const HISTORY: &[&str] = &["search_history", "recent_cleared_ms"];
    if APPEARANCE.contains(&key) || key.starts_with("hg_") {
        Part::Appearance
    } else if TABS.contains(&key) || key.starts_with("session_") || key.starts_with("tab_sep_") || key.starts_with("dual_pane_") {
        Part::Tabs
    } else if TOOLBAR.contains(&key) || key.starts_with("toolbar_") {
        Part::Toolbar
    } else if PLACES.contains(&key) || key.starts_with("sidebar_") {
        Part::Places
    } else if HISTORY.contains(&key) {
        Part::History
    } else if key.starts_with("dock_") || key.starts_with("shell_") || key.starts_with("desktop_") || key.starts_with("ferry_") || key == "snip_autosave" {
        Part::Dock
    } else {
        Part::General
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProfileData {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub settings: String,
    #[serde(default)]
    pub todo: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Bundle {
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub created: String,
    /// The active profile's settings.toml.
    #[serde(default)]
    pub settings: String,
    /// The active profile's and the app's data files by name (todo.json, tags.json, layouts.json, quicksearch.json,
    /// directlook.toml, folder_history.json).
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub profiles: Vec<ProfileData>,
}

// ---------------------------------------------------------------- where the data files live

fn app_dir() -> Option<PathBuf> {
    crate::settings::app_dir()
}

/// The data files in a bundle: (name in the bundle, path here, part).
fn file_targets() -> Vec<(&'static str, PathBuf, Part)> {
    let mut v = Vec::new();
    if let Some(app) = app_dir() {
        let profile = crate::profiles::dir_for(&app, &crate::profiles::active_id());
        v.push(("todo.json", profile.join("todo.json"), Part::Todo));
        v.push(("tags.json", app.join("tags.json"), Part::Tags));
        v.push(("layouts.json", app.join("layouts.json"), Part::Layouts));
        v.push(("quicksearch.json", app.join("quicksearch.json"), Part::History));
        v.push(("directlook.toml", app.join("directlook.toml"), Part::History));
    }
    if let Some(local) = crate::settings::local_data_dir() {
        v.push(("folder_history.json", crate::profiles::dir_for(&local, &crate::profiles::active_id()).join("folder_history.json"), Part::History));
    }
    v
}

// ---------------------------------------------------------------- export

/// Everything, as the text of the .sfbackup file.
pub fn export_json(settings: &Settings) -> Result<String, String> {
    let mut b = Bundle {
        format: FORMAT.into(),
        version: 1,
        app_version: crate::installer::version(),
        created: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        settings: toml::to_string_pretty(settings).map_err(|e| e.to_string())?,
        ..Default::default()
    };
    for (name, path, _) in file_targets() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            b.files.insert(name.to_string(), text);
        }
    }
    if let Some(app) = app_dir() {
        let reg = crate::profiles::load_registry();
        for p in reg.profiles.iter().filter(|p| p.id != crate::profiles::DEFAULT_ID && p.id != crate::profiles::active_id()) {
            let dir = crate::profiles::dir_for(&app, &p.id);
            b.profiles.push(ProfileData {
                id: p.id.clone(),
                name: p.name.clone(),
                settings: std::fs::read_to_string(dir.join("settings.toml")).unwrap_or_default(),
                todo: std::fs::read_to_string(dir.join("todo.json")).unwrap_or_default(),
            });
        }
    }
    serde_json::to_string_pretty(&b).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- import

/// Reads a backup file's text: the JSON bundle, or a bare settings.toml from an older build.
pub fn read(text: &str) -> Result<Bundle, String> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim_start().starts_with('{') {
        let b: Bundle = serde_json::from_str(text).map_err(|e| format!("not a backup file: {e}"))?;
        if b.format != FORMAT {
            return Err("not a Speed Fileman backup file".into());
        }
        toml::from_str::<toml::Table>(&b.settings).map_err(|e| format!("the settings in the backup are unreadable: {e}"))?;
        Ok(b)
    } else {
        toml::from_str::<toml::Table>(text).map_err(|e| format!("not a backup or settings file: {e}"))?;
        Ok(Bundle { format: FORMAT.into(), version: 1, settings: text.to_string(), ..Default::default() })
    }
}

/// The parts the backup actually holds something for (what the dialog lists).
pub fn available(b: &Bundle) -> Vec<Part> {
    let table: toml::Table = toml::from_str(&b.settings).unwrap_or_default();
    let mut present: HashSet<Part> = table.keys().map(|k| part_of(k)).collect();
    for (name, _, part) in file_targets() {
        if b.files.contains_key(name) {
            present.insert(part);
        }
    }
    if !b.profiles.is_empty() {
        present.insert(Part::Profiles);
    }
    Part::ALL.into_iter().filter(|p| present.contains(p)).collect()
}

/// The current settings with the chosen parts replaced by the backup's. A key of a chosen part that the backup does not name goes
/// back to its default (the backup was written without it because it was the default). Pure.
pub fn merge(current: &Settings, b: &Bundle, parts: &HashSet<Part>) -> Settings {
    let mut cur = toml::Table::try_from(current).unwrap_or_default();
    cur.retain(|k, _| !parts.contains(&part_of(k)));
    let theirs: toml::Table = toml::from_str(&b.settings).unwrap_or_default();
    for (k, v) in theirs {
        if parts.contains(&part_of(&k)) {
            cur.insert(k, v);
        }
    }
    toml::to_string(&cur).ok().and_then(|t| Settings::parse_lenient_pub(&t).ok()).unwrap_or_else(|| current.clone())
}

/// Writes the chosen data files and profiles, reloads what runs in memory. Returns what the user should be told.
fn apply_files(cx: &mut App, b: &Bundle, parts: &HashSet<Part>) -> Vec<&'static str> {
    let mut notes = Vec::new();
    for (name, path, part) in file_targets() {
        if !parts.contains(&part) {
            continue;
        }
        let Some(text) = b.files.get(name) else { continue };
        write_file(&path, text);
    }
    if parts.contains(&Part::Todo) && b.files.contains_key("todo.json") {
        crate::todo_store::init(cx);
    }
    if parts.contains(&Part::Tags) && b.files.contains_key("tags.json") {
        cx.set_global(crate::tags::load());
    }
    if parts.contains(&Part::Layouts) && b.files.contains_key("layouts.json") {
        crate::layouts::reload(cx);
    }
    if parts.contains(&Part::History) {
        notes.push("Restart Speed Fileman for the histories and Quick Look settings to apply.");
    }
    if parts.contains(&Part::Profiles) && !b.profiles.is_empty() {
        if let Some(app) = app_dir() {
            let mut reg = crate::profiles::load_registry();
            for p in &b.profiles {
                if reg.profiles.iter().any(|q| q.id == p.id) {
                    continue;
                }
                let dir = crate::profiles::dir_for(&app, &p.id);
                write_file(&dir.join("settings.toml"), &p.settings);
                if !p.todo.is_empty() {
                    write_file(&dir.join("todo.json"), &p.todo);
                }
                reg.profiles.push(crate::profiles::Profile { id: p.id.clone(), name: p.name.clone() });
            }
            let _ = crate::profiles::save_registry(&reg);
        }
    }
    notes
}

/// Temp file then rename: a crash cannot leave half a file.
fn write_file(path: &std::path::Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp-import");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

/// Applies the chosen parts. Before anything changes, the current state is saved to `backups/before-import-<time>.sfbackup` next
/// to the settings, so a wrong choice can be undone by importing that file.
pub fn apply(cx: &mut App, b: &Bundle, parts: &HashSet<Part>) -> String {
    let current = cx.global::<Settings>().clone();
    if let (Some(dir), Ok(text)) = (app_dir(), export_json(&current)) {
        let name = format!("before-import-{}.sfbackup", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        write_file(&dir.join("backups").join(name), &text);
    }
    if parts.iter().any(|p| p.is_settings()) {
        let new = merge(&current, b, parts);
        crate::settings::update(cx, |s| *s = new);
    }
    let notes = apply_files(cx, b, parts);
    cx.refresh_windows();
    let mut msg = String::from("Imported.");
    for n in notes {
        msg.push(' ');
        msg.push_str(n);
    }
    msg
}

// ---------------------------------------------------------------- the import dialog's state (the settings page draws it)

pub struct Draft {
    pub bundle: Bundle,
    pub available: Vec<Part>,
    pub chosen: HashSet<Part>,
    pub file: String,
}

static DRAFT: Mutex<Option<Draft>> = Mutex::new(None);
static STATUS: Mutex<String> = Mutex::new(String::new());

pub fn status() -> String {
    STATUS.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub fn set_status(s: impl Into<String>) {
    *STATUS.lock().unwrap_or_else(|p| p.into_inner()) = s.into();
}

/// Opens the dialog for a backup file's text: every part the file holds starts chosen (a fresh install gets its original state back).
pub fn open_draft(text: &str, file: &str) -> Result<(), String> {
    let bundle = read(text)?;
    let available = available(&bundle);
    let chosen = available.iter().copied().collect();
    *DRAFT.lock().unwrap_or_else(|p| p.into_inner()) = Some(Draft { bundle, available, chosen, file: file.to_string() });
    set_status("");
    Ok(())
}

pub fn draft_view() -> Option<(String, Vec<(Part, bool)>)> {
    let d = DRAFT.lock().unwrap_or_else(|p| p.into_inner());
    d.as_ref().map(|d| (d.file.clone(), d.available.iter().map(|p| (*p, d.chosen.contains(p))).collect()))
}

pub fn toggle(part: Part) {
    if let Some(d) = DRAFT.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
        if !d.chosen.remove(&part) {
            d.chosen.insert(part);
        }
    }
}

pub fn set_all(on: bool) {
    if let Some(d) = DRAFT.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
        d.chosen = if on { d.available.iter().copied().collect() } else { HashSet::new() };
    }
}

pub fn cancel() {
    *DRAFT.lock().unwrap_or_else(|p| p.into_inner()) = None;
}

/// The Import button: applies the chosen parts and closes the dialog.
pub fn confirm(cx: &mut App) {
    let Some(d) = DRAFT.lock().unwrap_or_else(|p| p.into_inner()).take() else { return };
    if d.chosen.is_empty() {
        set_status("Nothing was chosen.");
        return;
    }
    let msg = apply(cx, &d.bundle, &d.chosen);
    set_status(msg);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle_of(s: &Settings) -> Bundle {
        Bundle { format: FORMAT.into(), version: 1, settings: toml::to_string_pretty(s).unwrap(), ..Default::default() }
    }

    #[test]
    fn keys_land_in_their_parts() {
        assert_eq!(part_of("area_colors"), Part::Appearance);
        assert_eq!(part_of("hg_frost"), Part::Appearance);
        assert_eq!(part_of("tab_sep_color"), Part::Tabs);
        assert_eq!(part_of("session_tabs"), Part::Tabs);
        assert_eq!(part_of("toolbar_commands"), Part::Toolbar);
        assert_eq!(part_of("favourites"), Part::Places);
        assert_eq!(part_of("dock_size"), Part::Dock);
        assert_eq!(part_of("show_hidden"), Part::General);
        assert_eq!(part_of("some_future_setting"), Part::General);
    }

    #[test]
    fn importing_every_part_gives_the_backups_settings() {
        let mut theirs = Settings::default();
        theirs.area_colors.insert("list_bg".into(), "#112233".into());
        theirs.tab_sep_color = "#ff0000".into();
        theirs.show_hidden = !theirs.show_hidden;
        let all: HashSet<Part> = Part::ALL.into_iter().collect();
        let got = merge(&Settings::default(), &bundle_of(&theirs), &all);
        assert_eq!(got.area_colors, theirs.area_colors);
        assert_eq!(got.tab_sep_color, "#ff0000");
        assert_eq!(got.show_hidden, theirs.show_hidden);
    }

    #[test]
    fn an_unchosen_part_keeps_what_is_here() {
        let mut theirs = Settings::default();
        theirs.area_colors.insert("list_bg".into(), "#112233".into());
        theirs.show_hidden = !theirs.show_hidden;
        let mut here = Settings::default();
        here.tab_sep_color = "#00ff00".into();
        let only_colours: HashSet<Part> = [Part::Appearance].into_iter().collect();
        let got = merge(&here, &bundle_of(&theirs), &only_colours);
        assert_eq!(got.area_colors, theirs.area_colors, "the chosen part is taken");
        assert_eq!(got.tab_sep_color, "#00ff00", "the tabs part was not chosen");
        assert_eq!(got.show_hidden, here.show_hidden, "nor was the rest");
    }

    #[test]
    fn a_chosen_part_missing_in_the_backup_goes_back_to_default() {
        let theirs = Settings::default(); // area_colors empty: not written
        let mut here = Settings::default();
        here.area_colors.insert("list_bg".into(), "#abcdef".into());
        let only_colours: HashSet<Part> = [Part::Appearance].into_iter().collect();
        assert!(merge(&here, &bundle_of(&theirs), &only_colours).area_colors.is_empty());
    }

    #[test]
    fn a_bare_settings_toml_and_garbage() {
        let toml = toml::to_string_pretty(&Settings::default()).unwrap();
        assert!(read(&toml).is_ok());
        assert!(read("{\"format\":\"other\"}").is_err());
        assert!(read("not = [valid").is_err());
    }
}
