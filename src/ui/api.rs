#![allow(non_snake_case)]
use std::ffi::c_void;
pub type H = *mut c_void;
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
#[derive(Default)]
pub struct Paint {
    pub dc: H,
    erase: i32,
    rect: Rect,
    restore: i32,
    update: i32,
    reserved: [u8; 32],
}
#[repr(C)]
#[derive(Default)]
pub struct Msg {
    hwnd: H,
    id: u32,
    w: usize,
    l: isize,
    time: u32,
    pt: Point,
    private: u32,
}
#[repr(C)]
pub struct Class {
    pub style: u32,
    pub proc: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
    pub cls: i32,
    pub wnd: i32,
    pub instance: H,
    pub icon: H,
    pub cursor: H,
    pub background: H,
    pub menu: *const u16,
    pub name: *const u16,
}
#[repr(C)]
#[derive(Default)]
pub struct Track {
    pub size: u32,
    pub flags: u32,
    pub hwnd: H,
    pub time: u32,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(module: *const u16) -> H;
    pub fn GetLocalTime(t: *mut [u16; 8]);
}
#[link(name = "dwmapi")]
unsafe extern "system" {
    pub fn DwmSetWindowAttribute(h: H, attr: u32, value: *const u32, len: u32) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    pub fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    pub fn GetDpiForSystem() -> u32;
    pub fn GetDpiForWindow(h: H) -> u32;
    pub fn AdjustWindowRectExForDpi(r: *mut Rect, style: u32, menu: i32, ex: u32, dpi: u32) -> i32;
    pub fn RegisterClassW(c: *const Class) -> u16;
    pub fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        height: i32,
        parent: H,
        menu: H,
        inst: H,
        param: H,
    ) -> H;
    pub fn LoadCursorW(inst: H, id: usize) -> H;
    pub fn LoadIconW(inst: H, id: usize) -> H;
    pub fn LoadImageW(inst: H, id: usize, kind: u32, width: i32, height: i32, flags: u32) -> H;
    pub fn SendMessageW(h: H, msg: u32, w: usize, l: isize) -> isize;
    pub fn DestroyIcon(icon: H) -> i32;
    pub fn SetCursor(cursor: H) -> H;
    pub fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, height: i32, flags: u32) -> i32;
    pub fn ShowWindow(h: H, show: i32) -> i32;
    pub fn GetMessageW(msg: *mut Msg, h: H, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const Msg) -> i32;
    pub fn DispatchMessageW(msg: *const Msg) -> isize;
    pub fn DefWindowProcW(h: H, msg: u32, w: usize, l: isize) -> isize;
    pub fn PostQuitMessage(code: i32);
    pub fn SetTimer(h: H, id: usize, ms: u32, callback: H) -> usize;
    pub fn KillTimer(h: H, id: usize) -> i32;
    pub fn InvalidateRect(h: H, r: *const Rect, erase: i32) -> i32;
    pub fn BeginPaint(h: H, ps: *mut Paint) -> H;
    pub fn EndPaint(h: H, ps: *const Paint) -> i32;
    pub fn GetClientRect(h: H, r: *mut Rect) -> i32;
    pub fn DrawTextW(dc: H, text: *const u16, len: i32, rect: *mut Rect, flags: u32) -> i32;
    pub fn TrackMouseEvent(t: *mut Track) -> i32;
    pub fn ClientToScreen(h: H, p: *mut Point) -> i32;
    pub fn CreatePopupMenu() -> H;
    pub fn AppendMenuW(menu: H, flags: u32, id: usize, name: *const u16) -> i32;
    pub fn TrackPopupMenu(
        menu: H,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        h: H,
        r: *const Rect,
    ) -> i32;
    pub fn DestroyMenu(menu: H) -> i32;
    pub fn MessageBoxW(h: H, msg: *const u16, title: *const u16, style: u32) -> i32;
    pub fn PostMessageW(h: H, msg: u32, w: usize, l: isize) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateCompatibleDC(dc: H) -> H;
    pub fn CreateCompatibleBitmap(dc: H, w: i32, h: i32) -> H;
    pub fn SelectObject(dc: H, item: H) -> H;
    pub fn DeleteObject(obj: H) -> i32;
    pub fn DeleteDC(dc: H) -> i32;
    pub fn CreateSolidBrush(color: u32) -> H;
    pub fn CreatePen(style: i32, width: i32, color: u32) -> H;
    pub fn GetStockObject(id: i32) -> H;
    pub fn RoundRect(dc: H, x: i32, y: i32, right: i32, bottom: i32, rx: i32, ry: i32) -> i32;
    pub fn SetTextColor(dc: H, color: u32) -> u32;
    pub fn SetBkMode(dc: H, mode: i32) -> i32;
    pub fn CreateFontW(
        height: i32,
        width: i32,
        angle: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        name: *const u16,
    ) -> H;
    pub fn Polyline(dc: H, pts: *const Point, n: i32) -> i32;
    pub fn SetStretchBltMode(dc: H, mode: i32) -> i32;
    pub fn StretchBlt(
        dst: H,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: H,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        op: u32,
    ) -> i32;
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn rgb(hex: u32) -> u32 {
    hex.swap_bytes() >> 8
}
