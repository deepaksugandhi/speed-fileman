# Speed Fileman

A fast Windows file manager — dual pane, tabs, Favourites, a built-in To Do list,
live type-to-filter and a modal Settings window.

**Speed Fileman** is this fork's name and branding for a modified version of
[RustyFiles](https://github.com/gelenmedya/rustyfiles) by Özer Güzel (gelenmedya),
released under the MIT licence (see [LICENSE](LICENSE)). The original engine, UI
and speed are theirs. What this fork adds is listed first below. This fork's
version numbers start at 0.1.0.

<p align="center">
  <a href="https://github.com/deepaksugandhi/speed-fileman/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/deepaksugandhi/speed-fileman?label=release&labelColor=232326&color=ff6a1a"></a>
  <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-3d3d44?labelColor=232326">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-3d3d44?labelColor=232326"></a>
</p>

<p align="center">
  <a href="https://github.com/deepaksugandhi/speed-fileman/releases/latest/download/speedfileman-win-Setup.exe"><img alt="Download for Windows" src="https://img.shields.io/badge/Download_for_Windows-FF6A1A?style=for-the-badge&logo=windows11&logoColor=white"></a>
  <a href="https://github.com/deepaksugandhi/speed-fileman/releases"><img alt="All releases" src="https://img.shields.io/badge/All_releases-232326?style=for-the-badge&logo=github&logoColor=white"></a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/projects-dark.png">
  <img alt="Speed Fileman showing a Projects folder in details view, with tabs, a breadcrumb bar and pinned folders in the sidebar" src="docs/readme/projects-light.png" width="100%">
</picture>

<sub>The inherited RustyFiles browsing interface that this fork builds on.</sub>

## What's new in Speed Fileman

This fork's own work, in the order you meet it:

### Tabs and panes, rebuilt per pane

- **Each pane has its own tabs and its own active tab** — not one shared tab list.
- **One tab strip per pane, horizontal or vertical** (a setting, with resizable
  vertical strips; a fresh install starts **vertical**). Drag a tab **between the
  two panes**, or pull it out into a window.
- **Rename a tab**; the custom label is saved with the session.
- **Lock a tab**: close, close-others and navigation skip it, and opening a folder
  from it starts a tab beside it.
- **Tab groups** (named, collapsible — folded groups hide fully) and **separators**,
  each with its own **colour**, plus a filter highlight on tab contents.
- A fresh install **opens in dual pane** — Favourites and To Do on the first pane,
  Home on the second — instead of dual pane being off until turned on.

### New pages: Favourites and To Do

- **Favourites tab.** A page of links to files and folders, shared by all tabs and
  panes, added from the context menu or by dropping. A missing target is shown
  dimmed; opening a folder uses a new tab beside the page. The sidebar pins stay.
- **To Do tab and pop-up window.** Tasks nest three levels deep, with status
  (Not started, In progress, Blocked, Done), priority, due date, tags, notes and
  file or folder links. Includes a status menu, a details pop-up with inline cell
  editing and a multi-line notes editor, column sorting, add-under / add-near rules,
  drag and drop, and an archive that done tasks move to and can be restored from.
  A fresh install starts with a **sample list** that shows the tree and every column.

### Profiles, colour and filtering

- **Profiles.** Each profile has its own settings, tabs, favourites and recent
  folders, switched from the toolbar profile menu. The Default profile keeps the
  original locations, so upgrading loses nothing.
- **Type-to-filter, on by default.** Typing in a folder filters its listing live
  by name; the setting is an opt-out.
- **Colour picker.** Click-to-pick colour selection, with background and text
  colours for the list, the tabs and the folder tree.
- **Settings is a modal window**, closed with <kbd>Esc</kbd>.
- **The running version is on the main window**, beside the Settings button
  (bottom of the sidebar, or left of the button in the address bar when that
  placement is on) — no need to open About to check it.
- Saved layouts, tags and quick-search entries are kept as their own files and
  are part of backups (below).

### Backup, updates and renaming

- **Export and import of everything.** Settings › *Export everything* writes one
  `.sfbackup` file holding the active profile's settings, tab groups, separators
  and colours, To Do, tags, layouts, quick search, DirectLook settings, folder
  history and other profiles. *Import from a backup* offers **a switch per part**
  (Appearance, Tabs, Toolbar, Places, Dock, General, To Do, Tags, Layouts,
  History, Profiles); only the chosen parts are applied, and a
  `before-import-*.sfbackup` safety copy is written first. See
  [directives/backup_export_import.md](directives/backup_export_import.md).
- **Self-hosted, delta-only updates.** Installed copies check the static
  Velopack feed at `https://api.speed4ca.com/updates/speedfileman/` and, after
  the first release, download only the delta package when it is smaller than the
  full one. Publishing is one command — `node scripts/publish-update.js "notes"` —
  see [directives/publish_update.md](directives/publish_update.md). Dev builds and
  `scripts/install.ps1` copies never auto-update.
- **Installer and branding.** A Windows `speedfileman-win-Setup.exe` built with
  Velopack, Speed Fileman icons/window title/About credits across the build, and
  this fork's own repository links throughout. Transfer progress defaults to the
  floating card (Settings › Advanced).
- **Refinements:** folders-first-by-name sorting option, inline name-edit for
  "keep both" in the copy-conflict dialog, toolbar stays on special pages,
  long-press history menu, and an English-only UI (the other languages were removed).

A side-by-side table of these changes is in
[docs/improvements-over-rustyfiles.md](docs/improvements-over-rustyfiles.md).

### What this fork does not ship

The macOS port, winget packaging, the add-on manifest (and the Settings › Add-ons
page), and the forum screenshots were dropped. Speed Fileman targets Windows x64.
The original upstream README is preserved verbatim at
[docs/upstream-rustyfiles-README.md](docs/upstream-rustyfiles-README.md).

## Inherited from RustyFiles

Everything below is the original work this fork stands on — the fast engine, the
interface and the measurements are RustyFiles', by Özer Güzel. Full detail,
benchmarks and screenshots are in the
[preserved upstream README](docs/upstream-rustyfiles-README.md).

- **Never waits on the disk.** Listing, icons, thumbnails, the context menu and
  copies run off the window's thread; upstream measured a folder of 100,000 files
  opening in 281 ms, and its own copy engine copying 10,000 small files in 1.8 s
  against Windows' 25.6 s (re-measure on your PC with Settings › Speed test).
- **Browsing:** tabs, dual pane, Details/grid/list/column views, grouping, a
  folder tree in the sidebar (on by default, following the open folder), a preview
  pane, colour tags, the Shelf, saved sessions, libraries, network shares
  and FTP, a Git status column, on-demand folder sizes and disk usage with a treemap.
- **Files:** undo/redo, bulk rename, duplicate/copy/move to the other pane, the
  full Explorer context menu and drag-and-drop with other apps.
- **Archives** open like folders (ZIP, 7z, RAR, tar family, ISO; password-protected
  included), and ZIP/7z/tar can be edited inside — read by the pure-Rust
  `rarchive` engine.
- **Search:** a name index of local drives for instant subfolder search, plus
  quick search (<kbd>Alt</kbd>+<kbd>Space</kbd>) for apps, files, bookmarks and
  Windows settings.
- **DirectLook:** press <kbd>Space</kbd> for a preview — video/audio player,
  images, text and code, archive contents, and a details card for everything else.
- **Ferry:** send files to Speed Fileman on other computers on the same network,
  encrypted device-to-device (Settings › Ferry; see
  [docs/nearby-protocol.md](docs/nearby-protocol.md)).
- **Windows shell extras (experimental, off by default):** the HyperGlass backdrop,
  the Dock (Start, pinned/running apps, tray, control centre, notifications) and
  the Speed Fileman-drawn desktop. Optionally, Speed Fileman can be the default
  file manager, including <kbd>Win</kbd>+<kbd>E</kbd> and other apps' Open/Save dialogs.
- **Organising rules** for a folder, address-bar commands (`cmd`, `powershell`,
  `wt`, `code .`), and a name/date/size sort everywhere — no account, no ads,
  nothing sent anywhere.

## Install

**Windows (x64).** Download
[speedfileman-win-Setup.exe](https://github.com/deepaksugandhi/speed-fileman/releases/latest/download/speedfileman-win-Setup.exe)
and open it — no administrator password needed. Packs are unsigned, so SmartScreen
may warn ("Windows protected your PC" → **More info** → **Run anyway**). Afterwards
Speed Fileman is in the Start menu, and installed copies update themselves from this
fork's feed (delta-only after the first release; see above).

**Uninstall** like any app, from Windows Settings › Apps; everything Speed Fileman
changed goes back to File Explorer.

Pushing a tag such as `v0.1.0` also runs the GitHub Release workflow
([.github/workflows/release.yml](.github/workflows/release.yml)), which builds with
Velopack and publishes the GitHub release.

## Build from source

You need [Rust](https://rustup.rs) 1.95 or newer and the Visual Studio Build Tools
with the "Desktop development with C++" workload (one dependency, zstd, compiles
C code).

```powershell
git clone https://github.com/deepaksugandhi/speed-fileman
cd speed-fileman
.\scripts\install.ps1            # builds, then installs for your user
.\scripts\install.ps1 -Default   # also makes it the default file manager
.\scripts\install.ps1 -Uninstall
```

`cargo run --release -p rf-app` starts it without installing. A fast dev loop is
`cargo build --profile fast -p rf-app` (release without LTO; see `[profile.fast]`
in `Cargo.toml`).

Some internal names from the original project are kept for compatibility —
`RUSTYFILES_*` environment variables, `%APPDATA%\rustyfiles\settings.toml`, and the
`rustyfiles_dialog.dll` Open/Save-dialog library — so existing settings and
registrations carry over.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>N</kbd> / <kbd>Ctrl</kbd>+<kbd>W</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | New tab, close tab, reopen closed tab |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> | New window |
| <kbd>Ctrl</kbd>+<kbd>D</kbd> | Duplicate active tab |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> or <kbd>Alt</kbd>+<kbd>D</kbd> | Address bar |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Search (<kbd>Enter</kbd> searches subfolders too) |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> or <kbd>F1</kbd> | Command palette |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd>, <kbd>F6</kbd> | Dual pane, switch pane |
| <kbd>Shift</kbd>+<kbd>F5</kbd> / <kbd>Shift</kbd>+<kbd>F6</kbd> | Copy, move to the other pane |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>D</kbd> | Duplicate selected files |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> | New folder |
| <kbd>Alt</kbd>+<kbd>P</kbd>, <kbd>Ctrl</kbd>+<kbd>B</kbd> | Preview pane, sidebar |
| <kbd>Space</kbd> | DirectLook |
| <kbd>F2</kbd> | Rename (bulk rename with several items selected) |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Y</kbd> | Undo, redo |
| <kbd>Ctrl</kbd>+<kbd>H</kbd> | Show hidden items |

Every shortcut can be changed in Settings › Actions.

## Project layout

| Crate | What it holds |
|---|---|
| `crates/rf-app` | The Windows interface and its two programs: `speedfileman` and `directlook` (`src/look/`). This fork's Favourites, To Do, Profiles, per-pane tabs and backup live here |
| `crates/rf-core` | The shared model: locations, history, entries, formats |
| `crates/rf-win` | Windows and shell integration, the file-operation engine |
| `crates/rf-archive` | Archive operations: browse, extract, create, edit |
| `crates/rf-nearby` | Ferry nearby transfer |
| `crates/rf-player` | DirectLook's video and audio player |
| `crates/rf-dialog` | The Open/Save dialog replacement library |
| `crates/rf-shellguard` | Restores Explorer's taskbar if the Dock stops |
| `crates/rustdecoder` | Pure-Rust video engine (GPU-decoded H.264/HEVC/VP9/AV1 and more); see `docs/design/rustdecoder.md` |
| `tools/gpustress` | GPU stress tool |

The Windows interface is built with [GPUI](https://gpui.rs), the framework behind
the Zed editor, via the upstream fork with the GPU/CPU hot-swap renderer:
[gelenmedya/gpui-pre-windows](https://github.com/gelenmedya/gpui-pre-windows).

## Documentation in this repo

- [docs/improvements-over-rustyfiles.md](docs/improvements-over-rustyfiles.md) — what this fork adds, table by table
- [docs/upstream-rustyfiles-README.md](docs/upstream-rustyfiles-README.md) — the original RustyFiles README, preserved verbatim
- [directives/backup_export_import.md](directives/backup_export_import.md) — `.sfbackup` export/import and its parts
- [directives/publish_update.md](directives/publish_update.md) — publishing a self-hosted, delta-only update
- [docs/themes.md](docs/themes.md), [docs/nearby-protocol.md](docs/nearby-protocol.md), [docs/design/](docs/design/) — themes, Ferry protocol, and feature designs

## Credits and license

Speed Fileman (this version) is developed and maintained by
[Deepak Sugandhi](https://github.com/deepaksugandhi) — new features, updates and
support; see the About page in the app. It is a modified fork of
[RustyFiles](https://github.com/gelenmedya/rustyfiles) by Özer Güzel (gelenmedya) —
the original engine, interface and design work are his, and the upstream README
(which documents that work in full) is kept at
[docs/upstream-rustyfiles-README.md](docs/upstream-rustyfiles-README.md).

MIT, see [LICENSE](LICENSE). The GPUI fork keeps Zed's Apache-2.0 licence in its own
repository. Built with [windows-rs](https://github.com/microsoft/windows-rs),
[Velopack](https://velopack.io) (install and updates), and many more crates — see
the preserved upstream README's Thanks section for the full list.
