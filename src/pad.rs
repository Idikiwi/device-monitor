use crate::reading::Reading;
use crate::win::Channel;
use std::time::{Duration, Instant};

fn crc(bytes: impl IntoIterator<Item = u8>) -> u32 {
    let mut sum = u32::MAX;
    for b in bytes {
        sum ^= u32::from(b);
        for _ in 0..8 {
            sum = (sum >> 1) ^ if sum & 1 == 1 { 0xedb88320 } else { 0 };
        }
    }
    !sum
}

fn decode(r: &[u8]) -> Result<Reading, String> {
    let (link, b) = match (r.len(), r.first()) {
        (64, Some(1)) => ("USB", r[53]),
        (78, Some(0x31)) => {
            let check = crc(std::iter::once(0xa1).chain(r[..74].iter().copied()));
            if check.to_le_bytes() != r[74..] {
                return Err("CRC Bluetooth inválido".into());
            }
            ("Bluetooth", r[54])
        }
        (78, Some(1)) => return Err("Bluetooth básico · sin nivel".into()),
        _ => return Err("Informe DualSense desconocido".into()),
    };
    let level = b & 15;
    let state = match b >> 4 {
        2 => {
            return Ok(Reading {
                name: "DualSense".into(),
                link,
                state: "carga completa",
                percent: Some(100),
                estimated: false,
                detail: "Estado del mando".into(),
            });
        }
        0 => "en batería",
        1 => "cargando",
        _ => return Err("Estado de carga desconocido".into()),
    };
    if level > 10 {
        return Err("Nivel inválido".into());
    }
    let estimate = (level * 10 + 5).min(100);
    Ok(Reading {
        name: "DualSense".into(),
        link,
        state,
        percent: Some(estimate),
        estimated: true,
        detail: format!("Nivel {level}/10 · por tramos"),
    })
}

pub fn read(ch: &Channel, enhanced: bool) -> Result<Reading, String> {
    read_reports(
        enhanced,
        |timeout| ch.receive(timeout),
        || ch.request_dualsense_reports(),
    )
}

fn read_reports(
    enhanced: bool,
    mut receive: impl FnMut(Duration) -> Result<Vec<u8>, String>,
    request: impl FnOnce() -> Result<(), String>,
) -> Result<Reading, String> {
    let first = receive(Duration::from_millis(1200))?;
    if !enhanced || first.len() != 78 || first[0] != 0x01 {
        return decode(&first);
    }
    request().map_err(|e| format!("Bluetooth · consulta fallida ({e})"))?;
    // Basic input can still be queued after the feature read. A successful
    // request alone never establishes the battery level or the new mode.
    let deadline = Instant::now() + Duration::from_millis(900);
    for _ in 0..96 {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let r = receive(remaining)?;
        match (r.len(), r.first()) {
            (78, Some(0x01)) => continue,
            (78, Some(0x31)) => return decode(&r),
            _ => return Err("Informe Bluetooth inesperado".into()),
        }
    }
    Err("Bluetooth sigue en modo básico".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn basic() -> Vec<u8> {
        let mut r = vec![0; 78];
        r[0] = 1;
        r
    }
    fn full() -> Vec<u8> {
        let mut r = vec![0; 78];
        r[0] = 0x31;
        r[54] = 7;
        let check = crc(std::iter::once(0xa1).chain(r[..74].iter().copied()));
        r[74..].copy_from_slice(&check.to_le_bytes());
        r
    }
    #[test]
    fn basic_to_full_skips_stale_frames() {
        let mut frames = [basic(), basic(), basic(), full()].into_iter();
        let mut requested = false;
        let reading = read_reports(
            true,
            |_| Ok(frames.next().unwrap()),
            || {
                requested = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(requested && reading.estimated);
        assert_eq!(reading.link, "Bluetooth");
        assert_eq!(reading.percent, Some(75));
    }
    #[test]
    fn passive_usb_and_already_full_never_request() {
        let mut usb = vec![0; 64];
        usb[0] = 1;
        for (enabled, frame, valid) in [
            (true, usb, true),
            (true, full(), true),
            (false, basic(), false),
            (false, full(), true),
            (true, vec![0; 78], false),
        ] {
            assert_eq!(
                read_reports(enabled, |_| Ok(frame.clone()), || panic!()).is_ok(),
                valid
            );
        }
    }
    #[test]
    fn failed_transition_has_no_percentage() {
        let mut corrupt = full();
        corrupt[54] ^= 1;
        let mut frames = [basic(), corrupt].into_iter();
        assert!(read_reports(true, |_| Ok(frames.next().unwrap()), || Ok(())).is_err());
        assert!(read_reports(true, |_| Ok(basic()), || Err("denegado".into())).is_err());
        let mut count = 0;
        assert!(
            read_reports(
                true,
                |_| {
                    count += 1;
                    Ok(basic())
                },
                || Ok(())
            )
            .is_err()
        );
        assert!(count <= 97);
    }
    #[test]
    fn usb() {
        let mut r = [0; 64];
        r[0] = 1;
        r[53] = 0x13;
        assert!(decode(&r).unwrap().to_string().contains("≈35%"));
        for code in [0x0b, 0x30, 0xff] {
            r[53] = code;
            assert!(decode(&r).is_err())
        }
        r[53] = 0x20;
        assert!(decode(&r).unwrap().to_string().contains("completa"));
        assert!(decode(&r[..63]).is_err());
    }
    #[test]
    fn bluetooth() {
        assert_eq!(crc(*b"123456789"), 0xcbf43926);
        let mut r = [0; 78];
        r[0] = 0x31;
        r[54] = 7;
        let c = crc(std::iter::once(0xa1).chain(r[..74].iter().copied()));
        r[74..].copy_from_slice(&c.to_le_bytes());
        assert!(decode(&r).unwrap().to_string().contains("≈75%"));
        r[54] ^= 1;
        assert!(decode(&r).is_err());
        r[0] = 1;
        assert!(decode(&r).is_err());
    }
}
