use super::{INTERVALS, View, WIDTH, api::*};
use super::{badge, geometry};
use crate::reading::DEVICES;
use crate::win::Kind;

fn unavailable_text(kind: Kind, error: Option<&str>, details: bool) -> &str {
    match error {
        None => "Consultando…",
        Some(message) if details => message,
        Some("Interfaz compatible ausente") => "No detectado",
        Some(crate::logitech::LOGITECH_ERROR) if kind == Kind::Headset => "Batería no disponible",
        Some(message) => message,
    }
}

pub const BG: u32 = 0x101218;
const TINT: [u32; DEVICES.len()] = [0x153630, 0x252e48, 0x332945, 0x412d26];
const CARD: u32 = 0x1a1e27;
const TEXT: u32 = 0xf3f6fc;
const DIM: u32 = 0xa5afc2;
type Box4 = [i32; 4];
struct Canvas(H, i32);
impl Canvas {
    fn rect(&self, [x, y, w, h]: Box4, r: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        unsafe {
            let brush = CreateSolidBrush(rgb(color));
            let prev = SelectObject(self.0, brush);
            RoundRect(
                self.0,
                x * self.1,
                y * self.1,
                (x + w) * self.1,
                (y + h) * self.1,
                2 * r * self.1,
                2 * r * self.1,
            );
            SelectObject(self.0, prev);
            DeleteObject(brush);
        }
    }
    fn line(&self, x: i32, y: i32, pts: &[(i32, i32)], color: u32) {
        let path: Vec<_> = pts
            .iter()
            .map(|(a, b)| Point {
                x: (x + a) * self.1,
                y: (y + b) * self.1,
            })
            .collect();
        unsafe {
            let pen = CreatePen(0, 2 * self.1, rgb(color));
            let old = SelectObject(self.0, pen);
            Polyline(self.0, path.as_ptr(), path.len() as i32);
            SelectObject(self.0, old);
            DeleteObject(pen);
        }
    }
    fn text(&self, bounds: Box4, value: &str, size: i32, bold: bool, color: u32, right: bool) {
        self.label(bounds, value, size, bold, color, if right { 2 } else { 0 })
    }
    fn center(&self, bounds: Box4, value: &str, size: i32, color: u32) {
        self.label(bounds, value, size, true, color, 1)
    }
    fn label(
        &self,
        [x, y, w, h]: Box4,
        value: &str,
        size: i32,
        bold: bool,
        color: u32,
        align: u32,
    ) {
        let s = wide(value);
        let mut r = Rect {
            left: x * self.1,
            top: y * self.1,
            right: (x + w) * self.1,
            bottom: (y + h) * self.1,
        };
        unsafe {
            let font = CreateFontW(
                -size * self.1,
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                wide("Segoe UI").as_ptr(),
            );
            let old = SelectObject(self.0, font);
            SetTextColor(self.0, rgb(color));
            DrawTextW(self.0, s.as_ptr(), -1, &mut r, 0x8824 | align);
            SelectObject(self.0, old);
            DeleteObject(font);
        }
    }
    fn icon(&self, index: usize, y: i32, c: u32) {
        let x = 45;
        let stroke = |p: &[(i32, i32)]| self.line(x, y, p, c);
        match DEVICES[index].0 {
            Kind::Receiver => {
                self.rect([x + 8, y + 2, 22, 34], 11, c);
                self.rect([x + 10, y + 4, 18, 30], 9, 0x153630);
                self.rect([x + 18, y + 8, 2, 7], 1, c);
            }
            Kind::Headset | Kind::HyperX => {
                stroke(&[
                    (5, 22),
                    (5, 16),
                    (6, 12),
                    (9, 8),
                    (13, 5),
                    (19, 4),
                    (25, 5),
                    (29, 8),
                    (32, 12),
                    (33, 16),
                    (33, 22),
                ]);
                for dx in [4, 25] {
                    self.rect([x + dx, y + 18, 9, 15], 4, c);
                    self.rect([x + dx + 2, y + 20, 5, 11], 2, TINT[index]);
                }
            }
            Kind::Pad => {
                stroke(&[
                    (12, 10),
                    (7, 10),
                    (4, 13),
                    (2, 20),
                    (1, 28),
                    (3, 31),
                    (6, 31),
                    (12, 25),
                    (26, 25),
                    (32, 31),
                    (35, 31),
                    (37, 28),
                    (36, 20),
                    (34, 13),
                    (31, 10),
                    (26, 10),
                    (23, 12),
                    (15, 12),
                    (12, 10),
                ]);
                stroke(&[(8, 18), (14, 18)]);
                stroke(&[(11, 15), (11, 21)]);
                for (a, b) in [(25, 19), (29, 16)] {
                    self.rect([x + a - 1, y + b - 1, 3, 3], 1, c)
                }
            }
        }
    }
    fn buttons(&self, v: &View) {
        for (i, x) in [(1, 370), (2, 420)] {
            let hover = i == v.hover;
            self.rect([x, 24, 40, 40], 11, if hover { 0x343c4b } else { 0x222733 });
            let c = if (v.busy && i == 1) || (v.top && i == 2) {
                0x68e5bd
            } else {
                TEXT
            };
            if i == 1 {
                self.line(
                    x,
                    24,
                    &[
                        (29, 17),
                        (26, 13),
                        (22, 11),
                        (18, 11),
                        (14, 13),
                        (11, 17),
                        (11, 22),
                        (13, 26),
                        (17, 29),
                        (22, 29),
                        (26, 27),
                        (29, 23),
                    ],
                    c,
                );
                self.line(x, 24, &[(29, 11), (29, 17), (23, 17)], c);
            } else {
                for (y, dx) in [(16, 16), (24, 24)] {
                    self.line(x, 24, &[(11, y), (29, y)], c);
                    self.rect([x + dx - 3, 24 + y - 3, 6, 6], 3, c)
                }
            }
        }
    }
    fn strip(&self, v: &View, x: i32, y: i32, background: u32) {
        self.rect([x, y, v.selection.width(), geometry::HEIGHT], 0, background);
        for (position, i) in v.selection.indices().enumerate() {
            let slot = x + position as i32 * geometry::SLOT;
            let data = badge::reading(v, i);
            let color = if data.is_none() && !matches!(DEVICES[i].0, Kind::Headset | Kind::HyperX) {
                DIM
            } else {
                badge::COLORS[i]
            };
            if position > 0 {
                self.rect([slot, y + 9, 1, 18], 0, 0x3e4450);
            }
            let ix = slot + 6;
            let iy = y + 8;
            let path = |points: &[(i32, i32)]| self.line(ix, iy, points, color);
            match DEVICES[i].0 {
                Kind::Receiver => {
                    self.rect([ix + 4, iy, 13, 20], 7, color);
                    self.rect([ix + 6, iy + 2, 9, 16], 5, background);
                    self.rect([ix + 9, iy + 4, 3, 5], 1, color);
                }
                Kind::Headset | Kind::HyperX => {
                    path(&[
                        (2, 13),
                        (2, 9),
                        (3, 6),
                        (6, 3),
                        (10, 2),
                        (14, 3),
                        (17, 6),
                        (18, 9),
                        (18, 13),
                    ]);
                    for dx in [1, 14] {
                        self.rect([ix + dx, iy + 10, 6, 9], 2, color);
                    }
                }
                Kind::Pad => {
                    path(&[
                        (5, 5),
                        (2, 7),
                        (0, 16),
                        (2, 18),
                        (6, 15),
                        (14, 15),
                        (18, 18),
                        (20, 16),
                        (18, 7),
                        (15, 5),
                        (5, 5),
                    ]);
                    path(&[(4, 10), (8, 10)]);
                    path(&[(6, 8), (6, 12)]);
                    self.rect([ix + 12, iy + 10, 2, 2], 0, color);
                    self.rect([ix + 15, iy + 8, 2, 2], 0, color);
                }
            }
            let charging = data.is_some_and(|r| r.state == "cargando");
            let pct = data.and_then(|r| r.percent);
            let value = data.map_or_else(|| "—".into(), |r| r.value());
            let low = pct.is_some_and(|n| n <= 20) && !charging;
            let text = if low {
                0xff878c
            } else if pct.is_none() {
                DIM
            } else {
                TEXT
            };
            self.center(
                [slot + 27, y + 2, 49, 29],
                &value,
                if value.chars().count() >= 5 { 13 } else { 15 },
                text,
            );
            if let Some(n) = pct {
                self.rect([slot + 31, y + 29, 40, 3], 1, 0x373f4c);
                self.rect(
                    [slot + 31, y + 29, (40 * i32::from(n) + 50) / 100, 3],
                    1,
                    if low { text } else { color },
                );
            }
            if charging {
                self.line(
                    ix + 16,
                    iy + 12,
                    &[(4, 0), (0, 5), (5, 5), (1, 10)],
                    0xffdf76,
                );
            }
        }
    }
    fn tray_preview(&self, v: &View) {
        let y = v.selection.height() - 150;
        self.text(
            [22, y + 11, 310, 32],
            "Barra de tareas",
            17,
            true,
            TEXT,
            false,
        );
        self.text([276, y + 12, 182, 32], "Vista previa", 14, false, DIM, true);
        self.rect([20, y + 48, 440, 48], 12, 0x161a22);
        self.strip(v, (WIDTH - v.selection.width()) / 2, y + 54, 0x161a22);
        self.text(
            [22, y + 106, 228, 32],
            "≈  Porcentaje estimado",
            14,
            false,
            DIM,
            false,
        );
        let footer = format!(
            "{}Cada {} s",
            if v.top { "Siempre visible  ·  " } else { "" },
            INTERVALS[v.interval]
        );
        self.text([244, y + 106, 214, 32], &footer, 14, false, DIM, true);
    }
    fn dashboard(&self, v: &View) {
        self.rect([0, 0, WIDTH, v.selection.height()], 0, BG);
        self.text([21, 10, 330, 40], "Baterías", 28, true, TEXT, false);
        let total = v.selection.count();
        let count = v
            .selection
            .indices()
            .filter(|&i| badge::reading(v, i).is_some_and(|r| r.percent.is_some()))
            .count();
        let summary = if v.busy {
            "Consultando dispositivos…".into()
        } else {
            format!("{count} de {total} con lectura  ·  {}", v.time)
        };
        self.rect([23, 59, 7, 7], 4, if count > 0 { 0x64deb4 } else { DIM });
        self.text([38, 49, 314, 26], &summary, 14, false, DIM, false);
        self.buttons(v);
        self.rect([20, 84, 440, 90 * total], 18, 0x2a303b);
        self.rect([21, 85, 438, 90 * total - 2], 17, CARD);
        for (position, i) in v.selection.indices().enumerate() {
            let (kind, title) = &DEVICES[i];
            let y = 84 + position as i32 * 90;
            if position != 0 {
                self.rect([36, y, 408, 1], 0, 0x303641)
            }
            let row = v.rows.iter().find(|(k, _)| k == kind).map(|(_, r)| r);
            let data = row.and_then(|r| r.as_ref().ok());
            let accent = badge::COLORS[i];
            let color = match data {
                None => DIM,
                Some(d) if d.percent.is_some_and(|n| n <= 20) && d.state != "cargando" => 0xff878c,
                _ => accent,
            };
            let tint = TINT[i];
            self.rect([36, y + 17, 56, 56], 16, tint);
            self.icon(i, y + 26, accent);
            let name = data.map_or(*title, |d| &d.name);
            let (subtitle, value) = if let Some(d) = data {
                let status = if v.details {
                    d.detail.clone()
                } else {
                    format!("{}  ·  {}", d.link, d.state)
                };
                (status, d.value())
            } else {
                let err = row.and_then(|r| r.as_ref().err()).or(v.error.as_ref());
                (
                    unavailable_text(*kind, err.map(String::as_str), v.details).into(),
                    "—".into(),
                )
            };
            self.text([108, y + 10, 224, 26], name, 17, true, TEXT, false);
            self.text(
                [108, y + 36, if v.details { 334 } else { 225 }, 22],
                &subtitle,
                if v.details { 13 } else { 14 },
                false,
                if !v.details && data.is_some_and(|d| d.state == "cargando") {
                    accent
                } else {
                    DIM
                },
                false,
            );
            self.text(
                [
                    330,
                    y + if v.details { 5 } else { 11 },
                    112,
                    if v.details { 32 } else { 44 },
                ],
                &value,
                if v.details {
                    24
                } else if value.len() > 6 {
                    27
                } else {
                    31
                },
                true,
                color,
                true,
            );
            self.rect([108, y + 65, 334, 6], 3, 0x323a49);
            if let Some(p) = data.and_then(|d| d.percent) {
                self.rect([108, y + 65, bar(p), 6], 3, color);
            }
        }
        self.tray_preview(v)
    }
}
fn bar(p: u8) -> i32 {
    (334 * i32::from(p.min(100)) + 50) / 100
}

pub fn render(dst: H, r: Rect, v: &View) {
    surface(dst, r, WIDTH, v.selection.height(), |canvas| {
        canvas.dashboard(v)
    });
}
pub fn render_strip(dst: H, r: Rect, v: &View, background: u32) -> bool {
    surface(dst, r, v.selection.width(), geometry::HEIGHT, |canvas| {
        canvas.strip(v, 0, 0, background)
    })
}
// Keep extra detail for the tiny strip and high-DPI dashboards.
fn surface_scale(width: i32, height: i32, w: i32, h: i32) -> i32 {
    if width == WIDTH && w <= WIDTH * 3 / 2 && h <= height * 3 / 2 {
        2
    } else {
        3
    }
}

fn surface(dst: H, r: Rect, width: i32, height: i32, paint: impl FnOnce(Canvas)) -> bool {
    if r.right <= 0 || r.bottom <= 0 {
        return false;
    }
    let scale = surface_scale(width, height, r.right, r.bottom);
    let (src_w, src_h) = (width * scale, height * scale);
    // Each frame uses a private supersampled GDI surface. The original bitmap
    // is restored before destroying the temporary bitmap and compatible DC.
    unsafe {
        let dc = CreateCompatibleDC(dst);
        if dc.is_null() {
            return false;
        }
        let bitmap = CreateCompatibleBitmap(dst, src_w, src_h);
        if bitmap.is_null() {
            DeleteDC(dc);
            return false;
        }
        let prev = SelectObject(dc, bitmap);
        if prev.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return false;
        }
        let pen = SelectObject(dc, GetStockObject(8));
        SetBkMode(dc, 1);
        paint(Canvas(dc, scale));
        let old = SetStretchBltMode(dst, 4);
        let copied = StretchBlt(
            dst, 0, 0, r.right, r.bottom, dc, 0, 0, src_w, src_h, 0x00cc0020,
        );
        SetStretchBltMode(dst, old);
        SelectObject(dc, pen);
        SelectObject(dc, prev);
        DeleteObject(bitmap);
        DeleteDC(dc);
        copied != 0
    }
}
#[cfg(test)]
mod tests {
    const HEIGHT: i32 = 594;
    use super::*;
    #[test]
    fn headset_status_keeps_the_diagnostic() {
        let error = Some("HID++ error 0x05");
        assert_eq!(
            unavailable_text(Kind::Headset, error, false),
            "Batería no disponible"
        );
        assert_eq!(
            unavailable_text(Kind::Headset, error, true),
            "HID++ error 0x05"
        );
        assert_eq!(
            unavailable_text(Kind::Receiver, error, false),
            "HID++ error 0x05"
        );
        assert_eq!(
            unavailable_text(Kind::Headset, Some("HID++ error 0x04"), false),
            "HID++ error 0x04"
        );
        assert_eq!(
            unavailable_text(Kind::Headset, Some("Interfaz compatible ausente"), false),
            "No detectado"
        );
    }
    #[test]
    #[ignore = "Consultas HID reales y render de diagnóstico"]
    fn preview() {
        use std::ptr::null_mut;
        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn CreateDIBSection(
                dc: H,
                info: *const [u32; 10],
                usage: u32,
                bits: *mut *mut u8,
                section: H,
                offset: u32,
            ) -> H;
            fn GdiFlush() -> i32;
        }
        let mut time = [0; 8];
        let rows = crate::scan(false, |_| true, false).unwrap();
        unsafe { GetLocalTime(&mut time) }
        let mut v = View {
            rows,
            time: format!("{:02}:{:02}:{:02}", time[4], time[5], time[6]),
            interval: 1,
            ..View::default()
        };
        let bytes = (WIDTH * HEIGHT * 4) as u32;
        let info = [
            40,
            WIDTH as u32,
            HEIGHT as u32,
            0x00200001,
            0,
            bytes,
            0,
            0,
            0,
            0,
        ];
        let mut bmp = b"BM".to_vec();
        for n in [54 + bytes, 0, 54].into_iter().chain(info) {
            bmp.extend(n.to_le_bytes())
        }
        // A private 32-bit DIB remains selected until all GDI calls finish.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let mut pixels = null_mut();
            let dib = CreateDIBSection(dc, &info, 0, &mut pixels, null_mut(), 0);
            assert!(!dib.is_null() && !pixels.is_null());
            let prev = SelectObject(dc, dib);
            for details in [true, false] {
                v.details = details;
                render(
                    dc,
                    Rect {
                        right: WIDTH,
                        bottom: HEIGHT,
                        ..Rect::default()
                    },
                    &v,
                );
                GdiFlush();
                bmp.truncate(54);
                bmp.extend_from_slice(std::slice::from_raw_parts(pixels, bytes as usize));
                // The mouse may be asleep. Check solid regions present with or
                // without a battery reading, in both dashboard modes.
                for (x, y, expected) in [
                    (12, 12, BG),
                    (102, 100, CARD),
                    (44, 129, 0x153630),
                    (44, 219, 0x252e48),
                    (44, 309, 0x332945),
                    (44, 399, TINT[3]),
                    (44, 510, 0x161a22),
                ] {
                    // A positive DIB height stores rows from bottom to top.
                    let i = 54 + (((HEIGHT - 1 - y) * WIDTH + x) * 4) as usize;
                    assert_eq!(
                        &bmp[i..i + 3],
                        &expected.to_le_bytes()[..3],
                        "pixel {x},{y}"
                    );
                }
                let path = if details {
                    "target/detalles.bmp"
                } else {
                    "target/vista.bmp"
                };
                std::fs::write(path, &bmp).unwrap();
            }
            SelectObject(dc, prev);
            DeleteObject(dib);
            DeleteDC(dc);
        }
    }
    #[test]
    fn dashboard_scale() {
        assert_eq!(surface_scale(WIDTH, HEIGHT, WIDTH, HEIGHT), 2);
        assert_eq!(surface_scale(WIDTH, HEIGHT, 720, 756), 2);
        assert_eq!(surface_scale(WIDTH, HEIGHT, 960, 1008), 3);
        assert_eq!(
            surface_scale(geometry::SLOT * 3, geometry::HEIGHT, 234, 36),
            3
        );
    }
    #[test]
    fn lengths() {
        assert_eq!(bar(0), 0);
        assert_eq!(bar(50), 167);
        assert_eq!(bar(100), 334);
        assert!(bar(1) > 0);
        assert_eq!(bar(255), 334);
    }
}
