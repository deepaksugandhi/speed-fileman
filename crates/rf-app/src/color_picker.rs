//! The colour picker every colour setting uses: an optional "default" chip, the palette's swatches (Fluent's own set), and a
//! "my own colour…" chip that asks for #RRGGBB. The caller decides what a pick changes: `on_pick(Some(c))` for a colour,
//! `on_pick(None)` for the default.

use std::rc::Rc;

use gpui_kit::component::h_flex;
use gpui_kit::*;

use crate::prompt;
use crate::t;
use crate::theme::{self, Palette};

/// Blue, purple, magenta, red, orange, yellow, green, teal, grey; then white, light grey, dark grey, black (for backgrounds and text).
pub const PALETTE: [u32; 13] = [0x0078D4, 0x8764B8, 0xE3008C, 0xE81123, 0xF7630C, 0xFFB900, 0x107C10, 0x00B7C3, 0x69797E, 0xFFFFFF, 0xF3F3F3, 0x202020, 0x000000];

/// What a written colour is kept as ("#RRGGBB"), or what to tell the user.
pub fn answer(text: &str) -> Result<String, String> {
    rf_win::accent::parse_hex(text).map(rf_win::accent::to_hex).ok_or_else(|| t!("Rengi #RRGGBB biçiminde yazın, örneğin #F7630C.").to_string())
}

/// The picker. `current`: the chosen colour (None: the default). `default_label`: the text of the default chip (None: no such chip).
/// `title`: the heading of the "my own colour" dialog. `id` keeps the element ids of two pickers on one page apart.
pub fn color_picker(id: &'static str, p: &Palette, current: Option<u32>, default_label: Option<&'static str>, title: &'static str, on_pick: impl Fn(Option<u32>, &mut App) + 'static) -> AnyElement {
    let on_pick = Rc::new(on_pick);
    let chip = |id: (&'static str, usize), label: &'static str, on: bool| {
        div()
            .id(id)
            .h(px(28.))
            .px_3()
            .flex()
            .items_center()
            .rounded(theme::RADIUS_SM)
            .border_1()
            .border_color(if on { p.accent } else { p.border })
            .bg(p.hover)
            .text_sm()
            .cursor_pointer()
            .hover(|d| d.bg(p.pressed))
            .child(label)
    };
    let mut row = h_flex().flex_wrap().gap_2().items_center().justify_end();
    if let Some(label) = default_label {
        let f = on_pick.clone();
        row = row.child(chip((id, 1000), label, current.is_none()).on_click(move |_, _, cx| f(None, cx)));
    }
    for (i, c) in PALETTE.into_iter().enumerate() {
        let f = on_pick.clone();
        row = row.child(
            div()
                .id((id, i))
                .size(px(24.))
                .rounded_full()
                .bg(gpui_kit::rgb(c))
                .border_2()
                .border_color(if current == Some(c) { p.text } else { gpui_kit::transparent_black() })
                .cursor_pointer()
                .on_click(move |_, _, cx| f(Some(c), cx)),
        );
    }
    let shown = current.map(rf_win::accent::to_hex).unwrap_or_default();
    let own = current.is_some_and(|c| !PALETTE.contains(&c));
    let f = on_pick;
    row.child(chip((id, 1001), t!("Kendi rengim…"), own).on_click(move |_, window, cx| {
        let f = f.clone();
        prompt::show(
            title,
            Some(t!("Rengi #RRGGBB biçiminde yazın, örneğin #F7630C.").to_string()),
            Some((shown.clone(), "#F7630C".to_string())),
            vec![
                prompt::Button::new(t!("Kaydet"), prompt::Kind::Primary, move |text, _, cx| {
                    let c = rf_win::accent::parse_hex(&answer(&text.unwrap_or_default())?);
                    f(c, cx);
                    Ok(())
                }),
                prompt::Button::cancel(),
            ],
            window,
            cx,
        );
    }))
    .into_any_element()
}

#[cfg(test)]
mod tests {

    #[test]
    fn answers_and_palette() {
        assert_eq!(super::answer("f7630c"), Ok("#F7630C".to_string()));
        assert_eq!(super::answer(" #abc "), Ok("#AABBCC".to_string()));
        assert!(super::answer("turuncu").is_err());
        assert!(super::answer("").is_err());
        let unique: std::collections::HashSet<u32> = super::PALETTE.into_iter().collect();
        assert_eq!(unique.len(), super::PALETTE.len());
        assert!(super::PALETTE.iter().all(|c| *c <= 0xFF_FFFF));
    }
}
