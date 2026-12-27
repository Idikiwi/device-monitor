//! Cloud II Wireless. Only the battery level query (BB 02) is implemented.
use crate::{
    reading::Reading,
    win::{Caps, Channel},
};
use std::time::{Duration, Instant};

const KINGSTON: (u16, u16) = (0x0951, 0x1718);
const HP: (u16, u16) = (0x03f0, 0x0696);
const HP_REV: (u16, u16) = (0x03f0, 0x018b);
pub const IDS: &[(u16, u16)] = &[KINGSTON, HP, HP_REV];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Kingston,
    Hp,
}

impl Protocol {
    pub fn identify(ids: (u16, u16), caps: Caps) -> Option<Self> {
        // Windows exposes the longest report in each direction, including its ID.
        match (ids, caps.page, caps.usage, caps.input, caps.output) {
            (KINGSTON, 0xff13, 1, 8..=64, 62 | 64) => Some(Self::Kingston),
            (HP | HP_REV, 0xff90, 0x0303, 20..=64, 20 | 52 | 64) => Some(Self::Hp),
            _ => None,
        }
    }

    pub fn battery_request(self, size: u16) -> Result<Vec<u8>, String> {
        let prefix: &[u8] = match (self, size) {
            (Self::Hp, 20 | 52 | 64) => &[6, 0xff, 0xbb, 2],
            (Self::Kingston, 62 | 64) => &[
                6, 0, 2, 0, 0x9a, 0, 0, 0x68, 0x4a, 0x8e, 0x0a, 0, 0, 0, 0xbb, 2,
            ],
            _ => return Err("Formato de salida HyperX incompatible".into()),
        };
        let mut packet = vec![0; usize::from(size)];
        packet[..prefix.len()].copy_from_slice(prefix);
        Ok(packet)
    }

    fn percentage(self, report: &[u8]) -> Result<Option<u8>, String> {
        let header = match self {
            Self::Kingston => [0x0b, 0, 0xbb, 2],
            Self::Hp => [6, 0xff, 0xbb, 2],
        };
        if !report.starts_with(&header) {
            return Ok(None);
        }
        // On HP the outgoing packet has the same header. A zero-filled
        // payload cannot distinguish an echo from a genuine empty battery.
        if self == Self::Hp && report[4..].iter().all(|&b| b == 0) {
            return Ok(None);
        }
        match report.get(7) {
            Some(&n @ 0..=100) => Ok(Some(n)),
            _ => Err("Nivel HyperX no válido".into()),
        }
    }
}

pub fn read(channel: &Channel) -> Result<Reading, String> {
    let protocol = channel.query_cloud_ii()?;
    let end = Instant::now() + Duration::from_secs(1);
    // Events (mute, volume, etc.) may arrive while the request is pending.
    for _ in 0..32 {
        let Some(remaining) = end.checked_duration_since(Instant::now()) else {
            break;
        };
        let report = channel.receive(remaining)?;
        if let Some(n) = protocol.percentage(&report)? {
            return Ok(Reading {
                name: "HyperX Cloud II Wireless".into(),
                link: "Receptor USB",
                state: "nivel HID",
                percent: Some(n),
                estimated: false,
                detail: format!("HyperX · {protocol:?} · nivel informado por HID"),
            });
        }
    }
    Err("Sin respuesta de batería HyperX".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_receiver_collections() {
        for (ids, page, usage, input, output, protocol) in [
            (KINGSTON, 0xff13, 1, 64, 62, Protocol::Kingston),
            (HP, 0xff90, 0x303, 20, 52, Protocol::Hp),
            (HP_REV, 0xff90, 0x303, 20, 20, Protocol::Hp),
        ] {
            let mut caps = Caps::default();
            caps.page = page;
            caps.usage = usage;
            caps.input = input;
            caps.output = output;
            assert_eq!(Protocol::identify(ids, caps), Some(protocol));
            assert!(Protocol::identify((0x03f0, 0x0995), caps).is_none());
            caps.page = 0x0c;
            assert!(Protocol::identify(ids, caps).is_none());
            caps.page = page;
            caps.output = 16;
            assert!(Protocol::identify(ids, caps).is_none());
            caps.output = output;
            caps.input = 7;
            assert!(Protocol::identify(ids, caps).is_none());
        }
    }
    #[test]
    fn queries_are_fixed_and_padded() {
        for (p, size, pos) in [(Protocol::Kingston, 62, 14), (Protocol::Hp, 52, 2)] {
            let bytes = p.battery_request(size).unwrap();
            assert_eq!(bytes.len(), usize::from(size));
            assert_eq!(bytes[0], 6);
            assert_eq!(&bytes[pos..pos + 2], &[0xbb, 2]);
            assert!(bytes[pos + 2..].iter().all(|&b| b == 0));
            assert!(p.battery_request(2).is_err());
        }
    }
    #[test]
    fn reject_unrelated_short_and_invalid_reports() {
        for (p, id, flag) in [(Protocol::Kingston, 11, 0), (Protocol::Hp, 6, 255)] {
            let mut report = [id, flag, 0xbb, 2, 0, 0x0e, 0x90, 0];
            if p == Protocol::Hp {
                assert_eq!(p.percentage(&p.battery_request(52).unwrap()), Ok(None))
            }
            assert!(p.percentage(&report[..7]).is_err());
            for n in 0..=255 {
                report[7] = n;
                if n <= 100 {
                    assert_eq!(p.percentage(&report).unwrap(), Some(n))
                } else {
                    assert!(p.percentage(&report).is_err())
                }
            }
            for i in 0..4 {
                let mut other = report;
                other[i] ^= 1;
                assert_eq!(p.percentage(&other), Ok(None));
            }
        }
    }
}
