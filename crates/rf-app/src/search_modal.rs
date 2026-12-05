//! Ctrl+F: the search window. A modal over the lister: a name box, filters that are no text (kind, size, date, hidden items), and the
//! hits in their folder tree (the folders that lead to a hit are drawn too, dimmed). A double click on a folder opens it as a tab,
//! on a file opens the file.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::assets::IconName as L;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{self, Palette};

pub enum SearchModalEvent {
    Dismiss,
    OpenFolder(PathBuf),
    OpenFile(PathBuf),
}
impl EventEmitter<SearchModalEvent> for SearchModal {}

/// The most hits one search keeps (the walk stops there).
const MAX_HITS: usize = 20_000;
const ROW_H: f32 = 26.;
const MB: u64 = 1 << 20;
const DAY: i64 = 86_400_000;
const SIZE_W: f32 = 72.;
const DATE_W: f32 = 84.;

const KINDS: [(&str, &[&str]); 9] = [
    ("Any kind", &[]),
    ("Folders", &[]),
    ("Files", &[]),
    ("Images", &["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "svg", "heic", "ico"]),
    ("Video", &["mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "flv"]),
    ("Audio", &["mp3", "wav", "flac", "aac", "ogg", "m4a", "wma"]),
    ("Documents", &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "rtf", "odt", "csv"]),
    ("Archives", &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "iso"]),
    ("Code", &["rs", "py", "js", "ts", "tsx", "jsx", "c", "cpp", "h", "cs", "java", "go", "json", "toml", "yml", "yaml", "html", "css"]),
];
const SIZES: [(&str, u64, u64); 6] = [
    ("Any size", 0, u64::MAX),
    ("Over 1 MB", MB, u64::MAX),
    ("Over 10 MB", 10 * MB, u64::MAX),
    ("Over 100 MB", 100 * MB, u64::MAX),
    ("Over 1 GB", 1024 * MB, u64::MAX),
    ("Under 1 MB", 0, MB),
];
const WHEN: [(&str, i64); 5] = [("Any date", 0), ("Last day", DAY), ("Last 7 days", 7 * DAY), ("Last 30 days", 30 * DAY), ("Last year", 365 * DAY)];

#[derive(Clone, Copy, Default, PartialEq)]
struct Filters {
    /// Bit k set: KINDS[k] is wanted (none set: any kind).
    kinds: u32,
    size: usize,
    when: usize,
    hidden: bool,
}

#[derive(Clone)]
struct Hit {
    path: PathBuf,
    dir: bool,
    size: u64,
    modified: i64,
}

enum Msg {
    /// Folders looked into so far, and the one being read.
    Progress(usize, String),
    Batch(Vec<Hit>),
    Done,
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// A hit if the item passes the filters that are no text.
fn accept(md: &std::fs::Metadata, path: &Path, f: &Filters, now: i64) -> Option<Hit> {
    let dir = md.is_dir();
    if f.kinds != 0 {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let wanted = (1..KINDS.len()).filter(|k| f.kinds >> k & 1 == 1).any(|k| match k {
            1 => dir,
            2 => !dir,
            k => !dir && KINDS[k].1.contains(&ext.as_str()),
        });
        if !wanted {
            return None;
        }
    }
    let size = if dir { 0 } else { md.len() };
    let (_, min, max) = SIZES[f.size];
    if f.size != 0 && (dir || size < min || size > max) {
        return None;
    }
    let modified = md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
    let span = WHEN[f.when].1;
    if span != 0 && modified < now - span {
        return None;
    }
    Some(Hit { path: path.to_path_buf(), dir, size, modified })
}

/// "*" and "?" wildcards over a lowercase name.
fn glob(p: &[char], t: &[char]) -> bool {
    match p.split_first() {
        None => t.is_empty(),
        Some(('*', rest)) => (0..=t.len()).any(|i| glob(rest, &t[i..])),
        Some((c, rest)) => t.split_first().is_some_and(|(x, tr)| (*c == '?' || c == x) && glob(rest, tr)),
    }
}

/// The search thread: our name index when it covers the folder, else a walk of it.
fn run(root: PathBuf, query: String, f: Filters, cancel: Arc<AtomicBool>, tx: mpsc::UnboundedSender<Msg>) {
    let now = now_ms();
    let mut total = 0usize;
    let mut batch = Vec::new();
    let push = |h: Hit, batch: &mut Vec<Hit>, total: &mut usize| {
        batch.push(h);
        *total += 1;
        if batch.len() >= 200 {
            let _ = tx.unbounded_send(Msg::Batch(std::mem::take(batch)));
        }
    };
    let q = query.trim().to_lowercase();
    let indexed = if q.is_empty() { None } else { rf_win::indexer::search(&crate::search_kinds::expand(&q), &root, f.hidden, MAX_HITS * 2) };
    if let Some(paths) = indexed {
        for p in paths {
            if cancel.load(Ordering::Relaxed) || total >= MAX_HITS {
                break;
            }
            if let Ok(md) = std::fs::metadata(&p)
                && let Some(h) = accept(&md, &p, &f, now)
            {
                push(h, &mut batch, &mut total);
            }
        }
    } else {
        // ponytail: plain name match / wildcards; "kind:" words are the index's. A walk has no ranking.
        let pat: Vec<char> = q.chars().collect();
        let wild = q.contains(['*', '?']);
        let mut stack = vec![root];
        let (mut scanned, mut last) = (0usize, std::time::Instant::now());
        while let Some(dir) = stack.pop() {
            if cancel.load(Ordering::Relaxed) || total >= MAX_HITS {
                break;
            }
            scanned += 1;
            // every moment or so: what was found so far, and where the walk is (a slow folder must not look like nothing found)
            if last.elapsed() > std::time::Duration::from_millis(150) {
                last = std::time::Instant::now();
                if !batch.is_empty() {
                    let _ = tx.unbounded_send(Msg::Batch(std::mem::take(&mut batch)));
                }
                let _ = tx.unbounded_send(Msg::Progress(scanned, dir.display().to_string()));
            }
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                use std::os::windows::fs::MetadataExt;
                let Ok(md) = e.metadata() else { continue };
                let attrs = md.file_attributes();
                if !f.hidden && attrs & 0x2 != 0 {
                    continue;
                }
                let path = e.path();
                if md.is_dir() && attrs & 0x400 == 0 {
                    stack.push(path.clone());
                }
                let name = e.file_name().to_string_lossy().to_lowercase();
                let name_ok = q.is_empty() || if wild { glob(&pat, &name.chars().collect::<Vec<_>>()) } else { name.contains(&q) };
                if name_ok && let Some(h) = accept(&md, &path, &f, now) {
                    push(h, &mut batch, &mut total);
                }
            }
        }
    }
    if !batch.is_empty() {
        let _ = tx.unbounded_send(Msg::Batch(batch));
    }
    let _ = tx.unbounded_send(Msg::Done);
}

#[derive(Default)]
struct Tree {
    name: String,
    kids: BTreeMap<String, Tree>,
    hit: Option<Hit>,
}

impl Tree {
    fn is_dir(&self) -> bool {
        !self.kids.is_empty() || self.hit.as_ref().is_some_and(|h| h.dir)
    }
}

struct Row {
    path: PathBuf,
    name: String,
    depth: usize,
    dir: bool,
    /// A hit itself, not just a folder on the way to one.
    hit: Option<Hit>,
    has_kids: bool,
}

/// How the hits are ordered inside each folder: (column: 0 name, 1 size, 2 modified; ascending). Folders stay first.
type Sort = (u8, bool);

fn flatten(t: &Tree, path: &Path, depth: usize, collapsed: &HashSet<PathBuf>, sort: Sort, out: &mut Vec<Row>) {
    let mut kids: Vec<(&String, &Tree)> = t.kids.iter().collect();
    kids.sort_by(|(ka, a), (kb, b)| {
        let dirs = b.is_dir().cmp(&a.is_dir());
        if dirs != std::cmp::Ordering::Equal {
            return dirs;
        }
        let of = |t: &Tree| t.hit.as_ref().map_or((0, 0), |h| (h.size, h.modified));
        let o = match sort.0 {
            1 => of(a).0.cmp(&of(b).0),
            2 => of(a).1.cmp(&of(b).1),
            _ => ka.cmp(kb),
        }
        .then_with(|| ka.cmp(kb));
        if sort.1 { o } else { o.reverse() }
    });
    for (_, k) in kids {
        let p = path.join(&k.name);
        out.push(Row { path: p.clone(), name: k.name.clone(), depth, dir: k.is_dir(), hit: k.hit.clone(), has_kids: !k.kids.is_empty() });
        if !k.kids.is_empty() && !collapsed.contains(&p) {
            flatten(k, &p, depth + 1, collapsed, sort, out);
        }
    }
}

fn fmt_size(b: u64) -> String {
    match b {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= MB => format!("{:.1} MB", b as f64 / MB as f64),
        b if b >= 1024 => format!("{} KB", b / 1024),
        b => format!("{b} B"),
    }
}

/// "2026-11-30" from milliseconds since 1970 (days to civil date).
fn fmt_date(ms: i64) -> String {
    let z = ms.div_euclid(DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub struct SearchModal {
    input: Entity<InputState>,
    root: PathBuf,
    filters: Filters,
    sort: Sort,
    /// The open filter menu (0 kind, 1 size, 2 date).
    menu: Option<u8>,
    hits: Vec<Hit>,
    rows: Vec<Row>,
    collapsed: HashSet<PathBuf>,
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
    running: bool,
    started: std::time::Instant,
    scanned: usize,
    current: String,
    _tick: Option<Task<()>>,
    truncated: bool,
    cancel: Arc<AtomicBool>,
    task: Option<Task<()>>,
    _sub: Subscription,
}

impl SearchModal {
    pub fn new(root: PathBuf, query: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search names in this folder and below  (* and ? work)"));
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.start(cx);
            }
        });
        input.update(cx, |s, cx| {
            s.set_value(query.clone(), window, cx);
            s.focus(window, cx)
        });
        let mut this = Self {
            input,
            root,
            filters: Filters::default(),
            sort: (0, true),
            menu: None,
            hits: Vec::new(),
            rows: Vec::new(),
            collapsed: HashSet::new(),
            selected: None,
            scroll: UniformListScrollHandle::new(),
            running: false,
            started: std::time::Instant::now(),
            scanned: 0,
            current: String::new(),
            _tick: None,
            truncated: false,
            cancel: Arc::new(AtomicBool::new(false)),
            task: None,
            _sub: sub,
        };
        if !query.trim().is_empty() {
            this.start(cx);
        }
        this
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.hits.clear();
        self.truncated = false;
        self.selected = None;
        let query = self.input.read(cx).value().to_string();
        if query.trim().is_empty() && self.filters == Filters::default() {
            self.running = false;
            self.task = None;
            self.rebuild();
            cx.notify();
            return;
        }
        self.running = true;
        self.started = std::time::Instant::now();
        self.scanned = 0;
        self.current.clear();
        self.rebuild();
        // the clock and the moving bar need a redraw now and then, whether anything arrives or not
        self._tick = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(120)).await;
                let on = this.update(cx, |t, cx| {
                    if t.running {
                        cx.notify();
                    }
                    t.running
                });
                if !on.unwrap_or(false) {
                    break;
                }
            }
        }));
        let (tx, mut rx) = mpsc::unbounded();
        let (root, f, cancel) = (self.root.clone(), self.filters, self.cancel.clone());
        std::thread::Builder::new().name("rf-search-modal".into()).spawn(move || run(root, query, f, cancel, tx)).ok();
        self.task = Some(cx.spawn(async move |this, cx| {
            while let Some(m) = rx.next().await {
                let done = matches!(m, Msg::Done);
                if this.update(cx, |t, cx| t.apply(m, cx)).is_err() || done {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn apply(&mut self, m: Msg, cx: &mut Context<Self>) {
        match m {
            Msg::Batch(v) => {
                self.hits.extend(v);
                if self.hits.len() >= MAX_HITS {
                    self.truncated = true;
                    self.cancel.store(true, Ordering::Relaxed);
                }
            }
            Msg::Progress(n, dir) => {
                self.scanned = n;
                self.current = dir;
            }
            Msg::Done => self.running = false,
        }
        self.rebuild();
        cx.notify();
    }

    /// The tree of the hits under the root, and its rows (what a collapsed folder hides is left out).
    fn rebuild(&mut self) {
        let mut top = Tree::default();
        for h in &self.hits {
            let Ok(rel) = h.path.strip_prefix(&self.root) else { continue };
            let mut node = &mut top;
            for c in rel.components() {
                let name = c.as_os_str().to_string_lossy().into_owned();
                node = node.kids.entry(name.to_lowercase()).or_insert_with(|| Tree { name, ..Tree::default() });
            }
            node.hit = Some(h.clone());
        }
        self.rows.clear();
        flatten(&top, &self.root, 0, &self.collapsed, self.sort, &mut self.rows);
        if self.selected.is_some_and(|i| i >= self.rows.len()) {
            self.selected = None;
        }
    }

    fn activate(&mut self, ix: usize, clicks: usize, cx: &mut Context<Self>) {
        self.selected = Some(ix);
        if clicks >= 2
            && let Some(r) = self.rows.get(ix)
        {
            cx.emit(if r.dir { SearchModalEvent::OpenFolder(r.path.clone()) } else { SearchModalEvent::OpenFile(r.path.clone()) });
        }
        cx.notify();
    }

    fn toggle(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(r) = self.rows.get(ix) {
            let p = r.path.clone();
            if !self.collapsed.remove(&p) {
                self.collapsed.insert(p);
            }
            self.rebuild();
            cx.notify();
        }
    }

    fn chip(&self, id: &'static str, label: String, on: bool, p: &Palette, cx: &mut Context<Self>, f: impl Fn(&mut Filters) + 'static) -> AnyElement {
        div()
            .id(id)
            .px_2()
            .h(px(24.))
            .flex()
            .items_center()
            .rounded(theme::RADIUS_SM)
            .text_xs()
            .cursor_pointer()
            .border_1()
            .border_color(if on { p.accent } else { p.border })
            .when(on, |d| d.text_color(p.accent))
            .hover(|s| s.bg(p.hover))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                f(&mut this.filters);
                this.start(cx);
            }))
            .into_any_element()
    }

    /// A filter as a drop-down: the button, and under it (while open) the choices; `pick` changes the filter for choice i.
    fn dropdown(&self, id: u8, label: String, on: bool, items: Vec<(String, bool)>, p: &Palette, cx: &mut Context<Self>, pick: impl Fn(&mut Self, usize) + Clone + 'static) -> AnyElement {
        let open = self.menu == Some(id);
        let list = open.then(|| {
            let mut col = v_flex()
                .absolute()
                .top(px(28.))
                .left_0()
                .min_w(px(170.))
                .py_1()
                .rounded(theme::RADIUS)
                .bg(p.card_bg)
                .border_1()
                .border_color(p.border)
                .shadow_lg()
                .occlude();
            for (i, (text, checked)) in items.into_iter().enumerate() {
                let pick = pick.clone();
                col = col.child(
                    h_flex()
                        .id(("sm-dd-item", i))
                        .mx_1()
                        .px_2()
                        .h(px(26.))
                        .gap_2()
                        .items_center()
                        .rounded(theme::RADIUS_SM)
                        .text_sm()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.hover))
                        .child(div().size(px(14.)).children(checked.then(|| Icon::new(L::Check).size(px(12.)).text_color(p.accent))))
                        .child(text)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                pick(this, i);
                                this.start(cx);
                            }),
                        ),
                );
            }
            deferred(col).with_priority(5)
        });
        div()
            .relative()
            .child(
                div()
                    .id(("sm-dd", id as usize))
                    .px_2()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .rounded(theme::RADIUS_SM)
                    .text_xs()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if on { p.accent } else { p.border })
                    .when(on, |d| d.text_color(p.accent))
                    .hover(|s| s.bg(p.hover))
                    .child(label)
                    .child(Icon::new(L::ChevronDown).size(px(11.)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.menu = if this.menu == Some(id) { None } else { Some(id) };
                            cx.notify();
                        }),
                    ),
            )
            .children(list)
            .into_any_element()
    }

    /// A column header: a click sorts by it, a second click turns the order round.
    fn head_cell(&self, id: &'static str, label: &'static str, col: u8, w: Option<f32>, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let sorted = self.sort.0 == col;
        let arrow = if !sorted { "" } else if self.sort.1 { " ▲" } else { " ▼" };
        div()
            .id(id)
            .when_some(w, |d, w| d.w(px(w)).flex_shrink_0().text_right())
            .when(w.is_none(), |d| d.flex_1().pl(px(30.)))
            .text_xs()
            .text_color(if sorted { p.text } else { p.text_secondary })
            .cursor_pointer()
            .hover(|s| s.text_color(p.text))
            .child(format!("{label}{arrow}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.sort = if this.sort.0 == col { (col, !this.sort.1) } else { (col, col == 0) };
                this.rebuild();
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_rows(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = Palette::for_window(window);
        range
            .filter_map(|ix| {
                let r = self.rows.get(ix)?;
                let sel = self.selected == Some(ix);
                let collapsed = self.collapsed.contains(&r.path);
                let (has_kids, dir, depth, is_hit) = (r.has_kids, r.dir, r.depth, r.hit.is_some());
                let meta = r.hit.as_ref().filter(|h| !h.dir).map(|h| (fmt_size(h.size), fmt_date(h.modified)));
                Some(
                    h_flex()
                        .id(("sm-row", ix))
                        .h(px(ROW_H))
                        .w_full()
                        .pl(px(6. + depth as f32 * 18.))
                        .pr_2()
                        .gap_1()
                        .items_center()
                        .rounded(theme::RADIUS_SM)
                        .text_sm()
                        .when(sel, |d| d.bg(p.selection))
                        .when(!sel, |d| d.hover(|s| s.bg(p.hover)))
                        .child(if has_kids {
                            div()
                                .id(("sm-tog", ix))
                                .size(px(16.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(Icon::new(if collapsed { L::ChevronRight } else { L::ChevronDown }).size(px(12.)).text_color(p.text_secondary))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.toggle(ix, cx)
                                }))
                                .into_any_element()
                        } else {
                            div().size(px(16.)).into_any_element()
                        })
                        .child(Icon::new(if dir { L::Folder } else { L::File }).size(px(14.)).text_color(if dir { p.accent } else { p.text_secondary }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(if is_hit { p.text } else { p.text_tertiary })
                                .child(r.name.clone()),
                        )
                        .child(div().w(px(SIZE_W)).flex_shrink_0().text_xs().text_right().text_color(p.text_tertiary).child(meta.as_ref().map(|m| m.0.clone()).unwrap_or_default()))
                        .child(div().w(px(DATE_W)).flex_shrink_0().text_xs().text_right().text_color(p.text_tertiary).child(meta.map(|m| m.1).unwrap_or_default()))
                        .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| this.activate(ix, ev.click_count(), cx)))
                        .into_any_element(),
                )
            })
            .collect()
    }
}

impl Render for SearchModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_window(window);
        let f = self.filters;
        let status = if self.running {
            let ms = self.started.elapsed().as_millis();
            let place = if self.scanned == 0 { "name index".to_string() } else { format!("{} folders checked", self.scanned) };
            format!("Searching{}  {} found  ·  {place}  ·  {}s", ".".repeat((ms / 400 % 4) as usize), self.hits.len(), ms / 1000)
        } else if self.truncated {
            format!("First {MAX_HITS} results (narrow the search)")
        } else if self.hits.is_empty() && self.input.read(cx).value().trim().is_empty() && f == Filters::default() {
            "Type a name and press Enter".to_string()
        } else {
            format!("{} results", self.hits.len())
        };
        let n = self.rows.len();
        let list = uniform_list("sm-list", n, cx.processor(|this, range, window, cx| this.render_rows(range, window, cx))).track_scroll(&self.scroll).flex_1().px_1();
        let picked: Vec<usize> = (1..KINDS.len()).filter(|k| f.kinds >> k & 1 == 1).collect();
        let kind_label = match picked.len() {
            0 => "Any kind".to_string(),
            1 => KINDS[picked[0]].0.to_string(),
            n => format!("{n} kinds"),
        };
        let kind_items = (1..KINDS.len()).map(|k| (KINDS[k].0.to_string(), f.kinds >> k & 1 == 1)).collect();
        let mut size_items: Vec<(String, bool)> = SIZES.iter().enumerate().map(|(i, s)| (s.0.to_string(), i == f.size)).collect();
        size_items[0].0 = "Any size".into();
        let when_items = WHEN.iter().enumerate().map(|(i, w)| (w.0.to_string(), i == f.when)).collect();
        let chips = h_flex()
            .gap_2()
            .flex_wrap()
            // (kinds: several can be ticked, the menu stays open; size and date: one choice, the menu closes)
            .child(self.dropdown(0, kind_label, f.kinds != 0, kind_items, &p, cx, |t, i| t.filters.kinds ^= 1 << (i + 1)))
            .child(self.dropdown(1, SIZES[f.size].0.into(), f.size != 0, size_items, &p, cx, |t, i| {
                t.filters.size = i;
                t.menu = None;
            }))
            .child(self.dropdown(2, WHEN[f.when].0.into(), f.when != 0, when_items, &p, cx, |t, i| {
                t.filters.when = i;
                t.menu = None;
            }))
            .child(self.chip("sm-hidden", "Hidden items".into(), f.hidden, &p, cx, |f| f.hidden = !f.hidden));
        let header = h_flex()
            .px_1()
            .pr_2()
            .h(px(22.))
            .items_center()
            .border_b_1()
            .border_color(p.border)
            .child(self.head_cell("sm-h-name", "Name", 0, None, &p, cx))
            .child(self.head_cell("sm-h-size", "Size", 1, Some(SIZE_W), &p, cx))
            .child(self.head_cell("sm-h-date", "Modified", 2, Some(DATE_W), &p, cx));
        div()
            .id("search-modal-scrim")
            .absolute()
            .inset_0()
            .bg(hsla(0., 0., 0., 0.3))
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(SearchModalEvent::Dismiss)))
            .child(
                v_flex()
                    .id("search-modal")
                    .absolute()
                    .top(px(48.))
                    .bottom(px(48.))
                    .left(relative(0.5))
                    .ml(px(-380.))
                    .w(px(760.))
                    .p_3()
                    .gap_2()
                    .rounded(theme::RADIUS)
                    .bg(p.card_bg)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, _, cx| {
                            // (a press in the window closes an open filter menu)
                            cx.stop_propagation();
                            if this.menu.take().is_some() {
                                cx.notify();
                            }
                        }),
                    )
                    .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                        let n = this.rows.len();
                        match ev.keystroke.key.as_str() {
                            "down" if n > 0 => {
                                let i = this.selected.map_or(0, |i| (i + 1).min(n - 1));
                                this.selected = Some(i);
                                this.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                                cx.stop_propagation();
                                cx.notify();
                            }
                            "up" if n > 0 => {
                                let i = this.selected.map_or(0, |i| i.saturating_sub(1));
                                this.selected = Some(i);
                                this.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                                cx.stop_propagation();
                                cx.notify();
                            }
                            "escape" => {
                                cx.stop_propagation();
                                cx.emit(SearchModalEvent::Dismiss);
                            }
                            _ => {}
                        }
                    }))
                    .child(
                        div().h(px(38.)).px_2().flex().items_center().rounded(theme::RADIUS_SM).bg(p.hover).child(
                            Input::new(&self.input).appearance(false).prefix(Icon::new(L::Search).size(px(14.)).text_color(p.text_secondary)),
                        ),
                    )
                    .child(chips)
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_tertiary)
                            .truncate()
                            .child(format!("{status}   ·   in {}", self.root.display())),
                    )
                    .child(div().h(px(3.)).w_full().rounded_full().when(self.running, |d| {
                        // a bar sweeping to and fro while the search goes on
                        let t = (self.started.elapsed().as_millis() % 1600) as f32 / 800.;
                        let pos = if t > 1. { 2. - t } else { t };
                        d.bg(p.hover).child(div().h_full().w(relative(0.25)).ml(relative(pos * 0.75)).rounded_full().bg(p.accent))
                    }))
                    .child(header)
                    .child(if n == 0 && self.running {
                        v_flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .gap_1()
                            .text_color(p.text_secondary)
                            .child(div().text_base().child("Searching…"))
                            .child(div().max_w(px(640.)).truncate().text_xs().text_color(p.text_tertiary).child(if self.current.is_empty() { format!("in {}", self.root.display()) } else { self.current.clone() }))
                            .into_any_element()
                    } else {
                        list.into_any_element()
                    })
                    .child(div().text_xs().text_color(p.text_tertiary).child("Double-click a folder to open it in a tab, a file to open it.  Esc closes.")),
            )
    }
}
