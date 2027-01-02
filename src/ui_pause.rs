//! In-game Pause Menu settings page layout, inline button badges, and rendering.

use std::fmt::Write as _;
use std::sync::atomic::Ordering;
use std::sync::PoisonError;
use std::time::Instant;

use crate::button_icons::{self, IconId};
use crate::fov_sync;
use crate::pause_menu::{self, MenuAction, MenuRow, PausePageState};
use crate::vise::{
    release_pause_page_to_host, INPUT_IS_GAMEPAD, KEY_POLLER, MOUSE_TRACKER, NEED_ICON_RELEASE,
    PAD_POLLER, PAUSE_ANIM, PAUSE_PAGE, PAUSE_PAGE_OPEN, PAUSE_PAGE_VISIBLE,
};
use crate::vise_abi::{
    draw_crisp_text, icon_for_single, measure_crisp_text_w, monotonic_ms, try_draw_gradient,
    try_draw_icon, view_of, with_clip_rect, DrawView, Rect, Rgba, BACK_RELEASE_MAX_WAIT_S,
    BACK_RELEASE_SETTLE_S, PAUSE_FADE_IN_S, PAUSE_FADE_OUT_S, VISE_FONT_BOLD, VISE_FONT_REGULAR,
    VISE_GRADIENT_HORIZONTAL, VISE_GRADIENT_VERTICAL, VISE_TEXT_ALIGN_CENTER, VISE_TEXT_ALIGN_LEFT,
    VISE_TEXT_ALIGN_RIGHT,
};

#[derive(Clone, Copy)]
pub(crate) enum PauseAnim {
    Hidden,
    FadingIn(Instant),
    FadingOut {
        started: Instant,
        back_released_at: Option<Instant>,
        snapshot: PausePageState,
    },
}

fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Draws a smooth warm plum-magenta backdrop using VISE ABI 1.10 `draw_rect_gradient`
/// when available, with a banded fallback on older hosts.
unsafe fn draw_vice_backdrop(d: &DrawView, alpha: f32) {
    const BANDS: usize = 128;
    let vw = d.viewport_width;
    let vh = d.viewport_height;
    let (r0, g0, b0) = (0.486f32, 0.255f32, 0.467f32); // #7C4177
    let (r1, g1, b1) = (0.298f32, 0.149f32, 0.341f32); // #4C2657
                                                       // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if try_draw_gradient(
            d,
            0.0,
            0.0,
            vw,
            vh,
            r0,
            g0,
            b0,
            alpha,
            r1,
            g1,
            b1,
            alpha,
            VISE_GRADIENT_VERTICAL,
        ) {
            return;
        }
        for i in 0..BANDS {
            let y0 = ((i as f32) * vh / (BANDS as f32)).round();
            let y1 = (((i + 1) as f32) * vh / (BANDS as f32)).round();
            let h = y1 - y0;
            if h <= 0.0 {
                continue;
            }
            let t = (i as f32 + 0.5) / (BANDS as f32);
            let r = r0 + (r1 - r0) * t;
            let g = g0 + (g1 - g0) * t;
            let b = b0 + (b1 - b0) * t;
            d.draw_rect(0.0, y0, vw, h, r, g, b, alpha, 0.0);
        }
    }
}

unsafe fn draw_toggle_pill(d: &DrawView, rect: Rect, on: bool, selected: bool, s: f32, alpha: f32) {
    let pill_w = (48.0 * s).round();
    let pill_h = (24.0 * s).round();
    let pill_x = (rect.x + rect.w - pill_w).round();
    let pill_y = (rect.y + (rect.h - pill_h) * 0.5).round();
    let pill_r = pill_h * 0.5;
    let (br, bg, bb, ba) = if on {
        (0.937, 0.459, 0.663, 0.96)
    } else if selected {
        (0.48, 0.42, 0.52, 0.65)
    } else {
        (0.31, 0.22, 0.36, 0.65)
    };
    let (or, og, ob, oa) = if on {
        if selected {
            (0.16, 0.11, 0.22, 0.55)
        } else {
            (1.0, 0.94, 0.98, 0.55)
        }
    } else if selected {
        (0.18, 0.14, 0.24, 0.65)
    } else {
        (0.92, 0.88, 0.96, 0.52)
    };
    let knob_d = (18.0 * s).round();
    let knob_pad = ((pill_h - knob_d) * 0.5).round();
    let knob_x = if on {
        pill_x + pill_w - knob_d - knob_pad
    } else {
        pill_x + knob_pad
    };
    let knob_y = pill_y + knob_pad;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        d.draw_rect(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            br,
            bg,
            bb,
            ba * alpha,
            pill_r,
        );
        d.draw_rect_outline(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            or,
            og,
            ob,
            oa * alpha,
            pill_r,
            (1.2 * s).max(1.0),
        );
        d.draw_rect(
            knob_x,
            knob_y,
            knob_d,
            knob_d,
            0.99,
            0.98,
            1.0,
            alpha,
            knob_d * 0.5,
        );
        d.draw_rect_outline(
            knob_x,
            knob_y,
            knob_d,
            knob_d,
            0.16,
            0.12,
            0.20,
            0.35 * alpha,
            knob_d * 0.5,
            1.0,
        );
    }
}

/// Draws the signature bright-white-to-translucent-lavender selected row gradient bar
/// using VISE ABI 1.10 `draw_rect_gradient` when available, with a seamless slice fallback.
unsafe fn draw_selected_row_bar(d: &DrawView, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
    const SEGMENTS: usize = 128;
    let sy = y.round();
    let sh = h.round();
    let solid_w = (w * 0.32).round();
    let fade_x = x.round() + solid_w;
    let fade_w = (w - solid_w).max(0.0);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if fade_w > 0.0
            && try_draw_gradient(
                d,
                fade_x,
                sy,
                fade_w,
                sh,
                0.99,
                0.98,
                1.0,
                0.98 * alpha,
                0.80,
                0.74,
                0.84,
                0.28 * alpha,
                VISE_GRADIENT_HORIZONTAL,
            )
        {
            d.draw_rect(
                x.round(),
                sy,
                solid_w,
                sh,
                0.99,
                0.98,
                1.0,
                0.98 * alpha,
                0.0,
            );
            return;
        }
        for i in 0..SEGMENTS {
            let sx = (x + (i as f32) * w / (SEGMENTS as f32)).round();
            let nx = (x + ((i + 1) as f32) * w / (SEGMENTS as f32)).round();
            let sw = nx - sx;
            if sw <= 0.0 {
                continue;
            }
            let t = (i as f32 + 0.5) / (SEGMENTS as f32);
            let fade = ((t - 0.38) / 0.62).clamp(0.0, 1.0);
            let r = 0.98 - fade * 0.24;
            let g = 0.97 - fade * 0.27;
            let b = 0.99 - fade * 0.20;
            let a = (0.96 - fade * 0.54) * alpha;
            d.draw_rect(sx, sy, sw, sh, r, g, b, a, 0.0);
        }
    }
}

/// Draws a fading pink horizontal rule using ABI 1.10 `draw_rect_gradient` when available.
unsafe fn draw_fading_rule(d: &DrawView, rect: Rect, color: Rgba) {
    const SEGMENTS: usize = 24;
    let sy = rect.y.round();
    let sh = rect.h.max(1.0).round();
    let Rgba(r, g, b, max_alpha) = color;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if try_draw_gradient(
            d,
            rect.x.round(),
            sy,
            rect.w.round(),
            sh,
            r,
            g,
            b,
            max_alpha,
            r,
            g,
            b,
            0.0,
            VISE_GRADIENT_HORIZONTAL,
        ) {
            return;
        }
        let seg_w = rect.w / (SEGMENTS as f32);
        for i in 0..SEGMENTS {
            let t = (i as f32 + 0.5) / (SEGMENTS as f32);
            let a = max_alpha * (1.0 - t) * (1.0 - t * 0.35);
            if a <= 0.002 {
                continue;
            }
            let sx = (rect.x + (i as f32) * seg_w).round();
            let nx = (rect.x + ((i + 1) as f32) * seg_w).round();
            d.draw_rect(sx, sy, (nx - sx).max(1.0), sh, r, g, b, a, 0.0);
        }
    }
}

struct BadgeGlyphSpec<'a> {
    cx: f32,
    cy: f32,
    cap_h: f32,
    keycap: &'a str,
    is_circle_badge: bool,
    ps_symbols: bool,
    color: Rgba,
    s: f32,
}

unsafe fn draw_badge_glyph(d: &DrawView, spec: &BadgeGlyphSpec<'_>) {
    let Rgba(kr, kg, kb, alpha) = spec.color;
    let (cx, cy, cap_h, s) = (spec.cx, spec.cy, spec.cap_h, spec.s);
    let keycap = spec.keycap;
    let is_circle_badge = spec.is_circle_badge;
    let ps_symbols = spec.ps_symbols;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if is_circle_badge && ps_symbols {
            if keycap == "O" {
                let rad = (cap_h * 0.28).round();
                d.draw_rect_outline(
                    (cx - rad).round(),
                    (cy - rad).round(),
                    rad * 2.0,
                    rad * 2.0,
                    kr,
                    kg,
                    kb,
                    alpha,
                    rad,
                    (2.0 * s).max(1.5),
                );
                return;
            }
            if keycap == "X" {
                let arm = (cap_h * 0.24).round();
                let lw = (2.0 * s).max(1.5);
                d.draw_line(
                    cx - arm,
                    cy - arm,
                    cx + arm,
                    cy + arm,
                    kr,
                    kg,
                    kb,
                    alpha,
                    lw,
                );
                d.draw_line(
                    cx + arm,
                    cy - arm,
                    cx - arm,
                    cy + arm,
                    kr,
                    kg,
                    kb,
                    alpha,
                    lw,
                );
                return;
            }
        }
        let display = if keycap == "DPAD_LR" { "L/R" } else { keycap };
        let cap_text_size = (if is_circle_badge { 13.5 } else { 12.5 }) * s;
        draw_crisp_text(
            d,
            cx,
            cy - cap_text_size * 0.5 - 0.5 * s,
            view_of(display),
            cap_text_size,
            VISE_FONT_BOLD,
            kr,
            kg,
            kb,
            alpha,
            VISE_TEXT_ALIGN_CENTER,
        );
    }
}

unsafe fn try_draw_inline_badge_icon(
    d: &DrawView,
    line_rect: Rect,
    keycap: &str,
    input: InputStyle,
    s: f32,
    alpha: f32,
) -> Option<f32> {
    let icon_sz = (24.0 * s).round();
    let icon_y = (line_rect.y + (line_rect.h - icon_sz) * 0.5 + 0.5 * s).round();
    let tint = Rgba(0.98, 0.97, 1.0, 0.96 * alpha);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if input.is_pad && matches!(keycap, "LB / RB" | "L1 / R1" | "L / R") {
            let (left_ic, right_ic) = match input.pad_kind {
                pause_menu::GamepadKind::PlayStation => (IconId::PsL1, IconId::PsR1),
                pause_menu::GamepadKind::Nintendo => (IconId::SwitchL, IconId::SwitchR),
                pause_menu::GamepadKind::Xbox => (IconId::XboxLb, IconId::XboxRb),
            };
            let gap = (3.0 * s).round();
            if try_draw_icon(
                d,
                left_ic,
                Rect {
                    x: line_rect.x,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                tint,
            ) && try_draw_icon(
                d,
                right_ic,
                Rect {
                    x: line_rect.x + icon_sz + gap,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                tint,
            ) {
                return Some(icon_sz * 2.0 + gap);
            }
        }
        let icon = icon_for_single(keycap, input.is_pad, input.pad_kind)?;
        try_draw_icon(
            d,
            icon,
            Rect {
                x: line_rect.x,
                y: icon_y,
                w: icon_sz,
                h: icon_sz,
            },
            tint,
        )
        .then_some(icon_sz)
    }
}

struct InlineBadgeSpec<'a> {
    x: f32,
    line_y: f32,
    text_size: f32,
    keycap: &'a str,
    is_circle_badge: bool,
    ps_symbols: bool,
    input: InputStyle,
    s: f32,
    alpha: f32,
}

unsafe fn draw_inline_badge(d: &DrawView, spec: &InlineBadgeSpec<'_>) -> f32 {
    let (x, line_y, text_size, s, alpha) =
        (spec.x, spec.line_y, spec.text_size, spec.s, spec.alpha);
    let keycap = spec.keycap;
    let is_circle_badge = spec.is_circle_badge;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if let Some(w) = try_draw_inline_badge_icon(
            d,
            Rect {
                x,
                y: line_y,
                w: 0.0,
                h: text_size,
            },
            keycap,
            spec.input,
            s,
            alpha,
        ) {
            return w;
        }
        let cap_h = (21.0 * s).round();
        let pad_x = if is_circle_badge {
            0.0
        } else {
            (7.0 * s).round()
        };
        let text_w = measure_crisp_text_w(d, keycap, 12.5 * s, VISE_FONT_BOLD);
        let cap_w = if is_circle_badge {
            cap_h
        } else {
            (text_w + pad_x * 2.0).round().max(cap_h)
        };
        let cap_y = (line_y + (text_size - cap_h) * 0.5 + 0.5 * s).round();
        let radius = if is_circle_badge {
            cap_h * 0.5
        } else {
            4.0 * s
        };
        if is_circle_badge {
            d.draw_rect(
                x.round(),
                cap_y,
                cap_w,
                cap_h,
                0.98,
                0.97,
                1.0,
                0.96 * alpha,
                radius,
            );
        } else {
            d.draw_rect_outline(
                x.round(),
                cap_y,
                cap_w,
                cap_h,
                0.96,
                0.95,
                0.99,
                0.80 * alpha,
                radius,
                (1.2 * s).max(1.0),
            );
        }
        let (kr, kg, kb) = if is_circle_badge {
            (0.10, 0.08, 0.14)
        } else {
            (0.96, 0.96, 0.99)
        };
        draw_badge_glyph(
            d,
            &BadgeGlyphSpec {
                cx: x + cap_w * 0.5,
                cy: cap_y + cap_h * 0.5,
                cap_h,
                keycap,
                is_circle_badge,
                ps_symbols: spec.ps_symbols,
                color: Rgba(kr, kg, kb, alpha),
                s,
            },
        );
        cap_w
    }
}

unsafe fn draw_rich_desc_line(
    d: &DrawView,
    pos: (f32, f32),
    text: &str,
    size_px: f32,
    color: Rgba,
    input: InputStyle,
    s: f32,
) {
    let (start_x, y) = pos;
    let Rgba(r, g, b, a) = color;
    let is_pad = input.is_pad;
    let kind = input.pad_kind;
    let mut cx = start_x;
    let mut rest = text;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        while let Some(open) = rest.find('{') {
            if open > 0 {
                let chunk = &rest[..open];
                draw_crisp_text(
                    d,
                    cx,
                    y,
                    view_of(chunk),
                    size_px,
                    VISE_FONT_REGULAR,
                    r,
                    g,
                    b,
                    a,
                    VISE_TEXT_ALIGN_LEFT,
                );
                cx += measure_crisp_text_w(d, chunk, size_px, VISE_FONT_REGULAR);
            }
            let after_open = &rest[open + 1..];
            let Some(close) = after_open.find('}') else {
                rest = &rest[open..];
                break;
            };
            let tok = &after_open[..close];
            let (keycap, circle, ps) = if tok == "accept" {
                if is_pad {
                    match kind {
                        pause_menu::GamepadKind::PlayStation => ("X", true, true),
                        pause_menu::GamepadKind::Nintendo => ("B", true, false),
                        pause_menu::GamepadKind::Xbox => ("A", true, false),
                    }
                } else {
                    ("Enter", false, false)
                }
            } else if tok == "dpad_lr" {
                ("DPAD_LR", false, false)
            } else if tok == "fast_step" {
                if is_pad {
                    match kind {
                        pause_menu::GamepadKind::PlayStation => ("L1 / R1", false, false),
                        pause_menu::GamepadKind::Nintendo => ("L / R", false, false),
                        pause_menu::GamepadKind::Xbox => ("LB / RB", false, false),
                    }
                } else {
                    ("Shift", false, false)
                }
            } else {
                (tok, false, false)
            };
            cx += 2.0 * s;
            cx += draw_inline_badge(
                d,
                &InlineBadgeSpec {
                    x: cx,
                    line_y: y,
                    text_size: size_px,
                    keycap,
                    is_circle_badge: circle,
                    ps_symbols: ps,
                    input,
                    s,
                    alpha: a,
                },
            );
            cx += 2.0 * s;
            rest = &after_open[close + 1..];
        }
        if !rest.is_empty() {
            draw_crisp_text(
                d,
                cx,
                y,
                view_of(rest),
                size_px,
                VISE_FONT_REGULAR,
                r,
                g,
                b,
                a,
                VISE_TEXT_ALIGN_LEFT,
            );
        }
    }
}

#[derive(Clone, Copy)]
enum FooterBadgeStyle {
    Keycap,
    Circle { ps_symbols: bool },
}

struct FooterPromptSpec<'a> {
    right_x: f32,
    y: f32,
    h: f32,
    label: &'a str,
    keycap: &'a str,
    keycap_w: f32,
    badge: FooterBadgeStyle,
    is_pad: bool,
    kind: pause_menu::GamepadKind,
    hovered: bool,
    s: f32,
    alpha: f32,
}

unsafe fn try_draw_footer_prompt_icon(
    d: &DrawView,
    p: &FooterPromptSpec<'_>,
    label_size: f32,
    label_y: f32,
) -> Option<(f32, f32)> {
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if p.is_pad && matches!(p.keycap, "LB / RB" | "L1 / R1" | "L / R") {
            let (left_ic, right_ic) = match p.kind {
                pause_menu::GamepadKind::PlayStation => (IconId::PsL1, IconId::PsR1),
                pause_menu::GamepadKind::Nintendo => (IconId::SwitchL, IconId::SwitchR),
                pause_menu::GamepadKind::Xbox => (IconId::XboxLb, IconId::XboxRb),
            };
            let icon_sz = (28.0 * p.s).round();
            let gap = (4.0 * p.s).round();
            let icon_y = (p.y + (p.h - icon_sz) * 0.5).round();
            let rx = (p.right_x - icon_sz).round();
            let lx = (rx - gap - icon_sz).round();
            if try_draw_icon(
                d,
                right_ic,
                Rect {
                    x: rx,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                Rgba(0.98, 0.97, 1.0, p.alpha),
            ) && try_draw_icon(
                d,
                left_ic,
                Rect {
                    x: lx,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                Rgba(0.98, 0.97, 1.0, p.alpha),
            ) {
                let label_x = lx - 8.0 * p.s;
                draw_crisp_text(
                    d,
                    label_x,
                    label_y,
                    view_of(p.label),
                    label_size,
                    VISE_FONT_BOLD,
                    0.98,
                    0.97,
                    1.0,
                    (if p.hovered { 1.0 } else { 0.92 }) * p.alpha,
                    VISE_TEXT_ALIGN_RIGHT,
                );
                let lw = measure_crisp_text_w(d, p.label, label_size, VISE_FONT_BOLD);
                let left_x = label_x - lw;
                return Some((left_x, p.right_x - left_x));
            }
        }
        let icon = icon_for_single(p.keycap, p.is_pad, p.kind)?;
        let icon_sz = (28.0 * p.s).round();
        let icon_x = (p.right_x - icon_sz).round();
        let icon_y = (p.y + (p.h - icon_sz) * 0.5).round();
        if !try_draw_icon(
            d,
            icon,
            Rect {
                x: icon_x,
                y: icon_y,
                w: icon_sz,
                h: icon_sz,
            },
            Rgba(
                0.98,
                0.97,
                1.0,
                (if p.hovered { 1.0 } else { 0.96 }) * p.alpha,
            ),
        ) {
            return None;
        }
        let label_x = icon_x - 8.0 * p.s;
        draw_crisp_text(
            d,
            label_x,
            label_y,
            view_of(p.label),
            label_size,
            VISE_FONT_BOLD,
            0.98,
            0.97,
            1.0,
            (if p.hovered { 1.0 } else { 0.92 }) * p.alpha,
            VISE_TEXT_ALIGN_RIGHT,
        );
        let lw = measure_crisp_text_w(d, p.label, label_size, VISE_FONT_BOLD);
        let left_x = label_x - lw;
        Some((left_x, p.right_x - left_x))
    }
}

/// Draws a native bottom-right prompt (`LABEL [ICON]`) with real embedded button sprites
/// (falling back to crisp drawn badges on VISE < ABI 1.10).
unsafe fn draw_footer_prompt(d: &DrawView, p: &FooterPromptSpec<'_>) -> (f32, f32) {
    let label_size = 15.0 * p.s;
    let label_y = p.y + (p.h - label_size) * 0.5 - 0.5 * p.s;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if let Some(bounds) = try_draw_footer_prompt_icon(d, p, label_size, label_y) {
            return bounds;
        }
        let (is_circle_badge, ps_symbols) = match p.badge {
            FooterBadgeStyle::Keycap => (false, false),
            FooterBadgeStyle::Circle { ps_symbols } => (true, ps_symbols),
        };
        let cap_h = (24.0 * p.s).round();
        let cap_w = if is_circle_badge {
            cap_h
        } else {
            p.keycap_w.round()
        };
        let cap_x = (p.right_x - cap_w).round();
        let cap_y = (p.y + (p.h - cap_h) * 0.5).round();
        let radius = if is_circle_badge {
            cap_h * 0.5
        } else {
            4.0 * p.s
        };
        let label_x = cap_x - 8.0 * p.s;
        draw_crisp_text(
            d,
            label_x,
            label_y,
            view_of(p.label),
            label_size,
            VISE_FONT_BOLD,
            0.98,
            0.97,
            1.0,
            (if p.hovered { 1.0 } else { 0.92 }) * p.alpha,
            VISE_TEXT_ALIGN_RIGHT,
        );
        if is_circle_badge || p.hovered {
            d.draw_rect(
                cap_x,
                cap_y,
                cap_w,
                cap_h,
                0.98,
                0.97,
                1.0,
                0.96 * p.alpha,
                radius,
            );
        } else {
            d.draw_rect_outline(
                cap_x,
                cap_y,
                cap_w,
                cap_h,
                0.96,
                0.95,
                0.99,
                0.80 * p.alpha,
                radius,
                (1.3 * p.s).max(1.0),
            );
        }
        let dark_glyph = is_circle_badge || p.hovered;
        let (kr, kg, kb) = if dark_glyph {
            (0.10, 0.08, 0.14)
        } else {
            (0.96, 0.96, 0.99)
        };
        draw_badge_glyph(
            d,
            &BadgeGlyphSpec {
                cx: cap_x + cap_w * 0.5,
                cy: cap_y + cap_h * 0.5,
                cap_h,
                keycap: p.keycap,
                is_circle_badge,
                ps_symbols,
                color: Rgba(kr, kg, kb, p.alpha),
                s: p.s,
            },
        );
        let est_label_w = (p.label.len() as f32) * label_size * 0.55;
        let left_x = label_x - est_label_w;
        (left_x, p.right_x - left_x)
    }
}

struct PausePageLayout {
    vw: f32,
    vh: f32,
    s: f32,
    left_x: f32,
    left_w: f32,
    right_x: f32,
    right_w: f32,
    list_top: f32,
    header_h: f32,
    section_gap: f32,
    row_h: f32,
    row_right_x: f32,
    val_col_w: f32,
    track_w: f32,
    track_x: f32,
    footer_h: f32,
    footer_y: f32,
    back_right_x: f32,
    back_hit_x: f32,
}

#[derive(Clone, Copy)]
struct InputStyle {
    is_pad: bool,
    pad_kind: pause_menu::GamepadKind,
}

pub(crate) struct StackBuf {
    buf: [u8; 32],
    len: usize,
}

impl StackBuf {
    pub(crate) const fn new() -> Self {
        Self {
            buf: [0; 32],
            len: 0,
        }
    }

    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl std::fmt::Write for StackBuf {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let rem = self.buf.len().saturating_sub(self.len);
        let mut take = s.len().min(rem);
        while take > 0 && !s.is_char_boundary(take) {
            take -= 1;
        }
        self.buf[self.len..self.len + take].copy_from_slice(&s.as_bytes()[..take]);
        self.len += take;
        Ok(())
    }
}

impl PausePageLayout {
    unsafe fn new(d: &DrawView, is_pad: bool) -> Self {
        let vw = d.viewport_width;
        let vh = d.viewport_height;
        let s = (vh / 1080.0).clamp(0.75, 2.0);
        let margin_x = 34.0 * s;
        let left_x = margin_x;
        let left_w = (vw * 0.485).clamp(520.0 * s, 932.0 * s);
        let right_x = left_x + left_w + (vw * 0.105).clamp(84.0 * s, 210.0 * s);
        let right_w = (vw - right_x - margin_x).max(220.0 * s);
        let val_col_w = 112.0 * s;
        let track_w = (left_w * 0.21).clamp(155.0 * s, 200.0 * s);
        let track_x = left_x + left_w - val_col_w - track_w;
        let footer_h = 34.0 * s;
        let footer_y = vh - 52.0 * s;
        let back_right_x = vw - margin_x;
        // SAFETY: `d` is the active VISE draw context for this frame.
        let back_label_w = unsafe { measure_crisp_text_w(d, "BACK", 15.0 * s, VISE_FONT_BOLD) };
        let back_icon_w = if button_icons::canvases_usable(d.has_canvas(), monotonic_ms()) {
            (28.0 * s).round()
        } else if is_pad {
            (24.0 * s).round()
        } else {
            (44.0 * s).round()
        };
        let back_hit_w = back_label_w + 8.0 * s + back_icon_w + 6.0 * s;
        Self {
            vw,
            vh,
            s,
            left_x,
            left_w,
            right_x,
            right_w,
            list_top: 152.0 * s,
            header_h: 38.0 * s,
            section_gap: 22.0 * s,
            row_h: 54.0 * s,
            row_right_x: left_x + left_w - 22.0 * s,
            val_col_w,
            track_w,
            track_x,
            footer_h,
            footer_y,
            back_right_x,
            back_hit_x: back_right_x - back_hit_w,
        }
    }

    /// Row Y offset relative to `list_top` for the two sections:
    /// FIELD OF VIEW (`0..=3`) and GENERAL (`4..=7`).
    fn row_y_rel(&self, idx: usize) -> f32 {
        if idx < 4 {
            self.header_h + (idx as f32) * self.row_h
        } else {
            self.header_h
                + 4.0 * self.row_h
                + self.section_gap
                + self.header_h
                + ((idx - 4) as f32) * self.row_h
        }
    }
}

fn apply_fov_slider_drag(st: &mut PausePageState, row: usize, mx: f32, layout: &PausePageLayout) {
    let frac = ((mx - layout.track_x) / layout.track_w).clamp(0.0, 1.0);
    let slot = pause_menu::slot_from_fraction(frac, st.max_fov());
    let target = match row {
        0 => &mut st.foot_slot,
        1 => &mut st.vehicle_slot,
        2 => &mut st.third_person_slot,
        3 => &mut st.third_person_vehicle_slot,
        _ => return,
    };
    if *target != slot {
        *target = slot;
        st.dirty_fov = true;
    }
}

fn handle_pause_mouse_input(
    st: &mut PausePageState,
    layout: &PausePageLayout,
    mouse: Option<(f32, f32, bool)>,
) -> bool {
    let Some((mx, my, raw_down)) = mouse else {
        MOUSE_TRACKER
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .on_unfocused();
        return false;
    };
    let mut mt = MOUSE_TRACKER.lock().unwrap_or_else(PoisonError::into_inner);
    let (just_pressed, down, moved) = mt.update(mx, my, raw_down);
    if moved || just_pressed {
        INPUT_IS_GAMEPAD.store(false, Ordering::Release);
    }
    let back_hovered = mx >= layout.back_hit_x
        && mx <= layout.back_right_x
        && my >= layout.footer_y
        && my <= layout.footer_y + layout.footer_h;

    if let Some(drag_row) = mt.dragging_row() {
        if down {
            st.selected = drag_row;
            apply_fov_slider_drag(st, drag_row, mx, layout);
        }
        return back_hovered;
    }
    if just_pressed && back_hovered {
        st.apply(MenuAction::Back);
        return back_hovered;
    }
    if !moved && !just_pressed {
        return back_hovered;
    }
    for idx in 0..MenuRow::COUNT {
        let ry = layout.list_top + layout.row_y_rel(idx);
        let in_row = mx >= layout.left_x
            && mx <= layout.left_x + layout.left_w
            && my >= ry
            && my <= ry + layout.row_h;
        if !in_row {
            continue;
        }
        st.selected = idx;
        if just_pressed {
            match MenuRow::from_index(idx) {
                MenuRow::OnFootFov
                | MenuRow::InVehicleFov
                | MenuRow::ThirdPersonFov
                | MenuRow::ThirdPersonVehicleFov => {
                    if mx >= layout.track_x - 16.0 * layout.s
                        && mx <= layout.track_x + layout.track_w + 16.0 * layout.s
                    {
                        mt.set_dragging_row(Some(idx));
                        apply_fov_slider_drag(st, idx, mx, layout);
                    }
                }
                MenuRow::UnlockFovCap
                | MenuRow::UpdateAlerts
                | MenuRow::WarnOutdatedVise
                | MenuRow::ResetDefaults => {
                    st.apply(MenuAction::Accept);
                }
            }
        }
        break;
    }
    back_hovered
}

fn advance_open_pause_page(layout: &PausePageLayout) -> (PausePageState, f32, f32, bool) {
    // Poll gamepad + keyboard fallback on the render thread because script ticks pause in Pause Menu.
    let pad_action = PAD_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .poll();
    let (key_actions, key_count) = KEY_POLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .poll();
    let mouse = pause_menu::query_mouse(layout.vw, layout.vh);

    let (st, should_close, back_hovered) = {
        let mut st = PAUSE_PAGE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(action) = pad_action {
            INPUT_IS_GAMEPAD.store(true, Ordering::Release);
            st.apply(action);
        }
        if key_count > 0 {
            INPUT_IS_GAMEPAD.store(false, Ordering::Release);
        }
        for &act in &key_actions[..key_count] {
            st.apply(act);
        }
        let back_hovered = handle_pause_mouse_input(&mut st, layout, mouse);
        st.flush_to_config();
        let snapshot = *st;
        let should_close = st.close_requested;
        if should_close {
            st.close();
        }
        (snapshot, should_close, back_hovered)
    };

    if should_close {
        fov_sync::request_ini_flush_now();
        // Keep PAUSE_PAGE_VISIBLE true and hold pause-page ownership until fade-out finishes
        // and Back/Esc is released + settled so it never exits the Pause Menu.
        PAUSE_PAGE_OPEN.store(false, Ordering::Release);
        let now = Instant::now();
        let back_released_at = (!pause_menu::is_back_input_held()).then_some(now);
        *PAUSE_ANIM.lock().unwrap_or_else(PoisonError::into_inner) = PauseAnim::FadingOut {
            started: now,
            back_released_at,
            snapshot: st,
        };
        return (st, 1.0, 0.0, back_hovered);
    }
    let anim = *PAUSE_ANIM.lock().unwrap_or_else(PoisonError::into_inner);
    let t = match anim {
        PauseAnim::FadingIn(t0) => ease_out_cubic(t0.elapsed().as_secs_f32() / PAUSE_FADE_IN_S),
        _ => 1.0,
    };
    (st, t, (1.0 - t) * 8.0 * layout.s, back_hovered)
}

fn advance_fading_out_pause_page(
    layout: &PausePageLayout,
) -> Option<(PausePageState, f32, f32, bool)> {
    let mut anim_guard = PAUSE_ANIM.lock().unwrap_or_else(PoisonError::into_inner);
    let PauseAnim::FadingOut {
        started,
        mut back_released_at,
        snapshot,
    } = *anim_guard
    else {
        drop(anim_guard);
        PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
        return None;
    };
    let now = Instant::now();
    let elapsed = started.elapsed().as_secs_f32();
    if pause_menu::is_back_input_held() {
        back_released_at = None;
    } else if back_released_at.is_none() {
        back_released_at = Some(now);
    }
    let input_settled = back_released_at
        .is_some_and(|t| t.elapsed().as_secs_f32() >= BACK_RELEASE_SETTLE_S)
        || elapsed >= BACK_RELEASE_MAX_WAIT_S;
    let p = elapsed / PAUSE_FADE_OUT_S;
    if p >= 1.0 && input_settled {
        *anim_guard = PauseAnim::Hidden;
        drop(anim_guard);
        PAUSE_PAGE_VISIBLE.store(false, Ordering::Release);
        NEED_ICON_RELEASE.store(true, Ordering::Release);
        release_pause_page_to_host(true);
        return None;
    }
    *anim_guard = PauseAnim::FadingOut {
        started,
        back_released_at,
        snapshot,
    };
    drop(anim_guard);
    if p >= 1.0 {
        return None;
    }
    let t = 1.0 - ease_out_cubic(p);
    Some((snapshot, t, (1.0 - t) * 6.0 * layout.s, false))
}

unsafe fn draw_pause_page_header(
    d: &DrawView,
    layout: &PausePageLayout,
    alpha: f32,
    y_offset: f32,
) {
    let s = layout.s;
    let tab_y = (66.0 * s + y_offset * 0.4).round();
    let tab_w = 100.0 * s;
    let tab_h = 28.0 * s;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_crisp_text(
            d,
            layout.left_x,
            24.0 * s + y_offset * 0.4,
            view_of("NATIVE FIRST PERSON"),
            25.0 * s,
            VISE_FONT_BOLD,
            0.98,
            0.97,
            1.0,
            alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
        d.draw_rect(
            layout.left_x.round(),
            tab_y,
            tab_w.round(),
            tab_h.round(),
            0.99,
            0.98,
            1.0,
            0.98 * alpha,
            0.0,
        );
        draw_crisp_text(
            d,
            layout.left_x + tab_w * 0.5,
            tab_y + (tab_h - 14.5 * s) * 0.5 - 0.5 * s,
            view_of("SETTINGS"),
            14.5 * s,
            VISE_FONT_BOLD,
            0.10,
            0.07,
            0.14,
            alpha,
            VISE_TEXT_ALIGN_CENTER,
        );
        draw_crisp_text(
            d,
            layout.left_x + tab_w + 16.0 * s,
            tab_y + (tab_h - 14.5 * s) * 0.5 - 0.5 * s,
            view_of(concat!("v", env!("CARGO_PKG_VERSION"))),
            14.5 * s,
            VISE_FONT_REGULAR,
            0.92,
            0.86,
            0.96,
            0.80 * alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
        draw_fading_rule(
            d,
            Rect {
                x: layout.left_x,
                y: tab_y + tab_h + 1.0,
                w: layout.left_w * 1.1,
                h: 1.0,
            },
            Rgba(1.0, 1.0, 1.0, 0.18 * alpha),
        );
    }
}

fn slider_slot_and_label(st: &PausePageState, idx: usize) -> (u8, StackBuf) {
    let mut buf = StackBuf::new();
    match idx {
        0 => {
            pause_menu::write_foot_label(&mut buf, st.foot_slot);
            (st.foot_slot, buf)
        }
        1 => {
            pause_menu::write_vehicle_label(&mut buf, st.vehicle_slot);
            (st.vehicle_slot, buf)
        }
        2 => {
            if st.third_person_slot == 0 {
                let _ = buf.write_str("Default");
            } else {
                let _ = write!(&mut buf, "{}", st.third_person_slot);
            }
            (st.third_person_slot, buf)
        }
        _ => {
            if st.third_person_vehicle_slot == 0 {
                let _ = buf.write_str("Inherit");
            } else {
                let _ = write!(&mut buf, "{}", st.third_person_vehicle_slot);
            }
            (st.third_person_vehicle_slot, buf)
        }
    }
}

unsafe fn draw_pause_slider_row(
    d: &DrawView,
    st: &PausePageState,
    idx: usize,
    ry: f32,
    layout: &PausePageLayout,
    selected: bool,
    label_color: Rgba,
) {
    let s = layout.s;
    let alpha = label_color.3;
    let (slot, val_text) = slider_slot_and_label(st, idx);
    let frac = pause_menu::slot_fraction(slot, st.max_fov());
    let track_h = (8.0 * s).round();
    let track_y = (ry + (layout.row_h - track_h) * 0.5).round();
    let tx = layout.track_x.round();
    let tw = layout.track_w.round();
    let thumb_w = (3.0 * s).round().max(2.0);
    let thumb_h = (16.0 * s).round();
    let thumb_x = (tx + tw * frac - thumb_w * 0.5).round();
    let thumb_y = (ry + (layout.row_h - thumb_h) * 0.5).round();
    let val_size = 17.5 * s;
    let Rgba(lr, lg, lb, la) = label_color;

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        d.draw_rect(
            tx,
            track_y,
            tw,
            track_h,
            if selected { 0.52 } else { 0.42 },
            if selected { 0.46 } else { 0.34 },
            if selected { 0.56 } else { 0.48 },
            0.72 * alpha,
            0.0,
        );
        if frac > 0.0 {
            d.draw_rect(
                tx,
                track_y,
                (tw * frac).round(),
                track_h,
                0.933,
                0.467,
                0.659,
                0.96 * alpha,
                0.0,
            );
        }
        d.draw_rect_outline(
            tx,
            track_y,
            tw,
            track_h,
            0.14,
            0.09,
            0.18,
            0.78 * alpha,
            0.0,
            1.0,
        );
        d.draw_rect(
            thumb_x, thumb_y, thumb_w, thumb_h, 0.99, 0.98, 1.0, alpha, 0.0,
        );
        d.draw_rect_outline(
            thumb_x,
            thumb_y,
            thumb_w,
            thumb_h,
            0.14,
            0.09,
            0.18,
            0.80 * alpha,
            0.0,
            1.0,
        );
        draw_crisp_text(
            d,
            layout.left_x + layout.left_w - layout.val_col_w * 0.5,
            ry + (layout.row_h - val_size) * 0.5 - 1.0 * s,
            view_of(val_text.as_str()),
            val_size,
            VISE_FONT_REGULAR,
            lr,
            lg,
            lb,
            la,
            VISE_TEXT_ALIGN_CENTER,
        );
    }
}

unsafe fn draw_pause_toggle_row(
    d: &DrawView,
    on: bool,
    ry: f32,
    layout: &PausePageLayout,
    selected: bool,
    label_color: Rgba,
) {
    let s = layout.s;
    let text = if on { "On" } else { "Off" };
    let val_size = 17.5 * s;
    let Rgba(lr, lg, lb, la) = label_color;
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_toggle_pill(
            d,
            Rect {
                x: layout.left_x,
                y: ry,
                w: layout.row_right_x - layout.left_x,
                h: layout.row_h,
            },
            on,
            selected,
            s,
            la,
        );
        draw_crisp_text(
            d,
            layout.row_right_x - 62.0 * s,
            ry + (layout.row_h - val_size) * 0.5 - 1.0 * s,
            view_of(text),
            val_size,
            VISE_FONT_REGULAR,
            lr,
            lg,
            lb,
            la,
            VISE_TEXT_ALIGN_RIGHT,
        );
    }
}

struct ResetBadgeSpec<'a> {
    ry: f32,
    selected: bool,
    input: InputStyle,
    keycap: &'a str,
    prompt: &'a str,
    label_color: Rgba,
    alpha: f32,
}

unsafe fn draw_pause_reset_fallback_badge(
    d: &DrawView,
    layout: &PausePageLayout,
    spec: &ResetBadgeSpec<'_>,
) {
    let s = layout.s;
    let (ry, selected, keycap, prompt, alpha) =
        (spec.ry, spec.selected, spec.keycap, spec.prompt, spec.alpha);
    let is_pad = spec.input.is_pad;
    let is_ps = is_pad && spec.input.pad_kind == pause_menu::GamepadKind::PlayStation;
    let Rgba(lr, lg, lb, _) = spec.label_color;
    let text_size = 16.0 * s;
    let cap_h = (22.0 * s).round();
    let cap_w = if is_pad { cap_h } else { (48.0 * s).round() };
    let cap_x = (layout.row_right_x - cap_w).round();
    let cap_y = (ry + (layout.row_h - cap_h) * 0.5).round();
    let radius = if is_pad { cap_h * 0.5 } else { 4.0 * s };
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_crisp_text(
            d,
            cap_x - 8.0 * s,
            ry + (layout.row_h - text_size) * 0.5 - 1.0 * s,
            view_of(prompt),
            text_size,
            VISE_FONT_REGULAR,
            lr,
            lg,
            lb,
            (if selected { 0.85 } else { 0.70 }) * alpha,
            VISE_TEXT_ALIGN_RIGHT,
        );
        if is_pad {
            let (br, bg, bb) = if selected {
                (0.14, 0.10, 0.18)
            } else {
                (0.98, 0.97, 1.0)
            };
            d.draw_rect(cap_x, cap_y, cap_w, cap_h, br, bg, bb, 0.95 * alpha, radius);
            let (gr, gg, gb) = if selected {
                (0.98, 0.97, 1.0)
            } else {
                (0.10, 0.08, 0.14)
            };
            draw_badge_glyph(
                d,
                &BadgeGlyphSpec {
                    cx: cap_x + cap_w * 0.5,
                    cy: cap_y + cap_h * 0.5,
                    cap_h,
                    keycap,
                    is_circle_badge: true,
                    ps_symbols: is_ps,
                    color: Rgba(gr, gg, gb, alpha),
                    s,
                },
            );
        } else {
            d.draw_rect_outline(
                cap_x,
                cap_y,
                cap_w,
                cap_h,
                lr,
                lg,
                lb,
                0.72 * alpha,
                radius,
                (1.2 * s).max(1.0),
            );
            draw_badge_glyph(
                d,
                &BadgeGlyphSpec {
                    cx: cap_x + cap_w * 0.5,
                    cy: cap_y + cap_h * 0.5,
                    cap_h,
                    keycap,
                    is_circle_badge: false,
                    ps_symbols: false,
                    color: Rgba(lr, lg, lb, (if selected { 0.90 } else { 0.82 }) * alpha),
                    s,
                },
            );
        }
    }
}

unsafe fn draw_pause_reset_row(
    d: &DrawView,
    ry: f32,
    layout: &PausePageLayout,
    selected: bool,
    label_rgba: (f32, f32, f32, f32),
    alpha: f32,
    input: InputStyle,
) {
    let s = layout.s;
    let (lr, lg, lb, _) = label_rgba;
    let is_pad = input.is_pad;
    let kind = input.pad_kind;
    let keycap = if is_pad {
        match kind {
            pause_menu::GamepadKind::PlayStation => "X",
            pause_menu::GamepadKind::Nintendo => "B",
            pause_menu::GamepadKind::Xbox => "A",
        }
    } else {
        "Enter"
    };
    let text_size = 16.0 * s;
    let prompt = if is_pad { "Press" } else { "Click /" };
    let icon_sz = (25.0 * s).round();
    let icon_x = (layout.row_right_x - icon_sz).round();
    let icon_y = (ry + (layout.row_h - icon_sz) * 0.5).round();

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        if let Some(icon) = icon_for_single(keycap, is_pad, kind) {
            if try_draw_icon(
                d,
                icon,
                Rect {
                    x: icon_x,
                    y: icon_y,
                    w: icon_sz,
                    h: icon_sz,
                },
                Rgba(lr, lg, lb, (if selected { 0.92 } else { 0.88 }) * alpha),
            ) {
                draw_crisp_text(
                    d,
                    icon_x - 8.0 * s,
                    ry + (layout.row_h - text_size) * 0.5 - 1.0 * s,
                    view_of(prompt),
                    text_size,
                    VISE_FONT_REGULAR,
                    lr,
                    lg,
                    lb,
                    (if selected { 0.85 } else { 0.70 }) * alpha,
                    VISE_TEXT_ALIGN_RIGHT,
                );
                return;
            }
        }
        draw_pause_reset_fallback_badge(
            d,
            layout,
            &ResetBadgeSpec {
                ry,
                selected,
                input,
                keycap,
                prompt,
                label_color: Rgba(lr, lg, lb, label_rgba.3),
                alpha,
            },
        );
    }
}

unsafe fn draw_pause_section_headers_and_counter(
    d: &DrawView,
    selected_idx: usize,
    layout: &PausePageLayout,
    alpha: f32,
    y_offset: f32,
) {
    let s = layout.s;
    let fov_hdr_y = (layout.list_top + y_offset + 6.0 * s).round();
    let gen_hdr_y = (layout.list_top
        + layout.header_h
        + 4.0 * layout.row_h
        + layout.section_gap
        + y_offset
        + 6.0 * s)
        .round();
    let counter_y =
        layout.list_top + layout.row_y_rel(MenuRow::COUNT - 1) + layout.row_h + 36.0 * s + y_offset;
    let mut cur_str = StackBuf::new();
    let _ = write!(&mut cur_str, "{}", selected_idx + 1);
    let mut total_str = StackBuf::new();
    let _ = write!(&mut total_str, "/  {}", MenuRow::COUNT);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_crisp_text(
            d,
            layout.left_x,
            fov_hdr_y,
            view_of("FIELD OF VIEW"),
            20.5 * s,
            VISE_FONT_BOLD,
            0.98,
            0.97,
            1.0,
            0.96 * alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
        draw_crisp_text(
            d,
            layout.left_x,
            gen_hdr_y,
            view_of("GENERAL"),
            20.5 * s,
            VISE_FONT_BOLD,
            0.98,
            0.97,
            1.0,
            0.96 * alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
        draw_crisp_text(
            d,
            layout.left_x,
            counter_y,
            view_of(cur_str.as_str()),
            17.5 * s,
            VISE_FONT_REGULAR,
            0.98,
            0.97,
            1.0,
            alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
        draw_crisp_text(
            d,
            layout.left_x + 22.0 * s,
            counter_y,
            view_of(total_str.as_str()),
            17.5 * s,
            VISE_FONT_REGULAR,
            0.90,
            0.86,
            0.94,
            0.58 * alpha,
            VISE_TEXT_ALIGN_LEFT,
        );
    }
}

unsafe fn draw_pause_rows(
    d: &DrawView,
    st: &PausePageState,
    layout: &PausePageLayout,
    alpha: f32,
    y_offset: f32,
    input: InputStyle,
) {
    const LABELS: [&str; MenuRow::COUNT] = [
        "On-Foot FOV",
        "In-Vehicle FOV",
        "Third-Person FOV",
        "Third-Person Vehicle FOV",
        "Unlock Upper FOV Cap",
        "Startup Update Alerts",
        "Warn Outdated VISE",
        "Reset FOV to Default",
    ];
    let s = layout.s;

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_pause_section_headers_and_counter(d, st.selected, layout, alpha, y_offset);

        for (idx, label) in LABELS.iter().enumerate() {
            let ry = (layout.list_top + layout.row_y_rel(idx) + y_offset).round();
            let selected = st.selected == idx;
            if selected {
                draw_selected_row_bar(d, layout.left_x, ry, layout.left_w, layout.row_h, alpha);
            }
            d.draw_rect(
                layout.left_x.round(),
                (ry + layout.row_h - 1.0).round(),
                layout.left_w.round(),
                1.0,
                1.0,
                1.0,
                1.0,
                0.13 * alpha,
                0.0,
            );
            let label_rgba = if selected {
                (0.10, 0.07, 0.14, alpha)
            } else {
                (0.95, 0.93, 0.98, 0.90 * alpha)
            };
            let label_size = 18.0 * s;
            draw_crisp_text(
                d,
                layout.left_x + 18.0 * s,
                ry + (layout.row_h - label_size) * 0.5 - 1.0 * s,
                view_of(label),
                label_size,
                VISE_FONT_REGULAR,
                label_rgba.0,
                label_rgba.1,
                label_rgba.2,
                label_rgba.3,
                VISE_TEXT_ALIGN_LEFT,
            );
            match MenuRow::from_index(idx) {
                MenuRow::OnFootFov
                | MenuRow::InVehicleFov
                | MenuRow::ThirdPersonFov
                | MenuRow::ThirdPersonVehicleFov => {
                    draw_pause_slider_row(
                        d,
                        st,
                        idx,
                        ry,
                        layout,
                        selected,
                        Rgba(label_rgba.0, label_rgba.1, label_rgba.2, label_rgba.3),
                    );
                }
                MenuRow::UnlockFovCap => {
                    draw_pause_toggle_row(
                        d,
                        st.unlock_fov_cap,
                        ry,
                        layout,
                        selected,
                        Rgba(label_rgba.0, label_rgba.1, label_rgba.2, label_rgba.3),
                    );
                }
                MenuRow::UpdateAlerts => {
                    draw_pause_toggle_row(
                        d,
                        st.check_updates,
                        ry,
                        layout,
                        selected,
                        Rgba(label_rgba.0, label_rgba.1, label_rgba.2, label_rgba.3),
                    );
                }
                MenuRow::WarnOutdatedVise => {
                    draw_pause_toggle_row(
                        d,
                        st.warn_outdated_vise,
                        ry,
                        layout,
                        selected,
                        Rgba(label_rgba.0, label_rgba.1, label_rgba.2, label_rgba.3),
                    );
                }
                MenuRow::ResetDefaults => {
                    draw_pause_reset_row(d, ry, layout, selected, label_rgba, alpha, input);
                }
            }
        }
    }
}

fn pause_row_description(
    st: &PausePageState,
    is_pad: bool,
) -> (&'static str, &'static str, &'static str) {
    match MenuRow::from_index(st.selected) {
        MenuRow::OnFootFov => (
            "ON-FOOT FOV",
            if st.unlock_fov_cap {
                "Horizontal first-person field of view while walking or running (70-150 or Default)."
            } else {
                "Horizontal first-person field of view while walking or running (70-120 or Default)."
            },
            "Use {dpad_lr} to adjust ({fast_step} for +/-5). Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::InVehicleFov => (
            "IN-VEHICLE FOV",
            if st.unlock_fov_cap {
                "Independent first-person field of view while driving or riding (70-150 or Default)."
            } else {
                "Independent first-person field of view while driving or riding (70-120 or Default)."
            },
            "Use {dpad_lr} to adjust ({fast_step} for +/-5). Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::ThirdPersonFov => (
            "THIRD-PERSON FOV",
            if st.unlock_fov_cap {
                "Optional horizontal third-person field of view (70-150 or Default untouched)."
            } else {
                "Optional horizontal third-person field of view (70-120 or Default untouched)."
            },
            "Use {dpad_lr} to adjust ({fast_step} for +/-5). Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::ThirdPersonVehicleFov => (
            "THIRD-PERSON VEHICLE FOV",
            if st.unlock_fov_cap {
                "Independent third-person vehicle FOV (70-150, or Inherit Third-Person FOV)."
            } else {
                "Independent third-person vehicle FOV (70-120, or Inherit Third-Person FOV)."
            },
            "Use {dpad_lr} to adjust ({fast_step} for +/-5). Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::UnlockFovCap => (
            "UNLOCK UPPER FOV CAP",
            "Experimental: extends horizontal FOV up to 150. Higher values may look distorted or unexpected.",
            "Off by default; turning Off clamps values back to 120. Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::UpdateAlerts => (
            "STARTUP UPDATE ALERTS",
            "Shows a brief notification on startup when a newer release is available.",
            "Toggle Off to silence update checks on launch. Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::WarnOutdatedVise => (
            "WARN OUTDATED VISE",
            "Shows a startup warning if the installed VISE version is below this release's minimum or recommended version.",
            "Toggle Off to silence outdated VISE notices on launch. Saves to NativeFirstPerson.ini.",
        ),
        MenuRow::ResetDefaults => (
            "RESET FOV TO DEFAULT",
            "Restores all On-Foot, In-Vehicle, and Third-Person FOV settings to default.",
            if is_pad {
                "Press {accept} to reset immediately."
            } else {
                "Press {accept} or click to reset immediately."
            },
        ),
    }
}

unsafe fn draw_pause_description(
    d: &DrawView,
    st: &PausePageState,
    layout: &PausePageLayout,
    alpha: f32,
    y_offset: f32,
    input: InputStyle,
) {
    let s = layout.s;
    let is_pad = input.is_pad;
    let (desc_title, desc_line1, desc_line2) = pause_row_description(st, is_pad);
    let desc_top = 176.0 * s + y_offset;
    let clip_h = (layout.footer_y - desc_top).max(160.0 * s);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        with_clip_rect(d, layout.right_x, desc_top, layout.right_w, clip_h, || {
            draw_crisp_text(
                d,
                layout.right_x,
                desc_top,
                view_of(desc_title),
                21.5 * s,
                VISE_FONT_BOLD,
                0.98,
                0.97,
                1.0,
                alpha,
                VISE_TEXT_ALIGN_LEFT,
            );
            draw_fading_rule(
                d,
                Rect {
                    x: layout.right_x,
                    y: desc_top + 34.0 * s,
                    w: layout.right_w.min(520.0 * s),
                    h: 1.5 * s,
                },
                Rgba(0.94, 0.46, 0.66, 0.85 * alpha),
            );
            draw_rich_desc_line(
                d,
                (layout.right_x, desc_top + 56.0 * s),
                desc_line1,
                17.5 * s,
                Rgba(0.96, 0.94, 0.98, 0.94 * alpha),
                input,
                s,
            );
            draw_rich_desc_line(
                d,
                (layout.right_x, desc_top + 98.0 * s),
                desc_line2,
                16.5 * s,
                Rgba(0.90, 0.86, 0.94, 0.88 * alpha),
                input,
                s,
            );
        });
    }
}

struct FooterKeys {
    back_key: &'static str,
    back_w: f32,
    fast_key: &'static str,
    fast_w: f32,
    adj_label: &'static str,
    adj_key: &'static str,
    adj_w: f32,
    adj_badge: FooterBadgeStyle,
    back_badge: FooterBadgeStyle,
}

fn footer_prompt_keys(
    is_pad: bool,
    pad_kind: pause_menu::GamepadKind,
    on_slider: bool,
    s: f32,
) -> FooterKeys {
    let adj_label = if on_slider { "ADJUST" } else { "SELECT" };
    if !is_pad {
        return FooterKeys {
            back_key: "Esc",
            back_w: 44.0 * s,
            fast_key: "Shift",
            fast_w: 52.0 * s,
            adj_label,
            adj_key: if on_slider { "DPAD_LR" } else { "Enter" },
            adj_w: if on_slider { 56.0 * s } else { 50.0 * s },
            adj_badge: FooterBadgeStyle::Keycap,
            back_badge: FooterBadgeStyle::Keycap,
        };
    }
    let is_ps = pad_kind == pause_menu::GamepadKind::PlayStation;
    let (back_key, fast_key, fast_w, select_key) = match pad_kind {
        pause_menu::GamepadKind::PlayStation => ("O", "L1 / R1", 68.0 * s, "X"),
        pause_menu::GamepadKind::Nintendo => ("A", "L / R", 56.0 * s, "B"),
        pause_menu::GamepadKind::Xbox => ("B", "LB / RB", 68.0 * s, "A"),
    };
    FooterKeys {
        back_key,
        back_w: 24.0 * s,
        fast_key,
        fast_w,
        adj_label,
        adj_key: if on_slider { "DPAD_LR" } else { select_key },
        adj_w: if on_slider { 46.0 * s } else { 24.0 * s },
        adj_badge: if on_slider {
            FooterBadgeStyle::Keycap
        } else {
            FooterBadgeStyle::Circle { ps_symbols: is_ps }
        },
        back_badge: FooterBadgeStyle::Circle { ps_symbols: is_ps },
    }
}

unsafe fn draw_pause_footer(
    d: &DrawView,
    st: &PausePageState,
    layout: &PausePageLayout,
    back_hovered: bool,
    alpha: f32,
    input: InputStyle,
) {
    let s = layout.s;
    let is_pad = input.is_pad;
    let pad_kind = input.pad_kind;
    let on_slider = matches!(
        MenuRow::from_index(st.selected),
        MenuRow::OnFootFov
            | MenuRow::InVehicleFov
            | MenuRow::ThirdPersonFov
            | MenuRow::ThirdPersonVehicleFov
    );
    let keys = footer_prompt_keys(is_pad, pad_kind, on_slider, s);
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        let (back_left, _) = draw_footer_prompt(
            d,
            &FooterPromptSpec {
                right_x: layout.back_right_x,
                y: layout.footer_y,
                h: layout.footer_h,
                label: "BACK",
                keycap: keys.back_key,
                keycap_w: keys.back_w,
                badge: keys.back_badge,
                is_pad,
                kind: pad_kind,
                hovered: back_hovered,
                s,
                alpha,
            },
        );
        let (adj_left, _) = draw_footer_prompt(
            d,
            &FooterPromptSpec {
                right_x: back_left - 22.0 * s,
                y: layout.footer_y,
                h: layout.footer_h,
                label: keys.adj_label,
                keycap: keys.adj_key,
                keycap_w: keys.adj_w,
                badge: keys.adj_badge,
                is_pad,
                kind: pad_kind,
                hovered: false,
                s,
                alpha,
            },
        );
        let _ = draw_footer_prompt(
            d,
            &FooterPromptSpec {
                right_x: adj_left - 22.0 * s,
                y: layout.footer_y,
                h: layout.footer_h,
                label: "STEP +/-5",
                keycap: keys.fast_key,
                keycap_w: keys.fast_w,
                badge: FooterBadgeStyle::Keycap,
                is_pad,
                kind: pad_kind,
                hovered: false,
                s,
                alpha,
            },
        );
    }
}

pub(crate) unsafe fn draw_and_update_pause_page(d: &DrawView) {
    let input = InputStyle {
        is_pad: INPUT_IS_GAMEPAD.load(Ordering::Acquire),
        pad_kind: pause_menu::last_gamepad_kind(),
    };
    // SAFETY: `d` is the active VISE draw context for this frame.
    let layout = unsafe { PausePageLayout::new(d, input.is_pad) };
    let (st, alpha, y_offset, back_hovered) = if PAUSE_PAGE_OPEN.load(Ordering::Acquire) {
        advance_open_pause_page(&layout)
    } else if let Some(frame) = advance_fading_out_pause_page(&layout) {
        frame
    } else {
        return;
    };

    if alpha <= 0.001 {
        return;
    }

    button_icons::begin_frame();
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        draw_vice_backdrop(d, alpha);
        draw_pause_page_header(d, &layout, alpha, y_offset);
        draw_pause_rows(d, &st, &layout, alpha, y_offset, input);
        draw_pause_description(d, &st, &layout, alpha, y_offset, input);
        draw_pause_footer(d, &st, &layout, back_hovered, alpha, input);
    }
}
