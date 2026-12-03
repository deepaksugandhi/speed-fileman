//! The To Do page (Location::Todo, also shown in the pop-up window): the task tree with a status menu on every row, an Archived list,
//! and drag and drop to reorder tasks or move them under another task. State that belongs to the view (what is folded, the search text,
//! which list is shown) lives here; the tasks live in todo_store.

use std::collections::HashSet;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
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
        let rows: Vec<(usize, Task)> = todo_store::read(cx, |s| todo::flatten(&s.tasks, &self.collapsed, &self.filter, None).into_iter().map(|(l, t)| (l, t.clone())).collect());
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
                    .on_click(move |ev, window, cx| {
                        fluent_menu::show(Menu { quick: Vec::new(), items: status_menu(id, status) }, ev.position(), window, cx);
                    }),
            )
            .child(div().flex_1().min_w_0().truncate().text_sm().text_color(p.text).child(t.title.clone()))
            .child(
                div()
                    .id(("todo-prio", id))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(if prio == Priority::High { p.accent } else { p.text_secondary })
                    .child(prio.label())
                    .on_click(move |ev, window, cx| {
                        fluent_menu::show(Menu { quick: Vec::new(), items: priority_menu(id, prio) }, ev.position(), window, cx);
                    }),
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
                    fluent_menu::show(Menu { quick: Vec::new(), items: items.clone() }, ev.position(), window, cx);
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
