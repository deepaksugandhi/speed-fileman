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

/// What the columns sort by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey { Title, Status, Priority, Due, Tags, Notes, Path }

/// None = the order the user made (drag and drop); Some((key, ascending)).
pub type Sort = Option<(SortKey, bool)>;

fn is_empty_for(t: &Task, key: SortKey) -> bool {
    match key {
        SortKey::Due => t.due.is_none(),
        SortKey::Tags => t.tags.is_empty(),
        SortKey::Notes => t.notes.trim().is_empty(),
        SortKey::Path => t.links.is_empty(),
        _ => false,
    }
}

fn cmp_for(a: &Task, b: &Task, key: SortKey) -> std::cmp::Ordering {
    match key {
        SortKey::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
        SortKey::Status => (a.status as u8).cmp(&(b.status as u8)),
        SortKey::Priority => (a.priority as u8).cmp(&(b.priority as u8)),
        SortKey::Due => a.due.cmp(&b.due),
        SortKey::Tags => a.tags.join(",").to_lowercase().cmp(&b.tags.join(",").to_lowercase()),
        SortKey::Notes => a.notes.to_lowercase().cmp(&b.notes.to_lowercase()),
        SortKey::Path => a.links.first().cmp(&b.links.first()),
    }
}

/// The siblings in display order. The sort is stable and keeps empty values last in both directions.
fn sorted(list: &[Task], sort: Sort) -> Vec<&Task> {
    let mut v: Vec<&Task> = list.iter().collect();
    if let Some((key, asc)) = sort {
        v.sort_by(|a, b| {
            let (ea, eb) = (is_empty_for(a, key), is_empty_for(b, key));
            if ea || eb {
                return ea.cmp(&eb);
            }
            let o = cmp_for(a, b, key);
            if asc { o } else { o.reverse() }
        });
    }
    v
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
    /// The list a fresh install starts with: three levels deep, every status, priority, due date, tag and a note, so the To Do page
    /// shows what its columns and its tree are for. Delete it all or edit it freely.
    pub fn sample(today: chrono::NaiveDate) -> Store {
        let due = |days: i64| Some((today + chrono::Duration::days(days)).format("%Y-%m-%d").to_string());
        let mut s = Store::default();
        let put = |s: &mut Store, parent: Option<u64>, title: &str, status: Status, priority: Priority, due: Option<String>, tags: &[&str], notes: &str| {
            let id = s.add(parent, title).expect("sample task");
            let t = find_mut(&mut s.tasks, id).expect("just added");
            t.status = status;
            t.priority = priority;
            t.due = due;
            t.tags = tags.iter().map(|x| x.to_string()).collect();
            t.notes = notes.to_string();
            id
        };
        use Priority::*;
        use Status::*;
        let trip = put(&mut s, None, "Plan the Goa trip", InProgress, High, due(14), &["travel"], "A sample list: edit or delete anything here.");
        let book = put(&mut s, Some(trip), "Book travel", InProgress, High, due(5), &["travel"], "");
        put(&mut s, Some(book), "Compare flight prices", Done, Medium, due(-2), &[], "");
        put(&mut s, Some(book), "Reserve the hotel", NotStarted, Medium, due(4), &["travel"], "Near the beach, with breakfast.");
        put(&mut s, Some(trip), "Pack documents", NotStarted, Low, due(12), &[], "Passport, tickets, insurance.");
        let tax = put(&mut s, None, "File income tax return", Blocked, High, due(-1), &["finance"], "Waiting for Form 16 from the employer.");
        put(&mut s, Some(tax), "Collect bank statements", Done, Medium, None, &["finance"], "");
        put(&mut s, Some(tax), "Upload the return", Blocked, High, due(3), &["finance"], "");
        let files = put(&mut s, None, "Tidy the Documents folder", NotStarted, Low, None, &["files"], "Link a folder to a task with Add link.");
        put(&mut s, Some(files), "Archive last year's invoices", NotStarted, Low, due(30), &["files"], "");
        s
    }

    pub fn from_json(s: &str) -> Store {
        serde_json::from_str(s).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    #[cfg(test)]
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

    /// The 1-based level of a task in the active tree (1 = top level).
    pub fn level(&self, id: u64) -> Option<usize> {
        level_of(&self.tasks, id, 1)
    }

    /// The Add button: under the selected task when it has room, right after it (same parent) when it is on the last level, at the
    /// top level when nothing (or a task that is gone) is selected.
    pub fn add_near(&mut self, selected: Option<u64>, title: &str) -> Result<u64, String> {
        let Some(sel) = selected.filter(|s| self.level(*s).is_some()) else { return self.add(None, title) };
        if self.level(sel).expect("checked") < MAX_DEPTH {
            return self.add(Some(sel), title);
        }
        let id = self.add(None, title)?;
        self.move_task(id, sel, Zone::After).map(|_| id)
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
pub fn flatten<'a>(list: &'a [Task], collapsed: &std::collections::HashSet<u64>, q: &str, sort: Sort) -> Vec<(usize, &'a Task)> {
    fn subtree_matches(t: &Task, q: &str) -> bool {
        matches(t, q) || t.children.iter().any(|c| subtree_matches(c, q))
    }
    fn walk<'a>(list: &'a [Task], collapsed: &std::collections::HashSet<u64>, q: &str, sort: Sort, level: usize, out: &mut Vec<(usize, &'a Task)>) {
        for t in sorted(list, sort) {
            if !q.is_empty() && !subtree_matches(t, q) {
                continue;
            }
            out.push((level, t));
            if q.is_empty() && collapsed.contains(&t.id) {
                continue;
            }
            walk(&t.children, collapsed, q, sort, level + 1, out);
        }
    }
    let mut v = Vec::new();
    walk(list, collapsed, q.trim(), sort, 1, &mut v);
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_sample_list_is_three_levels_deep_with_every_status() {
        let s = super::Store::sample(chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
        let mut ids = Vec::new();
        fn walk(l: &[super::Task], d: usize, out: &mut Vec<(usize, super::Status)>) {
            for t in l {
                out.push((d, t.status));
                walk(&t.children, d + 1, out);
            }
        }
        walk(&s.tasks, 1, &mut ids);
        assert_eq!(ids.iter().map(|x| x.0).max(), Some(3));
        for st in super::Status::ALL {
            assert!(ids.iter().any(|x| x.1 == st));
        }
    }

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
        assert_eq!(ids(flatten(&s.tasks, &Default::default(), "", None)), vec![(1, a), (2, b), (3, c), (1, d)]);
        let closed: std::collections::HashSet<u64> = [a].into_iter().collect();
        assert_eq!(ids(flatten(&s.tasks, &closed, "", None)), vec![(1, a), (1, d)]);
        assert_eq!(ids(flatten(&s.tasks, &closed, "c", None)), vec![(1, a), (2, b), (3, c)]); // a search opens everything
    }

    #[test]
    fn sort_by_due_keeps_the_tree_and_puts_empty_last() {
        let mut s = Store::default();
        let x = s.add(None, "x").unwrap();
        let y = s.add(None, "y").unwrap();
        let z = s.add(None, "z").unwrap();
        let x1 = s.add(Some(x), "x1").unwrap();
        let x2 = s.add(Some(x), "x2").unwrap();
        s.task_mut(x).unwrap().due = Some("2026-03-01".into());
        s.task_mut(y).unwrap().due = Some("2026-01-01".into());
        // z has no due date
        s.task_mut(x1).unwrap().due = Some("2026-05-01".into());
        s.task_mut(x2).unwrap().due = Some("2026-02-01".into());
        let ids = |v: Vec<(usize, &Task)>| v.into_iter().map(|(_, t)| t.id).collect::<Vec<_>>();
        let none = Default::default();
        assert_eq!(ids(flatten(&s.tasks, &none, "", Some((SortKey::Due, true)))), vec![y, x, x2, x1, z]);
        assert_eq!(ids(flatten(&s.tasks, &none, "", Some((SortKey::Due, false)))), vec![x, x1, x2, y, z]); // empty stays last when descending
        assert_eq!(ids(flatten(&s.tasks, &none, "", None)), vec![x, x1, x2, y, z]); // manual order = insertion order
    }

    #[test]
    fn sort_by_title_and_priority() {
        let mut s = Store::default();
        let b = s.add(None, "beta").unwrap();
        let a = s.add(None, "Alpha").unwrap();
        s.task_mut(b).unwrap().priority = Priority::High;
        let ids = |v: Vec<(usize, &Task)>| v.into_iter().map(|(_, t)| t.id).collect::<Vec<_>>();
        let none = Default::default();
        assert_eq!(ids(flatten(&s.tasks, &none, "", Some((SortKey::Title, true)))), vec![a, b]); // any case
        assert_eq!(ids(flatten(&s.tasks, &none, "", Some((SortKey::Priority, true)))), vec![a, b]); // Medium before High
        assert_eq!(ids(flatten(&s.tasks, &none, "", Some((SortKey::Priority, false)))), vec![b, a]);
    }

    #[test]
    fn add_near_goes_under_the_selection_or_beside_it_on_the_last_level() {
        let (mut s, a, b, c, d) = sample();
        let under_d = s.add_near(Some(d), "under d").unwrap();
        assert_eq!(s.get(d).unwrap().children[0].id, under_d);
        let top = s.add_near(None, "top").unwrap();
        assert_eq!(s.tasks.last().unwrap().id, top);
        let beside_c = s.add_near(Some(c), "beside c").unwrap(); // c is on level 3: a sibling
        let bt = s.get(b).unwrap();
        assert_eq!(bt.children.iter().map(|t| t.id).collect::<Vec<_>>(), vec![c, beside_c]);
        let gone = s.add_near(Some(9999), "no such selection").unwrap(); // a selection that is gone: top level
        assert_eq!(s.tasks.last().unwrap().id, gone);
        assert!(s.add_near(Some(a), " ").is_err());
        assert_eq!(s.level(c), Some(3));
    }

    #[test]
    fn due_and_search() {
        assert_eq!(parse_due("").unwrap(), None);
        assert!(parse_due("2026-13-40").is_err());
        let t = Task { title: "Pay tax".into(), tags: vec!["Money".into()], ..Task::default() };
        assert!(matches(&t, "tax") && matches(&t, "MONEY") && matches(&t, "") && !matches(&t, "zzz"));
    }
}
