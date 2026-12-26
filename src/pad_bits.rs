//! Shared gamepad button bitmasks used across `XInput`, `GameInput`, `winmm`, and Sony HID readers.

pub(crate) const PAD_UP: u16 = 0x0001;
pub(crate) const PAD_DOWN: u16 = 0x0002;
pub(crate) const PAD_LEFT: u16 = 0x0004;
pub(crate) const PAD_RIGHT: u16 = 0x0008;
pub(crate) const PAD_LB: u16 = 0x0100;
pub(crate) const PAD_RB: u16 = 0x0200;
pub(crate) const PAD_A: u16 = 0x1000;
pub(crate) const PAD_B: u16 = 0x2000;
