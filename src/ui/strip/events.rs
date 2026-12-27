//! WinEvent delivery, timers and teardown all run on the window thread.
//! Only the existing worker touches UI Automation.
use super::{ABOVE, OWNER, PANEL, POS, REQUESTS, layout};
use crate::ui::api::*;
use std::{
    cell::Cell,
    ptr::null_mut,
    time::{Duration, Instant},
};

const CHECK: usize = 2;
const SCAN: usize = 3;
const BACKUP: usize = 4;
const FOREGROUND: u32 = 0x0003;
const MOVE_END: u32 = 0x000b;
const SHOW: u32 = 0x8002;
const HIDE: u32 = 0x8003;
const REORDER: u32 = 0x8004;
const RANGES: [(u32, u32); 3] = [
    (FOREGROUND, FOREGROUND),
    (MOVE_END, MOVE_END),
    (SHOW, REORDER),
];
const SETTLE: Duration = Duration::from_millis(350);
const MIN_GAP: Duration = Duration::from_secs(2);

thread_local! {
    static HOOKS: Cell<[H; RANGES.len()]> = const { Cell::new([null_mut(); RANGES.len()]) };
    static PENDING: Cell<bool> = const { Cell::new(false) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWinEventHook(
        min: u32,
        max: u32,
        module: H,
        callback: unsafe extern "system" fn(H, u32, H, i32, i32, u32, u32),
        process: u32,
        thread: u32,
        flags: u32,
    ) -> H;
    fn UnhookWinEvent(hook: H) -> i32;
    fn GetAncestor(hwnd: H, flags: u32) -> H;
    fn GetWindowLongW(hwnd: H, index: i32) -> i32;
}

// No object names, contents or input are read. Do not run layout, COM or
// blocking work inside a callback, which Windows may deliver reentrantly.
unsafe extern "system" fn notify(
    _: H,
    event: u32,
    hwnd: H,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if PANEL.get().is_null() || hwnd.is_null() || child != 0 {
        return;
    }
    match event {
        FOREGROUND => {
            // Only revalidate the cached placement on an ordinary focus change.
            unsafe {
                PostMessageW(OWNER.get(), super::LAYOUT, 0, 0);
            }
        }
        MOVE_END => changed(),
        SHOW | HIDE if object == 0 => {
            // Ignore child controls, menus and tooltips. A window might have
            // been destroyed by the time its asynchronous HIDE arrives.
            let root = unsafe { GetAncestor(hwnd, 2) }; // GA_ROOT
            if (root == hwnd && unsafe { GetWindowLongW(hwnd, -20) } & 0x80 == 0)
                || (event == HIDE && root.is_null())
            {
                changed();
            }
        }
        REORDER if object == 0 || object == -4 => {
            let root = unsafe { GetAncestor(hwnd, 2) };
            let screens = POS.get();
            if [screens.primary, screens.secondary]
                .into_iter()
                .flatten()
                .any(|p| p.bar == root as usize)
            {
                changed();
            }
        }
        _ => {}
    }
}

fn delay(last: Option<Instant>, now: Instant) -> Duration {
    last.map_or(SETTLE, |t| {
        MIN_GAP
            .saturating_sub(now.saturating_duration_since(t))
            .max(SETTLE)
    })
}

// One fixed deadline for a burst, so continuous changes cannot starve a scan.
pub fn changed() {
    if PANEL.get().is_null() || ABOVE.get() || PENDING.get() {
        return;
    }
    let ms = delay(LAST.get(), Instant::now()).as_millis() as u32;
    PENDING.set(unsafe { SetTimer(OWNER.get(), SCAN, ms, null_mut()) } != 0);
}

fn scan() {
    if PENDING.replace(false) {
        unsafe {
            KillTimer(OWNER.get(), SCAN);
        }
    }
    if !ABOVE.get() {
        REQUESTS.with_borrow(|sender| {
            if let Some(tx) = sender {
                // At most one additional scan queued while Explorer is busy.
                let _ = tx.try_send(crate::ui::VIEW.with_borrow(|v| v.selection.width()));
                LAST.set(Some(Instant::now()));
            }
        });
    }
}

pub fn on_timer(id: usize) -> bool {
    match id {
        CHECK => layout(),
        SCAN if PENDING.get() => scan(),
        BACKUP => {
            // Do not interrupt a burst still settling or duplicate a recent scan.
            if !PENDING.get() && LAST.get().is_none_or(|t| t.elapsed() >= MIN_GAP) {
                scan();
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn start(owner: H) {
    // WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS. No DLL injection.
    let hooks =
        RANGES.map(|(min, max)| unsafe { SetWinEventHook(min, max, null_mut(), notify, 0, 0, 2) });
    HOOKS.set(hooks);
    let backup = backup_interval(hooks.iter().all(|h| !h.is_null()));
    unsafe {
        SetTimer(owner, CHECK, 2000, null_mut());
        SetTimer(owner, BACKUP, backup, null_mut());
    }
    scan();
}

fn backup_interval(registered: bool) -> u32 {
    if !registered { 3000 } else { 30_000 }
}

pub(super) fn stop() {
    let owner = OWNER.get();
    if owner.is_null() {
        return;
    }
    for hook in HOOKS.replace([null_mut(); RANGES.len()]) {
        if !hook.is_null() {
            unsafe {
                UnhookWinEvent(hook);
            }
        }
    }
    for timer in [CHECK, SCAN, BACKUP] {
        unsafe {
            KillTimer(owner, timer);
        }
    }
    PENDING.set(false);
    LAST.set(None);
}

#[cfg(test)]
pub(super) fn active_hooks() -> usize {
    HOOKS.get().iter().filter(|h| !h.is_null()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_only_polls_frequently_without_hooks() {
        assert_eq!(backup_interval(true), 30_000);
        assert_eq!(backup_interval(false), 3_000);
    }

    #[test]
    fn scans_are_bounded_and_skip_above_mode() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        REQUESTS.with_borrow_mut(|s| *s = Some(tx));
        assert!(!on_timer(1)); // battery timer
        assert!(on_timer(BACKUP));
        assert!(rx.try_recv().is_ok());
        assert!(on_timer(BACKUP));
        assert!(rx.try_recv().is_err());
        scan();
        scan();
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_err());
        ABOVE.set(true);
        scan();
        assert!(rx.try_recv().is_err());
        ABOVE.set(false);
        REQUESTS.with_borrow_mut(|s| *s = None);
        LAST.set(None);
    }

    #[test]
    fn delay_limits_bursts_without_slowing_idle_changes() {
        let t = Instant::now();
        assert_eq!(delay(None, t), SETTLE);
        assert_eq!(
            delay(Some(t), t + Duration::from_millis(100)),
            Duration::from_millis(1900)
        );
        assert_eq!(delay(Some(t), t + MIN_GAP), SETTLE);
    }
}
