//! FP option flag for FOV — same `on` / `set` as `larp_hle::firstperson`.

pub fn set(on: bool) {
    crate::firstperson::set(on);
}

pub fn on() -> bool {
    crate::firstperson::on()
}