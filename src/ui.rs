mod api;
mod badge;
mod devices;
mod draw;
mod geometry;
mod strip;
mod tray;

use crate::reading::Snapshot;
use api::*;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
    thread,
};

const WIDTH: i32 = 480;
fn height() -> i32 {
    VIEW.with_borrow(|v| v.selection.height())
}
const APP_ICON: usize = 101;
const STYLE: u32 = 0x00ca0000; // caption, minimize, system menu
const READY: u32 = 0x8001;
const INTERVALS: [u32; 4] = [15, 30, 60, 120];
#[derive(Default)]
struct View {
    selection: devices::Selection,
    rows: Snapshot,
    error: Option<String>,
    time: String,
    busy: bool,
    interval: usize,
    hover: u8,
    top: bool,
    details: bool,
    passive_bt: bool,
}
thread_local! {
 static VIEW:RefCell<View>=RefCell::new(View{interval:1,..View::default()});
 static INBOX:RefCell<Option<Receiver<Result<Snapshot,String>>>>=const{RefCell::new(None)};
}

fn hit(x: i32, y: i32) -> u8 {
    match (x, y) {
        (370..410, 24..64) => 1,
        (420..460, 24..64) => 2,
        (20..460, 84..) if y < height() - 150 => 6,
        _ => 0,
    }
}

fn refresh(hwnd: H) {
    if VIEW.with_borrow_mut(|v| std::mem::replace(&mut v.busy, true)) {
        return;
    }
    let (tx, rx) = mpsc::channel();
    INBOX.with_borrow_mut(|slot| *slot = Some(rx));
    let id = hwnd as usize;
    let (enhanced, selection) = VIEW.with_borrow(|v| (!v.passive_bt, v.selection));
    // Only the UI thread touches window state. Post a signal, never a data pointer.
    let worker = thread::Builder::new().name("HID".into()).spawn(move || {
        let result = std::panic::catch_unwind(|| {
            crate::scan(false, |kind| selection.includes(kind), enhanced)
        })
        .unwrap_or_else(|_| Err("Error del lector".into()));
        if tx.send(result).is_ok() {
            unsafe {
                PostMessageW(id as H, READY, 0, 0);
            }
        }
    });
    if worker.is_err() {
        complete(hwnd)
    }
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}
fn complete(hwnd: H) {
    let result = INBOX.with_borrow_mut(|slot| {
        let rx = slot.as_ref()?;
        let reply = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err("Lector no disponible".into()),
        };
        *slot = None;
        Some(reply)
    });
    let Some(reply) = result else { return };
    let mut time = [0; 8];
    unsafe { GetLocalTime(&mut time) }
    let missing = VIEW.with_borrow_mut(|v| {
        v.busy = false;
        v.time = format!("{:02}:{:02}:{:02}", time[4], time[5], time[6]);
        match reply {
            Ok(mut rows) => {
                rows.retain(|(kind, _)| v.selection.includes(*kind));
                v.rows = rows;
                v.error = None;
                v.rows.len() < v.selection.count() as usize
            }
            Err(e) => {
                v.rows.clear();
                v.error = Some(e);
                false
            }
        }
    });
    // A device may have been enabled while a scan was in flight.
    if missing {
        refresh(hwnd);
    }
    tray::sync(hwnd);
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}

fn timer(h: H) {
    let seconds = VIEW.with_borrow(|v| INTERVALS[v.interval]);
    unsafe {
        SetTimer(h, 1, seconds * 1000, null_mut());
    }
}
fn settings(h: H) {
    let (index, top) = VIEW.with_borrow(|v| (v.interval, v.top));
    // Popup menu dispatches nested window messages. No RefCell borrow across calls.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, 3, 0, wide("Actualizar cada").as_ptr());
        for (i, s) in INTERVALS.iter().enumerate() {
            AppendMenuW(
                menu,
                if index == i { 8 } else { 0 },
                i + 1,
                wide(&format!("{s} segundos")).as_ptr(),
            );
        }
        AppendMenuW(menu, 0x800, 0, null());
        AppendMenuW(
            menu,
            if top { 8 } else { 0 },
            10,
            wide("Siempre visible").as_ptr(),
        );
        AppendMenuW(menu, 0x800, 0, null());
        let details = VIEW.with_borrow(|v| v.details);
        AppendMenuW(
            menu,
            if details { 8 } else { 0 },
            11,
            wide("Detalles técnicos").as_ptr(),
        );
        let passive = VIEW.with_borrow(|v| v.passive_bt);
        AppendMenuW(menu, 0x800, 0, null());
        AppendMenuW(
            menu,
            if passive { 0 } else { 8 },
            12,
            wide("DualSense · modo completo automático").as_ptr(),
        );
        AppendMenuW(
            menu,
            3,
            0,
            wide("Al desmarcar, apaga y enciende el mando").as_ptr(),
        );
        AppendMenuW(menu, 3, 0, wide("Se reactiva al reiniciar la app").as_ptr());
        devices::append(menu);
        strip::append_screens(menu);
        let mut r = Rect::default();
        GetClientRect(h, &mut r);
        let mut p = Point {
            x: r.right * 460 / WIDTH,
            y: r.bottom * 70 / height(),
        };
        ClientToScreen(h, &mut p);
        let selected = TrackPopupMenu(menu, 0x102, p.x, p.y, 0, h, null());
        DestroyMenu(menu);
        match selected {
            40..=43 => devices::command(h, selected),
            31 | 32 => strip::select_screen(selected == 32),
            33 => strip::toggle_above(),
            34 => strip::toggle_transparency(),
            11 => VIEW.with_borrow_mut(|v| v.details = !v.details),
            12 => {
                VIEW.with_borrow_mut(|v| v.passive_bt = !passive);
                if passive {
                    refresh(h);
                }
            }
            1..=4 => {
                VIEW.with_borrow_mut(|v| v.interval = selected as usize - 1);
                timer(h);
            }
            10 => {
                let after = if top { -2isize } else { -1 };
                if SetWindowPos(h, after as H, 0, 0, 0, 0, 0x13) != 0 {
                    VIEW.with_borrow_mut(|v| v.top = !top)
                }
            }
            _ => {}
        }
        InvalidateRect(h, null(), 0);
    }
}
fn size(dpi: u32) -> (i32, i32) {
    let scale = |x| (x * dpi as i32 + 48) / 96;
    let mut r = Rect {
        right: scale(WIDTH),
        bottom: scale(height()),
        ..Rect::default()
    };
    unsafe {
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
    }
    (r.right - r.left, r.bottom - r.top)
}
fn button(h: H, l: isize) -> u8 {
    let mut r = Rect::default();
    unsafe {
        GetClientRect(h, &mut r);
    }
    if r.right <= 0 || r.bottom <= 0 {
        return 0;
    }
    hit(
        (l as i16 as i32) * WIDTH / r.right,
        ((l >> 16) as i16 as i32) * height() / r.bottom,
    )
}

// The class owns a shared icon. Only handles from LoadImageW (without
// LR_SHARED) get destroyed when replaced or when the window closes.
fn set_window_icons(h: H, dpi: Option<u32>) {
    thread_local! {static ICONS:std::cell::Cell<[H;2]>=const{std::cell::Cell::new([std::ptr::null_mut();2])};}
    let mut handles = ICONS.get();
    unsafe {
        for (which, handle) in handles.iter_mut().enumerate() {
            let icon = if let Some(dpi) = dpi {
                let side = (([16, 32][which] * dpi.clamp(96, 768) + 48) / 96) as i32;
                let image = LoadImageW(GetModuleHandleW(null()), APP_ICON, 1, side, side, 0);
                if image.is_null() {
                    continue;
                }
                image
            } else {
                null_mut()
            };
            SendMessageW(h, 0x80, which, icon as isize);
            if !handle.is_null() {
                DestroyIcon(*handle);
            }
            *handle = icon;
        }
    }
    ICONS.set(handles);
}

// SAFETY: Windows calls this procedure on the owning thread. Message-specific
// pointers are only used synchronously, for their documented message.
unsafe extern "system" fn window(h: H, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            tray::CALLBACK => tray::event(h, w, l),
            strip::LAYOUT => strip::layout(),
            0x113 if strip::on_timer(w) => {}
            0x0112 if w & 0xfff0 == 0xf020 => {
                // SC_MINIMIZE. Keep the taskbar button if the shell has no icon.
                if !tray::hide(h) {
                    return DefWindowProcW(h, msg, w, l);
                }
            }
            0x0005 if w == 1 => {
                tray::hide(h);
            }
            m if tray::recreated(m) => {
                strip::changed();
                tray::sync(h);
            }
            // Display, settings and power changes can invalidate either taskbar.
            0x007e | 0x001a | 0x0218 => {
                strip::changed();
                return DefWindowProcW(h, msg, w, l);
            }
            0x318 if w != 0 => {
                // WM_PRINTCLIENT
                let mut r = Rect::default();
                GetClientRect(h, &mut r);
                VIEW.with_borrow(|v| draw::render(w as H, r, v));
            }
            0x0f => {
                let mut ps = Paint::default();
                let dc = BeginPaint(h, &mut ps);
                let mut rect = Rect::default();
                GetClientRect(h, &mut rect);
                if !dc.is_null() && rect.right > 0 && rect.bottom > 0 {
                    VIEW.with_borrow(|v| draw::render(dc, rect, v));
                }
                EndPaint(h, &ps);
            }
            0x14 => return 1,
            0x113 if w == 1 => refresh(h),
            READY => complete(h),
            0x100 if w == 0x74 => refresh(h),
            0x100 if w == 0x79 => settings(h),
            0x200 | 0x2a3 => {
                let hover = if msg == 0x200 { button(h, l) } else { 0 };
                if hover != 0 {
                    SetCursor(LoadCursorW(null_mut(), 32649));
                    let mut t = Track {
                        size: size_of::<Track>() as u32,
                        flags: 2,
                        hwnd: h,
                        time: 0,
                    };
                    TrackMouseEvent(&mut t);
                }
                if VIEW.with_borrow_mut(|v| std::mem::replace(&mut v.hover, hover) != hover) {
                    InvalidateRect(h, null(), 0);
                }
            }
            0x202 => match button(h, l) {
                1 => refresh(h),
                2 => settings(h),
                6 => {
                    VIEW.with_borrow_mut(|v| v.details = !v.details);
                    InvalidateRect(h, null(), 0);
                }
                _ => {}
            },
            0x02e0 if l != 0 => {
                strip::changed();
                set_window_icons(h, Some((w & 0xffff) as u32));
                let suggested = *(l as *const Rect);
                let (width, height) = size((w & 0xffff) as u32);
                SetWindowPos(
                    h,
                    null_mut(),
                    suggested.left,
                    suggested.top,
                    width,
                    height,
                    0x14,
                );
            }
            2 => {
                set_window_icons(h, None);
                strip::stop();
                KillTimer(h, 1);
                tray::remove(h);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(h, msg, w, l),
        }
        0
    }
}

fn create_window() -> Result<H, String> {
    // SAFETY: class and UTF-16 strings remain valid through registration and
    // creation. Windows owns the top-level window until WM_DESTROY.
    unsafe {
        SetProcessDpiAwarenessContext(-4);
        let title = wide("Device Monitor");
        let class = wide("DeviceMonitorRust070");
        tray::register();
        let instance = GetModuleHandleW(null());
        let wc = Class {
            style: 3,
            proc: window,
            cls: 0,
            wnd: 0,
            instance,
            icon: LoadIconW(instance, APP_ICON),
            cursor: LoadCursorW(null_mut(), 32512),
            background: null_mut(),
            menu: null(),
            name: class.as_ptr(),
        };
        // Window classes are process-wide. Both desktop tests use the same
        // procedure, so the second creation can reuse an existing class.
        if RegisterClassW(&wc) == 0 && std::io::Error::last_os_error().raw_os_error() != Some(1410)
        {
            return Err("No se pudo registrar la ventana".into());
        }
        let (width, height) = size(GetDpiForSystem());
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            STYLE,
            i32::MIN,
            0,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if h.is_null() {
            let error = std::io::Error::last_os_error().to_string();
            MessageBoxW(null_mut(), wide(&error).as_ptr(), title.as_ptr(), 16);
            return Err(error);
        }
        let (width, height) = size(GetDpiForWindow(h));
        SetWindowPos(h, null_mut(), 0, 0, width, height, 0x16);
        DwmSetWindowAttribute(h, 20, &1, 4);
        DwmSetWindowAttribute(h, 35, &rgb(draw::BG), 4);
        set_window_icons(h, Some(GetDpiForWindow(h)));
        Ok(h)
    }
}

pub fn run() -> Result<(), String> {
    let selection = devices::Selection::load();
    VIEW.with_borrow_mut(|v| v.selection = selection);
    let h = create_window()?;
    // SAFETY: the HWND and queue belong to this thread.
    unsafe {
        refresh(h);
        strip::start(h);
        tray::sync(h);
        timer(h);
        ShowWindow(h, 1);
        let mut msg = Msg::default();
        loop {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err("Error en la cola de mensajes".into()),
                0 => return Ok(()),
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_icons() {
        // Verify that Windows can decode the resource at every target size.
        unsafe {
            let module = GetModuleHandleW(null());
            assert!(!LoadIconW(module, APP_ICON).is_null());
            for side in [16, 20, 24, 32, 40, 48, 64, 96, 128, 256] {
                let image = LoadImageW(module, APP_ICON, 1, side, side, 0);
                assert!(!image.is_null(), "Missing icon at {side} px");
                assert_ne!(DestroyIcon(image), 0);
            }
        }
    }
    #[test]
    fn bounds() {
        assert_eq!(hit(375, 44), 1);
        assert_eq!(hit(440, 44), 2);
        assert_eq!(hit(415, 44), 0);
        assert_eq!(hit(400, 90), 6);
        assert_eq!(hit(100, 420), 6);
        assert_eq!(hit(100, 450), 0);
    }
    #[test]
    fn abi() {
        assert_eq!(size_of::<Paint>(), 72);
        assert_eq!(size_of::<Class>(), 72);
        assert_eq!(size_of::<Msg>(), 48);
    }
}
