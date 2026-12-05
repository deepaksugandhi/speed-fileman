# Speed Fileman: what it adds over RustyFiles

Speed Fileman is a fork of [RustyFiles](https://github.com/gelenmedya/rustyfiles) by Özer Güzel (MIT licence). The engine, the look and the speed are the original's. This page lists what this version changes or adds. The fork's version numbers start at 0.1.0.

## Tabs and panes

| Area | RustyFiles | Speed Fileman |
|---|---|---|
| Tab sets | One tab list; a tab holds one or two panes | **Each pane has its own tabs and its own active tab** |
| Tab strip | One horizontal strip | **One strip per pane, horizontal or vertical** (a setting; **vertical on a fresh install**, existing settings keep their layout) |
| Dual pane | Off until turned on | **Opens in dual pane on a fresh install**, with Favourites and To Do on the first pane and Home on the second |
| Tab names | Folder name | **Rename a tab**; the custom label is kept in the session |
| Locked tabs | None | **Lock a tab**: close, close-others and navigation skip it |
| Groups and separators | None | **Tab groups** (named, collapsible) and **separators**, each with its own **colour** |
| Moving tabs | Within the strip | Drag a tab **between the two panes** |

## New pages and tools

- **Favourites tab.** A page of links to files and folders, shared by all tabs and panes. A missing target is shown dimmed. Opening a folder uses a new tab beside the page. The sidebar pins stay.
- **To Do tab and pop-up window.** Tasks nest three levels deep, with status (Not started, In progress, Blocked, Done), priority, due date, tags, notes and file or folder links. Done tasks move to an archive that can restore them. A fresh install starts with a **sample list** that shows the tree and every column.
- **Profiles.** Each profile has its own settings, tabs, favourites and recent folders. The Default profile keeps the original locations, so upgrading loses nothing.
- **Saved layouts, tags and quick search** are kept as their own files and are part of backups.
- **Type-to-filter.** Typing in a folder filters its listing live.

## Settings, backup and updates

- **Export and import of everything.** One `.sfbackup` file holds settings, tab groups, separators, colours, To Do, tags, layouts, quick search, DirectLook settings and folder history. The import dialog lets you pick the parts to restore. A "before-import" safety backup is written first. See `directives/backup_export_import.md`.
- **Self-hosted, delta-only updates.** Updates come from a static feed on our own server (Velopack). After the first release the app downloads only the delta package when it is smaller than the full one. Releases are published with one command: `node scripts/publish-update.js "notes"`. See `directives/publish_update.md`.
- **Installer.** A Windows Setup.exe built with Velopack.
- **Floating Card** is the default transfer-progress display (Settings, Advanced).
- **Add-ons page removed** from Settings, and the add-on manifest is no longer shipped.
- **About page** names the developer of this version and links to its repository.

## What was removed

The macOS port, winget packaging, the add-on manifest and the forum screenshots are not part of this fork. Speed Fileman targets Windows x64 only.

## Housekeeping

- Compiler warnings cleaned up; unused dependencies dropped.
- A single `main` branch; scratch files stay in the ignored `.tmp/` folder.
