//! Profiles: named sets of settings (FileMan calls them users).
//!
//! The registry (profiles.json in the app data dir) lists the profiles and
//! which one is active. A profile's files live in dir_for(app_dir, id).
//! The active profile is read once per process (active_id); the rest is pure
//! logic. No UI yet.
#![allow(dead_code)]

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Id of the profile that keeps the legacy file locations unchanged.
pub(crate) const DEFAULT_ID: &str = "default";
const DEFAULT_NAME: &str = "Default";
const REGISTRY_FILE: &str = "profiles.json";
const MAX_NAME_CHARS: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Profile {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Registry {
    pub current: String,
    pub profiles: Vec<Profile>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            current: DEFAULT_ID.to_string(),
            profiles: vec![default_profile()],
        }
    }
}

fn default_profile() -> Profile {
    Profile {
        id: DEFAULT_ID.to_string(),
        name: DEFAULT_NAME.to_string(),
    }
}

/// Ids become folder names, so only plain ascii slugs are accepted.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

impl Registry {
    /// Reads dir/profiles.json. A missing, unreadable, corrupt or empty file
    /// gives the default registry: the app must always be able to start.
    pub(crate) fn load(dir: &Path) -> Registry {
        let mut reg: Registry = std::fs::read_to_string(dir.join(REGISTRY_FILE))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        reg.repair();
        reg
    }

    /// Makes a hand-edited or damaged registry safe to use: drops unusable and
    /// duplicate ids, keeps "default" present, and points current at a real profile.
    fn repair(&mut self) {
        let mut kept: Vec<Profile> = Vec::new();
        for p in std::mem::take(&mut self.profiles) {
            if !valid_id(&p.id) || kept.iter().any(|k| k.id == p.id) {
                continue;
            }
            // WHY: a profile with a blank name still owns its folders, so show its id.
            let name = p.name.trim();
            let name = if name.is_empty() { p.id.clone() } else { name.to_string() };
            kept.push(Profile { id: p.id, name });
        }
        // WHY: "default" maps to the legacy locations, so it must always exist.
        if !kept.iter().any(|p| p.id == DEFAULT_ID) {
            kept.insert(0, default_profile());
        }
        if !kept.iter().any(|p| p.id == self.current) {
            self.current = DEFAULT_ID.to_string();
        }
        self.profiles = kept;
    }

    /// Writes dir/profiles.json through a temp file, so a crash mid-write
    /// never leaves a truncated registry behind.
    pub(crate) fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(format!("{REGISTRY_FILE}.tmp"));
        std::fs::write(&tmp, json)?;
        // WHY: rename replaces the old file on Windows too (MoveFileEx), so no delete first.
        std::fs::rename(&tmp, dir.join(REGISTRY_FILE))
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.profiles.iter().position(|p| p.id == id)
    }

    /// Creates a profile with a fresh id. Does not switch to it.
    pub(crate) fn add(&mut self, name: &str) -> Result<String, &'static str> {
        let name = validate_name(name, &self.profiles, None)?;
        let base = slug(&name);
        // WHY: the number is never reused for a live id, so a new profile can't
        // inherit a deleted profile's folder while the old id is still listed.
        let id = (1..)
            .map(|n| format!("{base}-{n}"))
            .find(|cand| self.index_of(cand).is_none())
            .unwrap_or_default();
        self.profiles.push(Profile { id: id.clone(), name });
        Ok(id)
    }

    /// Changes the name only. The id stays, so folders never move.
    pub(crate) fn rename(&mut self, id: &str, name: &str) -> Result<(), &'static str> {
        let idx = self.index_of(id).ok_or("Unknown profile")?;
        let name = validate_name(name, &self.profiles, Some(id))?;
        self.profiles[idx].name = name;
        Ok(())
    }

    pub(crate) fn delete(&mut self, id: &str) -> Result<(), &'static str> {
        // WHY: Default holds the legacy files, and the active profile is in use.
        if id == DEFAULT_ID {
            return Err("The Default profile can't be deleted");
        }
        if id == self.current {
            return Err("Switch to another profile before deleting this one");
        }
        let idx = self.index_of(id).ok_or("Unknown profile")?;
        self.profiles.remove(idx);
        Ok(())
    }

    /// Returns false (and changes nothing) when the id is unknown.
    pub(crate) fn set_current(&mut self, id: &str) -> bool {
        if self.index_of(id).is_none() {
            return false;
        }
        self.current = id.to_string();
        true
    }
}

/// Trims the name and checks it. Uniqueness ignores case; ignore_id lets a
/// profile keep its own name when it is renamed.
pub(crate) fn validate_name(
    name: &str,
    existing: &[Profile],
    ignore_id: Option<&str>,
) -> Result<String, &'static str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Name can't be empty");
    }
    if trimmed.chars().count() > MAX_NAME_CHARS {
        return Err("Name is longer than 40 characters");
    }
    let lower = trimmed.to_lowercase();
    let taken = existing
        .iter()
        .any(|p| Some(p.id.as_str()) != ignore_id && p.name.trim().to_lowercase() == lower);
    if taken {
        return Err("A profile with this name already exists");
    }
    Ok(trimmed.to_string())
}

/// Lowercase ascii letters and digits; everything else becomes a single '-'.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let s = out.trim_matches('-');
    if s.is_empty() {
        "profile".to_string()
    } else {
        s.to_string()
    }
}

/// Folder of one profile. Default maps to app_dir itself, so its files stay
/// where they already are. Used for the settings dir and the local data dir.
pub(crate) fn dir_for(app_dir: &Path, id: &str) -> PathBuf {
    if id == DEFAULT_ID {
        app_dir.to_path_buf()
    } else {
        app_dir.join("profiles").join(id)
    }
}

/// Id of the profile this process runs with, read once from the registry at first use.
static ACTIVE: OnceLock<String> = OnceLock::new();

/// Folder of the registry file (profiles.json): the shared app dir itself.
pub(crate) fn registry_dir() -> Option<PathBuf> {
    crate::settings::app_dir()
}

/// The registry from its folder; the default registry when there is none or under test.
pub(crate) fn load_registry() -> Registry {
    if cfg!(test) {
        return Registry::default();
    }
    match registry_dir() {
        Some(dir) => Registry::load(&dir),
        None => Registry::default(),
    }
}

/// Writes the registry to its folder. A no-op under test.
pub(crate) fn save_registry(reg: &Registry) -> io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    match registry_dir() {
        Some(dir) => reg.save(&dir),
        None => Ok(()),
    }
}

/// The active profile id. The first call reads the registry; later calls reuse
/// that answer. "default" without touching disk when there is no app dir or under test.
pub(crate) fn active_id() -> String {
    if cfg!(test) {
        return DEFAULT_ID.to_string();
    }
    ACTIVE
        .get_or_init(|| match registry_dir() {
            Some(_) => load_registry().current,
            None => DEFAULT_ID.to_string(),
        })
        .clone()
}

/// The name on the toolbar button: at most `max` characters, the last one an ellipsis when it is cut.
pub(crate) fn short_name(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    let keep: String = name.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", keep.trim_end())
}

/// Name of the profile this process runs with (the registry's, read now, so a rename shows at once).
pub(crate) fn active_name() -> String {
    let id = active_id();
    load_registry().profiles.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| DEFAULT_NAME.to_string())
}

/// Deletes a profile's two folders: its settings (under the app dir) and its folder history (under the local dir). The Default
/// profile is never touched (its files are the legacy ones), and a folder that is not there is fine.
pub(crate) fn remove_folders(id: &str) -> io::Result<()> {
    if id == DEFAULT_ID || !valid_id(id) || cfg!(test) {
        return Ok(());
    }
    for base in [crate::settings::app_dir(), crate::settings::local_data_dir()].into_iter().flatten() {
        match std::fs::remove_dir_all(dir_for(&base, id)) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unique scratch folder under the OS temp dir, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir()
                .join(format!("rf-profiles-{tag}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn prof(id: &str, name: &str) -> Profile {
        Profile { id: id.into(), name: name.into() }
    }

    #[test]
    fn default_registry() {
        let reg = Registry::default();
        assert_eq!(reg.current, "default");
        assert_eq!(reg.profiles, vec![prof("default", "Default")]);
    }

    #[test]
    fn load_missing_is_default() {
        let s = Scratch::new("missing");
        assert_eq!(Registry::load(&s.0), Registry::default());
    }

    #[test]
    fn load_corrupt_is_default() {
        let s = Scratch::new("corrupt");
        std::fs::write(s.0.join(REGISTRY_FILE), "{ not json").unwrap();
        assert_eq!(Registry::load(&s.0), Registry::default());
    }

    #[test]
    fn load_empty_list_is_default() {
        let s = Scratch::new("empty");
        std::fs::write(s.0.join(REGISTRY_FILE), r#"{"current":"x","profiles":[]}"#).unwrap();
        assert_eq!(Registry::load(&s.0), Registry::default());
    }

    #[test]
    fn load_unknown_current_falls_back_and_adds_default() {
        let s = Scratch::new("repair");
        let json = r#"{"current":"gone","profiles":[{"id":"work-1","name":"Work"}]}"#;
        std::fs::write(s.0.join(REGISTRY_FILE), json).unwrap();
        let reg = Registry::load(&s.0);
        assert_eq!(reg.current, "default");
        assert_eq!(reg.profiles, vec![prof("default", "Default"), prof("work-1", "Work")]);
    }

    #[test]
    fn load_drops_unsafe_and_duplicate_ids() {
        let s = Scratch::new("unsafe");
        let json = r#"{"current":"../x","profiles":[{"id":"../x","name":"Bad"},{"id":"default","name":"Home"},{"id":"default","name":"Again"}]}"#;
        std::fs::write(s.0.join(REGISTRY_FILE), json).unwrap();
        let reg = Registry::load(&s.0);
        assert_eq!(reg.current, "default");
        assert_eq!(reg.profiles, vec![prof("default", "Home")]);
    }

    #[test]
    fn save_and_load_round_trip() {
        let s = Scratch::new("roundtrip");
        let mut reg = Registry::default();
        let id = reg.add("Work").unwrap();
        assert!(reg.set_current(&id));
        reg.save(&s.0).unwrap();
        reg.save(&s.0).unwrap(); // second save overwrites the first
        assert!(!s.0.join("profiles.json.tmp").exists());
        assert_eq!(Registry::load(&s.0), reg);
    }

    #[test]
    fn validate_name_rules() {
        let existing = vec![prof("default", "Default"), prof("work-1", "Work")];
        assert_eq!(validate_name("  Home  ", &existing, None), Ok("Home".to_string()));
        assert!(validate_name("", &existing, None).is_err());
        assert!(validate_name("   ", &existing, None).is_err());
        let long = "x".repeat(40);
        assert!(validate_name(&long, &existing, None).is_ok());
        assert!(validate_name(&format!("{long}x"), &existing, None).is_err());
        assert!(validate_name(" work ", &existing, None).is_err());
        assert!(validate_name("DEFAULT", &existing, None).is_err());
        // a profile may keep its own name when renamed
        assert_eq!(validate_name("Work", &existing, Some("work-1")), Ok("Work".to_string()));
    }

    #[test]
    fn add_ids_are_unique() {
        let mut reg = Registry::default();
        assert_eq!(reg.add("Work").unwrap(), "work-1");
        assert!(reg.add("Work").is_err()); // same name twice is refused
        assert_eq!(reg.add("work!").unwrap(), "work-2"); // different name, same slug
        assert_eq!(reg.current, "default"); // add does not switch
    }

    #[test]
    fn add_name_default_never_gets_default_id() {
        let mut reg = Registry::default();
        reg.rename("default", "Home").unwrap();
        assert_eq!(reg.add("Default").unwrap(), "default-1");
    }

    #[test]
    fn add_slugs_name() {
        let mut reg = Registry::default();
        assert_eq!(reg.add("My  Work!!").unwrap(), "my-work-1");
        assert_eq!(reg.add("!!!").unwrap(), "profile-1");
    }

    #[test]
    fn rename_keeps_id() {
        let mut reg = Registry::default();
        let id = reg.add("Work").unwrap();
        reg.rename(&id, "Office").unwrap();
        assert_eq!(reg.profiles[1], prof(&id, "Office"));
        assert!(reg.rename(&id, "default").is_err()); // clashes with "Default"
        assert!(reg.rename("nope", "X").is_err());
    }

    #[test]
    fn delete_refuses_default_current_and_unknown() {
        let mut reg = Registry::default();
        let work = reg.add("Work").unwrap();
        let other = reg.add("Other").unwrap();
        assert!(reg.delete("default").is_err());
        assert!(reg.set_current(&work));
        assert!(reg.delete(&work).is_err());
        assert!(reg.delete("nope").is_err());
        reg.delete(&other).unwrap();
        assert_eq!(reg.profiles.len(), 2);
    }

    #[test]
    fn set_current_rejects_unknown() {
        let mut reg = Registry::default();
        assert!(!reg.set_current("nope"));
        assert_eq!(reg.current, "default");
    }

    #[test]
    fn active_id_is_default_under_test() {
        assert_eq!(active_id(), "default");
    }

    #[test]
    fn registry_helpers_are_inert_under_test() {
        assert_eq!(load_registry(), Registry::default());
        assert!(save_registry(&Registry::default()).is_ok());
    }

    #[test]
    fn settings_path_follows_default_profile() {
        let path = crate::settings::path().expect("settings path");
        assert!(path.ends_with("settings.toml"));
        if let Some(dir) = crate::settings::app_dir() {
            assert_eq!(path, dir.join("settings.toml"));
        }
    }

    #[test]
    fn short_name_cuts_with_an_ellipsis() {
        assert_eq!(short_name("Work", 18), "Work");
        assert_eq!(short_name("abcdef", 6), "abcdef");
        assert_eq!(short_name("abcdefg", 6), "abcde…");
        assert_eq!(short_name("ab cdefgh", 4), "ab…", "a space before the cut is dropped");
        assert_eq!(short_name("çşğüöıİ", 4), "çşğ…", "counts characters, not bytes");
    }

    #[test]
    fn dir_for_default_is_app_dir() {
        let base = Path::new("base");
        assert_eq!(dir_for(base, "default"), base);
        assert_eq!(dir_for(base, "work-1"), base.join("profiles").join("work-1"));
    }
}
