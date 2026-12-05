//! A short message at the bottom of the window for an action that shows nothing by itself (a path copied, files put on the
//! clipboard...). One at a time, gone after a moment; the workspace of each window paints it (`status_center::action_toast`).
//! Callable from anywhere that has an `App`.

use std::time::Duration;

use gpui_kit::*;

/// How long a message stays.
const SHOWN_MS: u64 = 2200;

#[derive(Default)]
struct Toast {
    /// The message and the number of the call that set it (an older call's timer must not clear a newer message).
    msg: Option<(SharedString, u64)>,
    serial: u64,
}

impl Global for Toast {}

/// Shows `msg` for a moment, replacing the one on screen.
pub fn show(cx: &mut App, msg: impl Into<SharedString>) {
    let msg = msg.into();
    let serial = {
        let t = cx.default_global::<Toast>();
        t.serial += 1;
        t.msg = Some((msg, t.serial));
        t.serial
    };
    cx.refresh_windows();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(SHOWN_MS)).await;
        let _ = cx.update(|cx| {
            let t = cx.default_global::<Toast>();
            if t.msg.as_ref().is_some_and(|(_, s)| *s == serial) {
                t.msg = None;
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

/// The message on screen, if any.
pub fn current(cx: &App) -> Option<SharedString> {
    cx.try_global::<Toast>().and_then(|t| t.msg.as_ref().map(|(m, _)| m.clone()))
}
