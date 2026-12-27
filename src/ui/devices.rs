use super::{VIEW, api::*, refresh, size, strip, tray};
use crate::{reading::DEVICES, win::Kind};
use std::{
    fs,
    io::{self, Read},
    path::PathBuf,
    ptr::{null, null_mut},
};

const ALL: u8 = (1 << DEVICES.len()) - 1;
const FIRST: usize = 40;

// Bits follow the stable order of DEVICES. Keep one device available for clicks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Selection(u8);
impl Default for Selection {
    fn default() -> Self {
        Self(ALL)
    }
}
impl Selection {
    pub fn indices(self) -> impl Iterator<Item = usize> {
        (0..DEVICES.len()).filter(move |i| self.0 & (1 << i) != 0)
    }
    pub fn includes(self, kind: Kind) -> bool {
        self.indices().any(|i| DEVICES[i].0 == kind)
    }
    pub fn count(self) -> i32 {
        self.0.count_ones() as i32
    }
    pub fn width(self) -> i32 {
        self.count() * super::geometry::SLOT
    }
    pub fn height(self) -> i32 {
        234 + 90 * self.count()
    }
    pub(super) fn toggle(self, index: usize) -> Option<Self> {
        if index >= DEVICES.len() {
            return None;
        }
        Self::valid(self.0 ^ (1 << index))
    }
    fn valid(bits: u8) -> Option<Self> {
        (bits != 0 && bits & !ALL == 0).then_some(Self(bits))
    }
    // Desktop tests exercise menu commands without touching user preferences.
    #[cfg(test)]
    fn path() -> io::Result<PathBuf> {
        Ok(PathBuf::from("target").join(format!("test-visible-{}.bin", std::process::id())))
    }
    #[cfg(not(test))]
    fn path() -> io::Result<PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("DeviceMonitor").join("visible-v1.bin"))
            .ok_or(io::ErrorKind::NotFound.into())
    }
    fn decode(mut reader: impl Read) -> Option<Self> {
        let mut buf = [0; 2];
        reader.read_exact(&mut buf[..1]).ok()?;
        if reader.read(&mut buf[1..]).ok()? != 0 {
            return None;
        }
        Self::valid(buf[0])
    }
    pub fn load() -> Self {
        Self::path()
            .and_then(fs::File::open)
            .ok()
            .and_then(Self::decode)
            .unwrap_or_default()
    }
    fn save(self) -> io::Result<()> {
        let path = Self::path()?;
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, [self.0])
    }
}

pub(super) fn append(menu: H) {
    let selection = VIEW.with_borrow(|v| v.selection);
    unsafe {
        let sub = CreatePopupMenu();
        if sub.is_null() {
            return;
        }
        for (i, &(kind, name)) in DEVICES.iter().enumerate() {
            let checked = selection.includes(kind);
            let flags = if !checked {
                0
            } else if selection.count() == 1 {
                8 | 3
            } else {
                8
            };
            AppendMenuW(sub, flags, FIRST + i, wide(name).as_ptr());
        }
        // The parent owns the submenu after a successful append.
        if AppendMenuW(
            menu,
            0x10,
            sub as usize,
            wide("Mostrar dispositivos").as_ptr(),
        ) == 0
        {
            DestroyMenu(sub);
        }
    }
}

pub(super) fn command(h: H, id: i32) {
    let Some(index) = (id as usize).checked_sub(FIRST) else {
        return;
    };
    let Some(selection) = VIEW.with_borrow(|v| v.selection.toggle(index)) else {
        return;
    };
    apply(h, selection);
    if selection.save().is_err() {
        unsafe {
            MessageBoxW(
                h,
                wide("La selección se aplicó solo durante esta sesión. No se pudo guardar.")
                    .as_ptr(),
                wide("Device Monitor").as_ptr(),
                48,
            );
        }
    }
}

pub(super) fn apply(h: H, selection: Selection) {
    let added = VIEW.with_borrow_mut(|v| {
        let added = selection.count() > v.selection.count();
        v.selection = selection;
        v.rows.retain(|(k, _)| selection.includes(*k));
        v.hover = 0;
        added
    });
    unsafe {
        let (w, height) = size(GetDpiForWindow(h));
        SetWindowPos(h, null_mut(), 0, 0, w, height, 0x16);
        InvalidateRect(h, null(), 0);
    }
    strip::layout();
    strip::changed();
    tray::sync(h);
    if added {
        refresh(h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_layouts_and_saved_values() {
        for bits in 0..=255u8 {
            let stored = [bits];
            let decoded = Selection::decode(&stored[..]);
            assert_eq!(decoded.is_some(), (1..=ALL).contains(&bits));
            if let Some(s) = decoded {
                assert_eq!(s.indices().count(), bits.count_ones() as usize);
                assert_eq!(s.width(), 78 * s.count());
                assert_eq!(s.height(), 234 + 90 * s.count());
                for i in 0..DEVICES.len() {
                    if let Some(next) = s.toggle(i) {
                        assert_eq!(next.toggle(i), Some(s));
                    } else {
                        assert_eq!(bits, 1 << i)
                    }
                }
            }
        }
        assert_eq!(Selection::decode(&[][..]), None);
        assert_eq!(Selection::decode(&[1, 2][..]), None);
    }
    #[test]
    fn hyperx_alone() {
        let s = Selection::default()
            .toggle(0)
            .unwrap()
            .toggle(1)
            .unwrap()
            .toggle(2)
            .unwrap();
        assert!(s.includes(Kind::HyperX));
        assert!(!s.includes(Kind::Headset));
        assert_eq!(s.indices().collect::<Vec<_>>(), [3]);
        assert!(s.toggle(3).is_none());
        assert!(s.toggle(4).is_none());
    }
}
