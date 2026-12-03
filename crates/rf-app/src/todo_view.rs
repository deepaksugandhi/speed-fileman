//! The To Do page (Location::Todo, also shown in the pop-up window): the task tree with a status menu on every row, an Archived list,
//! and drag and drop to reorder tasks or move them under another task. State that belongs to the view (what is folded, the search text,
//! which list is shown) lives here; the tasks live in todo_store.

use std::collections::HashSet;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::fluent_menu::{self, Item, Menu, MenuIcon};
use crate::prompt::{self, Button, Kind};
use crate::theme::Palette;
use crate::todo::{self, MAX_DEPTH, Priority, SortKey, Status, Task, Zone};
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

/// The pop-up's cells that edit in place.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Col {
    Title,
    Due,
    Tags,
    Notes,
    Path,
}

impl Col {
    /// The column's width in px (0 = the flexible Task column).
    fn width(self) -> f32 {
        match self {
            Col::Title => 0.,
            Col::Due => COL_DUE,
            Col::Tags => COL_TAGS,
            Col::Notes => COL_NOTES,
            Col::Path => COL_PATH,
        }
    }
}

/// The text box of the cell being edited: one line, or the multi-line notes editor.
#[derive(Clone)]
enum Field {
    Line(Entity<InputState>),
    Multi(Entity<TextareaState>),
}

impl Field {
    fn is(&self, id: EntityId) -> bool {
        match self {
            Field::Line(e) => e.entity_id() == id,
            Field::Multi(e) => e.entity_id() == id,
        }
    }

    fn text(&self, cx: &App) -> String {
        match self {
            Field::Line(e) => e.read(cx).value().to_string(),
            Field::Multi(e) => e.read(cx).value().to_string(),
        }
    }
}

/// A cell open for editing in the pop-up. `error` is the message shown under the box after a refused save.
struct Editing {
    id: u64,
    col: Col,
    kind: Field,
    error: Option<String>,
    _sub: Subscription,
}

pub struct TodoView {
    collapsed: HashSet<u64>,
    filter: String,
    show_archive: bool,
    /// The row the pointer is over while dragging, and the part of it.
    hover: Option<(u64, Zone)>,
    /// True in the pop-up window: the button there closes instead of expanding.
    popup: bool,
    /// The row the user clicked (highlighted). The Add button adds under it.
    selected: Option<u64>,
    /// The column sort (None = the order the user made by dragging).
    sort: todo::Sort,
    /// The cell open for editing (pop-up only).
    editing: Option<Editing>,
}

impl EventEmitter<TodoEvent> for TodoView {}

impl TodoView {
    pub fn new(popup: bool) -> Self {
        Self { collapsed: HashSet::new(), filter: String::new(), show_archive: false, hover: None, popup, selected: None, sort: None, editing: None }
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

/// The pop-up's columns: the title, the sort key and the width in px (0 = the flexible Task column).
const COLUMNS: [(&str, SortKey, f32); 7] = [
    ("Task", SortKey::Title, 0.),
    ("Status", SortKey::Status, COL_STATUS),
    ("Priority", SortKey::Priority, COL_PRIO),
    ("Due", SortKey::Due, COL_DUE),
    ("Tags", SortKey::Tags, COL_TAGS),
    ("Notes", SortKey::Notes, COL_NOTES),
    ("Path", SortKey::Path, COL_PATH),
];
const COL_STATUS: f32 = 110.;
const COL_PRIO: f32 = 80.;
const COL_DUE: f32 = 100.;
const COL_TAGS: f32 = 160.;
const COL_NOTES: f32 = 220.;
const COL_PATH: f32 = 220.;

/// A column title's box: the Task column (width 0) takes the rest of the row and is at least 200 px wide.
fn col(w: f32) -> Div {
    let d = div().min_w_0().overflow_hidden();
    if w == 0. { d.flex_1().min_w(px(200.)) } else { d.w(px(w)).flex_shrink_0() }
}

/// The click on a column title: ascending, then descending, then the manual order again.
fn next_sort(cur: todo::Sort, key: SortKey) -> todo::Sort {
    match cur {
        Some((k, true)) if k == key => Some((key, false)),
        Some((k, false)) if k == key => None,
        _ => Some((key, true)),
    }
}

/// The title of a task anywhere in the tree.
fn title_of(list: &[Task], id: u64) -> Option<String> {
    list.iter().find_map(|t| if t.id == id { Some(t.title.clone()) } else { title_of(&t.children, id) })
}

/// A title in a button label: cut to 23 characters and an ellipsis when it is longer than 24.
fn short_title(t: &str) -> String {
    if t.chars().count() > 24 { format!("{}…", t.chars().take(23).collect::<String>()) } else { t.to_string() }
}

/// The name a link shows: its file or folder name.
fn link_name(l: &std::path::Path) -> String {
    l.file_name().map_or_else(|| "link".to_string(), |n| n.to_string_lossy().into_owned())
}

/// The task with this id anywhere in the tree.
fn find_task(list: &[Task], id: u64) -> Option<&Task> {
    list.iter().find_map(|t| if t.id == id { Some(t) } else { find_task(&t.children, id) })
}

/// The text a cell's box starts with.
fn cell_text(t: &Task, c: Col) -> String {
    match c {
        Col::Title => t.title.clone(),
        Col::Due => t.due.clone().unwrap_or_default(),
        Col::Tags => t.tags.join(", "),
        Col::Notes => t.notes.clone(),
        Col::Path => t.links.iter().map(|l| l.display().to_string()).collect::<Vec<_>>().join("; "),
    }
}

/// Saves a cell's text. A refused value comes back as the message to show under the box.
fn save_cell(id: u64, c: Col, text: &str, cx: &mut App) -> Result<(), String> {
    match c {
        Col::Title => {
            let title = text.trim();
            if title.is_empty() {
                return Err("A task needs a title".into());
            }
            let title = title.to_string();
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    t.title = title;
                }
            });
        }
        Col::Due => {
            let due = todo::parse_due(text)?;
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    t.due = due;
                }
            });
        }
        Col::Tags => {
            let tags = todo::parse_tags(text);
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    t.tags = tags;
                }
            });
        }
        Col::Notes => {
            // Ctrl+Enter saves, and the newline the editor types for it is not part of the notes
            let notes = text.trim_end_matches(['\r', '\n']).to_string();
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    t.notes = notes;
                }
            });
        }
        Col::Path => {
            let links: Vec<std::path::PathBuf> = text.split(';').map(|p| p.trim().trim_matches('"').trim()).filter(|p| !p.is_empty()).map(std::path::PathBuf::from).collect();
            todo_store::update(cx, |s| {
                if let Some(t) = s.task_mut(id) {
                    t.links = links;
                }
            });
        }
    }
    Ok(())
}

/// A text cell of the pop-up: a click starts an edit in it.
fn edit_text(id: u64, name: &'static str, c: Col, s: String, p: &Palette, cx: &mut Context<TodoView>) -> AnyElement {
    col(c.width())
        .id((name, id))
        .cursor_pointer()
        .min_h(px(16.))
        .truncate()
        .text_xs()
        .text_color(p.text_secondary)
        .child(s)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.start_edit(id, c, window, cx);
            cx.stop_propagation();
        }))
        .into_any_element()
}

/// The text box that stands in for a cell while it is edited, with the refusal message under it.
fn edit_box(id: u64, f: &Field, err: Option<&str>, c: Col, p: &Palette) -> AnyElement {
    let field = match f {
        Field::Line(e) => Input::new(e).into_any_element(),
        Field::Multi(e) => Textarea::new(e).into_any_element(),
    };
    let mut b = v_flex().id(("todo-edit", id)).w_full().gap_1().child(field);
    if let Some(msg) = err {
        b = b.child(div().text_xs().text_color(p.danger).child(msg.to_string()));
    }
    // a click in the box does not select the row
    col(c.width()).child(b.on_click(|_, _, cx| cx.stop_propagation())).into_any_element()
}

impl TodoView {
    /// Opens a cell for editing. The cell open before is saved first; if its value is refused it is cancelled instead.
    fn start_edit(&mut self, id: u64, c: Col, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() && !self.commit(cx) {
            self.editing = None;
        }
        let Some(text) = todo_store::read(cx, |s| find_task(&s.tasks, id).map(|t| cell_text(t, c))) else { return };
        let (kind, sub) = if c == Col::Notes {
            let e = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 10));
            let sub = cx.subscribe_in(&e, window, |this, ent, ev: &InputEvent, _, cx| this.on_field_event(ent.entity_id(), ev, cx));
            e.update(cx, |s, cx| {
                s.set_value(text, window, cx);
                s.focus(window, cx)
            });
            (Field::Multi(e), sub)
        } else {
            let placeholder = match c {
                Col::Due => "YYYY-MM-DD (empty clears it)",
                Col::Tags => "comma, separated",
                Col::Path => "File or folder paths, separated by ;",
                _ => "Title",
            };
            let e = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            let sub = cx.subscribe_in(&e, window, |this, ent, ev: &InputEvent, _, cx| this.on_field_event(ent.entity_id(), ev, cx));
            e.update(cx, |s, cx| {
                s.set_value(text, window, cx);
                s.focus(window, cx)
            });
            (Field::Line(e), sub)
        };
        self.editing = Some(Editing { id, col: c, kind, error: None, _sub: sub });
        cx.notify();
    }

    /// A text box fired an event. Blur saves; a plain Enter saves a one-line box; Ctrl+Enter saves the notes.
    fn on_field_event(&mut self, from: EntityId, ev: &InputEvent, cx: &mut Context<Self>) {
        let Some(ed) = self.editing.as_ref().filter(|e| e.kind.is(from)) else { return };
        let save = match ev {
            InputEvent::Blur => true,
            InputEvent::PressEnter { secondary, .. } => matches!(ed.kind, Field::Line(_)) || *secondary,
            _ => false,
        };
        if save {
            self.commit(cx);
        }
    }

    /// Saves the open cell. False when its value is refused: the box stays open with the message under it.
    fn commit(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(ed) = self.editing.as_ref() else { return true };
        let (id, c, text) = (ed.id, ed.col, ed.kind.text(cx));
        match save_cell(id, c, &text, cx) {
            Ok(()) => self.editing = None,
            Err(msg) => {
                if let Some(ed) = self.editing.as_mut() {
                    ed.error = Some(msg);
                }
                cx.notify();
                return false;
            }
        }
        cx.notify();
        true
    }
}

impl Render for TodoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        // a selected task that was deleted (or archived) is no longer selected
        if let Some(sel) = self.selected {
            if todo_store::read(cx, |s| s.level(sel)).is_none() {
                self.selected = None;
            }
        }
        // a task that was deleted under an open box takes the box with it
        let stale = self.editing.as_ref().is_some_and(|ed| todo_store::read(cx, |s| s.level(ed.id)).is_none());
        if stale {
            self.editing = None;
        }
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
        // the Add button names the selected task: a subtask under it, or a sibling when it is on the last level
        let sel = self.selected.and_then(|id| todo_store::read(cx, |s| s.level(id).map(|l| (l, title_of(&s.tasks, id).unwrap_or_default()))));
        let add_label = match &sel {
            Some((level, title)) if *level >= MAX_DEPTH => format!("Add sibling to \"{}\"", short_title(title)),
            Some((_, title)) => format!("Add subtask to \"{}\"", short_title(title)),
            None => "Add task".to_string(),
        };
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
                d.child(div().id("todo-add").px_3().py_1().cursor_pointer().rounded(crate::theme::RADIUS).bg(p.accent).text_sm().text_color(p.text).child(add_label).on_click(cx.listener(
                    |this, _, window, cx| {
                        let selected = this.selected;
                        let me = cx.entity().downgrade();
                        ask_text("Add task", "", "Title", window, cx, move |text, cx| {
                            let mut under = false;
                            let mut res = Ok(0);
                            todo_store::update(cx, |s| {
                                under = selected.and_then(|sel| s.level(sel)).is_some_and(|l| l < MAX_DEPTH);
                                res = s.add_near(selected, text);
                            });
                            let id = res?;
                            let _ = me.update(cx, |this, cx| {
                                if under {
                                    if let Some(sel) = selected {
                                        this.collapsed.remove(&sel);
                                    }
                                }
                                this.selected = Some(id);
                                cx.notify();
                            });
                            Ok(())
                        });
                    },
                )))
            })
            .child(div().id("todo-expand").p_1().cursor_pointer().child(Icon::new(expand_icon).size(px(16.)).text_color(p.text_secondary)).on_click(
                cx.listener(|this, _, _, cx| cx.emit(if this.popup { TodoEvent::Close } else { TodoEvent::Expand })),
            ))
            .into_any_element()
    }

    fn tree_body(&mut self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let sort = self.sort;
        let rows: Vec<(usize, Task)> = todo_store::read(cx, |s| todo::flatten(&s.tasks, &self.collapsed, &self.filter, sort).into_iter().map(|(l, t)| (l, t.clone())).collect());
        if rows.is_empty() {
            return div().w_full().py_12().text_sm().text_color(p.text_secondary).child("No tasks. Add one with Add task.").into_any_element();
        }
        let mut list = v_flex().w_full().gap_1();
        if self.popup {
            list = list.child(self.columns_header(p, cx)).min_w(px(1200.));
        }
        for (level, t) in &rows {
            list = list.child(self.row(*level, t, p, cx));
        }
        let scroll = div().id("todo-scroll").size_full();
        let scroll = if self.popup { scroll.overflow_scroll() } else { scroll.overflow_y_scroll() };
        // the empty space below the rows: a task dropped there becomes the last top-level one
        scroll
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

    /// The pop-up's column titles. A click sorts by the column: ascending, then descending, then the manual order again.
    fn columns_header(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut row = h_flex().w_full().items_center().gap_2().pl(px(12.)).pr_3().text_xs().text_color(p.text_secondary);
        for (i, (label, key, w)) in COLUMNS.into_iter().enumerate() {
            let arrow = match self.sort {
                Some((k, true)) if k == key => " ↑",
                Some((k, false)) if k == key => " ↓",
                _ => "",
            };
            row = row.child(col(w).id(("todo-col", i)).cursor_pointer().child(format!("{label}{arrow}")).on_click(cx.listener(move |this, _, _, cx| {
                this.sort = next_sort(this.sort, key);
                cx.notify();
            })));
        }
        // the space of the "..." button in the rows
        row.child(div().w(px(24.))).into_any_element()
    }

    fn row(&mut self, level: usize, t: &Task, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let id = t.id;
        let popup = self.popup;
        let drag = TaskDrag { id, title: t.title.clone() };
        let has_children = !t.children.is_empty();
        let folded = self.collapsed.contains(&id);
        let dragging = cx.has_active_drag();
        let hover = self.hover.filter(|(h, _)| *h == id && dragging).map(|(_, z)| z);
        let selected = self.selected == Some(id);
        let menu = task_menu(t, level);
        let (status, prio) = (t.status, t.priority);
        // the cell being edited (pop-up only) shows its text box in place of its text
        let open = self.editing.as_ref().filter(|e| e.id == id).map(|e| (e.col, e.kind.clone(), e.error.clone()));
        let editor_for = |c: Col| open.as_ref().filter(|o| o.0 == c).map(|o| edit_box(id, &o.1, o.2.as_deref(), c, p));
        // the parts of the row that both layouts show
        let fold = div()
            .id(("todo-fold", id))
            .w(px(16.))
            .cursor_pointer()
            .when(has_children, |d| d.child(Icon::new(if folded { L::ChevronRight } else { L::ChevronDown }).size(px(14.)).text_color(p.text_secondary)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.collapsed.remove(&id) {
                    this.collapsed.insert(id);
                }
                cx.stop_propagation();
                cx.notify();
            }));
        let title = div().flex_1().min_w_0().truncate().text_sm().text_color(p.text).child(t.title.clone());
        let prio_items = priority_menu(id, prio);
        let prio_el = div()
            .id(("todo-prio", id))
            .cursor_pointer()
            .text_xs()
            .text_color(if prio == Priority::High { p.accent } else { p.text_secondary })
            .child(prio.label())
            .on_click(move |ev, window, cx| {
                fluent_menu::show(Menu { quick: Vec::new(), items: prio_items.clone() }, ev.position(), window, cx);
                cx.stop_propagation();
            });
        let more_items = menu.clone();
        let more = div().id(("todo-more", id)).p_1().cursor_pointer().child(Icon::new(L::Ellipsis).size(px(16.)).text_color(p.text_secondary)).on_click(move |ev, window, cx| {
            fluent_menu::show(Menu { quick: Vec::new(), items: more_items.clone() }, ev.position(), window, cx);
            cx.stop_propagation();
        });
        let cells: Vec<AnyElement> = if popup {
            // Task (with the indent), Status, Priority, Due, Tags, Notes, Path. Status and Priority open their menus;
            // the Task title (on a double click), Due, Tags, Notes and Path edit in place
            let icon_items = status_menu(id, status);
            let title_el = match editor_for(Col::Title) {
                Some(e) => e,
                None => title
                    .id(("todo-title", id))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        if ev.click_count() == 2 {
                            this.start_edit(id, Col::Title, window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .into_any_element(),
            };
            let task_cell = h_flex()
                .flex_1()
                .min_w(px(200.))
                .min_w_0()
                .items_center()
                .gap_2()
                .pl(px(22. * (level as f32 - 1.)))
                .child(fold)
                .child(div().id(("todo-status", id)).cursor_pointer().child(Icon::new(status_icon(status)).size(px(18.)).text_color(p.accent)).on_click(move |ev, window, cx| {
                    fluent_menu::show(Menu { quick: Vec::new(), items: icon_items.clone() }, ev.position(), window, cx);
                    cx.stop_propagation();
                }))
                .child(title_el);
            let label_items = status_menu(id, status);
            let status_cell = h_flex()
                .id(("todo-status-cell", id))
                .w(px(COL_STATUS))
                .flex_shrink_0()
                .gap_1()
                .items_center()
                .cursor_pointer()
                .child(Icon::new(status_icon(status)).size(px(16.)).text_color(p.accent))
                .child(div().text_xs().text_color(p.text).child(status.label()))
                .on_click(move |ev, window, cx| {
                    fluent_menu::show(Menu { quick: Vec::new(), items: label_items.clone() }, ev.position(), window, cx);
                    cx.stop_propagation();
                });
            let due = match editor_for(Col::Due) {
                Some(e) => e,
                None => edit_text(id, "todo-due", Col::Due, t.due.clone().unwrap_or_default(), p, cx),
            };
            let tags = match editor_for(Col::Tags) {
                Some(e) => e,
                None => edit_text(id, "todo-tags", Col::Tags, t.tags.join(", "), p, cx),
            };
            let notes = match editor_for(Col::Notes) {
                Some(e) => e,
                None => edit_text(id, "todo-notes", Col::Notes, t.notes.lines().next().unwrap_or("").trim().to_string(), p, cx),
            };
            let path = match editor_for(Col::Path) {
                Some(e) => e,
                None => {
                    let mut path = h_flex().id(("todo-path", id)).w(px(COL_PATH)).flex_shrink_0().min_w_0().min_h(px(16.)).overflow_hidden().cursor_pointer().text_xs().text_color(p.text_secondary);
                    for (i, l) in t.links.iter().enumerate() {
                        if i > 0 {
                            path = path.child("; ");
                        }
                        let (link, name) = (l.clone(), link_name(l));
                        path = path.child(div().id(SharedString::from(format!("todo-path-{id}-{i}"))).cursor_pointer().text_color(p.accent).child(name).on_click(move |_, _, cx| {
                            open_link(link.clone());
                            cx.stop_propagation();
                        }));
                    }
                    path.on_click(cx.listener(move |this, _, window, cx| {
                        this.start_edit(id, Col::Path, window, cx);
                        cx.stop_propagation();
                    }))
                    .into_any_element()
                }
            };
            vec![
                task_cell.into_any_element(),
                status_cell.into_any_element(),
                prio_el.w(px(COL_PRIO)).flex_shrink_0().into_any_element(),
                due,
                tags,
                notes,
                path,
                more.into_any_element(),
            ]
        } else {
            let icon_items = status_menu(id, status);
            let mut v: Vec<AnyElement> = vec![
                fold.into_any_element(),
                div()
                    .id(("todo-status", id))
                    .cursor_pointer()
                    .child(Icon::new(status_icon(status)).size(px(18.)).text_color(p.accent))
                    .on_click(move |ev, window, cx| {
                        fluent_menu::show(Menu { quick: Vec::new(), items: icon_items.clone() }, ev.position(), window, cx);
                        cx.stop_propagation();
                    })
                    .into_any_element(),
                title.into_any_element(),
                prio_el.into_any_element(),
            ];
            if let Some(due) = &t.due {
                v.push(div().text_xs().text_color(p.text_secondary).child(due.clone()).into_any_element());
            }
            for g in &t.tags {
                v.push(div().px_2().rounded(crate::theme::RADIUS).bg(p.selection).text_xs().text_color(p.text_secondary).child(g.clone()).into_any_element());
            }
            for l in &t.links {
                let (path, name) = (l.clone(), link_name(l));
                v.push(
                    div()
                        .id(SharedString::from(format!("todo-link-{id}-{name}")))
                        .cursor_pointer()
                        .text_xs()
                        .text_color(p.accent)
                        .child(name)
                        .on_click(move |_, _, cx| {
                            open_link(path.clone());
                            cx.stop_propagation();
                        })
                        .into_any_element(),
                );
            }
            v.push(more.into_any_element());
            v
        };
        let mut r = h_flex()
            .id(("todo-row", id))
            .w_full()
            .items_center()
            .gap_2()
            .py_2()
            .pr_3()
            .pl(px(if popup { 12. } else { 12. + 22. * (level as f32 - 1.) }))
            .rounded(crate::theme::RADIUS)
            .bg(p.tile_bg)
            .border_1()
            .border_color(p.border)
            .when(selected, |d| d.bg(p.selection).border_color(p.accent))
            .when(hover == Some(Zone::Before), |d| d.border_t_2().border_color(p.accent))
            .when(hover == Some(Zone::After), |d| d.border_b_2().border_color(p.accent))
            .when(hover == Some(Zone::Inside), |d| d.bg(p.selection).border_color(p.accent))
            .children(cells)
            // Esc closes the open text box without saving; with no box open the key goes on to the window
            .on_action(cx.listener(|this, _: &Escape, _, cx| {
                if this.editing.is_some() {
                    this.editing = None;
                    cx.notify();
                } else {
                    cx.propagate();
                }
            }))
            // a click on the row body selects it; a second click deselects it
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = if this.selected == Some(id) { None } else { Some(id) };
                cx.notify();
            }))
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
                // a sorted list has no manual order, so a drop on a row only makes the dragged task its subtask
                let zone = if this.sort.is_some() {
                    Zone::Inside
                } else if y < 0.25 {
                    Zone::Before
                } else if y > 0.75 {
                    Zone::After
                } else {
                    Zone::Inside
                };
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
