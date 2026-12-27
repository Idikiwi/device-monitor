//! One fallback notification icon and the shared context menu for the strip.
use super::{VIEW, View, api::*, refresh};
use super::{badge, strip};
use crate::reading::DEVICES;
use std::{ptr::null, sync::OnceLock};

pub const CALLBACK: u32 = 0x8002;
const ID: u32 = 1;

const ADD: u32 = 0;
const MODIFY: u32 = 1;
const DELETE: u32 = 2;
const SET_VERSION: u32 = 4;
const MESSAGE: u32 = 1;
const ICON: u32 = 2;
const TIP: u32 = 4;
const SHOW_TIP: u32 = 0x80;

#[repr(C)]
struct Notify {
    size: u32,
    hwnd: H,
    id: u32,
    flags: u32,
    message: u32,
    icon: H,
    tip: [u16; 128],
    state: u32,
    mask: u32,
    info: [u16; 256],
    version: u32,
    title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon: H,
}
impl Notify {
    fn new(hwnd: H) -> Self {
        // SAFETY: NOTIFYICONDATAW consists only of integers and nullable handles.
        let mut n: Self = unsafe { std::mem::zeroed() };
        n.size = size_of::<Self>() as u32;
        n.hwnd = hwnd;
        n.id = ID;
        n
    }
    fn set_tip(&mut self, s: &str) {
        self.tip.fill(0);
        let mut end = 0;
        for c in s.chars() {
            let next = end + c.len_utf16();
            if next >= self.tip.len() {
                break;
            }
            c.encode_utf16(&mut self.tip[end..next]);
            end = next;
        }
    }
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(op: u32, data: *const Notify) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterWindowMessageW(s: *const u16) -> u32;
    fn CreateIcon(
        instance: H,
        width: i32,
        height: i32,
        planes: u8,
        depth: u8,
        and_mask: *const u8,
        xor: *const u8,
    ) -> H;
    fn DestroyIcon(h: H) -> i32;
    fn IsWindowVisible(h: H) -> i32;
    fn SetForegroundWindow(h: H) -> i32;
    fn GetCursorPos(p: *mut Point) -> i32;
}
static TASKBAR: OnceLock<u32> = OnceLock::new();

pub fn register() {
    TASKBAR.get_or_init(|| unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) });
}
pub fn recreated(msg: u32) -> bool {
    msg != 0 && TASKBAR.get() == Some(&msg)
}

fn lines(view: &View) -> Vec<String> {
    view.selection
        .indices()
        .map(|i| {
            let label = DEVICES[i].1;
            let reading = badge::reading(view, i);
            let value = match reading {
                Some(r) if r.state == "cargando" && r.percent.is_some() => {
                    format!("{} ⚡", r.value())
                }
                Some(r) if r.percent.is_some() => r.value(),
                Some(r) => r.state.into(),
                None if view.busy && view.rows.is_empty() => "Consultando…".into(),
                None => "Sin datos".into(),
            };
            format!("{label}   {value}")
        })
        .collect()
}
fn tooltip(v: &View) -> String {
    let mut result = lines(v).join("\n");
    if !v.time.is_empty() && result.encode_utf16().count() + v.time.len() + 1 < 128 {
        result.push('\n');
        result.push_str(&v.time);
    }
    result
}

fn publish(h: H) -> bool {
    if strip::visible() && strip::redraw() {
        return true;
    }
    let mut data = Notify::new(h);
    let (tip, (mask, pixels)) = VIEW.with_borrow(|v| (tooltip(v), badge::bitmap(v)));
    data.flags = TIP | SHOW_TIP | MESSAGE | ICON;
    data.message = CALLBACK;
    data.set_tip(&tip);
    unsafe {
        data.icon = CreateIcon(
            GetModuleHandleW(null()),
            32,
            32,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr().cast(),
        );
        if data.icon.is_null() {
            return false;
        }
        let modified = Shell_NotifyIconW(MODIFY, &data) != 0;
        let visible = modified || Shell_NotifyIconW(ADD, &data) != 0;
        DestroyIcon(data.icon);
        if visible && !modified {
            let mut version = Notify::new(h);
            version.version = 4;
            Shell_NotifyIconW(SET_VERSION, &version);
        }
        visible
    }
}
pub fn sync(h: H) {
    // Avoid trapping the user in a hidden process if Explorer is unavailable.
    if !publish(h) && unsafe { IsWindowVisible(h) } == 0 {
        unsafe {
            ShowWindow(h, 4);
        }
    }
}
pub fn remove(h: H) {
    unsafe {
        Shell_NotifyIconW(DELETE, &Notify::new(h));
    }
}
pub fn hide(h: H) -> bool {
    if !publish(h) {
        return false;
    }
    unsafe {
        ShowWindow(h, 0);
    }
    true
}
pub(super) fn show(h: H) {
    unsafe {
        ShowWindow(h, 9);
        SetForegroundWindow(h);
    }
}
fn make_menu(visible: bool) -> H {
    let (rows, busy) = VIEW.with_borrow(|v| (lines(v), v.busy));
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return menu;
        }
        for row in rows {
            AppendMenuW(menu, 3, 0, wide(&row).as_ptr());
        }
        AppendMenuW(menu, 0x800, 0, null());
        let action = if visible {
            "Ocultar ventana"
        } else {
            "Mostrar ventana"
        };
        AppendMenuW(menu, 0, 1, wide(action).as_ptr());
        AppendMenuW(
            menu,
            if busy { 3 } else { 0 },
            2,
            wide("Actualizar ahora").as_ptr(),
        );
        super::devices::append(menu);
        strip::append_screens(menu);

        AppendMenuW(menu, 0x800, 0, null());
        AppendMenuW(menu, 0, 3, wide("Salir de Device Monitor").as_ptr());
        menu
    }
}
pub(super) fn context(h: H, mut point: Point) {
    // TrackPopupMenu dispatches nested messages. Do not hold a VIEW borrow.
    unsafe {
        let visible = IsWindowVisible(h) != 0;
        let menu = make_menu(visible);
        if menu.is_null() {
            return;
        }
        if point.x == -1 && point.y == -1 {
            GetCursorPos(&mut point);
        }
        SetForegroundWindow(h);
        let selected = TrackPopupMenu(menu, 0x102, point.x, point.y, 0, h, null());
        DestroyMenu(menu);
        PostMessageW(h, 0, 0, 0);
        match selected {
            40..=43 => super::devices::command(h, selected),
            31 | 32 => strip::select_screen(selected == 32),
            33 => strip::toggle_above(),
            34 => strip::toggle_transparency(),
            1 if visible => {
                hide(h);
            }
            1 => show(h),
            2 => refresh(h),

            3 => {
                PostMessageW(h, 0x10, 0, 0);
            }
            _ => {}
        }
    }
}
pub fn event(h: H, w: usize, l: isize) {
    let id = (l as u32) >> 16;
    let code = l as u16;
    if id == ID {
        match code {
            0x202 | 0x400 | 0x401 => show(h), // mouse release / NIN_SELECT / NIN_KEYSELECT
            0x7b => context(
                h,
                Point {
                    x: w as i16 as i32,
                    y: (w >> 16) as i16 as i32,
                },
            ),
            _ => {}
        }
    } else if id == 0 && w == ID as usize {
        match code {
            0x202 => show(h),
            0x205 => context(h, Point { x: -1, y: -1 }),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;
    #[test]
    #[ignore = "Requiere el escritorio de Windows y la bandeja de Explorer"]
    fn tray_lifecycle() {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SendMessageW(h: H, msg: u32, w: usize, l: isize) -> isize;
            fn GetSubMenu(menu: H, pos: i32) -> H;
            fn GetMenuItemCount(menu: H) -> i32;
            fn GetMenuItemID(menu: H, pos: i32) -> u32;
            fn DestroyWindow(h: H) -> i32;
        }
        let h = super::super::create_window().unwrap();
        struct Cleanup(H);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                unsafe {
                    DestroyWindow(self.0);
                }
            }
        }
        let _cleanup = Cleanup(h);
        // Exercise the real notification area without touching other windows,
        // moving the pointer, sending keyboard input or restarting Explorer.
        unsafe {
            ShowWindow(h, 4);
            for dpi in [96, 144, 192, GetDpiForWindow(h)] {
                super::super::set_window_icons(h, Some(dpi));
                for kind in [0, 1] {
                    assert_ne!(SendMessageW(h, 0x7f, kind, 0), 0);
                }
            }
            assert!(publish(h));
            let mut probe = Notify::new(h);
            probe.flags = TIP | SHOW_TIP;
            probe.set_tip("Device Monitor · prueba");
            assert_ne!(Shell_NotifyIconW(MODIFY, &probe), 0);
            SendMessageW(h, 0x112, 0xf020, 0);
            assert_eq!(IsWindowVisible(h), 0);
            let menu = make_menu(false);
            assert!(!menu.is_null());
            let count = GetMenuItemCount(menu);
            let sub = GetSubMenu(menu, 7);
            assert_eq!(GetMenuItemCount(sub), 4);
            assert_eq!(
                [0, 1, 2, 3].map(|i| GetMenuItemID(sub, i)),
                [40, 41, 42, 43]
            );
            let ids = [5, 6, 9, 10, 11, 12, 14].map(|pos| GetMenuItemID(menu, pos));
            DestroyMenu(menu);
            assert_eq!(count, 15);
            assert_eq!(ids, [1, 2, 31, 32, 33, 34, 3]);
            SendMessageW(h, CALLBACK, 0, 0x10400);
            assert_ne!(IsWindowVisible(h), 0);
            remove(h);
            assert_eq!(Shell_NotifyIconW(MODIFY, &probe), 0);
            let message = *TASKBAR.get().unwrap();
            assert_ne!(message, 0);
            SendMessageW(h, message, 0, 0);
            assert_ne!(Shell_NotifyIconW(MODIFY, &probe), 0);
        }
    }
    #[test]
    fn layout() {
        assert_eq!(size_of::<Notify>(), 976);
        assert_eq!(std::mem::offset_of!(Notify, tip), 40);
        assert_eq!(std::mem::offset_of!(Notify, version), 816);
    }
    #[test]
    fn bounded_utf16() {
        let mut n = Notify::new(null_mut());
        n.set_tip(&format!("{}🔋", "a".repeat(126)));
        assert_eq!(n.tip[126..], [0, 0]);
        n.set_tip("≈58%");
        assert_eq!(n.tip[4], 0);
    }
    #[test]
    fn readings() {
        use crate::{reading::Reading, win::Kind};
        let mut v = View::default();
        v.rows.push((
            Kind::Pad,
            Ok(Reading {
                name: "DualSense".into(),
                link: "USB",
                state: "cargando",
                percent: Some(45),
                estimated: true,
                detail: String::new(),
            }),
        ));
        let text = tooltip(&v);
        assert!(text.contains("≈45% ⚡"));
        assert_eq!(text.matches("Sin datos").count(), 3);
        v.selection = v.selection.toggle(2).unwrap();
        assert!(!tooltip(&v).contains("DualSense"));
        assert!(tooltip(&v).contains("HyperX"));
        assert!(text.encode_utf16().count() < 128);
        v.rows.clear();
        assert!(!tooltip(&v).contains('%'));
    }
}
