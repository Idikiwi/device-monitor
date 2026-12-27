//! Read only bounding rectangles of the taskbars' descendants.
//! UI Automation runs on a separate MTA thread, never in a window procedure.
use super::api::*;
use std::ptr::{null, null_mut};

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: H, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        cls: *const [u32; 4],
        outer: H,
        context: u32,
        iid: *const [u32; 4],
        out: *mut H,
    ) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> H;
    fn FindWindowExW(parent: H, after: H, class: *const u16, title: *const u16) -> H;
    pub(super) fn GetWindowRect(h: H, r: *mut Rect) -> i32;
}
struct Com(H);
impl Com {
    fn take(call: impl FnOnce(*mut H) -> i32) -> Option<Self> {
        let mut p = null_mut();
        let result = call(&mut p);
        if result < 0 || p.is_null() {
            None
        } else {
            Some(Self(p))
        }
    }
}
// The following slots and signatures are from the Windows SDK
// UIAutomationClient.h (IUnknown, IUIAutomation, IUIAutomationElement,
// IUIAutomationCacheRequest, IUIAutomationElementArray). Only local COM
// references returned by the exact preceding method are used as receivers.
macro_rules! method {
    ($obj:ident, $slot:literal, $($t:ty),+) => {{
        let table= *($obj.0 as *const *const H);
        std::mem::transmute::<H,unsafe extern "system" fn(H,$($t),+)->i32>(*table.add($slot))
    }};
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let table = *(self.0 as *const *const H);
            let release =
                std::mem::transmute::<H, unsafe extern "system" fn(H) -> u32>(*table.add(2));
            release(self.0);
        }
    }
}
pub struct Apartment;
impl Apartment {
    pub fn init() -> Option<Self> {
        if unsafe { CoInitializeEx(null_mut(), 0) } < 0 {
            None
        } else {
            Some(Self)
        }
    }
    fn rectangles(&self, bar: H) -> Option<Vec<Rect>> {
        // CLSID_CUIAutomation, IID_IUIAutomation in native little-endian order.
        let cls = [0xff48dba4, 0x420160ef, 0x105487aa, 0x4e59ef3e];
        let iid = [0x30cbe57d, 0x452ad9d0, 0xc57a13ab, 0xee2548ac];
        unsafe {
            let client = Com::take(|out| CoCreateInstance(&cls, null_mut(), 1, &iid, out))?;
            let root = Com::take(|out| method!(client, 6, H, *mut H)(client.0, bar, out))?;
            let cache = Com::take(|out| method!(client, 20, *mut H)(client.0, out))?;
            let all = Com::take(|out| method!(client, 21, *mut H)(client.0, out))?;
            // BoundingRectangle only. Do not request control names or contents.
            if method!(cache, 3, i32)(cache.0, 30001) < 0 || method!(cache, 11, i32)(cache.0, 0) < 0
            {
                return None;
            }
            let items = Com::take(|out| {
                method!(root, 8, i32, H, H, *mut H)(root.0, 4, all.0, cache.0, out)
            })?;
            let mut count = 0;
            if method!(items, 3, *mut i32)(items.0, &mut count) < 0 || !(1..=2048).contains(&count)
            {
                return None;
            }
            let mut rects = Vec::new();
            for index in 0..count {
                let item = Com::take(|out| method!(items, 4, i32, *mut H)(items.0, index, out))?;
                let mut rect = Rect::default();
                if method!(item, 75, *mut Rect)(item.0, &mut rect) >= 0 {
                    rects.push(rect)
                }
            }
            Some(rects)
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub const SLOT: i32 = 78;
pub const HEIGHT: i32 = 36;
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub bar: usize,
    pub bounds: Rect,
    pub area: Rect,
}
// Alternative position independent of UI Automation. Keep the strip clear
// of the taskbar and its clock, including on monitors with negative origins.
fn above_area(bounds: Rect, dpi: u32, width: i32) -> Option<Rect> {
    let px = |v: i32| (v * dpi.clamp(96, 768) as i32 + 48) / 96;
    let right = bounds.right - px(12);
    let bottom = bounds.top - px(6);
    let left = right - px(width);
    (left >= bounds.left && bounds.bottom > bounds.top).then_some(Rect {
        left,
        right,
        top: bottom - px(HEIGHT),
        bottom,
    })
}
fn taskbar(secondary: bool) -> Option<(H, Rect)> {
    let class = if secondary {
        "Shell_SecondaryTrayWnd"
    } else {
        "Shell_TrayWnd"
    };
    let mut bounds = Rect::default();
    unsafe {
        let bar = FindWindowW(wide(class).as_ptr(), null());
        if bar.is_null() || GetWindowRect(bar, &mut bounds) == 0 {
            return None;
        }
        Some((bar, bounds))
    }
}
pub fn above(secondary: bool, width: i32) -> Option<Placement> {
    let (bar, bounds) = taskbar(secondary)?;
    let area = above_area(bounds, unsafe { GetDpiForWindow(bar) }, width)?;
    Some(Placement {
        bar: bar as usize,
        bounds,
        area,
    })
}
fn choose(bar: Rect, end: i32, buttons: &[Rect], dpi: u32, width: i32) -> Option<Rect> {
    let px = |n: i32| (n * dpi.clamp(96, 768) as i32 + 48) / 96;
    let w = px(width);
    let h = px(HEIGHT);
    let gap = px(4);
    if bar.bottom - bar.top < h || end <= bar.left || end > bar.right {
        return None;
    }
    let mut ranges: Vec<_> = buttons
        .iter()
        .filter(|b| {
            b.bottom > bar.top
                && b.top < bar.bottom
                && b.left >= bar.left
                && b.right <= end
                && !(b.left == bar.left && b.right == bar.right)
                && b.right > b.left
                && b.bottom > b.top
        })
        .map(|b| (b.left, b.right))
        .collect();
    if ranges.is_empty() {
        return None;
    }
    ranges.sort_unstable_by_key(|&(_, right)| std::cmp::Reverse(right));
    let mut right = end - gap;
    for (start, stop) in ranges {
        if right - w >= stop + gap {
            break;
        }
        right = right.min(start - gap);
    }
    let y = bar.top + (bar.bottom - bar.top - h) / 2;
    (right - w >= bar.left + gap).then_some(Rect {
        left: right - w,
        right,
        top: y,
        bottom: y + h,
    })
}
pub fn locate(com: &Apartment, secondary: bool, width: i32) -> Option<Placement> {
    let (bar, bounds) = taskbar(secondary)?;
    unsafe {
        let tray = FindWindowExW(bar, null_mut(), wide("TrayNotifyWnd").as_ptr(), null());
        let mut notification = Rect::default();
        // Secondary taskbars on Windows 11 expose clock buttons via UIA
        // without a separate TrayNotifyWnd child. Include them as obstacles.
        let end = if !tray.is_null() && GetWindowRect(tray, &mut notification) != 0 {
            notification.left
        } else if secondary {
            bounds.right
        } else {
            return None;
        };
        let buttons = com.rectangles(bar)?;
        let area = choose(bounds, end, &buttons, GetDpiForWindow(bar), width)?;
        Some(Placement {
            bar: bar as usize,
            bounds,
            area,
        })
    }
}
#[cfg(test)]
mod tests {
    const WIDTH: i32 = 3 * SLOT;
    use super::*;
    fn range(left: i32, right: i32) -> Rect {
        Rect {
            left,
            right,
            top: 1032,
            bottom: 1080,
        }
    }
    #[test]
    fn above_either_screen() {
        for x in [-1920, 0, 1920] {
            let bounds = range(x, x + 1920);
            let r = above_area(bounds, 96, WIDTH).unwrap();
            assert_eq!(r.bottom, bounds.top - 6);
            assert_eq!(r.right, bounds.right - 12);
            assert_eq!(r.right - r.left, WIDTH);
        }
        assert!(above_area(range(0, 120), 96, WIDTH).is_none());
    }
    #[test]
    fn secondary_clock() {
        for offset in [1920, -1920] {
            let at = |a, b| range(offset + a, offset + b);
            let bar = at(0, 1920);
            let r = choose(
                bar,
                bar.right,
                &[bar, at(584, 1337), at(1814, 1884), at(1888, 1900)],
                96,
                WIDTH,
            )
            .unwrap();
            assert_eq!(r.right, offset + 1810);
            assert!(r.left > offset + 1337);
        }
    }
    #[test]
    fn adjacent_to_tray() {
        let b = range(0, 1920);
        let area = choose(
            b,
            1602,
            &[b, range(584, 1337), range(1602, 1920)],
            96,
            WIDTH,
        )
        .unwrap();
        assert_eq!(area.right, 1598);
        assert!(area.left > 1337);
        assert_eq!(area.bottom, 1074);
    }
    #[test]
    fn avoid_collisions() {
        let b = range(0, 1920);
        assert!(
            choose(b, 1602, &[b, range(584, 1500), range(0, 150)], 96, WIDTH)
                .unwrap()
                .right
                < 584
        );
        assert!(choose(b, 1602, &[range(0, 1500)], 96, WIDTH).is_none());
        assert!(choose(b, 1602, &[b], 96, WIDTH).is_none());
        let r = choose(
            Rect { bottom: 1104, ..b },
            1602,
            &[range(0, 1000)],
            144,
            WIDTH,
        )
        .unwrap();
        assert_eq!(r.right - r.left, 351);
    }
}
