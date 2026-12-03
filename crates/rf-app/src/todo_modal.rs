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
        focus.focus(window, cx);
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
