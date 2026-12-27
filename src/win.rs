use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, RawHandle},
    },
    ptr::null_mut,
};

#[repr(C)]
#[derive(Default)]
struct Attributes {
    size: u32,
    vendor: u16,
    product: u16,
    version: u16,
}

#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct Caps {
    pub usage: u16,
    pub page: u16,
    pub input: u16,
    pub output: u16,
    pub feature: u16,
    rest: [u16; 27],
}
#[link(name = "hid")]
unsafe extern "system" {
    fn HidD_GetAttributes(h: RawHandle, a: *mut Attributes) -> u8;
    fn HidD_GetPreparsedData(h: RawHandle, p: *mut *mut c_void) -> u8;
    fn HidD_FreePreparsedData(p: *mut c_void) -> u8;
    fn HidP_GetCaps(p: *const c_void, c: *mut Caps) -> i32;
}

fn failed() -> String {
    io::Error::last_os_error().to_string()
}
fn describe(f: &File) -> Result<(u16, u16, Caps), String> {
    let h = f.as_raw_handle();
    let mut attrs = Attributes {
        size: size_of::<Attributes>() as u32,
        ..Default::default()
    };
    let mut data = null_mut();
    let mut caps = Caps::default();
    // SAFETY: the file stays open, the output structures have the HID ABI.
    // The preparsed data is released exactly once after the synchronous call.
    unsafe {
        if HidD_GetAttributes(h, &mut attrs) == 0 || HidD_GetPreparsedData(h, &mut data) == 0 {
            return Err(failed());
        }
        let status = HidP_GetCaps(data, &mut caps);
        HidD_FreePreparsedData(data);
        if status != 0x110000 {
            return Err(format!("Descriptor HID {status:#x}"));
        }
    }
    Ok((attrs.vendor, attrs.product, caps))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Receiver,
    Headset,
    Pad,
    HyperX,
}
impl Kind {
    fn ids(self) -> &'static [(u16, u16)] {
        match self {
            Self::Receiver => &[(0x046d, 0xc54d)],
            Self::Headset => &[(0x046d, 0x0aba)],
            Self::Pad => &[(0x054c, 0x0ce6)],
            Self::HyperX => crate::hyperx::IDS,
        }
    }
    fn candidate(path: &str) -> Option<Self> {
        let path = path.to_ascii_uppercase();
        let info = path.strip_prefix(r"\\?\HID#")?.split('#').next()?;
        crate::reading::DEVICES
            .into_iter()
            .map(|(kind, _)| kind)
            .find(|kind| {
                kind.ids().iter().any(|&(v, p)| {
                    let mut tokens = info.split('&');
                    let vid = format!("VID_{v:04X}");
                    let pid = format!("PID_{p:04X}");
                    let bt = format!("VID&0002{v:04X}&PID&{p:04X}");
                    (tokens.next() == Some(&vid) && tokens.next() == Some(&pid))
                        || (*kind == Self::Pad
                            && info.split_once("_VID&").is_some_and(|(_, suffix)| {
                                format!("VID&{suffix}")
                                    .replace("_PID&", "&PID&")
                                    .split(['&', '_'])
                                    .take(4)
                                    .eq(bt.split('&'))
                            }))
                })
            })
    }
}
pub struct Device {
    path: String,
    pub ids: (u16, u16),
    pub kind: Kind,
    pub caps: Caps,
}
impl Device {
    // One dashboard row per kind. Prefer USB only for exactly one USB
    // and one Bluetooth pad interface, independent of enumeration order.
    pub fn select(devices: &[Self], kind: Kind) -> Result<&Self, &'static str> {
        let mut matches = devices.iter().filter(|d| d.kind == kind);
        let first = matches.next().ok_or("Interfaz compatible ausente")?;
        let Some(second) = matches.next() else {
            return Ok(first);
        };
        if kind == Kind::Pad && matches.next().is_none() {
            match (first.caps.input, second.caps.input) {
                (64, 78) => return Ok(first),
                (78, 64) => return Ok(second),
                _ => {}
            }
        }
        Err(match kind {
            Kind::Pad => "Varias conexiones DualSense",
            _ => "Hay varias interfaces candidatas",
        })
    }

    pub fn inspect(path: String, include: &impl Fn(Kind) -> bool) -> Option<Result<Self, String>> {
        let kind = Kind::candidate(&path).filter(|k| include(*k))?;
        Some((|| {
            let file = OpenOptions::new()
                .access_mode(0)
                .share_mode(3)
                .open(&path)
                .map_err(|e| format!("{kind:?}: {e}"))?;
            let (v, p, caps) = describe(&file)?;
            if !kind.ids().contains(&(v, p)) {
                return Err("Identidad HID inconsistente".into());
            }
            Ok(Self {
                path,
                kind,
                caps,
                ids: (v, p),
            })
        })())
    }
}

use std::{
    os::windows::io::{FromRawHandle, OwnedHandle},
    ptr::null,
    time::Duration,
};

#[repr(C)]
#[derive(Default)]
struct Overlapped {
    status: usize,
    transferred: usize,
    offset: [u32; 2],
    event: RawHandle,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(attr: *const c_void, manual: i32, initial: i32, name: *const u16) -> RawHandle;
    fn ReadFile(file: RawHandle, buf: *mut u8, len: u32, n: *mut u32, op: *mut Overlapped) -> i32;
    fn DeviceIoControl(
        file: RawHandle,
        code: u32,
        input: *const u8,
        input_len: u32,
        output: *mut u8,
        output_len: u32,
        n: *mut u32,
        op: *mut Overlapped,
    ) -> i32;
    fn WriteFile(
        file: RawHandle,
        buf: *const u8,
        len: u32,
        n: *mut u32,
        op: *mut Overlapped,
    ) -> i32;
    fn WaitForSingleObject(event: RawHandle, timeout: u32) -> u32;
    fn CancelIoEx(file: RawHandle, op: *mut Overlapped) -> i32;
    fn GetOverlappedResult(file: RawHandle, op: *mut Overlapped, n: *mut u32, wait: i32) -> i32;
}
impl Kind {
    fn supports(self, c: Caps, ids: (u16, u16)) -> bool {
        match self {
            Self::Receiver => (c.page, c.usage, c.input, c.output) == (0xff00, 2, 20, 20),
            Self::Headset => (c.page, c.usage, c.input, c.output) == (0xff43, 0x202, 20, 20),
            Self::HyperX => crate::hyperx::Protocol::identify(ids, c).is_some(),
            Self::Pad => c.page == 1 && c.usage == 5 && matches!(c.input, 64 | 78),
        }
    }
}
pub struct Channel {
    file: File,
    kind: Kind,
    input: usize,
    hyperx: Option<(crate::hyperx::Protocol, u16)>,
    feature: u16,
}

enum Transfer {
    Read,
    Write,
    GetFeature,
}

fn dualsense_feature_size(kind: Kind, input: usize, feature: u16) -> Option<usize> {
    // ID 05 has 41 bytes including its ID. Windows exposes the maximum
    // feature length of this Bluetooth collection (547 on the tested pad).
    match (kind, input, feature) {
        (Kind::Pad, 78, 41..=547) => Some(usize::from(feature)),
        _ => None,
    }
}
impl Device {
    pub fn supported(&self) -> bool {
        self.kind.supports(self.caps, self.ids)
    }
    pub fn open(&self) -> Result<Channel, String> {
        if !self.supported() {
            return Err("Interfaz no autorizada".into());
        }
        let file = OpenOptions::new()
            .read(true)
            .write(self.kind != Kind::Pad)
            .share_mode(3)
            .custom_flags(0x40000000) // FILE_FLAG_OVERLAPPED
            .open(&self.path)
            .map_err(|e| e.to_string())?;
        let (v, p, c) = describe(&file)?;
        if (v, p) != self.ids
            || !self.kind.supports(c, self.ids)
            || c.input != self.caps.input
            || c.output != self.caps.output
        {
            return Err("El dispositivo cambió".into());
        }
        Ok(Channel {
            file,
            kind: self.kind,
            input: c.input as usize,
            feature: c.feature,
            hyperx: crate::hyperx::Protocol::identify(self.ids, c).map(|p| (p, c.output)),
        })
    }
}

impl Channel {
    pub fn request_dualsense_reports(&self) -> Result<(), String> {
        let size = dualsense_feature_size(self.kind, self.input, self.feature)
            .ok_or("Descriptor Bluetooth incompatible")?;
        // A calibration read switches Bluetooth to full input reports.
        // Discard calibration data. Never send SET_FEATURE or output to a pad.
        let mut data = vec![0; size];
        data[0] = 0x05;
        self.transfer(&mut data, Transfer::GetFeature, Duration::from_millis(800))?;
        Ok(())
    }

    pub fn receive(&self, timeout: Duration) -> Result<Vec<u8>, String> {
        let mut bytes = vec![0; self.input];
        let count = self.transfer(&mut bytes, Transfer::Read, timeout)?;
        if count != self.input {
            return Err("Informe incompleto".into());
        }
        Ok(bytes)
    }
    pub fn query_cloud_ii(&self) -> Result<crate::hyperx::Protocol, String> {
        let (protocol, size) = self
            .hyperx
            .filter(|_| self.kind == Kind::HyperX)
            .ok_or("Consulta bloqueada")?;
        let mut packet = protocol.battery_request(size)?;
        if self.transfer(&mut packet, Transfer::Write, Duration::from_millis(500))? != packet.len()
        {
            return Err("Consulta incompleta".into());
        }
        Ok(protocol)
    }
    pub fn send(&self, mut request: [u8; 20]) -> Result<(), String> {
        if !matches!(self.kind, Kind::Receiver | Kind::Headset) || request[0] != 0x11 {
            return Err("Consulta bloqueada".into());
        }
        if self.transfer(&mut request, Transfer::Write, Duration::from_millis(500))? != 20 {
            return Err("Consulta incompleta".into());
        }
        Ok(())
    }
    fn transfer(
        &self,
        buf: &mut [u8],
        operation: Transfer,
        timeout: Duration,
    ) -> Result<usize, String> {
        let h = self.file.as_raw_handle();
        // SAFETY: no shared event, and op, event, file and buffer remain alive
        // through completion, including the cancellation race. No early return
        // while an operation is pending.
        unsafe {
            let event = CreateEventW(null(), 1, 0, null());
            if event.is_null() {
                return Err(failed());
            }
            let _guard = OwnedHandle::from_raw_handle(event);
            let mut op = Overlapped {
                event,
                ..Default::default()
            };
            let ptr = &raw mut op;
            let len = buf.len() as u32;
            let mut n = 0;
            // hidclass.h: HID_OUT_CTL_CODE(100). The report ID is supplied in
            // the output buffer, which lives until completion or cancellation.
            const IOCTL_HID_GET_FEATURE: u32 = 0x000b_0192;
            let ok = match operation {
                Transfer::Write => WriteFile(h, buf.as_ptr(), len, &mut n, ptr),
                Transfer::Read => ReadFile(h, buf.as_mut_ptr(), len, &mut n, ptr),
                Transfer::GetFeature => DeviceIoControl(
                    h,
                    IOCTL_HID_GET_FEATURE,
                    null(),
                    0,
                    buf.as_mut_ptr(),
                    len,
                    &mut n,
                    ptr,
                ),
            };
            if ok == 0 {
                let e = io::Error::last_os_error();
                if e.raw_os_error() != Some(997) {
                    return Err(e.to_string());
                }
                if WaitForSingleObject(event, timeout.as_millis().min(5000) as u32) != 0 {
                    CancelIoEx(h, ptr);
                    GetOverlappedResult(h, ptr, &mut n, 1);
                    return Err("Tiempo de espera agotado".into());
                }
            }
            if GetOverlappedResult(h, ptr, &mut n, 1) == 0 {
                return Err(failed());
            }
            Ok(n as usize)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate(kind: Kind, input: u16) -> Device {
        Device {
            path: String::new(),
            ids: kind.ids()[0],
            kind,
            caps: Caps {
                input,
                ..Default::default()
            },
        }
    }

    #[test]
    fn prefer_usb_regardless_of_order() {
        for (a, b) in [(64, 78), (78, 64)] {
            let devices = [
                candidate(Kind::Pad, a),
                candidate(Kind::Receiver, 20),
                candidate(Kind::Pad, b),
            ];
            assert_eq!(Device::select(&devices, Kind::Pad).unwrap().caps.input, 64);
            assert_eq!(
                Device::select(&devices, Kind::Receiver).unwrap().caps.input,
                20
            );
        }
    }

    #[test]
    fn reselect_when_cable_changes() {
        let mut devices = vec![candidate(Kind::Pad, 78)];
        let input = |devices: &[Device]| Device::select(devices, Kind::Pad).map(|d| d.caps.input);
        assert_eq!(input(&devices), Ok(78));
        devices.push(candidate(Kind::Pad, 64));
        assert_eq!(input(&devices), Ok(64));
        devices.pop();
        assert_eq!(input(&devices), Ok(78));
        devices.clear();
        assert_eq!(input(&devices), Err("Interfaz compatible ausente"));
        devices.push(candidate(Kind::Pad, 64));
        assert_eq!(input(&devices), Ok(64));
    }

    #[test]
    fn reject_ambiguous_interfaces() {
        for lengths in [&[64, 64][..], &[78, 78], &[64, 78, 64], &[78, 64, 78]] {
            let devices: Vec<_> = lengths.iter().map(|&n| candidate(Kind::Pad, n)).collect();
            assert!(Device::select(&devices, Kind::Pad).is_err());
        }
        for kind in [Kind::Receiver, Kind::Headset, Kind::HyperX] {
            assert!(Device::select(&[candidate(kind, 20), candidate(kind, 20)], kind).is_err());
        }
    }
    #[test]
    fn feature_only_for_bluetooth_pad() {
        assert_eq!(dualsense_feature_size(Kind::Pad, 78, 547), Some(547));
        for (kind, len, size) in [
            (Kind::Pad, 64, 547),
            (Kind::Pad, 78, 40),
            (Kind::Pad, 78, 548),
            (Kind::Headset, 78, 547),
            (Kind::Receiver, 78, 547),
        ] {
            assert_eq!(dualsense_feature_size(kind, len, size), None);
        }
    }
    #[test]
    fn identities() {
        for (vid, pid) in Kind::HyperX.ids() {
            assert_eq!(
                Kind::candidate(&format!(r"\\?\hid#vid_{vid:04x}&pid_{pid:04x}&mi_03#abc")),
                Some(Kind::HyperX)
            );
        }
        assert_eq!(Kind::candidate(r"\\?\hid#vid_03f0&pid_0995#abc"), None);
        assert_eq!(
            Kind::candidate(r"\\?\hid#vid_046d&pid_c54d&mi_02#abc"),
            Some(Kind::Receiver)
        );
        assert_eq!(Kind::candidate(r"\\?\hid#vid_046d&pid_c54d0#abc"), None);
        assert_eq!(
            Kind::candidate(r"\\?\hid#{uuid}_vid&0002054c&pid&0ce6&col01#xyz"),
            Some(Kind::Pad)
        );
        assert_eq!(Kind::candidate(r"\\?\hid#vid_046d&pid_c358#abc"), None);
    }
    #[test]
    fn abi() {
        assert_eq!(size_of::<Caps>(), 64);
        assert_eq!(size_of::<Attributes>(), 12);
        assert_eq!(size_of::<Overlapped>(), 32);
    }
    #[test]
    fn interfaces() {
        assert_eq!(
            Kind::candidate(r"\\?\hid#{uuid}_vid&0002054c_pid&0ce6#x"),
            Some(Kind::Pad)
        );
        let hid = Caps {
            page: 0xff43,
            usage: 0x202,
            input: 20,
            output: 20,
            ..Default::default()
        };
        assert!(Kind::Headset.supports(hid, (0, 0)));
        assert!(!Kind::Receiver.supports(hid, (0, 0)));
        assert!(!Kind::Headset.supports(Caps { usage: 1, ..hid }, (0, 0)));
        assert!(!Kind::Receiver.supports(
            Caps {
                page: 1,
                usage: 2,
                ..hid
            },
            (0, 0)
        ));
        assert!(Kind::Pad.supports(
            Caps {
                page: 1,
                usage: 5,
                input: 78,
                ..hid
            },
            (0, 0)
        ));
    }
}
