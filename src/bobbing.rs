//! Head bobbing: offsets the first-person camera while walking.
//!
//! Layout of the frame published at `fov::PUBLISH_CALL`, read from an in-game dump:
//! right `+0x00`, forward `+0x10`, up `+0x20`, position `+0x30` (`f32` triples, metres, Z up).
//!
//! Not verified: that the frame is rebuilt on every publish, and behaviour while climbing,
//! swimming or ragdolling. Speed is estimated from the change in camera position.

use std::f32::consts::TAU;
use std::sync::Mutex;
use std::time::Instant;

use crate::{fov_sync, log};

const RIGHT: usize = 0x00;
const UP: usize = 0x20;
const POSITION: usize = 0x30;

/// Distance covered by one full cycle (two steps), in metres.
const CYCLE_METRES: f32 = 1.6;
/// Speed at which the amplitude stops growing, in metres per second.
const FULL_SPEED: f32 = 1.5;
/// Below this the player counts as standing still.
const MIN_SPEED: f32 = 0.3;
/// Above this the move is a teleport or camera cut, not walking.
const MAX_SPEED: f32 = 12.0;
/// Peak offsets at 100% intensity and full speed, in metres.
const PEAK_VERTICAL: f32 = 0.035;
const PEAK_LATERAL: f32 = 0.018;

/// Camera-local offset in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Offset {
    lateral: f32,
    vertical: f32,
}

/// Advances the cycle by the distance travelled, keeping the phase in `0..TAU`.
fn advance_phase(phase: f32, speed: f32, dt: f32) -> f32 {
    let step = speed * dt / CYCLE_METRES * TAU;
    if !step.is_finite() || step <= 0.0 {
        return phase;
    }
    (phase + step).rem_euclid(TAU)
}

/// One sideways sway and two vertical dips per cycle, scaled by speed and intensity.
fn offset(phase: f32, speed: f32, intensity: u8) -> Offset {
    if intensity == 0 || !phase.is_finite() || !speed.is_finite() || speed <= 0.0 {
        return Offset::default();
    }
    let strength = f32::from(intensity.min(fov_sync::BOBBING_MAX))
        / f32::from(fov_sync::BOBBING_MAX)
        * (speed / FULL_SPEED).min(1.0);
    Offset {
        lateral: phase.sin() * PEAK_LATERAL * strength,
        vertical: (2.0 * phase).sin() * PEAK_VERTICAL * strength,
    }
}

#[derive(Clone, Copy)]
struct State {
    position: [f32; 3],
    at: Instant,
    speed: f32,
    phase: f32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

impl State {
    /// Updates speed and phase from the next unmodified camera position.
    fn step(&mut self, position: [f32; 3], dt: f32) {
        let dx = position[0] - self.position[0];
        let dy = position[1] - self.position[1];
        let measured = dx.hypot(dy) / dt;
        let measured = if (MIN_SPEED..=MAX_SPEED).contains(&measured) {
            measured
        } else {
            0.0
        };
        self.speed += (measured - self.speed) * (dt * 8.0).min(1.0);
        self.phase = advance_phase(self.phase, self.speed, dt);
        self.position = position;
    }
}

fn is_unit(v: [f32; 3]) -> bool {
    let len = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    (0.9..=1.1).contains(&len)
}

fn shifted(position: [f32; 3], right: [f32; 3], up: [f32; 3], by: Offset) -> [f32; 3] {
    std::array::from_fn(|i| position[i] + right[i] * by.lateral + up[i] * by.vertical)
}

/// Called from the FOV hook on every on-foot first-person publish.
///
/// # Safety
/// `frame` must be readable and writable for `0x40` bytes.
pub unsafe fn on_foot_tick(frame: *mut u8) {
    let intensity = fov_sync::bobbing_intensity();
    let Ok(mut slot) = STATE.lock() else {
        return;
    };
    if intensity == 0 {
        *slot = None;
        return;
    }
    let read = |at: usize| unsafe { std::ptr::read_unaligned(frame.add(at).cast::<[f32; 3]>()) };
    let (right, up, position) = (read(RIGHT), read(UP), read(POSITION));
    if !is_unit(right) || !is_unit(up) || !position.iter().all(|v| v.is_finite()) {
        return;
    }
    let now = Instant::now();
    let state = slot.get_or_insert_with(|| {
        log::line("NativeFirstPerson: head bobbing active");
        State {
            position,
            at: now,
            speed: 0.0,
            phase: 0.0,
        }
    });
    let dt = now.duration_since(state.at).as_secs_f32();
    if dt > 0.25 {
        // Pause, loading or a stretch outside on-foot first person.
        state.position = position;
        state.at = now;
        state.speed = 0.0;
    } else if dt > 0.0 && (position != state.position || dt > 0.05) {
        // Repeated publishes of one position keep the previous speed and phase.
        state.step(position, dt);
        state.at = now;
    }
    let by = offset(state.phase, state.speed, intensity);
    let next = shifted(position, right, up, by);
    unsafe { std::ptr::write_unaligned(frame.add(POSITION).cast::<[f32; 3]>(), next) };
}

#[cfg(test)]
mod tests {
    use super::{
        advance_phase, offset, shifted, Offset, FULL_SPEED, PEAK_LATERAL, PEAK_VERTICAL, TAU,
    };

    #[test]
    fn phase_follows_distance_and_wraps() {
        assert!((advance_phase(0.0, 1.6, 0.5) - TAU * 0.5).abs() < 1e-5);
        assert!((advance_phase(TAU * 0.75, 1.6, 0.5) - TAU * 0.25).abs() < 1e-5);
    }

    #[test]
    fn phase_holds_on_idle_or_bad_input() {
        assert_eq!(advance_phase(1.0, 0.0, 0.016), 1.0);
        assert_eq!(advance_phase(1.0, -3.0, 0.016), 1.0);
        assert_eq!(advance_phase(1.0, f32::NAN, 0.016), 1.0);
        assert_eq!(advance_phase(1.0, 3.0, f32::INFINITY), 1.0);
    }

    #[test]
    fn offset_is_zero_when_off_or_idle() {
        assert_eq!(offset(1.0, 5.0, 0), Offset::default());
        assert_eq!(offset(1.0, 0.0, 100), Offset::default());
        assert_eq!(offset(f32::NAN, 5.0, 100), Offset::default());
        assert_eq!(offset(1.0, f32::NAN, 100), Offset::default());
    }

    #[test]
    fn offset_scales_with_speed_and_intensity_up_to_the_peak() {
        let phase = TAU / 8.0;
        let full = offset(phase, FULL_SPEED, 100);
        assert!((full.vertical - PEAK_VERTICAL).abs() < 1e-6);
        assert!(full.lateral > 0.0 && full.lateral < PEAK_LATERAL);
        assert!((offset(phase, FULL_SPEED, 50).vertical - PEAK_VERTICAL * 0.5).abs() < 1e-6);
        assert!((offset(phase, FULL_SPEED / 2.0, 100).vertical - PEAK_VERTICAL * 0.5).abs() < 1e-6);
        assert_eq!(offset(phase, 50.0, 255), full);
    }

    #[test]
    fn offset_follows_the_camera_axes() {
        let by = Offset {
            lateral: 0.5,
            vertical: 0.25,
        };
        let got = shifted([1.0, 2.0, 3.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], by);
        assert_eq!(got, [1.0, 2.5, 3.25]);
    }
}
