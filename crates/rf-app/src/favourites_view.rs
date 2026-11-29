//! The Favourites page (`Location::Favourites`): the links the user stored (see `favourites`), one row each. A click on a folder opens it in a
//! new tab beside this page (the workspace places it), a file opens with its program. The right-click menu opens, moves and removes;
//! files and folders dropped on the page are added. The list is `Settings::favourites`; every change goes through `settings::update`,
//! which refreshes the windows, so the page shows it at once.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::*;
use rf_core::Location;

use crate::favourites::{self, Favourite};
use crate::fluent_menu::{self, Item, Menu, MenuIcon};
use crate::folder_view::{self, FolderEvent, FolderView};
use crate::settings::{self, Settings};
use crate::t;
use crate::theme::Palette;

/// The page's content (the tab's place under the tab strip): the header with the count, then the rows, or a hint when there are none.
pub(crate) fn render(p: &Palette, cx: &mut Context<FolderView>) -> AnyElement {
    let favs = cx.global::<Settings>().favourites.clone();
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
            list = list.child(row(i, favs.len(), f, p, &me));
        }
        list.into_any_element()
    };
    let (pressed, drop_me) = (p.pressed, me.clone());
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
        .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(pressed))
        .on_drop(move |paths: &ExternalPaths, _, cx| {
            let paths = paths.paths().to_vec();
            let _ = drop_me.update(cx, |_, cx| add_paths(paths, cx));
        })
        .into_any_element()
}

/// One stored item: its icon, its name and the folder it is in (or that it is missing). A row whose item is missing does nothing on a click.
fn row(i: usize, count: usize, f: &Favourite, p: &Palette, me: &WeakEntity<FolderView>) -> AnyElement {
    let path = f.path.clone();
    // (a link whose target is gone is shown dimmed, not dropped: the user may plug the disk back in)
    let meta = std::fs::metadata(&path).ok();
    let exists = meta.is_some();
    let is_dir = meta.is_some_and(|m| m.is_dir());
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
        folder_view::open_in_background(path.to_path_buf(), cx);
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
        if let Some(parent) = path.parent().map(Path::to_path_buf) {
            let m = me.clone();
            v.push(Item::action(t!("Show in folder"), MenuIcon::Lucide(L::Folder), move |_, cx| {
                let parent = parent.clone();
                let _ = m.update(cx, |_, cx| cx.emit(FolderEvent::OpenInNewTab(Location::Path(parent))));
            }));
        }
        v.push(Item::Separator);
    }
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

/// Adds what was dropped on the page (files and folders), at the end of the list; the ones already there are left as they are.
fn add_paths(paths: Vec<PathBuf>, cx: &mut App) {
    settings::update(cx, |s| {
        for p in paths {
            favourites::add(&mut s.favourites, p);
        }
    });
}
