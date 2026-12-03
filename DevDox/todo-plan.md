# To Do Tab Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A To Do manager inside Speed Fileman: one tab (`Location::Todo`) that lives in either pane, a pop-up window for more room, three task levels, a status dropdown per task (Done archives), an archive with restore/delete, and drag-and-drop reorder and re-parent.

**Architecture:** Pure logic in `todo.rs` (tree, depth cap, archive, move; unit-tested). `todo_store.rs` keeps one global `Store` and writes `todo.json` after each change. `todo_view.rs` is a gpui entity drawn as the tab's content and inside `todo_modal.rs`. The tab kind follows `Location::Favourites`.

**Tech Stack:** Rust, gpui (via gpui_kit / gpui-component), serde_json and chrono (both already rf-app dependencies).

**Spec:** `DevDox/todo-design.md` (repo `E:\Projects\fileman2-tabs`, branch `feature/per-pane-tabs`).

## Global Constraints

- Work in `E:\Projects\fileman2-tabs`, branch `feature/per-pane-tabs`. Commit only the files of the task (the tree has other uncommitted work: use `git add <files>`, never `git add -A`).
- Depth is capped at 3 (`todo::MAX_DEPTH`). Statuses: Not started, In progress, Blocked, Done. Done archives the task with its subtree.
- Tasks live in `todo.json` beside `settings.toml` (profile folder), not in `Settings`.
- Commit messages end with: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`
- Keep command output short (pipe through `tail -n 40`). The UI strings are plain English literals for now (see Deferred).
- **Verification honesty:** Task 1's code was compiled and tested in a scratch crate (9 tests pass). The code in Tasks 2-5 follows APIs seen in this repo but was **not compiled**. Expect small compile fixes (icon names, event-position accessors); fix them, do not change the design.

## File Structure

- Create `crates/rf-app/src/todo.rs`: data and rules, no UI.
- Create `crates/rf-app/src/todo_store.rs`: global store and file.
- Create `crates/rf-app/src/todo_view.rs`: the page (tree, archive, menus, drag and drop).
- Create `crates/rf-app/src/todo_modal.rs`: the pop-up window.
- Modify `crates/rf-core/src/history.rs`, `crates/rf-app/src/{lib.rs, workspace.rs, folder_view.rs, actions.rs, command_palette.rs}`.

---

### Task 1: Task tree logic (`todo.rs`)

**Files:**
- Create: `crates/rf-app/src/todo.rs`
- Modify: `crates/rf-app/src/lib.rs` (add `mod todo;` after `mod favourites_view;`, line 42)

**Interfaces:**
- Produces: `Task`, `Store` (`add`, `set_status`, `archive_task`, `restore`, `delete`, `move_task`, `move_to_end`, `open_descendants`, `get`, `task_mut`, `from_json`, `to_json`, pub fields `tasks`, `archive`), `Status`, `Priority`, `Zone`, `MAX_DEPTH`, `parse_due`, `parse_tags`, `matches`, `flatten`, `find`.

- [ ] **Step 1: Create `crates/rf-app/src/todo.rs` with exactly this content** (it includes its 9 tests: depth cap, move before/after/inside, cycle and depth rejection, archive and restore, orphan restore, delete, JSON round trip, due/search, flatten)

~~~rust
//! The To Do list's data and rules, without any UI: tasks nest up to [MAX_DEPTH] levels, a task marked Done goes to the archive
//! (with its subtree), and the archive can restore or delete. The view (todo_view.rs) and the file (todo_store.rs) sit on top of this.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Task, subtask, sub-subtask.
pub const MAX_DEPTH: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Status {
    #[default]
    NotStarted,
    InProgress,
    Blocked,
    Done,
}

impl Status {
    pub const ALL: [Status; 4] = [Status::NotStarted, Status::InProgress, Status::Blocked, Status::Done];
    pub fn label(self) -> &'static str {
        match self {
            Status::NotStarted => "Not started",
            Status::InProgress => "In progress",
            Status::Blocked => "Blocked",
            Status::Done => "Done",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Priority {
    Low,
    #[default]
    Medium,
    High,
}

impl Priority {
    pub const ALL: [Priority; 3] = [Priority::Low, Priority::Medium, Priority::High];
    pub fn label(self) -> &'static str {
        match self {
            Priority::Low => "Low",
            Priority::Medium => "Medium",
            Priority::High => "High",
        }
    }
}

/// Where a dragged task lands relative to the task it is dropped on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Before,
    After,
    Inside,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub status: Status,
    pub notes: String,
    /// "YYYY-MM-DD" (see [parse_due]).
    pub due: Option<String>,
    pub priority: Priority,
    pub tags: Vec<String>,
    pub links: Vec<PathBuf>,
    pub children: Vec<Task>,
    /// Unix seconds; set only on a task in the archive.
    pub archived_at: Option<i64>,
    /// The parent a task had when it was archived, so a restore can put it back.
    pub origin_parent: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    next_id: u64,
    pub tasks: Vec<Task>,
    /// Archived tasks, each with the subtree it had when archived.
    pub archive: Vec<Task>,
}

/// "" is no date; anything else must be a real YYYY-MM-DD date.
pub fn parse_due(s: &str) -> Result<Option<String>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").map(|d| Some(d.format("%Y-%m-%d").to_string())).map_err(|_| "Use the form YYYY-MM-DD".to_string())
}

/// Tags typed as "a, b ,c" become ["a","b","c"] (empty ones dropped, no repeats).
pub fn parse_tags(s: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for t in s.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        if !v.iter().any(|x| x.eq_ignore_ascii_case(t)) {
            v.push(t.to_string());
        }
    }
    v
}

/// Does the task match the search text (title, notes or a tag, any case)?
pub fn matches(t: &Task, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    q.is_empty() || t.title.to_lowercase().contains(&q) || t.notes.to_lowercase().contains(&q) || t.tags.iter().any(|g| g.to_lowercase().contains(&q))
}

fn height(t: &Task) -> usize {
    1 + t.children.iter().map(height).max().unwrap_or(0)
}

fn count_descendants(t: &Task) -> usize {
    t.children.iter().map(|c| 1 + count_descendants(c)).sum()
}

pub fn find(list: &[Task], id: u64) -> Option<&Task> {
    list.iter().find_map(|t| if t.id == id { Some(t) } else { find(&t.children, id) })
}

fn find_mut(list: &mut [Task], id: u64) -> Option<&mut Task> {
    for t in list.iter_mut() {
        if t.id == id {
            return Some(t);
        }
        if let Some(f) = find_mut(&mut t.children, id) {
            return Some(f);
        }
    }
    None
}

/// The 1-based level of the task (1 = top level), "level" being the level of the list it is looked for in.
fn level_of(list: &[Task], id: u64, level: usize) -> Option<usize> {
    list.iter().find_map(|t| if t.id == id { Some(level) } else { level_of(&t.children, id, level + 1) })
}

/// Takes the task out of the tree; also says which task was its parent.
fn take(list: &mut Vec<Task>, id: u64, parent: Option<u64>) -> Option<(Task, Option<u64>)> {
    if let Some(i) = list.iter().position(|t| t.id == id) {
        return Some((list.remove(i), parent));
    }
    for t in list.iter_mut() {
        let pid = t.id;
        if let Some(r) = take(&mut t.children, id, Some(pid)) {
            return Some(r);
        }
    }
    None
}

fn insert(list: &mut Vec<Task>, target: u64, zone: Zone, t: Task) -> Result<(), Task> {
    if let Some(i) = list.iter().position(|x| x.id == target) {
        match zone {
            Zone::Before => list.insert(i, t),
            Zone::After => list.insert(i + 1, t),
            Zone::Inside => list[i].children.push(t),
        }
        return Ok(());
    }
    let mut t = t;
    for c in list.iter_mut() {
        match insert(&mut c.children, target, zone, t) {
            Ok(()) => return Ok(()),
            Err(back) => t = back,
        }
    }
    Err(t)
}

impl Store {
    pub fn from_json(s: &str) -> Store {
        serde_json::from_str(s).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn get(&self, id: u64) -> Option<&Task> {
        find(&self.tasks, id).or_else(|| find(&self.archive, id))
    }

    pub fn task_mut(&mut self, id: u64) -> Option<&mut Task> {
        find_mut(&mut self.tasks, id)
    }

    /// Adds a task at the top level (parent None) or under a parent; refused when the parent is already on the last level.
    pub fn add(&mut self, parent: Option<u64>, title: &str) -> Result<u64, String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("A task needs a title".into());
        }
        if let Some(p) = parent {
            let level = level_of(&self.tasks, p, 1).ok_or("No such task")?;
            if level >= MAX_DEPTH {
                return Err("Tasks nest three levels deep at most".into());
            }
        }
        self.next_id += 1;
        let t = Task { id: self.next_id, title: title.to_string(), ..Task::default() };
        match parent {
            None => self.tasks.push(t),
            Some(p) => find_mut(&mut self.tasks, p).expect("checked above").children.push(t),
        }
        Ok(self.next_id)
    }

    /// Done archives the task (see [Store::archive_task]); the other statuses just set it.
    pub fn set_status(&mut self, id: u64, s: Status, now: i64) -> Result<(), String> {
        if s == Status::Done {
            return self.archive_task(id, now);
        }
        self.task_mut(id).ok_or("No such task")?.status = s;
        Ok(())
    }

    /// How many subtasks a task has (what a "mark Done" would archive with it).
    pub fn open_descendants(&self, id: u64) -> usize {
        find(&self.tasks, id).map_or(0, count_descendants)
    }

    /// The task and its whole subtree go to the archive.
    pub fn archive_task(&mut self, id: u64, now: i64) -> Result<(), String> {
        let (mut t, parent) = take(&mut self.tasks, id, None).ok_or("No such task")?;
        t.status = Status::Done;
        t.archived_at = Some(now);
        t.origin_parent = parent;
        self.archive.push(t);
        Ok(())
    }

    /// Back from the archive with its subtree: under the parent it had when that is still an active task with room for it,
    /// at the top level otherwise.
    pub fn restore(&mut self, id: u64) -> Result<(), String> {
        let i = self.archive.iter().position(|t| t.id == id).ok_or("Not in the archive")?;
        let mut t = self.archive.remove(i);
        t.archived_at = None;
        t.status = Status::NotStarted;
        let parent = t.origin_parent.take();
        if let Some(p) = parent {
            if let Some(level) = level_of(&self.tasks, p, 1) {
                if level + height(&t) <= MAX_DEPTH {
                    find_mut(&mut self.tasks, p).expect("level found").children.push(t);
                    return Ok(());
                }
            }
        }
        self.tasks.push(t);
        Ok(())
    }

    /// Removes a task for good: from the archive, or (with its subtree) from the active tree.
    pub fn delete(&mut self, id: u64) -> Result<(), String> {
        if let Some(i) = self.archive.iter().position(|t| t.id == id) {
            self.archive.remove(i);
            return Ok(());
        }
        take(&mut self.tasks, id, None).map(|_| ()).ok_or_else(|| "No such task".to_string())
    }

    /// Drag and drop: the task goes before, after or inside the target. Refused when the target is the task itself or in its
    /// subtree, or when the subtree would end up deeper than [MAX_DEPTH].
    pub fn move_task(&mut self, id: u64, target: u64, zone: Zone) -> Result<(), String> {
        if id == target {
            return Err("A task cannot go into itself".into());
        }
        let moving = find(&self.tasks, id).ok_or("No such task")?;
        if find(&moving.children, target).is_some() {
            return Err("A task cannot go into its own subtasks".into());
        }
        let h = height(moving);
        let tlevel = level_of(&self.tasks, target, 1).ok_or("No such target")?;
        let new_level = if zone == Zone::Inside { tlevel + 1 } else { tlevel };
        if new_level + h - 1 > MAX_DEPTH {
            return Err("Tasks nest three levels deep at most".into());
        }
        let (t, _) = take(&mut self.tasks, id, None).expect("found above");
        insert(&mut self.tasks, target, zone, t).map_err(|_| "No such target".to_string())
    }

    /// Drag and drop onto the empty space: the task becomes the last top-level one.
    pub fn move_to_end(&mut self, id: u64) -> Result<(), String> {
        let (t, _) = take(&mut self.tasks, id, None).ok_or("No such task")?;
        self.tasks.push(t);
        Ok(())
    }
}

/// The rows the list shows, as (level, task) in order. The subtasks of a collapsed task are left out. With a search text a task shows when
/// it or one of its subtasks matches, and everything is open.
pub fn flatten<'a>(list: &'a [Task], collapsed: &std::collections::HashSet<u64>, q: &str) -> Vec<(usize, &'a Task)> {
    fn subtree_matches(t: &Task, q: &str) -> bool {
        matches(t, q) || t.children.iter().any(|c| subtree_matches(c, q))
    }
    fn walk<'a>(list: &'a [Task], collapsed: &std::collections::HashSet<u64>, q: &str, level: usize, out: &mut Vec<(usize, &'a Task)>) {
        for t in list {
            if !q.is_empty() && !subtree_matches(t, q) {
                continue;
            }
            out.push((level, t));
            if q.is_empty() && collapsed.contains(&t.id) {
                continue;
            }
            walk(&t.children, collapsed, q, level + 1, out);
        }
    }
    let mut v = Vec::new();
    walk(list, collapsed, q.trim(), 1, &mut v);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Store, u64, u64, u64, u64) {
        // a { b { c } }, d
        let mut s = Store::default();
        let a = s.add(None, "a").unwrap();
        let b = s.add(Some(a), "b").unwrap();
        let c = s.add(Some(b), "c").unwrap();
        let d = s.add(None, "d").unwrap();
        (s, a, b, c, d)
    }

    #[test]
    fn depth_is_capped_at_three() {
        let (mut s, _, _, c, _) = sample();
        assert!(s.add(Some(c), "too deep").is_err());
        assert!(s.add(None, "  ").is_err());
    }

    #[test]
    fn move_before_after_inside() {
        let (mut s, a, _, _, d) = sample();
        s.move_task(d, a, Zone::Before).unwrap();
        assert_eq!(s.tasks.iter().map(|t| t.id).collect::<Vec<_>>(), vec![d, a]);
        s.move_task(d, a, Zone::After).unwrap();
        assert_eq!(s.tasks.iter().map(|t| t.id).collect::<Vec<_>>(), vec![a, d]);
        s.move_task(d, a, Zone::Inside).unwrap();
        assert_eq!(s.tasks.len(), 1);
        assert_eq!(s.tasks[0].children.last().unwrap().id, d);
    }

    #[test]
    fn move_rejects_cycles_and_depth() {
        let (mut s, a, b, c, d) = sample();
        assert!(s.move_task(a, a, Zone::Inside).is_err());
        assert!(s.move_task(a, c, Zone::Inside).is_err()); // into its own subtree
        assert!(s.move_task(a, d, Zone::Inside).is_err()); // a's subtree is 3 deep: d's child level 2 -> 4 levels
        assert!(s.move_task(d, c, Zone::Inside).is_err()); // c is on level 3
        assert!(s.move_task(d, c, Zone::After).is_ok()); // beside c: still level 3
        assert!(s.move_task(c, a, Zone::After).is_ok()); // c up to the top level
        assert_eq!(s.tasks.iter().map(|t| t.id).collect::<Vec<_>>(), vec![a, c]);
        assert_eq!(find(&s.tasks, b).unwrap().children.len(), 1); // d is now b's child
    }

    #[test]
    fn done_archives_the_subtree_and_restore_brings_it_back() {
        let (mut s, a, b, c, _) = sample();
        assert_eq!(s.open_descendants(a), 2);
        s.set_status(b, Status::Done, 100).unwrap();
        assert!(find(&s.tasks, b).is_none() && find(&s.tasks, c).is_none());
        assert_eq!(s.archive[0].archived_at, Some(100));
        assert_eq!(s.archive[0].children.len(), 1);
        s.restore(b).unwrap();
        let a_task = find(&s.tasks, a).unwrap();
        assert_eq!(a_task.children[0].id, b);
        assert_eq!(a_task.children[0].children[0].id, c);
        assert_eq!(a_task.children[0].status, Status::NotStarted);
        assert!(s.archive.is_empty());
    }

    #[test]
    fn restore_with_archived_parent_goes_to_the_top() {
        let (mut s, a, b, _, d) = sample();
        s.archive_task(b, 1).unwrap();
        s.archive_task(a, 2).unwrap();
        s.restore(b).unwrap();
        assert_eq!(s.tasks.iter().map(|t| t.id).collect::<Vec<_>>(), vec![d, b]);
    }

    #[test]
    fn status_changes_and_delete() {
        let (mut s, a, _, _, d) = sample();
        s.set_status(a, Status::Blocked, 0).unwrap();
        assert_eq!(s.get(a).unwrap().status, Status::Blocked);
        s.archive_task(d, 5).unwrap();
        s.delete(d).unwrap();
        assert!(s.archive.is_empty());
        s.delete(a).unwrap();
        assert!(s.tasks.is_empty());
        assert!(s.delete(a).is_err());
    }

    #[test]
    fn json_round_trip_keeps_ids_going() {
        let (mut s, _, b, _, _) = sample();
        s.task_mut(b).unwrap().tags = parse_tags("x, y,,X");
        s.task_mut(b).unwrap().due = parse_due("2026-12-31").unwrap();
        let mut back = Store::from_json(&s.to_json());
        assert_eq!(back.tasks, s.tasks);
        assert_eq!(back.task_mut(b).unwrap().tags, vec!["x", "y"]);
        let e = back.add(None, "e").unwrap();
        assert!(find(&s.tasks, e).is_none(), "ids must not repeat");
        assert!(Store::from_json("not json").tasks.is_empty());
    }

    #[test]
    fn flatten_collapse_and_search() {
        let (s, a, b, c, d) = sample();
        let ids = |v: Vec<(usize, &Task)>| v.into_iter().map(|(l, t)| (l, t.id)).collect::<Vec<_>>();
        assert_eq!(ids(flatten(&s.tasks, &Default::default(), "")), vec![(1, a), (2, b), (3, c), (1, d)]);
        let closed: std::collections::HashSet<u64> = [a].into_iter().collect();
        assert_eq!(ids(flatten(&s.tasks, &closed, "")), vec![(1, a), (1, d)]);
        assert_eq!(ids(flatten(&s.tasks, &closed, "c")), vec![(1, a), (2, b), (3, c)]); // a search opens everything
    }

    #[test]
    fn due_and_search() {
        assert_eq!(parse_due("").unwrap(), None);
        assert!(parse_due("2026-13-40").is_err());
        let t = Task { title: "Pay tax".into(), tags: vec!["Money".into()], ..Task::default() };
        assert!(matches(&t, "tax") && matches(&t, "MONEY") && matches(&t, "") && !matches(&t, "zzz"));
    }
}
~~~

- [ ] **Step 2: Register the module.** In `crates/rf-app/src/lib.rs` add `mod todo;` after `mod favourites_view;`.

- [ ] **Step 3: Run the tests**

~~~bash
cargo test -p rf-app todo:: 2>&1 | tail -n 20
~~~
Expected: `test result: ok. 9 passed` (a first build of rf-app can take several minutes; unused-code warnings are fine at this point).

- [ ] **Step 4: Commit**

~~~bash
git add crates/rf-app/src/todo.rs crates/rf-app/src/lib.rs
git commit -m "To Do: the task tree, archive and move rules" -m "Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
~~~

---

### Task 2: The store and its file (`todo_store.rs`)

**Files:**
- Create: `crates/rf-app/src/todo_store.rs`
- Modify: `crates/rf-app/src/lib.rs` (module line; `init` call after line 924 `cx.set_global(settings::Settings::load());`)

**Interfaces:**
- Consumes: `todo::Store`.
- Produces: `todo_store::init(&mut App)`, `todo_store::read(&App, FnOnce(&Store)->R) -> R`, `todo_store::update(&mut App, FnOnce(&mut Store))` (saves and redraws all windows), `todo_store::now() -> i64`.

- [ ] **Step 1: Create `crates/rf-app/src/todo_store.rs`**

~~~rust
//! The To Do list's file and its place in the app: one global [Store], read at start, written after every change (a small file, so the
//! write is on the calling thread: no two writes can race).

use std::path::PathBuf;

use gpui::{App, Global};

use crate::todo::Store;

struct TodoGlobal(Store);
impl Global for TodoGlobal {}

/// todo.json next to settings.toml, in the active profile's folder.
fn path() -> Option<PathBuf> {
    let dir = crate::settings::app_dir()?;
    Some(crate::profiles::dir_for(&dir, &crate::profiles::active_id()).join("todo.json"))
}

/// Reads the file (a missing or broken one gives an empty list). Call once at start-up.
pub fn init(cx: &mut App) {
    let store = path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Store::from_json(&t)).unwrap_or_default();
    cx.set_global(TodoGlobal(store));
}

pub fn read<R>(cx: &App, f: impl FnOnce(&Store) -> R) -> R {
    f(&cx.global::<TodoGlobal>().0)
}

/// Changes the list, writes it (temp file, then rename, so a crash cannot leave half a file) and redraws every window.
pub fn update(cx: &mut App, f: impl FnOnce(&mut Store)) {
    cx.update_global::<TodoGlobal, _>(|g, _| f(&mut g.0));
    if let Some(p) = path() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, cx.global::<TodoGlobal>().0.to_json()).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
    cx.refresh_windows();
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
~~~

- [ ] **Step 2: Wire it.** In `lib.rs` add `mod todo_store;` next to `mod todo;`, and directly after `cx.set_global(settings::Settings::load());` add `todo_store::init(cx);`.

- [ ] **Step 3: Check it compiles**

~~~bash
cargo check -p rf-app 2>&1 | grep -E '^error' -A6 | head -n 30
~~~
Expected: no `error` lines. If `profiles::dir_for` / `active_id` differ from `settings::path()` (settings.rs:1505), copy that function's exact calls.

- [ ] **Step 4: Commit** `git add crates/rf-app/src/todo_store.rs crates/rf-app/src/lib.rs`, message "To Do: the global store and todo.json".

---

### Task 3: `Location::Todo` plumbing (tab kind, session, sidebar, command)

**Files:**
- Modify: `crates/rf-core/src/history.rs` (enum line 25, `from_shell_name` line 44, parent arm lines 106-108, `title` line 127, tests module line 313)
- Modify: `crates/rf-app/src/workspace.rs` (`session_text` ~542; `open_tab` ~1865; `GoFavourites` handler ~7691; sidebar ~5966)
- Modify: `crates/rf-app/src/folder_view.rs` (`tab_icon` ~1214; render dispatch ~7133)
- Modify: `crates/rf-app/src/actions.rs` (line 76), `crates/rf-app/src/command_palette.rs` (line 53)

**Interfaces:**
- Produces: `Location::Todo`, session text `rustyfiles:todo`, action `GoTodo`.

- [ ] **Step 1: Failing test.** Append to `crates/rf-core/src/history.rs`:

~~~rust
#[cfg(test)]
mod todo_location_tests {
    use super::*;

    #[test]
    fn todo_location_round_trips_and_has_a_title() {
        assert_eq!(Location::from_shell_name("rustyfiles:todo"), Some(Location::Todo));
        assert_eq!(Location::Todo.title(), "To Do");
        assert_eq!(Location::Todo.parent(), Some(Location::Home));
    }
}
~~~
Run `cargo test -p rf-core todo_location 2>&1 | tail -n 8`. Expected: compile error, no variant `Todo`. (If `parent` is not the name of the method containing the parent arm at lines 98-110, use that method's real name.)

- [ ] **Step 2: Add the variant in rf-core.** In `history.rs`:
  - after `Favourites,` (line 25) add `/// The To Do page: tasks in three levels with an archive (see rf-app \`todo\`).` and `Todo,`
  - after `"rustyfiles:favourites" => Some(Location::Favourites),` add `"rustyfiles:todo" => Some(Location::Todo),`
  - change `| Location::Favourites => {` to `| Location::Favourites | Location::Todo => {`
  - after `Location::Favourites => "Favourites".into(),` add `Location::Todo => "To Do".into(),`
  Run the test again. Expected: PASS.

- [ ] **Step 3: Make rf-app compile with it.**
  - `workspace.rs` `session_text`: after the Favourites line add `Location::Todo => "rustyfiles:todo".into(),`
  - `folder_view.rs` `tab_icon`: after `Location::Favourites => L::Star,` add `Location::Todo => L::CircleCheck,`
  - `folder_view.rs` render dispatch, after the Favourites arm (~7133) add a stub (replaced in Task 4):
    `Location::Todo => div().p_6().child("To Do").into_any_element(),`
  - Run `cargo check -p rf-app 2>&1 | grep -E '^error' -A8 | head -n 40` and add `Location::Todo` to every other non-exhaustive `match` the compiler reports, behaving like `Location::Favourites` there. For the three folder-less checks in `workspace.rs` (lines ~1761, 3473, 3826: `matches!(..., Location::Favourites)`) read each and extend it with `| Location::Todo` where it means "this tab has no folder" (the file-drop hint at ~3673 and ~3946 stays Favourites-only).
  - If `L::CircleCheck` does not exist: `rg -n -i "check|list" ~/.cargo/registry/src/*/gpui-component-0.9.0/src/icon.rs | head` and use any existing check-like icon, using the same one everywhere below.

- [ ] **Step 4: One tab per window.** In `workspace.rs` `open_tab` change both `Location::Settings | Location::RecycleBin` to `Location::Settings | Location::RecycleBin | Location::Todo` (the comment above it explains the rule: a second request focuses the tab that is there).

- [ ] **Step 5: Action, palette, sidebar.**
  - `actions.rs`: after `GoFavourites,` add `GoTodo,`
  - `command_palette.rs`: after the Favourites `cmd!` add `cmd!("To Do", "", L::CircleCheck, GoTodo),`
  - `workspace.rs`, next to the `GoFavourites` handler (~7691): `.on_action(cx.listener(|this, _: &GoTodo, window, cx| this.open_tab(Location::Todo, window, cx)))`
  - `workspace.rs` sidebar: directly after the `"sb-favourites"` `sidebar_item` call add a copy with `"sb-todo".into()`, `L::CircleCheck`, `"To Do".into()`, `Location::Todo`, `cur == Location::Todo`.

- [ ] **Step 6: Verify and commit.** `cargo check -p rf-app 2>&1 | grep -E '^error' | head` → none; `cargo test -p rf-core 2>&1 | tail -n 4` → ok. Commit rf-core, rf-app files touched; message "To Do: Location::Todo, sidebar entry, command, one tab per window".

---

### Task 4: The page (`todo_view.rs`): tree, status dropdown, details, archive, drag and drop

**Files:**
- Create: `crates/rf-app/src/todo_view.rs`
- Modify: `crates/rf-app/src/lib.rs` (`mod todo_view;`), `crates/rf-app/src/folder_view.rs` (struct field ~893 + init ~1133, `FolderEvent` ~331, render arm), `crates/rf-app/src/workspace.rs` (event arm ~1818, added in Task 5)

**Interfaces:**
- Consumes: `todo::{Store, Task, Status, Priority, Zone, MAX_DEPTH, flatten, matches, parse_due, parse_tags}`, `todo_store::{read, update, now}`, `prompt::{show, notice, Button, Kind}`, `fluent_menu::{show, Menu, Item, MenuIcon}`.
- Produces: `todo_view::TodoView::new(popup: bool)`, `todo_view::TodoEvent::{Expand, Close}`, `todo_view::TaskDrag`.

Behaviour in this file (matches the spec): header with Active / Archived tabs, Filter, Add task, pop-out button. Each row: fold arrow, status icon (click → menu of the four statuses; Done archives, asking first when there are subtasks), title, priority (click → menu), due date, tag chips, link chips (click opens; files dropped on a row become links), "…" and right-click menu (Add subtask, Rename, Notes, Due date, Tags, Add link, Remove link, Delete). Archived tab: Restore, Delete forever. Drag a row: top quarter = before, bottom quarter = after, middle half = inside; drop below the rows = last top-level; refused moves show a notice.

- [ ] **Step 1: Create `crates/rf-app/src/todo_view.rs`**

~~~rust
//! The To Do page (Location::Todo, also shown in the pop-up window): the task tree with a status menu on every row, an Archived list,
//! and drag and drop to reorder tasks or move them under another task. State that belongs to the view (what is folded, the search text,
//! which list is shown) lives here; the tasks live in todo_store.

use std::collections::HashSet;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::*;

use crate::fluent_menu::{self, Item, Menu, MenuIcon};
use crate::prompt::{self, Button, Kind};
use crate::theme::Palette;
use crate::todo::{self, MAX_DEPTH, Priority, Status, Task, Zone};
use crate::todo_store;

/// What a dragged row carries.
#[derive(Clone)]
pub struct TaskDrag {
    pub id: u64,
    pub title: String,
}

/// The small label that follows the pointer while a row is dragged.
impl Render for TaskDrag {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        div().px_3().py_1().rounded(crate::theme::RADIUS).bg(p.accent).text_color(p.text).text_sm().child(self.title.clone())
    }
}

pub enum TodoEvent {
    /// The header's pop-out button: the workspace shows the pop-up window.
    Expand,
    /// The pop-up's close button.
    Close,
}

pub struct TodoView {
    collapsed: HashSet<u64>,
    filter: String,
    show_archive: bool,
    /// The row the pointer is over while dragging, and the part of it.
    hover: Option<(u64, Zone)>,
    /// True in the pop-up window: the button there closes instead of expanding.
    popup: bool,
}

impl EventEmitter<TodoEvent> for TodoView {}

impl TodoView {
    pub fn new(popup: bool) -> Self {
        Self { collapsed: HashSet::new(), filter: String::new(), show_archive: false, hover: None, popup }
    }
}

/// A text box dialog: [ok] gets the text and may refuse it with a message (shown in the dialog).
fn ask_text(title: &str, initial: &str, placeholder: &str, window: &mut Window, cx: &mut App, ok: impl Fn(&str, &mut App) -> Result<(), String> + 'static) {
    prompt::show(
        title.to_string(),
        None,
        Some((initial.to_string(), placeholder.to_string())),
        vec![Button::cancel(), Button::new("Save", Kind::Primary, move |text, _, cx| ok(text.unwrap_or_default().trim(), cx))],
        window,
        cx,
    );
}

fn show_error(msg: String, window: &mut Window, cx: &mut App) {
    prompt::notice("To Do", msg, window, cx);
}

fn status_icon(s: Status) -> L {
    match s {
        Status::NotStarted => L::Circle,
        Status::InProgress => L::CircleDot,
        Status::Blocked => L::CircleAlert,
        Status::Done => L::CircleCheck,
    }
}

/// Marks Done: a task with subtasks asks first, as they go to the archive with it.
fn mark_done(id: u64, window: &mut Window, cx: &mut App) {
    let n = todo_store::read(cx, |s| s.open_descendants(id));
    let archive = move |cx: &mut App| {
        todo_store::update(cx, |s| {
            let _ = s.archive_task(id, todo_store::now());
        });
    };
    if n == 0 {
        archive(cx);
    } else {
        prompt::show(
            "Mark as Done",
            Some(format!("This task has {n} subtask(s). They are archived with it.")),
            None,
            vec![Button::cancel(), Button::new("Archive all", Kind::Primary, move |_, _, cx| {
                archive(cx);
                Ok(())
            })],
            window,
            cx,
        );
    }
}

fn status_menu(id: u64, current: Status) -> Vec<Item> {
    Status::ALL
        .iter()
        .map(|&s| {
            let label = if s == current { format!("{} ✓", s.label()) } else { s.label().to_string() };
            Item::action(label, MenuIcon::Lucide(status_icon(s)), move |window, cx| {
                if s == Status::Done {
                    mark_done(id, window, cx);
                } else {
                    todo_store::update(cx, |st| {
                        let _ = st.set_status(id, s, 0);
                    });
                }
            })
        })
        .collect()
}

fn priority_menu(id: u64, current: Priority) -> Vec<Item> {
    Priority::ALL
        .iter()
        .map(|&pr| {
            let label = if pr == current { format!("{} ✓", pr.label()) } else { pr.label().to_string() };
            Item::action(label, MenuIcon::Lucide(L::Flag), move |_, cx| {
                todo_store::update(cx, |st| {
                    if let Some(t) = st.task_mut(id) {
                        t.priority = pr;
                    }
                })
            })
        })
        .collect()
}

/// The "…" and right-click menu of a row: everything about the task except its status and priority chips.
fn task_menu(t: &Task, level: usize) -> Vec<Item> {
    let (id, mut v) = (t.id, Vec::new());
    if level < MAX_DEPTH {
        v.push(Item::action("Add subtask…", MenuIcon::Lucide(L::Plus), move |window, cx| {
            ask_text("Add subtask", "", "Title", window, cx, move |text, cx| {
                let mut res = Ok(());
                todo_store::update(cx, |s| res = s.add(Some(id), text).map(|_| ()));
                res
            })
        }));
    }
    let (title, notes, due, tags) = (t.title.clone(), t.notes.clone(), t.due.clone().unwrap_or_default(), t.tags.join(", "));
    v.push(Item::action("Rename…", MenuIcon::Lucide(L::Pencil), move |window, cx| {
        ask_text("Rename", &title, "Title", window, cx, move |text, cx| {
            if text.is_empty() {
                return Err("A task needs a title".into());
            }
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    t.title = text.to_string();
                }
            });
            Ok(())
        })
    }));
    v.push(Item::action("Notes…", MenuIcon::Lucide(L::NotebookPen), move |window, cx| {
        ask_text("Notes", &notes, "Notes", window, cx, move |text, cx| {
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    t.notes = text.to_string();
                }
            });
            Ok(())
        })
    }));
    v.push(Item::action("Due date…", MenuIcon::Lucide(L::Calendar), move |window, cx| {
        ask_text("Due date", &due, "YYYY-MM-DD (empty clears it)", window, cx, move |text, cx| {
            let d = todo::parse_due(text)?;
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    t.due = d;
                }
            });
            Ok(())
        })
    }));
    v.push(Item::action("Tags…", MenuIcon::Lucide(L::Tag), move |window, cx| {
        ask_text("Tags", &tags, "comma, separated", window, cx, move |text, cx| {
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    t.tags = todo::parse_tags(text);
                }
            });
            Ok(())
        })
    }));
    v.push(Item::action("Add link…", MenuIcon::Lucide(L::Link), move |window, cx| {
        ask_text("Add link", "", "File or folder path", window, cx, move |text, cx| {
            if text.is_empty() {
                return Err("Type or paste a path".into());
            }
            add_links(id, vec![std::path::PathBuf::from(text.trim_matches('"'))], cx);
            Ok(())
        })
    }));
    for (i, l) in t.links.iter().enumerate() {
        let name = l.file_name().map_or_else(|| l.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
        v.push(Item::action(format!("Remove link: {name}"), MenuIcon::Lucide(L::Unlink), move |_, cx| {
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    if i < t.links.len() {
                        t.links.remove(i);
                    }
                }
            })
        }));
    }
    v.push(Item::Separator);
    v.push(Item::action("Delete", MenuIcon::Lucide(L::Trash), move |_, cx| {
        todo_store::update(cx, |s| {
            let _ = s.delete(id);
        })
    }));
    v
}

fn add_links(id: u64, paths: Vec<std::path::PathBuf>, cx: &mut App) {
    todo_store::update(cx, |s| {
        if let Some(t) = s.task_mut(id) {
            for p in paths {
                if !t.links.contains(&p) {
                    t.links.push(p);
                }
            }
        }
    });
}

/// A link on a row opens with its program (a folder in Explorer's way: the shell opens it).
fn open_link(p: std::path::PathBuf) {
    std::thread::spawn(move || {
        let _ = rf_win::shell::open(&p);
    });
}

impl Render for TodoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let header = self.header(&p, cx);
        let body = if self.show_archive { self.archive_body(&p, cx) } else { self.tree_body(&p, cx) };
        v_flex().id("todo-page").size_full().p_6().gap_4().child(header).child(body)
    }
}

impl TodoView {
    fn header(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let tab = |label: &'static str, on: bool, archive: bool, cx: &mut Context<Self>| {
            div()
                .id(label)
                .px_3()
                .py_1()
                .rounded(crate::theme::RADIUS)
                .cursor_pointer()
                .text_sm()
                .when(on, |d| d.bg(p.selection).text_color(p.text))
                .when(!on, |d| d.text_color(p.text_secondary))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.show_archive = archive;
                    cx.notify();
                }))
        };
        let filter_label = if self.filter.is_empty() { "Filter…".to_string() } else { format!("Filter: {}  ✕", self.filter) };
        let expand_icon = if self.popup { L::X } else { L::Maximize2 };
        h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child("To Do"))
            .child(tab("Active", !self.show_archive, false, cx))
            .child(tab("Archived", self.show_archive, true, cx))
            .child(div().flex_1())
            .child(
                div().id("todo-filter").px_3().py_1().cursor_pointer().text_sm().text_color(p.text_secondary).child(filter_label).on_click(cx.listener(
                    |this, _, window, cx| {
                        if !this.filter.is_empty() {
                            this.filter.clear();
                            cx.notify();
                            return;
                        }
                        let me = cx.entity().downgrade();
                        ask_text("Filter", "", "Title, notes or tag", window, cx, move |text, cx| {
                            let text = text.to_string();
                            let _ = me.update(cx, |this, cx| {
                                this.filter = text;
                                cx.notify();
                            });
                            Ok(())
                        });
                    },
                )),
            )
            .when(!self.show_archive, |d| {
                d.child(div().id("todo-add").px_3().py_1().cursor_pointer().rounded(crate::theme::RADIUS).bg(p.accent).text_sm().text_color(p.text).child("Add task").on_click(
                    |_, window, cx| {
                        ask_text("Add task", "", "Title", window, cx, |text, cx| {
                            let mut res = Ok(());
                            todo_store::update(cx, |s| res = s.add(None, text).map(|_| ()));
                            res
                        })
                    },
                ))
            })
            .child(div().id("todo-expand").p_1().cursor_pointer().child(Icon::new(expand_icon).size(px(16.)).text_color(p.text_secondary)).on_click(
                cx.listener(|this, _, _, cx| cx.emit(if this.popup { TodoEvent::Close } else { TodoEvent::Expand })),
            ))
            .into_any_element()
    }

    fn tree_body(&mut self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<(usize, Task)> = todo_store::read(cx, |s| todo::flatten(&s.tasks, &self.collapsed, &self.filter).into_iter().map(|(l, t)| (l, t.clone())).collect());
        if rows.is_empty() {
            return div().w_full().py_12().text_sm().text_color(p.text_secondary).child("No tasks. Add one with Add task.").into_any_element();
        }
        let mut list = v_flex().w_full().gap_1();
        for (level, t) in &rows {
            list = list.child(self.row(*level, t, p, cx));
        }
        // the empty space below the rows: a task dropped there becomes the last top-level one
        div()
            .id("todo-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(list)
            .on_drop(cx.listener(|this, d: &TaskDrag, window, cx| {
                this.hover = None;
                let mut res = Ok(());
                todo_store::update(cx, |s| res = s.move_to_end(d.id));
                if let Err(e) = res {
                    show_error(e, window, cx);
                }
            }))
            .into_any_element()
    }

    fn row(&mut self, level: usize, t: &Task, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let id = t.id;
        let drag = TaskDrag { id, title: t.title.clone() };
        let has_children = !t.children.is_empty();
        let folded = self.collapsed.contains(&id);
        let dragging = cx.has_active_drag();
        let hover = self.hover.filter(|(h, _)| *h == id && dragging).map(|(_, z)| z);
        let menu = task_menu(t, level);
        let (status, prio) = (t.status, t.priority);
        let mut r = h_flex()
            .id(("todo-row", id))
            .w_full()
            .items_center()
            .gap_2()
            .py_2()
            .pr_3()
            .pl(px(12. + 22. * (level as f32 - 1.)))
            .rounded(crate::theme::RADIUS)
            .bg(p.tile_bg)
            .border_1()
            .border_color(p.border)
            .when(hover == Some(Zone::Before), |d| d.border_t_2().border_color(p.accent))
            .when(hover == Some(Zone::After), |d| d.border_b_2().border_color(p.accent))
            .when(hover == Some(Zone::Inside), |d| d.bg(p.selection).border_color(p.accent))
            .child(
                div()
                    .id(("todo-fold", id))
                    .w(px(16.))
                    .cursor_pointer()
                    .when(has_children, |d| d.child(Icon::new(if folded { L::ChevronRight } else { L::ChevronDown }).size(px(14.)).text_color(p.text_secondary)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.collapsed.remove(&id) {
                            this.collapsed.insert(id);
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id(("todo-status", id))
                    .cursor_pointer()
                    .child(Icon::new(status_icon(status)).size(px(18.)).text_color(p.accent))
                    .on_click(move |ev, window, cx| fluent_menu::show(Menu { quick: Vec::new(), items: status_menu(id, status) }, ev.position(), window, cx)),
            )
            .child(div().flex_1().min_w_0().truncate().text_sm().text_color(p.text).child(t.title.clone()))
            .child(
                div()
                    .id(("todo-prio", id))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(if prio == Priority::High { p.accent } else { p.text_secondary })
                    .child(prio.label())
                    .on_click(move |ev, window, cx| fluent_menu::show(Menu { quick: Vec::new(), items: priority_menu(id, prio) }, ev.position(), window, cx)),
            )
            .when_some(t.due.clone(), |d, due| d.child(div().text_xs().text_color(p.text_secondary).child(due)))
            .children(t.tags.iter().map(|g| div().px_2().rounded(crate::theme::RADIUS).bg(p.selection).text_xs().text_color(p.text_secondary).child(g.clone())))
            .children(t.links.iter().map(|l| {
                let (path, name) = (l.clone(), l.file_name().map_or_else(|| "link".to_string(), |n| n.to_string_lossy().into_owned()));
                div().id(SharedString::from(format!("todo-link-{id}-{name}"))).cursor_pointer().text_xs().text_color(p.accent).child(name).on_click(move |_, _, _| open_link(path.clone()))
            }))
            .child({
                let items = menu.clone();
                div().id(("todo-more", id)).p_1().cursor_pointer().child(Icon::new(L::Ellipsis).size(px(16.)).text_color(p.text_secondary)).on_click(move |ev, window, cx| {
                    fluent_menu::show(Menu { quick: Vec::new(), items: items.clone() }, ev.position(), window, cx)
                })
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                fluent_menu::show(Menu { quick: Vec::new(), items: menu.clone() }, ev.position, window, cx);
            })
            // drag a row to reorder it or to put it under another one
            .on_drag(drag, |d: &TaskDrag, _, _, cx| cx.new(|_| d.clone()))
            .on_drag_move::<TaskDrag>(cx.listener(move |this, ev: &DragMoveEvent<TaskDrag>, _, cx| {
                if !ev.bounds.contains(&ev.event.position) {
                    return;
                }
                let y = (ev.event.position.y - ev.bounds.origin.y) / ev.bounds.size.height;
                let zone = if y < 0.25 { Zone::Before } else if y > 0.75 { Zone::After } else { Zone::Inside };
                if this.hover != Some((id, zone)) {
                    this.hover = Some((id, zone));
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(move |this, d: &TaskDrag, window, cx| {
                let Some((_, zone)) = this.hover.take() else { return };
                let mut res = Ok(());
                todo_store::update(cx, |s| res = s.move_task(d.id, id, zone));
                if let Err(e) = res {
                    show_error(e, window, cx);
                }
            }))
            // files and folders dropped on a row become its links
            .on_drop(move |paths: &ExternalPaths, _, cx| add_links(id, paths.paths().to_vec(), cx));
        if folded {
            r = r.opacity(0.9);
        }
        r.into_any_element()
    }

    fn archive_body(&mut self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let q = self.filter.clone();
        let rows: Vec<Task> = todo_store::read(cx, |s| s.archive.iter().rev().filter(|t| todo::matches(t, &q)).cloned().collect());
        if rows.is_empty() {
            return div().w_full().py_12().text_sm().text_color(p.text_secondary).child("Nothing archived.").into_any_element();
        }
        let mut list = v_flex().w_full().gap_1();
        for t in rows {
            let id = t.id;
            let when = t.archived_at.and_then(|s| chrono::DateTime::from_timestamp(s, 0)).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
            let subs = t.children.len();
            list = list.child(
                h_flex()
                    .id(("todo-arch", id))
                    .w_full()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .rounded(crate::theme::RADIUS)
                    .bg(p.tile_bg)
                    .border_1()
                    .border_color(p.border)
                    .child(Icon::new(L::CircleCheck).size(px(18.)).text_color(p.text_secondary))
                    .child(div().flex_1().min_w_0().truncate().text_sm().text_color(p.text_secondary).child(if subs > 0 { format!("{}  (+{subs})", t.title) } else { t.title.clone() }))
                    .child(div().text_xs().text_color(p.text_secondary).child(when))
                    .child(div().id(("todo-restore", id)).px_2().cursor_pointer().text_sm().text_color(p.accent).child("Restore").on_click(move |_, _, cx| {
                        todo_store::update(cx, |s| {
                            let _ = s.restore(id);
                        })
                    }))
                    .child(div().id(("todo-purge", id)).px_2().cursor_pointer().text_sm().text_color(p.text_secondary).child("Delete forever").on_click(
                        move |_, window, cx| {
                            prompt::show(
                                "Delete forever",
                                Some("This archived task and its subtasks cannot be brought back.".into()),
                                None,
                                vec![Button::cancel(), Button::new("Delete", Kind::Danger, move |_, _, cx| {
                                    todo_store::update(cx, |s| {
                                        let _ = s.delete(id);
                                    });
                                    Ok(())
                                })],
                                window,
                                cx,
                            )
                        },
                    )),
            );
        }
        div().id("todo-arch-scroll").size_full().overflow_y_scroll().child(list).into_any_element()
    }
}
~~~

- [ ] **Step 2: Wire it into the tab.** In `lib.rs` add `mod todo_view;`. In `folder_view.rs`:
  - struct (near `disk_usage: Option<...>`, ~893): `todo: Option<Entity<crate::todo_view::TodoView>>,` and in the constructor (~1133) `todo: None,`
  - `FolderEvent` (~331): add `/// The To Do page's pop-out button.` and `OpenTodoModal,`
  - replace the stub arm from Task 3 with:

~~~rust
Location::Todo => {
    let tv = match &self.todo {
        Some(tv) => tv.clone(),
        None => {
            let tv = cx.new(|_| crate::todo_view::TodoView::new(false));
            cx.subscribe(&tv, |_, _, ev: &crate::todo_view::TodoEvent, cx| {
                if let crate::todo_view::TodoEvent::Expand = ev {
                    cx.emit(FolderEvent::OpenTodoModal);
                }
            })
            .detach();
            self.todo = Some(tv.clone());
            tv
        }
    };
    div().size_full().child(tv).into_any_element()
}
~~~
  - In `workspace.rs` the `FolderEvent` match (~1818, next to `AddToShelf`) now needs the new variant; add a temporary arm `FolderEvent::OpenTodoModal => {}` (Task 5 fills it in).

- [ ] **Step 3: Compile.** `cargo check -p rf-app 2>&1 | grep -E '^error' -A10 | head -n 60`. Expected first-pass problems, and the fix for each:
  - an icon name missing from `gpui_kit::assets::IconName` (Circle, CircleDot, CircleAlert, CircleCheck, Flag, Plus, Pencil, NotebookPen, Calendar, Tag, Link, Unlink, Trash, Ellipsis, ChevronRight, ChevronDown, Maximize2, X): substitute the nearest existing one (`rg -n -i "<word>" ~/.cargo/registry/src/*/gpui-component-0.9.0/src/icon.rs`);
  - `ev.position()` on `ClickEvent` not existing: use the accessor the app uses for click positions (`rg -n "fluent_menu::show" crates/rf-app/src | head` shows how other `on_click`/`on_mouse_down` handlers get the point);
  - the `prompt::show` input tuple order: check `prompt.rs:83` (`Some((initial, placeholder))` assumed);
  - `rf_win::shell::open` signature (used the same way in `workspace.rs` search-modal handler: copy that call).

- [ ] **Step 4: Manual check** (`cargo run -p rf-app --release` or the usual debug build): open To Do from the sidebar; Add task; add a subtask and a sub-subtask (the Add subtask entry disappears on level 3); change status through the icon menu; mark a parent Done (confirm shows the subtask count) and see it in Archived; Restore it; Delete forever; drag a row before, after and inside another; try dropping a parent into its own child (notice appears); drop a file on a row (link chip appears and opens on click); restart the app (tasks remain).

- [ ] **Step 5: Commit** the new file and modified ones (`git add` each), message "To Do: the page with status menu, details, archive and drag and drop".

---

### Task 5: The pop-up window (`todo_modal.rs`)

**Files:**
- Create: `crates/rf-app/src/todo_modal.rs`
- Modify: `crates/rf-app/src/lib.rs` (`mod todo_modal;`), `crates/rf-app/src/workspace.rs` (fields next to `search_modal` ~231 and init ~1332; `open_todo_modal` next to `open_search_modal` ~4689; the event arm from Task 4; render at ~7848; `overlay_open` at ~7452)

**Interfaces:**
- Consumes: `TodoView::new(true)`, `TodoEvent::Close`.
- Produces: `TodoModal::new(window, cx)`, `TodoModalEvent::Closed`.

- [ ] **Step 1: Create `crates/rf-app/src/todo_modal.rs`**

~~~rust
//! The To Do pop-up window: the same [TodoView] over a dimmed window, for when the tab is too small. Closing it (the button or Esc)
//! leaves the tab where it was.

use gpui_kit::*;

use crate::theme::Palette;
use crate::todo_view::{TodoEvent, TodoView};

pub enum TodoModalEvent {
    Closed,
}

pub struct TodoModal {
    view: Entity<TodoView>,
    focus: FocusHandle,
    _sub: Subscription,
}

impl EventEmitter<TodoModalEvent> for TodoModal {}

impl TodoModal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let view = cx.new(|_| TodoView::new(true));
        let sub = cx.subscribe(&view, |_, _, ev: &TodoEvent, cx| {
            if let TodoEvent::Close = ev {
                cx.emit(TodoModalEvent::Closed);
            }
        });
        let focus = cx.focus_handle();
        focus.focus(window);
        Self { view, focus, _sub: sub }
    }
}

impl Render for TodoModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        div()
            .id("todo-modal")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black().opacity(0.45))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    cx.emit(TodoModalEvent::Closed);
                }
            }))
            // a click on the dimmed part closes it too; the card below stops the click
            .on_click(cx.listener(|_, _, _, cx| cx.emit(TodoModalEvent::Closed)))
            .child(
                div()
                    .id("todo-modal-card")
                    .w(relative(0.8))
                    .h(relative(0.85))
                    .rounded(crate::theme::RADIUS)
                    .bg(p.card_bg)
                    .border_1()
                    .border_color(p.border)
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(self.view.clone()),
            )
    }
}
~~~

- [ ] **Step 2: Hold it in the workspace** (pattern of `open_search_modal`, workspace.rs:4689):
  - fields: `todo_modal: Option<Entity<crate::todo_modal::TodoModal>>,` and `_todo_modal_sub: Option<Subscription>,`; init both to `None`.
  - method:

~~~rust
/// The To Do pop-up window; closing it leaves the tab as it was.
fn open_todo_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    use crate::todo_modal::{TodoModal, TodoModalEvent};
    if self.todo_modal.is_some() {
        return;
    }
    let modal = cx.new(|cx| TodoModal::new(window, cx));
    self._todo_modal_sub = Some(cx.subscribe_in(&modal, window, |this, _, _: &TodoModalEvent, window, cx| {
        this.todo_modal = None;
        this._todo_modal_sub = None;
        this.focus_active(window, cx);
        cx.notify();
    }));
    self.todo_modal = Some(modal);
    cx.notify();
}
~~~
  - the arm: `FolderEvent::OpenTodoModal => this.open_todo_modal(window, cx),`
  - render: directly after `.children(self.search_modal.clone())` add `.children(self.todo_modal.clone())`
  - `overlay_open` (~7452): append `|| self.todo_modal.is_some()`

- [ ] **Step 3: Compile** (`cargo check -p rf-app`; fix `relative`, `gpui::black`, `KeyDownEvent` paths to whatever `search_modal.rs` imports for the same things).

- [ ] **Step 4: Manual check.** From the tab press the pop-out button: the big window opens over the app showing the same tasks; add a task there, close it (button, Esc, and a click outside) and see it in the tab; with the To Do tab in the right pane (drag it across, or the tab menu "move to other pane") it still works.

- [ ] **Step 5: Commit** message "To Do: pop-up window".

---

### Task 6: Release build and hand-off

- [ ] **Step 1:** `cargo build --release -p rf-app 2>&1 | tail -n 5` → success. Note the exe path.
- [ ] **Step 2:** Run the manual checks of Tasks 4 and 5 against the release exe; list anything that fails.
- [ ] **Step 3:** Save a short note to `DevDox/` with what was built, what was verified by hand and what was not (the user's rule: a session note when a task is finished).

---

## Deferred (from the spec, to be rethought later)

Recurring tasks, reminders and notifications, sync or sharing, a date picker widget, keyboard shortcuts beyond Esc, bulk actions, undo, import and export. Also deferred by this plan, each with its upgrade path:

- **Translations:** UI strings are English literals (no `t!`). Add them to `i18n_en.rs` and the locale files as in commit `ac7a88df` when the feature settles.
- **Notes and tags are typed in a one-line dialog** (`prompt::show`). Upgrade to a detail pane with `gpui-component`'s `Textarea` if notes grow long.
- **Filter** is a dialog plus a chip, not a live search box (a live box needs an `InputState` entity and a window at construction).
- **Status and priority menus** use the app's `fluent_menu` instead of gpui-component's `Select`, which nothing in the app uses yet.
- **The tab shows its tasks while the pop-up is open** (both views read one store, so they cannot disagree) instead of a placeholder.
- **Save is synchronous** (a small file); move it to a background thread only if it ever stalls.
