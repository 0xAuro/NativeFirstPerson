//! Auto-generated embedded 48x48 button prompt alpha masks (RLE-encoded).
//! Art credit: Kenney Input Prompts (CC0 1.0 Public Domain) & @thyaguster (MIT).

use std::ffi::c_void;
use std::sync::Mutex;

pub const ICON_SIZE: u32 = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum IconId {
    XboxA = 0,
    XboxB = 1,
    XboxLb = 2,
    XboxRb = 3,
    XboxDpadLr = 4,
    PsCross = 5,
    PsCircle = 6,
    PsL1 = 7,
    PsR1 = 8,
    PsDpadLr = 9,
    SwitchA = 10,
    SwitchB = 11,
    SwitchL = 12,
    SwitchR = 13,
    SwitchDpadLr = 14,
    KeyEsc = 15,
    KeyEnter = 16,
    KeyShift = 17,
    KeyArrows = 18,
    KeyArrowsLr = 19,
}

const ICON_COUNT: usize = 20;

use crate::button_icon_data::{
    ICON_KEYARROWS, ICON_KEYARROWSLR, ICON_KEYENTER, ICON_KEYESC, ICON_KEYSHIFT, ICON_PSCIRCLE,
    ICON_PSCROSS, ICON_PSDPADLR, ICON_PSL1, ICON_PSR1, ICON_SWITCHA, ICON_SWITCHB,
    ICON_SWITCHDPADLR, ICON_SWITCHL, ICON_SWITCHR, ICON_XBOXA, ICON_XBOXB, ICON_XBOXDPADLR,
    ICON_XBOXLB, ICON_XBOXRB,
};

impl IconId {
    fn rle(self) -> &'static [u8] {
        match self {
            IconId::XboxA => ICON_XBOXA,
            IconId::XboxB => ICON_XBOXB,
            IconId::XboxLb => ICON_XBOXLB,
            IconId::XboxRb => ICON_XBOXRB,
            IconId::XboxDpadLr => ICON_XBOXDPADLR,
            IconId::PsCross => ICON_PSCROSS,
            IconId::PsCircle => ICON_PSCIRCLE,
            IconId::PsL1 => ICON_PSL1,
            IconId::PsR1 => ICON_PSR1,
            IconId::PsDpadLr => ICON_PSDPADLR,
            IconId::SwitchA => ICON_SWITCHA,
            IconId::SwitchB => ICON_SWITCHB,
            IconId::SwitchL => ICON_SWITCHL,
            IconId::SwitchR => ICON_SWITCHR,
            IconId::SwitchDpadLr => ICON_SWITCHDPADLR,
            IconId::KeyEsc => ICON_KEYESC,
            IconId::KeyEnter => ICON_KEYENTER,
            IconId::KeyShift => ICON_KEYSHIFT,
            IconId::KeyArrows => ICON_KEYARROWS,
            IconId::KeyArrowsLr => ICON_KEYARROWSLR,
        }
    }
}

const MAX_LIVE_ICONS: usize = 6;
const ICON_RGBA_BYTES: usize = (ICON_SIZE as usize) * (ICON_SIZE as usize) * 4;
const CIRCUIT_COOLDOWN_MS: u64 = 2_000;
const CIRCUIT_MAX_FAILURES: u8 = 4;

#[derive(Clone, Copy)]
struct CacheEntry {
    canvas_id: u32,
    last_frame: u64,
}

struct IconCache {
    ctx_key: usize,
    frame: u64,
    consecutive_failures: u8,
    cooldown_until_ms: u64,
    entries: [CacheEntry; ICON_COUNT],
}

impl IconCache {
    const fn new() -> Self {
        Self {
            ctx_key: 0,
            frame: 1,
            consecutive_failures: 0,
            cooldown_until_ms: 0,
            entries: [CacheEntry {
                canvas_id: 0,
                last_frame: 0,
            }; ICON_COUNT],
        }
    }

    fn begin_frame(&mut self) {
        self.frame = self.frame.wrapping_add(1).max(1);
    }

    fn reset_if_ctx_changed(&mut self, ctx_key: usize) {
        if self.ctx_key != ctx_key {
            self.ctx_key = ctx_key;
            self.consecutive_failures = 0;
            self.cooldown_until_ms = 0;
            self.entries = [CacheEntry {
                canvas_id: 0,
                last_frame: 0,
            }; ICON_COUNT];
        }
    }

    fn is_in_cooldown(&self, ctx_key: usize, now_ms: u64) -> bool {
        self.ctx_key == ctx_key && now_ms < self.cooldown_until_ms
    }

    fn slot(&mut self, ctx_key: usize, idx: usize) -> u32 {
        self.reset_if_ctx_changed(ctx_key);
        let e = &mut self.entries[idx];
        if e.canvas_id != 0 {
            e.last_frame = self.frame;
        }
        e.canvas_id
    }

    fn insert(&mut self, ctx_key: usize, idx: usize, canvas_id: u32) -> Result<Option<u32>, ()> {
        self.reset_if_ctx_changed(ctx_key);
        let mut evicted = None;
        let live = self.entries.iter().filter(|e| e.canvas_id != 0).count();
        if self.entries[idx].canvas_id == 0 && live >= MAX_LIVE_ICONS {
            let mut victim: Option<(usize, u64)> = None;
            for (i, e) in self.entries.iter().enumerate() {
                if i != idx
                    && e.canvas_id != 0
                    && e.last_frame != self.frame
                    && victim.is_none_or(|(_, f)| e.last_frame < f)
                {
                    victim = Some((i, e.last_frame));
                }
            }
            let Some((vi, _)) = victim else {
                return Err(());
            };
            evicted = Some(self.entries[vi].canvas_id);
            self.entries[vi] = CacheEntry {
                canvas_id: 0,
                last_frame: 0,
            };
        }
        self.entries[idx] = CacheEntry {
            canvas_id,
            last_frame: self.frame,
        };
        Ok(evicted)
    }

    fn invalidate(&mut self, ctx_key: usize, idx: usize, expected_cid: u32) {
        if self.ctx_key == ctx_key && self.entries[idx].canvas_id == expected_cid {
            self.entries[idx] = CacheEntry {
                canvas_id: 0,
                last_frame: 0,
            };
        }
    }

    fn record_draw_success(&mut self, ctx_key: usize) {
        if self.ctx_key == ctx_key {
            self.consecutive_failures = 0;
            self.cooldown_until_ms = 0;
        }
    }

    fn record_failure(
        &mut self,
        ctx_key: usize,
        now_ms: u64,
        trip_immediately: bool,
    ) -> ([u32; ICON_COUNT], usize) {
        self.reset_if_ctx_changed(ctx_key);
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        if trip_immediately || self.consecutive_failures >= CIRCUIT_MAX_FAILURES {
            self.cooldown_until_ms = now_ms.saturating_add(CIRCUIT_COOLDOWN_MS);
            self.consecutive_failures = 0;
            return self.take_all_for_ctx(ctx_key);
        }
        ([0u32; ICON_COUNT], 0)
    }

    fn take_all_for_ctx(&mut self, ctx_key: usize) -> ([u32; ICON_COUNT], usize) {
        let mut out = [0u32; ICON_COUNT];
        let mut count = 0usize;
        if self.ctx_key == ctx_key {
            for e in &mut self.entries {
                if e.canvas_id != 0 {
                    out[count] = e.canvas_id;
                    count += 1;
                    *e = CacheEntry {
                        canvas_id: 0,
                        last_frame: 0,
                    };
                }
            }
        }
        (out, count)
    }
}

static CACHE: Mutex<IconCache> = Mutex::new(IconCache::new());

/// Returns `true` when ABI 1.10 canvases are advertised and the icon cache circuit breaker is
/// not in cooldown (e.g. external Frame Generation overlay mode where `draw_canvas` is unsupported).
pub fn canvases_usable(has_canvas_api: bool, now_ms: u64) -> bool {
    if !has_canvas_api {
        return false;
    }
    let guard = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    now_ms >= guard.cooldown_until_ms
}

/// Advances the icon cache frame counter so LRU eviction never destroys an icon drawn earlier
/// on the same DX12 frame.
pub fn begin_frame() {
    CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .begin_frame();
}

/// Releases all cached icon canvases for `ctx` when the pause page closes so VISE's shared
/// canvas budget is returned to other plugins.
///
/// # Safety
/// `ctx` and `destroy_canvas` must belong to the active VISE draw callback.
pub unsafe fn release_all(ctx: *mut c_void, destroy_canvas: Option<DestroyCanvasFn>) {
    let ctx_key = ctx as usize;
    let (ids, count) = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take_all_for_ctx(ctx_key);
    if let Some(destroy_fn) = destroy_canvas {
        for &cid in &ids[..count] {
            // SAFETY: each `cid` was created on `ctx` and removed from `CACHE` above.
            unsafe { destroy_fn(ctx, cid) };
        }
    }
}

pub type CreateCanvasFn = unsafe extern "C" fn(*mut c_void, u32, u32) -> u32;
pub type UpdateCanvasFn = unsafe extern "C" fn(*mut c_void, u32, *const u8, usize, u32) -> i32;
pub type DrawCanvasFn =
    unsafe extern "C" fn(*mut c_void, u32, f32, f32, f32, f32, f32, f32, f32, f32) -> i32;
pub type DestroyCanvasFn = unsafe extern "C" fn(*mut c_void, u32);

fn decode_icon_rgba_into(id: IconId, out: &mut [u8; ICON_RGBA_BYTES]) {
    out.fill(0);
    let mut dst_pixels = out.as_chunks_mut::<4>().0.iter_mut();
    for &[run, alpha] in id.rle().as_chunks::<2>().0 {
        for _ in 0..(run as usize) {
            let Some(px) = dst_pixels.next() else {
                return;
            };
            *px = [255, 255, 255, alpha];
        }
    }
}

unsafe fn destroy_batch(
    ctx: *mut c_void,
    destroy_canvas: Option<DestroyCanvasFn>,
    ids: &[u32],
    skip_id: u32,
) {
    let Some(destroy_fn) = destroy_canvas else {
        return;
    };
    for &id in ids {
        if id != 0 && id != skip_id {
            // SAFETY: each `id` was created on `ctx` and removed from the cache before destruction.
            unsafe { destroy_fn(ctx, id) };
        }
    }
}

unsafe fn record_and_release_on_failure(
    cache: &Mutex<IconCache>,
    ctx: *mut c_void,
    destroy_canvas: Option<DestroyCanvasFn>,
    now_ms: u64,
    trip_immediately: bool,
    failed_cid: u32,
) {
    let (released, count) = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .record_failure(ctx as usize, now_ms, trip_immediately);
    if let Some(destroy_fn) = destroy_canvas {
        if failed_cid != 0 {
            // SAFETY: `failed_cid` was created on `ctx` and is no longer cached.
            unsafe { destroy_fn(ctx, failed_cid) };
        }
    }
    // SAFETY: `released[..count]` were removed from `cache` on `ctx` above.
    unsafe { destroy_batch(ctx, destroy_canvas, &released[..count], failed_cid) };
}

#[expect(
    clippy::too_many_arguments,
    reason = "mirrors VISE canvas FFI callback parameters alongside icon geometry, tint, and clock"
)]
unsafe fn draw_icon_with_cache(
    cache: &Mutex<IconCache>,
    ctx: *mut c_void,
    create_canvas: Option<CreateCanvasFn>,
    update_canvas: Option<UpdateCanvasFn>,
    draw_canvas: Option<DrawCanvasFn>,
    destroy_canvas: Option<DestroyCanvasFn>,
    id: IconId,
    x: f32,
    y: f32,
    size: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    now_ms: u64,
) -> bool {
    let (Some(create_fn), Some(update_fn), Some(draw_fn)) =
        (create_canvas, update_canvas, draw_canvas)
    else {
        return false;
    };
    let ctx_key = ctx as usize;
    let idx = id as usize;
    let (mut cid, in_cooldown) = {
        let mut guard = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let c = guard.slot(ctx_key, idx);
        (c, guard.is_in_cooldown(ctx_key, now_ms))
    };
    if cid == 0 && in_cooldown {
        return false;
    }

    let mut created_this_call = false;
    if cid == 0 {
        // SAFETY: `ctx` and `create_fn` are valid for the active VISE draw callback.
        let new_id = unsafe { create_fn(ctx, ICON_SIZE, ICON_SIZE) };
        if new_id == 0 {
            // SAFETY: `ctx` and `destroy_canvas` belong to the active VISE draw callback.
            unsafe { record_and_release_on_failure(cache, ctx, destroy_canvas, now_ms, false, 0) };
            return false;
        }
        created_this_call = true;
        let mut rgba = [0u8; ICON_RGBA_BYTES];
        decode_icon_rgba_into(id, &mut rgba);
        // SAFETY: `rgba` holds `ICON_RGBA_BYTES` bytes and `new_id` belongs to `ctx`.
        let updated = unsafe { update_fn(ctx, new_id, rgba.as_ptr(), rgba.len(), ICON_SIZE * 4) };
        if updated == 0 {
            // SAFETY: `new_id` was created on `ctx` and failed upload.
            unsafe {
                record_and_release_on_failure(cache, ctx, destroy_canvas, now_ms, false, new_id);
            }
            return false;
        }
        let insert_res = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(ctx_key, idx, new_id);
        if let Ok(evicted) = insert_res {
            if let (Some(old_id), Some(destroy_fn)) = (evicted, destroy_canvas) {
                // SAFETY: `old_id` was evicted from an earlier frame on the same `ctx`.
                unsafe { destroy_fn(ctx, old_id) };
            }
            cid = new_id;
        } else {
            if let Some(destroy_fn) = destroy_canvas {
                // SAFETY: `new_id` could not be cached without exceeding `MAX_LIVE_ICONS`.
                unsafe { destroy_fn(ctx, new_id) };
            }
            return false;
        }
    }

    let s = size.round();
    // SAFETY: `ctx`, `draw_fn`, and `cid` are valid for the active VISE draw callback.
    let drawn = unsafe { draw_fn(ctx, cid, x.round(), y.round(), s, s, r, g, b, a) != 0 };
    if drawn {
        cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .record_draw_success(ctx_key);
        return true;
    }
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .invalidate(ctx_key, idx, cid);
    // SAFETY: `cid` failed to draw and was invalidated from `cache`.
    unsafe {
        record_and_release_on_failure(cache, ctx, destroy_canvas, now_ms, created_this_call, cid);
    }
    false
}

#[expect(
    clippy::too_many_arguments,
    reason = "mirrors VISE canvas FFI callback parameters alongside icon geometry, tint, and clock"
)]
pub unsafe fn draw_icon(
    ctx: *mut c_void,
    create_canvas: Option<CreateCanvasFn>,
    update_canvas: Option<UpdateCanvasFn>,
    draw_canvas: Option<DrawCanvasFn>,
    destroy_canvas: Option<DestroyCanvasFn>,
    id: IconId,
    x: f32,
    y: f32,
    size: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    now_ms: u64,
) -> bool {
    // SAFETY: caller upholds active VISE draw callback validity for all pointers and callbacks.
    unsafe {
        draw_icon_with_cache(
            &CACHE,
            ctx,
            create_canvas,
            update_canvas,
            draw_canvas,
            destroy_canvas,
            id,
            x,
            y,
            size,
            r,
            g,
            b,
            a,
            now_ms,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_ICONS: [IconId; ICON_COUNT] = [
        IconId::XboxA,
        IconId::XboxB,
        IconId::XboxLb,
        IconId::XboxRb,
        IconId::XboxDpadLr,
        IconId::PsCross,
        IconId::PsCircle,
        IconId::PsL1,
        IconId::PsR1,
        IconId::PsDpadLr,
        IconId::SwitchA,
        IconId::SwitchB,
        IconId::SwitchL,
        IconId::SwitchR,
        IconId::SwitchDpadLr,
        IconId::KeyEsc,
        IconId::KeyEnter,
        IconId::KeyShift,
        IconId::KeyArrows,
        IconId::KeyArrowsLr,
    ];

    struct MockOverlay {
        create_returns_zero: bool,
        draw_returns_zero: bool,
        next_id: u32,
        create_calls: u32,
        live_ids: Vec<u32>,
    }

    impl MockOverlay {
        fn new(create_returns_zero: bool, draw_returns_zero: bool) -> Self {
            Self {
                create_returns_zero,
                draw_returns_zero,
                next_id: 1,
                create_calls: 0,
                live_ids: Vec::new(),
            }
        }
    }

    unsafe extern "C" fn mock_create(ctx: *mut c_void, _w: u32, _h: u32) -> u32 {
        // SAFETY: `ctx` is a valid `&mut MockOverlay` in unit tests.
        let m = unsafe { &mut *ctx.cast::<MockOverlay>() };
        m.create_calls += 1;
        if m.create_returns_zero {
            return 0;
        }
        let id = m.next_id;
        m.next_id += 1;
        m.live_ids.push(id);
        id
    }

    unsafe extern "C" fn mock_update(
        _ctx: *mut c_void,
        _id: u32,
        _rgba: *const u8,
        _len: usize,
        _stride: u32,
    ) -> i32 {
        1
    }

    unsafe extern "C" fn mock_draw(
        ctx: *mut c_void,
        _id: u32,
        _x: f32,
        _y: f32,
        _w: f32,
        _h: f32,
        _r: f32,
        _g: f32,
        _b: f32,
        _a: f32,
    ) -> i32 {
        // SAFETY: `ctx` is a valid `&mut MockOverlay` in unit tests.
        let m = unsafe { &mut *ctx.cast::<MockOverlay>() };
        i32::from(!m.draw_returns_zero)
    }

    unsafe extern "C" fn mock_destroy(ctx: *mut c_void, id: u32) {
        // SAFETY: `ctx` is a valid `&mut MockOverlay` in unit tests.
        let m = unsafe { &mut *ctx.cast::<MockOverlay>() };
        if let Some(pos) = m.live_ids.iter().position(|&v| v == id) {
            m.live_ids.swap_remove(pos);
        }
    }

    #[test]
    fn all_embedded_rle_icons_decode_to_exact_48x48_masks() {
        let expected_px = (ICON_SIZE as usize) * (ICON_SIZE as usize);
        let mut rgba = [0u8; ICON_RGBA_BYTES];
        for id in ALL_ICONS {
            let rle = id.rle();
            assert_eq!(rle.len() % 2, 0, "{id:?} RLE must have even byte length");
            let run_sum: usize = rle
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[run, _]| run as usize)
                .sum();
            assert_eq!(run_sum, expected_px, "{id:?} run sum mismatch");

            decode_icon_rgba_into(id, &mut rgba);
            assert_eq!(rgba.len(), expected_px * 4);
            assert!(
                rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                "{id:?} decoded completely transparent"
            );
        }
    }

    #[test]
    fn icon_cache_recovers_after_failure_and_resets_on_context_change() {
        let mut cache = IconCache::new();
        assert_eq!(cache.slot(0x1000, IconId::KeyEnter as usize), 0);
        // Transient create/update failure leaves slot at 0 so future frames retry.
        assert_eq!(cache.slot(0x1000, IconId::KeyEnter as usize), 0);

        assert_eq!(cache.insert(0x1000, IconId::KeyEnter as usize, 7), Ok(None));
        assert_eq!(cache.slot(0x1000, IconId::KeyEnter as usize), 7);

        // Failed draw invalidates the stale canvas ID immediately.
        cache.invalidate(0x1000, IconId::KeyEnter as usize, 7);
        assert_eq!(cache.slot(0x1000, IconId::KeyEnter as usize), 0);

        // LRU eviction bounds live canvases while protecting same-frame draws.
        cache.begin_frame();
        assert_eq!(cache.insert(0x1000, 0, 10), Ok(None));
        for i in 1..MAX_LIVE_ICONS {
            cache.begin_frame();
            assert_eq!(cache.insert(0x1000, i, 10 + i as u32), Ok(None));
        }
        cache.begin_frame();
        assert_eq!(cache.insert(0x1000, MAX_LIVE_ICONS, 99), Ok(Some(10)));
        assert_eq!(cache.slot(0x1000, 0), 0);

        // Same-frame saturation refuses to exceed MAX_LIVE_ICONS.
        let mut same_frame = IconCache::new();
        for i in 0..MAX_LIVE_ICONS {
            assert_eq!(same_frame.insert(0x3000, i, 20 + i as u32), Ok(None));
        }
        assert_eq!(same_frame.insert(0x3000, MAX_LIVE_ICONS, 99), Err(()));

        // New overlay context invalidates stale canvas IDs.
        assert_eq!(cache.slot(0x2000, IconId::KeyEnter as usize), 0);
    }

    #[test]
    fn circuit_breaker_trips_on_create_zero_with_cooldown() {
        let cache = Mutex::new(IconCache::new());
        let mut mock = MockOverlay::new(true, false);
        let ctx = (&raw mut mock).cast::<c_void>();

        for i in 0..4u64 {
            // SAFETY: `ctx` points to live `mock` with matching test callbacks.
            let ok = unsafe {
                draw_icon_with_cache(
                    &cache,
                    ctx,
                    Some(mock_create),
                    Some(mock_update),
                    Some(mock_draw),
                    Some(mock_destroy),
                    IconId::KeyEsc,
                    0.0,
                    0.0,
                    24.0,
                    1.0,
                    1.0,
                    1.0,
                    1.0,
                    100 + i,
                )
            };
            assert!(!ok);
        }
        assert_eq!(mock.create_calls, 4);
        assert!(mock.live_ids.is_empty());

        // During the 2000 ms cooldown, `create_canvas` must not be called.
        // SAFETY: `ctx` points to live `mock` with matching test callbacks.
        let skipped = unsafe {
            draw_icon_with_cache(
                &cache,
                ctx,
                Some(mock_create),
                Some(mock_update),
                Some(mock_draw),
                Some(mock_destroy),
                IconId::KeyEsc,
                0.0,
                0.0,
                24.0,
                1.0,
                1.0,
                1.0,
                1.0,
                1_500,
            )
        };
        assert!(!skipped);
        assert_eq!(mock.create_calls, 4);

        // After cooldown expires (`103 + 2000 = 2103`), retries cleanly.
        mock.create_returns_zero = false;
        // SAFETY: `ctx` points to live `mock` with matching test callbacks.
        let recovered = unsafe {
            draw_icon_with_cache(
                &cache,
                ctx,
                Some(mock_create),
                Some(mock_update),
                Some(mock_draw),
                Some(mock_destroy),
                IconId::KeyEsc,
                0.0,
                0.0,
                24.0,
                1.0,
                1.0,
                1.0,
                1.0,
                2_200,
            )
        };
        assert!(recovered);
        assert_eq!(mock.create_calls, 5);
        assert_eq!(mock.live_ids.len(), 1);
    }

    #[test]
    fn circuit_breaker_trips_immediately_when_fresh_canvas_fails_draw() {
        let cache = Mutex::new(IconCache::new());
        let mut mock = MockOverlay::new(false, false);
        let ctx = (&raw mut mock).cast::<c_void>();

        // First draw succeeds and caches one live icon.
        // SAFETY: `ctx` points to live `mock` with matching test callbacks.
        assert!(unsafe {
            draw_icon_with_cache(
                &cache,
                ctx,
                Some(mock_create),
                Some(mock_update),
                Some(mock_draw),
                Some(mock_destroy),
                IconId::KeyEnter,
                0.0,
                0.0,
                24.0,
                1.0,
                1.0,
                1.0,
                1.0,
                100,
            )
        });
        assert_eq!(mock.live_ids.len(), 1);

        // External overlay mode: create_canvas succeeds, draw_canvas returns 0 on the same call.
        mock.draw_returns_zero = true;
        // SAFETY: `ctx` points to live `mock` with matching test callbacks.
        let ok = unsafe {
            draw_icon_with_cache(
                &cache,
                ctx,
                Some(mock_create),
                Some(mock_update),
                Some(mock_draw),
                Some(mock_destroy),
                IconId::KeyEsc,
                0.0,
                0.0,
                24.0,
                1.0,
                1.0,
                1.0,
                1.0,
                500,
            )
        };
        assert!(!ok);
        // Both the newly created canvas and all previously cached live canvases are destroyed.
        assert!(mock.live_ids.is_empty());
        assert!(cache.lock().unwrap().is_in_cooldown(ctx as usize, 2_499));
        assert!(!cache.lock().unwrap().is_in_cooldown(ctx as usize, 2_500));

        // Calls during cooldown do not touch `create_canvas`.
        let calls_before = mock.create_calls;
        // SAFETY: `ctx` points to live `mock` with matching test callbacks.
        assert!(!unsafe {
            draw_icon_with_cache(
                &cache,
                ctx,
                Some(mock_create),
                Some(mock_update),
                Some(mock_draw),
                Some(mock_destroy),
                IconId::KeyEsc,
                0.0,
                0.0,
                24.0,
                1.0,
                1.0,
                1.0,
                1.0,
                1_000,
            )
        });
        assert_eq!(mock.create_calls, calls_before);
    }
}
