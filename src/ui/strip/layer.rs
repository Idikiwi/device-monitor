//! Compose the taskbar strip locally. No desktop pixels are sampled.
use crate::ui::{View, api::*, draw, geometry};
use std::ptr::{null, null_mut};

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateDIBSection(
        dc: H,
        info: *const [u32; 10],
        usage: u32,
        pixels: *mut *mut u8,
        section: H,
        offset: u32,
    ) -> H;
    fn GdiFlush() -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn UpdateLayeredWindow(
        window: H,
        dst: H,
        position: *const Point,
        size: *const [i32; 2],
        src: H,
        origin: *const Point,
        key: u32,
        blend: *const [u8; 4],
        flags: u32,
    ) -> i32;
}

// The DC owns a selected, top-down, 32-bit DIB for just one update.
pub(super) struct Frame {
    dc: H,
    bitmap: H,
    previous: H,
    bits: *mut u8,
    size: [i32; 2],
}

impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

impl Frame {
    fn new(width: i32, height: i32) -> Option<Self> {
        if !(1..=geometry::SLOT * crate::reading::DEVICES.len() as i32 * 8).contains(&width)
            || !(1..=geometry::HEIGHT * 8).contains(&height)
        {
            return None;
        }
        let info = [
            40,
            width as u32,
            (-height) as u32,
            0x00200001,
            0,
            0,
            0,
            0,
            0,
            0,
        ];
        // SAFETY: BITMAPINFOHEADER, BI_RGB, one plane, no palette.
        // Only a fully constructed frame transfers ownership to Drop.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, null_mut(), 0);
            let previous = if bitmap.is_null() || bits.is_null() {
                null_mut()
            } else {
                SelectObject(dc, bitmap)
            };
            if previous.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
                bits,
                size: [width, height],
            })
        }
    }

    fn pixels(&mut self) -> &mut [[u8; 4]] {
        // SAFETY: GDI has finished drawing, 32-bit rows have no padding,
        // and the mutable borrow prevents further drawing or deletion.
        let len = (self.size[0] * self.size[1]) as usize;
        unsafe { std::slice::from_raw_parts_mut(self.bits.cast(), len) }
    }

    pub(super) fn paint(r: Rect, view: &View, transparent: bool) -> Option<Self> {
        let mut frame = Self::new(r.right, r.bottom)?;
        let paint = |frame: &mut Self, bg| {
            draw::render_strip(frame.dc, r, view, bg) && unsafe { GdiFlush() != 0 }
        };
        if !transparent {
            if !paint(&mut frame, 0x161a22) {
                return None;
            }
            for p in frame.pixels() {
                p[3] = 255;
            }
            return Some(frame);
        }
        // GDI does not preserve alpha. Render against black and white to
        // recover coverage at antialiased edges, including the mouse cutout.
        if !paint(&mut frame, 0) {
            return None;
        }
        let mut ink = frame.pixels().to_vec();
        if !paint(&mut frame, 0xffffff) {
            return None;
        }
        let pixels = frame.pixels();
        for (p, white) in ink.iter_mut().zip(pixels.iter()) {
            let gap = (0..3).map(|c| white[c].saturating_sub(p[c])).min().unwrap();
            p[3] = 255 - gap;
        }
        let w = r.right as usize;
        for (i, dst) in pixels.iter_mut().enumerate() {
            let mut p = ink[i];
            let x = i % w;
            if x > 0 && x + 1 < w && i >= w && i + w < ink.len() {
                // A thin dark contour keeps light text legible on pale bars.
                let edge = [i - 1, i + 1, i - w, i + w]
                    .into_iter()
                    .map(|j| ink[j][3])
                    .max()
                    .unwrap();
                p[3] += ((255 - p[3]) as u16 * edge as u16 / 420) as u8;
                // Windows passes clicks through alpha 0. Keep the space
                // inside each indicator clickable with a 1/255 hit surface.
                if i / w >= (r.bottom as usize / 8) && i / w < (r.bottom as usize * 7 / 8) {
                    p[3] = p[3].max(1);
                }
            }
            *dst = p;
        }
        Some(frame)
    }

    pub(super) fn present(&self, panel: H) -> bool {
        // AC_SRC_OVER, constant alpha 255, AC_SRC_ALPHA, ULW_ALPHA.
        let blend = [0, 0, 255, 1];
        unsafe {
            UpdateLayeredWindow(
                panel,
                null_mut(),
                null(),
                &self.size,
                self.dc,
                &Point::default(),
                0,
                &blend,
                2,
            ) != 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_strip_preserves_ink_and_clicks() {
        for (width, height) in [(312, 36), (390, 45), (468, 54), (624, 72)] {
            let r = Rect {
                right: width,
                bottom: height,
                ..Rect::default()
            };
            let v = View::default();
            let mut frame = Frame::paint(r, &v, true).unwrap();
            let pixels = frame.pixels();
            assert_eq!(pixels[0], [0; 4]);
            assert_eq!(pixels[(height / 2 * width + 2) as usize], [0, 0, 0, 1]);
            assert!(pixels.iter().any(|p| p[3] == 255));
            assert!(pixels.iter().any(|p| (2..255).contains(&p[3])));
            assert!(pixels.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])));
            assert!(pixels.iter().filter(|p| p[3] <= 1).count() > pixels.len() / 2);
            let mut solid = Frame::paint(r, &v, false).unwrap();
            assert!(solid.pixels().iter().all(|p| p[3] == 255));
        }
    }

    #[test]
    fn reject_invalid_sizes() {
        assert!(Frame::new(0, 36).is_none());
        assert!(Frame::new(234, -1).is_none());
        assert!(Frame::new(i32::MAX, 36).is_none());
    }
}
