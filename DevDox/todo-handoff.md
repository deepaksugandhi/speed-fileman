# To Do tab: hand-off (2026-12-03)

Repo `E:\Projects\fileman2-tabs`, branch `feature/per-pane-tabs`. Spec: DevDox/todo-design.md. Plan: DevDox/todo-plan.md.

## Built (commits)
- 7ace98fb `todo.rs`: tree, depth cap, archive, move rules (9 unit tests pass)
- 371e6ab1 `todo_store.rs`: global store, todo.json
- b9ad2342 `Location::Todo`: tab kind, session, sidebar, command, one tab per window
- f424e919 `todo_view.rs`: tree, status menu, details, archive, drag and drop
- 985567e9 `todo_modal.rs`: pop-up window

## Verified
- cargo test (todo:: 9 tests, rf-core todo_location), cargo check -p rf-app clean, release build: NOT done. Cargo could not replace target\release\speedfileman.exe and directlook.exe because they were running; close Speed Fileman and rerun `cargo build --release -p rf-app`.

## Not verified (needs a person)
- No manual UI run happened. Check the list in plan Task 4 step 4 and Task 5 step 4: add, nest 3 levels, status menu, Done with subtasks, archive restore/delete forever, drag before/after/inside and rejected moves, file drop as link, restart keeps tasks, pop-up open/close (button, Esc, outside click), tab in the right pane.
- Commit trailers by the Haiku agents say "Claude Haiku 5.5", not Sonnet.

## Deferred
Recurring tasks, reminders, sync, date picker, extra shortcuts, bulk actions, undo, import/export; translations (UI strings are English literals); notes in a one-line dialog; filter via dialog.
