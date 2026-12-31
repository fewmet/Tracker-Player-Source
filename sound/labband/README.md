The other half of `check.sh`: LabBand's own effects, set up as its mastering sets them, so that `master.c` can be compared with them.

Next to a copy of https://github.com/Blueturboguy07/labband (commit 860f60c), make a cargo project `oracle` with the dependency
`dsp = { path = "../labband/native/vendor/dsp" }`. Its `src` holds `main.rs` and `howl.rs` from here, `bits.rs` and `fx.rs` from LabBand's `native/core/src`,
and `lab.rs` with the lines of LabBand's `lab.rs` from `loudness` to `measure`, after
`use crate::bits::*; pub struct Clip { pub audio: Vec<f32>, pub stereo: bool } impl Clip { pub fn frames(&self) -> usize { self.audio.len() / 2 } }`.
`cargo run --release -- <folder>` reads `in.f32` there and writes `r<style>_<intensity>.f32`.

This folder is under the AGPL-3.0-or-later, like LabBand.
