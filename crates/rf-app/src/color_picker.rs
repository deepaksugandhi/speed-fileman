//! A colour picker you click, no code: a field of shades (left: grey, right: full colour; top: light, bottom: dark), a strip of hues
//! under it, a few plain colours, "default", and "type a colour…" for #RRGGBB. The caller decides what a pick changes:
//! `on_pick(Some(c))` for a colour, `on_pick(None)` for the default.

use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::prompt;
use crate::t;
use crate::theme::{self, Palette};

/// Plain colours: white, light grey, grey, dark grey, black, then the Fluent set.
pub const PALETTE: [u32; 14] = [0xFFFFFF, 0xF3F3F3, 0xA0A0A0, 0x404040, 0x202020, 0x000000, 0x0078D4, 0x8764B8, 0xE3008C, 0xE81123, 0xF7630C, 0xFFB900, 0x107C10, 0x00B7C3];

const COLS: usize = 24;
const ROWS: usize = 10;
const HUES: usize = 36;
const CELL: f32 = 12.;

/// The hue (0..360, in tenths) the field shows while the chosen colour is grey and has none of its own.
static HUE: AtomicU32 = AtomicU32::new(2100);

/// What a written colour is kept as ("#RRGGBB"), or what to tell the user.
pub fn answer(text: &str) -> Result<String, String> {
    rf_win::accent::parse_hex(text).map(rf_win::accent::to_hex).ok_or_else(|| t!("Rengi #RRGGBB biçiminde yazın, örneğin #F7630C.").to_string())
}

/// Hue (degrees), saturation, value (0..1) -> 0xRRGGBB.
pub fn from_hsv(h: f32, s: f32, v: f32) -> u32 {
    let (h, c) = (h.rem_euclid(360.) / 60., v * s);
    let x = c * (1. - (h % 2. - 1.).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let m = v - c;
    let q = |f: f32| ((f + m) * 255.).round().clamp(0., 255.) as u32;
    q(r) << 16 | q(g) << 8 | q(b)
}

/// 0xRRGGBB -> (hue in degrees, saturation, value).
pub fn to_hsv(c: u32) -> (f32, f32, f32) {
    let (r, g, b) = (((c >> 16) & 255) as f32 / 255., ((c >> 8) & 255) as f32 / 255., (c & 255) as f32 / 255.);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    let h = if d == 0. {
        0.
    } else if mx == r {
        60. * ((g - b) / d).rem_euclid(6.)
    } else if mx == g {
        60. * ((b - r) / d + 2.)
    } else {
        60. * ((r - g) / d + 4.)
    };
    (h, if mx == 0. { 0. } else { d / mx }, mx)
}

/// The picker. `current`: the chosen colour (None: the default). `default_label`: the text of the default chip (None: no such chip).
/// `title`: the heading of the "type a colour" dialog. `id` keeps the element ids of two pickers on one page apart.
pub fn color_picker(id: &'static str, p: &Palette, current: Option<u32>, default_label: Option<&'static str>, title: &'static str, on_pick: impl Fn(Option<u32>, &mut App) + 'static) -> AnyElement {
    let on_pick = Rc::new(on_pick);
    // the hue in use: the colour's own, or the last one chosen while the colour is grey
    let hue = match current.map(to_hsv) {
        Some((h, s, v)) if s > 0.05 && v > 0.05 => {
            HUE.store((h * 10.) as u32, Relaxed);
            h
        }
        _ => HUE.load(Relaxed) as f32 / 10.,
    };
    let (cur_s, cur_v) = current.map(|c| { let (_, s, v) = to_hsv(c); (s, v) }).unwrap_or((0.65, 0.9));
    let edge = |on: bool| if on { p.text } else { gpui_kit::transparent_black() };

    // the field: saturation grows to the right, value falls downwards
    let mut field = v_flex().rounded(theme::RADIUS_SM).overflow_hidden().border_1().border_color(p.border);
    let near = |a: f32, b: f32, n: usize| (a - b).abs() < 0.5 / n as f32;
    for r in 0..ROWS {
        let v = 1. - r as f32 / (ROWS - 1) as f32 * 0.92;
        let mut row = h_flex();
        for c in 0..COLS {
            let s = c as f32 / (COLS - 1) as f32;
            let col = from_hsv(hue, s, v);
            let f = on_pick.clone();
            let on = current.is_some() && near(cur_s, s, COLS - 1) && near(cur_v, v, ROWS - 1);
            row = row.child(div().id((id, 1 + r * 100 + c)).size(px(CELL)).bg(gpui_kit::rgb(col)).border_1().border_color(edge(on)).cursor_pointer().on_click(move |_, _, cx| f(Some(col), cx)));
        }
        field = field.child(row);
    }
    // the hues, at the saturation and value of the colour (or a lively one)
    let mut strip = h_flex().rounded(theme::RADIUS_SM).overflow_hidden().border_1().border_color(p.border);
    for i in 0..HUES {
        let h = i as f32 * 360. / HUES as f32;
        let col = from_hsv(h, cur_s.max(0.5), cur_v.max(0.6));
        let f = on_pick.clone();
        let on = (hue - h).abs() < 5.;
        strip = strip.child(div().id((id, 5000 + i)).w(px(CELL * COLS as f32 / HUES as f32)).h(px(CELL)).bg(gpui_kit::rgb(col)).border_b_2().border_color(edge(on)).cursor_pointer().on_click(move |_, _, cx| {
            HUE.store((h * 10.) as u32, Relaxed);
            f(Some(col), cx)
        }));
    }

    let chip = |id: (&'static str, usize), label: &'static str, on: bool| {
        div().id(id).h(px(26.)).px_3().flex().items_center().rounded(theme::RADIUS_SM).border_1().border_color(if on { p.accent } else { p.border }).bg(p.hover).text_sm().cursor_pointer().hover(|d| d.bg(p.pressed)).child(label)
    };
    let mut plain = h_flex().flex_wrap().gap_1p5().items_center();
    for (i, c) in PALETTE.into_iter().enumerate() {
        let f = on_pick.clone();
        plain = plain.child(div().id((id, 6000 + i)).size(px(20.)).rounded_full().bg(gpui_kit::rgb(c)).border_2().border_color(if current == Some(c) { p.accent } else { p.border }).cursor_pointer().on_click(move |_, _, cx| f(Some(c), cx)));
    }
    let shown = current.map(rf_win::accent::to_hex).unwrap_or_default();
    let mut actions = h_flex().gap_2().items_center();
    if let Some(label) = default_label {
        let f = on_pick.clone();
        actions = actions.child(chip((id, 7000), label, current.is_none()).on_click(move |_, _, cx| f(None, cx)));
    }
    let f = on_pick;
    actions = actions.child(chip((id, 7001), t!("Rengi yazın…"), false).on_click(move |_, window, cx| {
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
    }));
    // the colour as it is now, beside the hex
    let swatch = div().w(px(44.)).h(px(26.)).rounded(theme::RADIUS_SM).border_1().border_color(p.border).when_some(current, |d, c| d.bg(gpui_kit::rgb(c)));
    actions = actions.child(swatch).child(div().text_xs().text_color(p.text_secondary).child(if current.is_some() { rf_win::accent::to_hex(current.unwrap_or(0)) } else { String::new() }));
    v_flex().gap_2().items_start().child(field).child(strip).child(plain).child(actions).into_any_element()
}

#[cfg(test)]
mod tests {
    #[test]
    fn answers_palette_and_hsv() {
        assert_eq!(super::answer("f7630c"), Ok("#F7630C".to_string()));
        assert!(super::answer("turuncu").is_err());
        let unique: std::collections::HashSet<u32> = super::PALETTE.into_iter().collect();
        assert_eq!(unique.len(), super::PALETTE.len());
        assert_eq!(super::from_hsv(0., 1., 1.), 0xFF0000);
        assert_eq!(super::from_hsv(120., 1., 1.), 0x00FF00);
        assert_eq!(super::from_hsv(240., 0., 0.), 0);
        for c in [0xF7630C, 0x0078D4, 0x107C10, 0xFFB900] {
            let (h, s, v) = super::to_hsv(c);
            let back = super::from_hsv(h, s, v);
            let d = |a: u32, b: u32| (a as i32 - b as i32).abs();
            assert!(d(back >> 16, c >> 16) <= 1 && d(back >> 8 & 255, c >> 8 & 255) <= 1 && d(back & 255, c & 255) <= 1, "{c:06X} {back:06X}");
        }
    }
}
