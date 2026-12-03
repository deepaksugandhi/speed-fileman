# To Do tab: design (2026-12-03)

Repo: `fileman2-tabs`, branch `feature/per-pane-tabs`. Status: design approved in chat; spec awaiting review.

## Goal
A To Do manager inside the file manager. One tab, placeable in either pane. A popup modal gives more room, and closing it returns to the tab. Tasks nest 3 levels deep (task, subtask, sub-subtask). Each task has a status dropdown. Marking Done archives it. An archive view allows restore or delete.

## Data (`todo.rs`, plain Rust, no UI)
```
Task { id, title, status, notes, due: Option<date>, priority: Low|Med|High,
       tags: Vec<String>, links: Vec<PathBuf>, children: Vec<Task>, archived_at: Option<timestamp> }
```
- Statuses: Not started, In progress, Blocked, Done. Done sets `archived_at` and moves the task to the archive.
- Nested tree, depth capped at 3. Drops or adds that exceed the cap are rejected.
- Stored in `todo.json` beside `settings.toml` (not in Settings). Loaded once into a global. Atomic write (temp file, then rename) on each change, then `cx.refresh_windows()`. `serde_json` is already a dependency.
- Parent marked Done: its whole subtree is archived, with one confirm prompt if open subtasks exist. Restoring a parent restores its subtree. Restoring a subtask whose parent is archived puts it at the top level.

## Tab (`todo_view.rs`)
- New `Location::Todo` (`rf-core/src/history.rs`, next to Favourites). Also needs: session string `rustyfiles:todo` (`workspace.rs` session_text/session_place), `from_shell_name`, title and icon (`folder_view.rs`), render dispatch, sidebar entry, `GoTodo` action and palette command.
- Single instance: opening To Do focuses the existing tab.
- Moves between panes with the existing tab drag, `move_tab_across`, and the tab menu "move to other pane".

## Modal
- `TodoModal` entity held on `Workspace` (pattern: `search_modal.rs`, `open_search_modal`). Header has an Expand button. Esc or the close button dismisses.
- While the modal is open the tab shows an "Open in popup" placeholder, so there is only one live view. Closing the modal returns to the tab, which never moved.

## Row UI
- Collapse arrow, title, status `Select` dropdown (gpui-component, not yet used in the app), priority chip, due date, tag chips, link count.
- Inline `Input` for the title. Detail pane or popover for notes (`Textarea`), due date (typed YYYY-MM-DD; the date picker can come later), tags, and links.
- Links: drop files or folders onto a task (as Favourites does); click to open.
- Header: Active and Archived tabs, search box, Add task. Archive view rows have Restore and Delete forever.

## Drag and drop (new code)
- `TaskDrag { id }` payload with `on_drag`, `drag_over` and `on_drop`.
- Zone from the pointer's vertical position on the target row: top quarter = before, bottom quarter = after, middle half = become its child. Show a line or highlight.
- Reject the drop if it exceeds depth 3, or if the target is the dragged task or one of its descendants. One tree operation, then save.

## Testing
Unit tests in `todo.rs`: depth cap, move (including cycle rejection), archive and restore (including orphan restore), JSON round-trip. The UI is checked by hand.

## Not included (deferred, to be rethought later)
- Recurring tasks (daily or weekly repeat, regenerate on completion).
- Reminders and notifications (due-date alerts, toast or tray).
- Sync or sharing across machines or accounts (the file is local only).
- Date picker widget (typed date only at first).
- Not decided: keyboard shortcuts beyond Esc, bulk actions, undo, import and export.
