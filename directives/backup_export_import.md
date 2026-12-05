# Backup: export and import of settings and data

## What it is
Settings -> "Export everything" writes one `.sfbackup` file (JSON, `crates/rf-app/src/backup.rs`). "Import from a backup" opens a file and shows a
switch per part the file holds; only the chosen parts are applied. A fresh install on the same PC returns to its original state when all parts are imported.

## What the file holds
- `settings`: the active profile's settings.toml text (every key of `Settings`).
- `files`: todo.json (active profile folder), tags.json, layouts.json, quicksearch.json, directlook.toml (app dir), folder_history.json (local data dir).
- `profiles`: every other profile (id, name, settings.toml, todo.json).
- A bare settings.toml from older builds is still accepted (settings parts only).

## Parts (import choices)
Appearance, Tabs (windows, tab groups, separators, session, saved windows, window position), Toolbar, Places (favourites, pinned, sidebar),
Dock (dock, desktop, shell, Ferry), General (every other settings key), To Do, Tags, Layouts, History, Profiles.
A settings key belongs to a part through `backup::part_of` (name lists and prefixes). **A key not listed lands in General**, so a new setting is
exported and imported with no change here. Add it to a list only when it should be offered under another part.

## Rules the import follows
- Chosen part: its keys are replaced by the backup's; a key the backup does not name returns to default (it was default when exported).
- Unchosen part: untouched.
- Before applying, the current state is written to `<app dir>/backups/before-import-<time>.sfbackup` (undo = import that file).
- To Do, tags and layouts reload in memory at once. History, Quick Look settings and imported profiles need a restart (the dialog says so).
- Profiles are only added (same id is skipped), never overwritten.

## When you add something that is saved
- A new field in `Settings`: nothing to do (it is in the export; check `part_of` if it should be a different part).
- A new data file next to settings.toml: add it to `backup::file_targets` (name, path, part), and if it is held in memory, reload it in `apply_files`.
  Forgetting this means the feature is silently missing from backups. Check this on every feature that writes its own file.
- A new part: add it to `Part` (ALL, label, desc, is_settings), the icon match in `settings_view::import_panel`, and a test in `backup.rs`.

## Tests
`cargo test -p rf-app --lib backup` (part mapping, full import, partial import, defaults restored, bare toml/garbage).
Not covered by tests: the dialog itself and the file writes; try an export, change things, import, and check on screen after UI changes.
