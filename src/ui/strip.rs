//! A single non-activating popup in an unoccupied section of the taskbar.
mod events;
mod layer;
use super::{
    VIEW,
    api::*,
    geometry::{self, GetWindowRect, Placement},
    tray,
};
pub use events::{changed, on_timer};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
};
pub const LAYOUT: u32 = 0x8003;

#[derive(Clone, Copy, Debug, Default)]
struct Screens {
    width: i32,
    primary: Option<Placement>,
    secondary: Option<Placement>,
}
impl Screens {
    fn usable(
        self,
        secondary: bool,
        mut valid: impl FnMut(Placement) -> bool,
    ) -> Option<Placement> {
        let order = if secondary {
            [self.secondary, self.primary]
        } else {
            [self.primary, self.secondary]
        };
        order.into_iter().flatten().find(|p| valid(*p))
    }
}
thread_local! {
    static PANEL:Cell<H>=const{Cell::new(null_mut())};
    static OWNER:Cell<H>=const{Cell::new(null_mut())};
    static POS:Cell<Screens>=Cell::new(Screens::default());
    static ABOVE:Cell<bool>=const{Cell::new(false)};
    static TRANSPARENT:Cell<bool>=const{Cell::new(true)};
    static SECONDARY:Cell<bool>=const{Cell::new(true)};
    static UPDATES:RefCell<Option<Receiver<Screens>>>=const{RefCell::new(None)};
    static REQUESTS:RefCell<Option<SyncSender<i32>>>=const{RefCell::new(None)};
}
pub fn append_screens(menu: H) {
    let other = SECONDARY.get();
    unsafe {
        AppendMenuW(menu, 0x800, 0, null());
        AppendMenuW(
            menu,
            if other { 0 } else { 8 },
            31,
            wide("Franja en pantalla principal").as_ptr(),
        );
        AppendMenuW(
            menu,
            if other { 8 } else { 0 },
            32,
            wide("Franja en segunda pantalla").as_ptr(),
        );
        AppendMenuW(
            menu,
            if ABOVE.get() { 8 } else { 0 },
            33,
            wide("Colocar encima de la barra").as_ptr(),
        );
        AppendMenuW(
            menu,
            if TRANSPARENT.get() { 8 } else { 0 },
            34,
            wide("Fondo transparente").as_ptr(),
        );
    }
}
pub fn toggle_transparency() {
    TRANSPARENT.set(!TRANSPARENT.get());
    tray::sync(OWNER.get());
}
pub fn toggle_above() {
    ABOVE.set(!ABOVE.get());
    if !ABOVE.get() {
        changed();
    }
    layout();
}
pub fn select_screen(secondary: bool) {
    SECONDARY.set(secondary);
    changed();
    layout();
}
#[repr(C)]
#[derive(Default)]
struct Monitor {
    size: u32,
    screen: Rect,
    work: Rect,
    flags: u32,
}
#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> H;
    fn MonitorFromWindow(h: H, flags: u32) -> H;
    fn GetMonitorInfoW(m: H, info: *mut Monitor) -> i32;
    fn IsWindowVisible(h: H) -> i32;
    fn IsIconic(h: H) -> i32;
    fn DestroyWindow(h: H) -> i32;
    fn GetClassNameW(h: H, s: *mut u16, n: i32) -> i32;
}
fn fullscreen(bar: H, screen: Rect) -> bool {
    unsafe {
        let f = GetForegroundWindow();
        if f.is_null() || f == bar {
            return false;
        }
        let mut r = Rect::default();
        if GetWindowRect(f, &mut r) == 0
            || r.left > screen.left
            || r.top > screen.top
            || r.right < screen.right
            || r.bottom < screen.bottom
        {
            return false;
        }
        let mut name = [0; 64];
        let n = GetClassNameW(f, name.as_mut_ptr(), 64);
        !matches!(
            String::from_utf16_lossy(&name[..n as usize]).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    }
}

fn target(pos: Placement) -> Option<Rect> {
    unsafe {
        let bar = pos.bar as H;
        let mut current = Rect::default();
        let mut monitor = Monitor {
            size: size_of::<Monitor>() as u32,
            ..Monitor::default()
        };
        if IsWindowVisible(bar) == 0
            || GetWindowRect(bar, &mut current) == 0
            || current != pos.bounds
            || GetMonitorInfoW(MonitorFromWindow(bar, 0), &mut monitor) == 0
        {
            return None;
        }
        let s = monitor.screen;
        let r = pos.area;
        if current.top < s.top
            || current.bottom > s.bottom
            || r.left < s.left
            || r.right > s.right
            || r.top < s.top
            || r.bottom > s.bottom
            || fullscreen(bar, s)
        {
            return None;
        }
        Some(r)
    }
}
pub fn visible() -> bool {
    let panel = PANEL.get();
    !panel.is_null() && unsafe { IsWindowVisible(panel) != 0 && IsIconic(panel) == 0 }
}
pub fn redraw() -> bool {
    let panel = PANEL.get();
    if panel.is_null() {
        return false;
    }
    let mut r = Rect::default();
    let frame = if unsafe { GetClientRect(panel, &mut r) } != 0 {
        VIEW.with_borrow(|v| layer::Frame::paint(r, v, TRANSPARENT.get()))
    } else {
        None
    };
    // Release the view borrow before a call that can dispatch window messages.
    if frame.is_some_and(|f| f.present(panel)) {
        return true;
    }
    unsafe {
        ShowWindow(panel, 0);
    }
    false
}
pub fn layout() {
    let panel = PANEL.get();
    if panel.is_null() {
        return;
    }
    let width = VIEW.with_borrow(|v| v.selection.width());
    let mut fresh = false;
    UPDATES.with_borrow(|updates| {
        if let Some(rx) = updates {
            while let Ok(pos) = rx.try_recv() {
                if pos.width == width {
                    fresh = true;
                    POS.set(pos)
                } else {
                    // A newer selection may have arrived while the scan was queued.
                    changed();
                }
            }
        }
    });
    let shown = visible();
    let preferred = SECONDARY.get();
    let inline = if ABOVE.get() || POS.get().width != width {
        None
    } else {
        POS.get().usable(preferred, |p| target(p).is_some())
    };
    // If UI Automation cannot find a gap, keep the group above the taskbar.
    let placement = inline.or_else(|| {
        [preferred, !preferred]
            .into_iter()
            .filter_map(|secondary| geometry::above(secondary, width))
            .find(|p| target(*p).is_some())
    });
    unsafe {
        if let Some(pos) = placement {
            let r = pos.area;
            if IsIconic(panel) != 0 {
                ShowWindow(panel, 4);
            }
            let mut old = Rect::default();
            GetWindowRect(panel, &mut old);
            // Explorer can move ahead of the strip without moving the bar.
            // Reassert topmost on each geometry update without taking focus.
            if !shown || old != r || fresh || GetForegroundWindow() == pos.bar as H {
                // HWND_TOPMOST with SWP_NOACTIVATE | SWP_SHOWWINDOW
                SetWindowPos(
                    panel,
                    -1isize as H,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    0x250,
                );
                if !shown || old != r {
                    redraw();
                }
            }
        } else if shown {
            ShowWindow(panel, 0);
        }
    }
    if shown != visible() {
        if visible() {
            tray::remove(OWNER.get());
        } else {
            tray::sync(OWNER.get())
        }
    }
}

pub fn start(owner: H) {
    OWNER.set(owner);
    unsafe {
        let name = wide("DeviceMonitorStrip070");
        let instance = GetModuleHandleW(null());
        let class = Class {
            style: 3,
            proc: procedure,
            cls: 0,
            wnd: 0,
            instance,
            icon: null_mut(),
            cursor: LoadCursorW(null_mut(), 32649),
            background: null_mut(),
            menu: null(),
            name: name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        // WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED, WS_POPUP. Independent of
        // Explorer and the main window so minimizing it keeps the strip visible.
        let panel = CreateWindowExW(
            0x08080080,
            name.as_ptr(),
            wide("Device Monitor · Baterías").as_ptr(),
            0x80000000,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if panel.is_null() {
            return;
        }
        PANEL.set(panel);
    }
    let (tx, rx) = mpsc::sync_channel(1);
    let (request, work) = mpsc::sync_channel(1);
    UPDATES.with_borrow_mut(|u| *u = Some(rx));
    REQUESTS.with_borrow_mut(|s| *s = Some(request));
    let hwnd = owner as usize;
    let _ = thread::Builder::new()
        .name("Barra de tareas".into())
        .spawn(move || {
            let Some(com) = geometry::Apartment::init() else {
                return;
            };
            while let Ok(width) = work.recv() {
                let placement = Screens {
                    width,
                    primary: geometry::locate(&com, false, width),
                    secondary: geometry::locate(&com, true, width),
                };
                if tx.send(placement).is_err() {
                    break;
                }
                unsafe {
                    PostMessageW(hwnd as H, LAYOUT, 0, 0);
                }
            }
        });
    events::start(owner);
}
pub fn stop() {
    events::stop();
    REQUESTS.with_borrow_mut(|s| *s = None);
    UPDATES.with_borrow_mut(|u| *u = None);
    let panel = PANEL.replace(null_mut());
    if !panel.is_null() {
        unsafe {
            DestroyWindow(panel);
        }
    }
    POS.set(Screens::default());
    OWNER.set(null_mut());
    ABOVE.set(false);
    TRANSPARENT.set(true);
    SECONDARY.set(true);
}
unsafe extern "system" fn procedure(h: H, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            // Windows retains the last per-pixel image sent by UpdateLayeredWindow.
            0x14 => return 1,
            0x21 => return 3, // MA_NOACTIVATE
            0x202 => tray::show(OWNER.get()),
            0x205 => tray::context(OWNER.get(), Point { x: -1, y: -1 }),
            0x10 => {
                PostMessageW(OWNER.get(), 0x10, 0, 0);
            }
            _ => return DefWindowProcW(h, msg, w, l),
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn single_screen_fallback() {
        let p = Placement {
            bar: 1,
            bounds: Rect::default(),
            area: Rect::default(),
        };
        let mut screens = Screens {
            width: 234,
            primary: Some(p),
            secondary: None,
        };
        assert_eq!(screens.usable(true, |_| true).unwrap().bar, 1);
        screens.secondary = Some(Placement { bar: 2, ..p });
        assert_eq!(screens.usable(true, |_| true).unwrap().bar, 2);
        assert_eq!(screens.usable(false, |_| true).unwrap().bar, 1);
        assert_eq!(screens.usable(true, |p| p.bar != 2).unwrap().bar, 1);
        assert_eq!(screens.usable(false, |p| p.bar != 1).unwrap().bar, 2);
        assert!(screens.usable(true, |_| false).is_none());
    }
    #[test]
    #[ignore = "Requiere una barra de tareas visible con espacio libre"]
    fn grouped_taskbar() {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn PeekMessageW(msg: *mut Msg, h: H, first: u32, last: u32, flags: u32) -> i32;
            fn SendMessageW(h: H, msg: u32, w: usize, l: isize) -> isize;
            fn WindowFromPoint(point: Point) -> H;
            fn GetGuiResources(process: H, flags: u32) -> u32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> H;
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
        let _guard = Cleanup(h);
        unsafe {
            ShowWindow(h, 4);
            start(h);
            assert_eq!(events::active_hooks(), 3);
            let mut msg = Msg::default();
            for _ in 0..100 {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, 1) != 0 {
                    DispatchMessageW(&msg);
                }
                if visible() && POS.get().usable(true, |p| target(p).is_some()).is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            println!("Taskbar placement: {:?}", POS.get());
            assert!(visible());
            let panel = PANEL.get();
            let mut r = Rect::default();
            assert_ne!(GetWindowRect(panel, &mut r), 0);
            let screens = POS.get();
            let active = screens.usable(true, |p| target(p).is_some()).unwrap();
            assert_eq!(r, active.area);
            assert!(TRANSPARENT.get() && redraw());
            let inside = Point {
                x: r.left + 2,
                y: (r.top + r.bottom) / 2,
            };
            let corner = Point {
                x: r.left,
                y: r.top,
            };
            assert_eq!(WindowFromPoint(inside), panel);
            assert_ne!(WindowFromPoint(corner), panel);
            toggle_transparency();
            assert!(!TRANSPARENT.get() && visible());
            assert_eq!(WindowFromPoint(corner), panel);
            toggle_transparency();
            assert!(TRANSPARENT.get() && visible());
            let before = GetGuiResources(GetCurrentProcess(), 0);
            for _ in 0..200 {
                assert!(redraw());
            }
            let after = GetGuiResources(GetCurrentProcess(), 0);
            println!("GDI objects across 200 strip redraws: {before} -> {after}");
            assert!(before > 0 && after <= before + 1);
            // A burst of display changes must trigger a fresh worker result
            // well before the periodic fallback, even after clearing the cache.
            POS.set(Screens::default());
            for _ in 0..10 {
                SendMessageW(h, 0x007e, 32, 0);
            }
            for _ in 0..100 {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, 1) != 0 {
                    DispatchMessageW(&msg);
                }
                if POS.get().usable(true, |p| target(p).is_some()).is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            assert!(POS.get().usable(true, |p| target(p).is_some()).is_some());
            let screens = POS.get();
            let active = screens.usable(true, |p| target(p).is_some()).unwrap();
            toggle_above();
            assert_ne!(GetWindowRect(panel, &mut r), 0);
            assert!(r.bottom <= active.bounds.top);
            toggle_above();
            assert_ne!(GetWindowRect(panel, &mut r), 0);
            assert_eq!(r, active.area);
            if let (Some(first), Some(second)) = (screens.primary, screens.secondary) {
                assert_ne!(first.bar, second.bar);
                // A fullscreen application can take either screen during the test.
                // Verify fallback only if the preferred monitor is actually covered.
                for (secondary, preferred, other) in [(false, first, second), (true, second, first)]
                {
                    select_screen(secondary);
                    assert_eq!(SECONDARY.get(), secondary);
                    assert_ne!(GetWindowRect(panel, &mut r), 0);
                    let bar = preferred.bar as H;
                    let mut monitor = Monitor {
                        size: size_of::<Monitor>() as u32,
                        ..Monitor::default()
                    };
                    assert_ne!(GetMonitorInfoW(MonitorFromWindow(bar, 0), &mut monitor), 0);
                    let covered = fullscreen(bar, monitor.screen);
                    println!("Secondary={secondary}, fullscreen={covered}, actual={r:?}");
                    assert_eq!(r, if covered { other.area } else { preferred.area });
                }
            }
            SendMessageW(h, 0x112, 0xf020, 0);
            assert_eq!(IsWindowVisible(h), 0);
            assert!(visible());
            SendMessageW(panel, 0x202, 0, 0);
            assert_ne!(IsWindowVisible(h), 0);
            // Hide the first three devices using the same commands as the
            // popup. The worker may still have an older width queued.
            use crate::ui::devices;
            for id in 40..43 {
                devices::command(h, id);
            }
            let selection = devices::Selection::load();
            assert_eq!(selection.indices().collect::<Vec<_>>(), [3]);
            assert_eq!(VIEW.with_borrow(|v| v.selection), selection);
            for _ in 0..120 {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, 1) != 0 {
                    DispatchMessageW(&msg);
                }
                if POS.get().width == selection.width() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            assert_eq!(POS.get().width, 78);
            assert!(visible() && redraw());
            let single = POS.get().usable(true, |p| target(p).is_some()).unwrap();
            assert_ne!(GetWindowRect(panel, &mut r), 0);
            assert_eq!(r, single.area);
            let dpi = GetDpiForWindow(single.bar as H) as i32;
            assert_eq!(r.right - r.left, (78 * dpi + 48) / 96);
            let mut client = Rect::default();
            GetClientRect(h, &mut client);
            assert_eq!(client.bottom, (324 * GetDpiForWindow(h) as i32 + 48) / 96);
            println!(
                "HyperX only: width {}, dashboard height {}",
                r.right - r.left,
                client.bottom
            );
            stop();
            assert_eq!(events::active_hooks(), 0);
            assert!(!visible());
        }
    }
}
