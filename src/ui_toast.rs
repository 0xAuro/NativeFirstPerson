//! Toast notification card geometry, animation curves, and rendering.

use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use crate::toast_board::ToastActiveState;
use crate::ui_pause::StackBuf;
use crate::update_check;
use crate::vise_abi::{
    draw_crisp_text, view_of, with_clip_rect, DrawView, FEATURE_GRACE_S, TOAST_FADE_IN_S,
    TOAST_FADE_OUT_S, TOAST_GAP_PX, TOAST_PRIO_FEATURE, TOAST_PRIO_VISE, VISE_FONT_BOLD,
    VISE_FONT_REGULAR, VISE_TEXT_ALIGN_LEFT, VISE_TEXT_ALIGN_RIGHT,
};

static HUD_FIRST_SEEN: OnceLock<Instant> = OnceLock::new();

pub(crate) fn note_hud_seen() {
    let _ = HUD_FIRST_SEEN.get_or_init(Instant::now);
}

fn toast_alpha(elapsed_s: f32, total_s: f32) -> f32 {
    if elapsed_s < 0.0 || elapsed_s >= total_s {
        return 0.0;
    }
    let fade_in = (elapsed_s / TOAST_FADE_IN_S).clamp(0.0, 1.0);
    let fade_out = ((total_s - elapsed_s) / TOAST_FADE_OUT_S).clamp(0.0, 1.0);
    fade_in.min(fade_out)
}

pub(crate) struct ToastChannel<'a> {
    pub(crate) state: &'a Mutex<Option<ToastActiveState>>,
    pub(crate) clear: fn(),
    pub(crate) on_first_show: Option<fn()>,
    pub(crate) total_s: f32,
    pub(crate) owner_key: u64,
    pub(crate) priority: u32,
}

unsafe fn measure_toast_text(
    d: &DrawView,
    text: &str,
    px: f32,
    font: i32,
    fallback_scale: f32,
) -> (f32, f32) {
    let (mut w, mut h) = (0.0f32, 0.0f32);
    if let Some(f) = d.measure_text_px() {
        // SAFETY: `d` is the active VISE draw context and `w`/`h` are valid stack outputs.
        unsafe { f(d.ctx, view_of(text), px, font, &raw mut w, &raw mut h) };
        return (w.max(0.0), h.max(px));
    }
    // SAFETY: `d` is the active VISE draw context and `w`/`h` are valid stack outputs.
    unsafe { d.measure_text(view_of(text), fallback_scale, &raw mut w, &raw mut h) };
    (w.max(0.0) * 1.18, h.max(14.0 * fallback_scale))
}

struct ToastCardGeometry {
    x: f32,
    y: f32,
    card_w: f32,
    card_h: f32,
    accent_w: f32,
    pad_x: f32,
    pad_y: f32,
    gap: f32,
    th: f32,
    tmw: f32,
    l1h: f32,
    l2h: f32,
}

struct ToastTextSpec<'a> {
    title: &'a str,
    timer_text: &'a str,
    line1: &'a str,
    line2: &'a str,
    line3: Option<&'a str>,
    s: f32,
    alpha: f32,
}

unsafe fn draw_toast_card_text(d: &DrawView, geom: &ToastCardGeometry, text: &ToastTextSpec<'_>) {
    let (title, timer_text, line1, line2, line3, s, alpha) = (
        text.title,
        text.timer_text,
        text.line1,
        text.line2,
        text.line3,
        text.s,
        text.alpha,
    );
    let tx = geom.x + geom.accent_w + geom.pad_x;
    let inner_w = (geom.card_w - geom.accent_w - geom.pad_x * 2.0).max(0.0);
    let title_clip_w = (inner_w - geom.tmw - 12.0 * s).max(0.0);
    let mut ty = geom.y + geom.pad_y;

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        with_clip_rect(d, tx, ty, title_clip_w, geom.th + 6.0 * s, || {
            draw_crisp_text(
                d,
                tx,
                ty,
                view_of(title),
                19.5 * s,
                VISE_FONT_BOLD,
                0.98,
                0.98,
                1.0,
                alpha,
                VISE_TEXT_ALIGN_LEFT,
            );
        });
        draw_crisp_text(
            d,
            geom.x + geom.card_w - geom.pad_x,
            ty + 2.0 * s,
            view_of(timer_text),
            14.5 * s,
            VISE_FONT_REGULAR,
            0.66,
            0.73,
            0.84,
            0.90 * alpha,
            VISE_TEXT_ALIGN_RIGHT,
        );
        ty += geom.th + geom.gap;
        with_clip_rect(
            d,
            tx,
            ty,
            inner_w,
            (geom.y + geom.card_h - ty).max(0.0),
            || {
                let mut body_y = ty;
                draw_crisp_text(
                    d,
                    tx,
                    body_y,
                    view_of(line1),
                    17.0 * s,
                    VISE_FONT_REGULAR,
                    0.86,
                    0.89,
                    0.94,
                    alpha,
                    VISE_TEXT_ALIGN_LEFT,
                );
                body_y += geom.l1h + geom.gap * 0.7;
                draw_crisp_text(
                    d,
                    tx,
                    body_y,
                    view_of(line2),
                    15.0 * s,
                    VISE_FONT_REGULAR,
                    0.66,
                    0.73,
                    0.84,
                    0.92 * alpha,
                    VISE_TEXT_ALIGN_LEFT,
                );
                if let Some(text) = line3 {
                    body_y += geom.l2h + geom.gap * 0.7;
                    draw_crisp_text(
                        d,
                        tx,
                        body_y,
                        view_of(text),
                        13.5 * s,
                        VISE_FONT_REGULAR,
                        0.88,
                        0.76,
                        0.52,
                        0.88 * alpha,
                        VISE_TEXT_ALIGN_LEFT,
                    );
                }
            },
        );
    }
}

unsafe fn compute_toast_card_geometry(
    d: &DrawView,
    title: &str,
    line1: &str,
    line2: &str,
    line3: Option<&str>,
    state: &Mutex<Option<ToastActiveState>>,
    s: f32,
) -> ToastCardGeometry {
    // SAFETY: `d` is the active VISE draw context for this frame.
    let (tw, th, tmw, l1w, l1h, l2w, l2h, l3w, l3h) = unsafe {
        let (tw, th) = measure_toast_text(d, title, 19.5 * s, VISE_FONT_BOLD, 1.08 * s);
        let (tmw, _) = measure_toast_text(
            d,
            "(hiding alert in 30s)",
            14.5 * s,
            VISE_FONT_REGULAR,
            0.84 * s,
        );
        let (l1w, l1h) = measure_toast_text(d, line1, 17.0 * s, VISE_FONT_REGULAR, 0.94 * s);
        let (l2w, l2h) = measure_toast_text(d, line2, 15.0 * s, VISE_FONT_REGULAR, 0.84 * s);
        let (l3w, l3h) = match line3 {
            Some(text) => measure_toast_text(d, text, 13.5 * s, VISE_FONT_REGULAR, 0.78 * s),
            None => (0.0, 0.0),
        };
        (tw, th, tmw, l1w, l1h, l2w, l2h, l3w, l3h)
    };
    let accent_w = 4.0 * s;
    let pad_x = 18.0 * s;
    let pad_y = 12.0 * s;
    let gap = 5.0 * s;
    let header_w = tw + 24.0 * s + tmw;
    let text_w = header_w.max(l1w).max(l2w).max(l3w);
    let card_w = (accent_w + pad_x * 2.0 + text_w).min(d.viewport_width * 0.62);
    let extra_h = if line3.is_some() {
        gap * 0.7 + l3h
    } else {
        0.0
    };
    let card_h = pad_y * 2.0 + th + gap + l1h + gap * 0.7 + l2h + extra_h;
    let base_y = (d.viewport_height * 0.34).max(24.0 * s);
    let y = {
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.as_mut() {
            Some(st) => st.advance_y(card_h, base_y, TOAST_GAP_PX * s),
            None => base_y,
        }
    };
    ToastCardGeometry {
        x: 28.0 * s,
        y,
        card_w,
        card_h,
        accent_w,
        pad_x,
        pad_y,
        gap,
        th,
        tmw,
        l1h,
        l2h,
    }
}

unsafe fn draw_toast_card(
    d: &DrawView,
    notice: &update_check::UpdateNotice,
    elapsed_s: f32,
    total_s: f32,
    state: &Mutex<Option<ToastActiveState>>,
    accent: (f32, f32, f32),
) {
    let alpha = toast_alpha(elapsed_s, total_s);
    if alpha <= 0.001 {
        return;
    }

    let s = (d.viewport_height / 1080.0).clamp(0.75, 2.0);
    let title = notice.hint_title();
    let (line1, line2) = notice.toast_lines();
    let line3 = matches!(notice, update_check::UpdateNotice::OutdatedVise { .. })
        .then(update_check::vise_requesters_line);
    let remaining_s = (total_s - elapsed_s).ceil().max(1.0) as u32;
    let mut timer_text = StackBuf::new();
    let _ = write!(&mut timer_text, "(hiding alert in {remaining_s}s)");
    // SAFETY: `d` is the active VISE draw context for this frame.
    let geom =
        unsafe { compute_toast_card_geometry(d, title, &line1, line2, line3.as_deref(), state, s) };
    let rounding = 8.0 * s;

    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe {
        d.draw_rect(
            geom.x,
            geom.y,
            geom.card_w,
            geom.card_h,
            0.07,
            0.08,
            0.11,
            0.88 * alpha,
            rounding,
        );
        d.draw_rect_outline(
            geom.x,
            geom.y,
            geom.card_w,
            geom.card_h,
            1.0,
            1.0,
            1.0,
            0.14 * alpha,
            rounding,
            1.0 * s,
        );
        d.draw_rect(
            geom.x,
            geom.y,
            geom.accent_w,
            geom.card_h,
            accent.0,
            accent.1,
            accent.2,
            0.95 * alpha,
            2.0 * s,
        );
        draw_toast_card_text(
            d,
            &geom,
            &ToastTextSpec {
                title,
                timer_text: timer_text.as_str(),
                line1: &line1,
                line2,
                line3: line3.as_deref(),
                s,
                alpha,
            },
        );
    }
}

pub(crate) unsafe fn tick_and_draw_toast(
    d: &DrawView,
    notice: Option<update_check::UpdateNotice>,
    ch: &ToastChannel<'_>,
) {
    let (state, clear, on_first_show, total_s, owner_key, priority) = (
        ch.state,
        ch.clear,
        ch.on_first_show,
        ch.total_s,
        ch.owner_key,
        ch.priority,
    );
    let Some(notice) = notice else {
        return;
    };
    if priority >= TOAST_PRIO_FEATURE {
        let hud_age = HUD_FIRST_SEEN
            .get_or_init(Instant::now)
            .elapsed()
            .as_secs_f32();
        if hud_age < FEATURE_GRACE_S {
            return;
        }
    }
    let s = (d.viewport_height / 1080.0).clamp(0.75, 2.0);
    let initial_h = if priority == TOAST_PRIO_VISE {
        102.0 * s
    } else {
        85.0 * s
    };
    let (elapsed_s, first_show) = {
        let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(st) = guard.as_ref() {
            (st.started.elapsed().as_secs_f32(), false)
        } else {
            let Some(acquired) = ToastActiveState::try_acquire(owner_key, priority, initial_h)
            else {
                // All 4 cross-mod toast slots are occupied (or reserved for waiting update alerts).
                return;
            };
            let st = guard.insert(acquired);
            (st.started.elapsed().as_secs_f32(), true)
        }
    };
    if first_show {
        if let Some(cb) = on_first_show {
            cb();
        }
    }
    if elapsed_s >= total_s {
        clear();
        *state.lock().unwrap_or_else(PoisonError::into_inner) = None;
        return;
    }
    let accent = notice.toast_accent();
    // SAFETY: `d` is the active VISE draw context for this frame.
    unsafe { draw_toast_card(d, &notice, elapsed_s, total_s, state, accent) };
}
