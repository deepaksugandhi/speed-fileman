# Note: T7a — typing filters the folder automatically (any character)

Date: 2026-11-29. Branch: `feature/t6-window-title` (off `main`). Task source: `DevDox/Plan_Remaining_Ports.md`, T7a.

## What changed
Type-to-filter was gated behind the `Settings → "Typing filters this folder"` option (`type_to_filter`).
That gate is removed, so **any character typed in a focused folder list now filters the folder by name
automatically** — the letters go to the filter bar and narrow the list immediately. This matches the
request that "just typing anything should implement the live filtering automatically" (not just `*`, and
no setting toggle required).

The behaviour itself already existed via `FolderEvent::StartFilter` (`workspace.rs:1335`): open the bar,
accumulate text, focus it, apply the query. Only the opt-in gate was removed.

## Files
- `crates/rf-app/src/folder_view.rs` — `on_typeahead`: dropped the `cx.global::<Settings>().type_to_filter`
  condition from the filter branch (was line ~4292). Guards kept: non-empty, non-control char; real folder
  path only (`self.location().path().is_some()`, shell places like Control Panel are not filtered); not a picker.

Event scoping is unchanged and safe: `on_key_down` lives on the FolderView element (folder_view.rs:7249), so it
only fires when the list has focus. Focused inputs — address bar, search box, rename — capture their own keys and
do not reach this handler, so text editing there is unaffected.

## Build / test
- `cargo check -p rf-app`: **passes** (Finished dev profile in ~5s). Only warning is the pre-existing unused
  workspace dependency `natord` (present on baseline; unrelated).
- No new unit test: this behaviour is tied to GPUI key events and needs a full FolderView + event harness. The
  existing folder_view tests are pure-data (column order, tooltip size, names) and don't cover type-ahead.

## Manual checklist (for the user to run on a real PC)
1. Open a folder with many files. Type letters in the list → the folder filters by name live (works even if
   Settings → "Typing filters this folder" is OFF).
2. Backspace in the filter bar clears toward empty; Esc closes the bar and clears the filter (existing behaviour).
3. Type in the address bar (`Ctrl+L`), the search box, and during a rename — those still edit text and do NOT
   trigger filtering / do not steal focus to the filter bar.
4. Shell places (Control Panel, network) are not filtered by typing.

## Open issues / follow-ups
- **Resolved (user choice): `type_to_filter` is now a functional opt-out, not inert.** The gate was kept and the
  default flipped `false → true` (`settings.rs`). So: on by default = automatic filtering; toggling it OFF opts out
  to type-ahead selection. Existing users who had `type_to_filter: false` in their config keep that choice (serde reads
  it); only fresh installs get auto-filter on. The existing Settings label/description ("…when off, typing selects the
  item whose name starts with those letters") already described this and was left unchanged — no i18n churn.
- Original T7a also listed `*` focusing the filter box and Esc clearing — not implemented here; the request was
  redirected to "any character filters automatically", which supersedes the `*` special case. Esc-clear already
  works (see checklist item 2).

## Notes for parallel agents / merge
- This branch also carries the T6 title work, but T6 is already implemented on `main` (commit 47bb3650), so this
  branch's only real change is the one line above. Consider squashing to a single focused commit or dropping this
  branch and making the edit on a clean `feature/t7a-*` branch before merge.
