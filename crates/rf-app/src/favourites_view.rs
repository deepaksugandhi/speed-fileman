//! The Favourites page (`Location::Favourites`): the links the user stored (see `favourites`), one row each. A click on a folder opens it in a
//! new tab beside this page (the workspace places it), a file opens with its program. The right-click menu opens, moves and removes;
//! files and folders dropped on the page are added. The list is `Settings::favourites`; every change goes through `settings::update`,
//! which refreshes the windows, so the page shows it at once.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::*;
use rf_core::Location;

use crate::favourites::{self, Favourite, Presence, PresenceCache};
use crate::prompt;
use crate::fluent_menu::{self, Item, Menu, MenuIcon};
use crate::folder_view::{self, FolderEvent, FolderView};
use crate::settings::{self, Settings};
use crate::t;
use crate::theme::Palette;

/// The page's content (the tab's place under the tab strip): the header with the count, then the rows, or a hint when there are none.
pub(crate) fn render(p: &Palette, cache: &mut PresenceCache, cx: &mut Context<FolderView>) -> AnyElement {
    let favs = cx.global::<Settings>().favourites.clone();
    if cache.wants_check(&favs, std::time::Instant::now()) {
        start_check(&favs, cache, cx);
    }
    let me = cx.entity().downgrade();
    let header = h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(t!("Favourites")))
        .child(div().text_sm().text_color(p.text_secondary).child(favs.len().to_string()));
    let body = if favs.is_empty() {
        div().w_full().py_12().child(div().text_sm().text_color(p.text_secondary).child(t!("Right-click a file or folder, then choose Add to Favourites, or drop one here."))).into_any_element()
    } else {
        let mut list = v_flex().w_full().gap_2();
        for (i, f) in favs.iter().enumerate() {
            list = list.child(row(i, favs.len(), f, cache.get(&f.path), p, &me));
        }
        list.into_any_element()
    };
    let (drop_bg, drop_border, drop_me) = (p.selection, p.accent, me.clone());
    div()
        .id("favourites-page")
        .size_full()
        .overflow_y_scroll()
        .p_6()
        .gap_4()
        .flex()
        .flex_col()
        .child(header)
        .child(body)
        .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(drop_bg).border_1().border_color(drop_border))
        // (the whole page is the drop target: header, rows and the empty space; the effect is a copy, as the file list shows for files)
        .on_drag_move::<ExternalPaths>(|ev: &DragMoveEvent<ExternalPaths>, _, _| {
            if ev.bounds.contains(&ev.event.position) {
                gpui_windows::dnd_hint::set(gpui_windows::dnd_hint::COPY);
            }
        })
        .on_drop(move |paths: &ExternalPaths, _, cx| {
            let paths = paths.paths().to_vec();
            let _ = drop_me.update(cx, |_, cx| add_paths(paths, cx));
        })
        .into_any_element()
}

/// One stored item: its icon, its name and the folder it is in (or that it is missing). A row whose item is missing does nothing on a click.
fn row(i: usize, count: usize, f: &Favourite, pr: Option<Presence>, p: &Palette, me: &WeakEntity<FolderView>) -> AnyElement {
    let path = f.path.clone();
    // (a link whose target is gone is shown dimmed, not dropped: the user may plug the disk back in)
    // (from the page's cache: an item not checked yet is drawn as present)
    let (exists, is_dir) = pr.map_or((true, false), |x| (x.exists, x.is_dir));
    let sub = {
        let parent = favourites::parent_text(f);
        if exists { parent } else if parent.is_empty() { t!("Not found").to_string() } else { format!("{} · {parent}", t!("Not found")) }
    };
    let icon = if is_dir { L::Folder } else { L::File };
    let items = menu_items(i, count, &path, is_dir, exists, me);
    let mut r = h_flex()
        .id(("favourite", i))
        .w_full()
        .p_3()
        .gap_3()
        .items_center()
        .rounded(crate::theme::RADIUS)
        .bg(p.tile_bg)
        .border_1()
        .border_color(p.border)
        .child(Icon::new(icon).size(px(20.)).text_color(if exists { p.accent } else { p.text_secondary }))
        .child(
            v_flex()
                .min_w_0()
                .flex_1()
                .child(div().text_sm().truncate().text_color(if exists { p.text } else { p.text_secondary }).child(favourites::display_name(f)))
                .child(div().text_xs().truncate().text_color(p.text_secondary).child(sub)),
        )
        .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
            fluent_menu::show(Menu { quick: Vec::new(), items: items.clone() }, ev.position, window, cx);
        });
    if exists {
        let me = me.clone();
        let hover = p.tile_hover;
        r = r.cursor_pointer().hover(|s| s.bg(hover)).on_click(move |_, _, cx| {
            let path = path.clone();
            let _ = me.update(cx, |_, cx| open_item(&path, is_dir, cx));
        });
    }
    r.into_any_element()
}

/// A folder opens in a new tab (beside this page, focused: the workspace places it); a file opens with the program that has it.
fn open_item(path: &Path, is_dir: bool, cx: &mut Context<FolderView>) {
    if is_dir {
        cx.emit(FolderEvent::OpenInNewTab(Location::Path(path.to_path_buf())));
    } else {
        open_file(path.to_path_buf(), cx.entity().downgrade(), cx);
    }
}

/// The row's right-click menu. `i` is the row's place in the list, `count` how many there are.
fn menu_items(i: usize, count: usize, path: &Path, is_dir: bool, exists: bool, me: &WeakEntity<FolderView>) -> Vec<Item> {
    let mut v = Vec::new();
    if exists {
        let (m, pth) = (me.clone(), path.to_path_buf());
        if is_dir {
            v.push(Item::action(t!("Open in new tab"), MenuIcon::Lucide(L::FolderOpen), move |_, cx| {
                let _ = m.update(cx, |_, cx| open_item(&pth, true, cx));
            }));
        } else {
            v.push(Item::action(t!("Open"), MenuIcon::Lucide(L::ExternalLink), move |_, cx| {
                let _ = m.update(cx, |_, cx| open_item(&pth, false, cx));
            }));
        }
        if let (Some(parent), Some(name)) = (path.parent().map(Path::to_path_buf), path.file_name().map(|n| n.to_string_lossy().into_owned())) {
            let m = me.clone();
            v.push(Item::action(t!("Show in folder"), MenuIcon::Lucide(L::Folder), move |_, cx| {
                let parent = parent.clone();
                let name = name.clone();
                let _ = m.update(cx, |_, cx| cx.emit(FolderEvent::OpenInNewTabSelecting(Location::Path(parent), name)));
            }));
        }
        v.push(Item::Separator);
    }
    let rn = path.to_path_buf();
    v.push(Item::action(t!("Rename..."), MenuIcon::Lucide(L::Pencil), move |window, cx| rename_dialog(rn.clone(), window, cx)));
    if i > 0 {
        v.push(Item::action(t!("Move up"), MenuIcon::Lucide(L::ArrowUp), move |_, cx| {
            settings::update(cx, |s| {
                favourites::move_up(&mut s.favourites, i);
            });
        }));
    }
    if i + 1 < count {
        v.push(Item::action(t!("Move down"), MenuIcon::Lucide(L::ArrowDown), move |_, cx| {
            settings::update(cx, |s| {
                favourites::move_down(&mut s.favourites, i);
            });
        }));
    }
    let pth = path.to_path_buf();
    v.push(Item::action(t!("Remove from Favourites"), MenuIcon::Lucide(L::X), move |_, cx| {
        let pth = pth.clone();
        settings::update(cx, |s| {
            favourites::remove(&mut s.favourites, &pth);
        });
    }));
    v
}

/// Starts the presence check of the stored items on a background thread (a dead network path can hold it for long) when none is running
/// and the cache wants one. The page is drawn again when the time is up, so the check is repeated while the page is shown.
fn start_check(favs: &[Favourite], cache: &mut PresenceCache, cx: &mut Context<FolderView>) {
    cache.begin();
    let paths: Vec<PathBuf> = favs.iter().map(|f| f.path.clone()).collect();
    let me = cx.entity().downgrade();
    cx.spawn(async move |this, cx| {
        let results = cx
            .background_executor()
            .spawn(async move { paths.into_iter().map(|p| {
                let presence = favourites::presence_of(&p);
                (p, presence)
            }).collect::<HashMap<PathBuf, Presence>>() })
            .await;
        let _ = this.update(cx, |v, cx| {
            v.fav_presence.finish(results, std::time::Instant::now());
            cx.notify();
        });
    })
    .detach();
    cx.spawn(async move |_, cx| {
        cx.background_executor().timer(favourites::RECHECK_EVERY).await;
        let _ = me.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

/// A file on the page opens exactly as a double click on it in the file list does: the same function on the same worker thread, so the
/// user's program for its type is used when there is a rule, Windows' default otherwise (through the shell, which takes the open for the
/// program already running when it can), and the packaged photo and media apps get the folder's neighbours. A shortcut to a folder opens
/// the folder in a tab.
fn open_file(path: PathBuf, me: WeakEntity<FolderView>, cx: &mut App) {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
        return folder_view::open_file_or_link(path, cx, move |dir, cx| {
            let _ = me.update(cx, |_, cx| cx.emit(FolderEvent::OpenInNewTab(Location::Path(dir))));
        });
    }
    folder_view::open_in_background(path, cx);
}

/// Rename... : a dialog prefilled with the name the item shows. A blank name takes the file's own name back.
fn rename_dialog(path: PathBuf, window: &mut Window, cx: &mut App) {
    let current = cx.global::<Settings>().favourites.iter().find(|f| f.path == path).map(favourites::display_name).unwrap_or_default();
    prompt::show(
        t!("Rename favourite"),
        Some(t!("Leave the name empty to show the file's own name.").to_string()),
        Some((current, String::new())),
        vec![
            prompt::Button::new(t!("Save"), prompt::Kind::Primary, move |text, _, cx| {
                let name = text.unwrap_or_default();
                let path = path.clone();
                settings::update(cx, move |s| {
                    favourites::rename(&mut s.favourites, &path, Some(name.as_str()));
                });
                Ok(())
            }),
            prompt::Button::cancel(),
        ],
        window,
        cx,
    );
}

/// Files and folders dropped on a Favourites tab (a tab has no folder of its own): added the way a drop on the page adds them.
pub(crate) fn add_dropped(paths: &ExternalPaths, cx: &mut App) {
    add_paths(paths.paths().to_vec(), cx);
}

/// The drop effect over a Favourites tab or the page: a copy, as the page has always shown it.
pub(crate) fn drop_hint(ev: &DragMoveEvent<ExternalPaths>, _: &mut Window, _: &mut App) {
    if ev.bounds.contains(&ev.event.position) {
        gpui_windows::dnd_hint::set(gpui_windows::dnd_hint::COPY);
    }
}

/// Adds what was dropped on the page (files and folders), at the end of the list; the ones already there are left as they are.
fn add_paths(paths: Vec<PathBuf>, cx: &mut App) {
    settings::update(cx, |s| {
        for p in paths {
            favourites::add(&mut s.favourites, p);
        }
    });
}
