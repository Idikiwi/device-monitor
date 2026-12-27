//! One fallback icon with one level bar per visible device if no taskbar gap is available.
use super::View;
use crate::reading::{DEVICES, Reading};
pub const COLORS: [u32; DEVICES.len()] = [0x68e5bd, 0x86b6ff, 0xc3a3ff, 0xffbe88];
pub fn reading(view: &View, i: usize) -> Option<&Reading> {
    view.rows
        .iter()
        .find(|(k, _)| *k == DEVICES[i].0)
        .and_then(|(_, r)| r.as_ref().ok())
}
pub fn bitmap(v: &View) -> ([u8; 128], [u32; 1024]) {
    let mut mask = [0xff; 128];
    let mut pixels = [0; 1024];
    let count = v.selection.count() as usize;
    let stride = (28 / count).min(12);
    let start = (32 - stride * count) / 2 + 1;
    for (slot, i) in v.selection.indices().enumerate() {
        let left = start + slot * stride;
        let pct = reading(v, i).and_then(|d| d.percent);
        let height = usize::from(pct.unwrap_or(0).min(100)) * 24 / 100;
        for y in 4..28 {
            for x in left..left + stride - 2 {
                let j = y * 32 + x;
                mask[j / 8] &= !(0x80 >> (j % 8));
                pixels[j] = 0xff000000
                    | if y >= 28 - height {
                        COLORS[i]
                    } else {
                        0x414957
                    };
            }
        }
    }
    (mask, pixels)
}
