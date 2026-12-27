//! Optional, read-only discharge model for the original PRO X Wireless.
use std::{fs::File, io::Read, path::Path};

fn read(path: &Path, text: &mut String) -> Option<()> {
    const LIMIT: u64 = 1_048_576;
    let file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len > LIMIT {
        return None;
    }
    text.clear();
    text.reserve_exact(len as usize + 64);
    file.take(LIMIT + 1).read_to_string(text).ok()?;
    (text.len() as u64 <= LIMIT).then_some(())
}

fn build(manifest: &str) -> Option<&str> {
    let (_, value) = manifest.split_once("\"buildId\"")?;
    let id = value
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?
        .split_once('"')?
        .0;
    (!id.is_empty() && id.len() <= 12 && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

pub fn discharge(mv: u16) -> Option<u8> {
    let root = Path::new(r"C:\ProgramData\LGHUB");
    let mut text = String::new();
    read(&root.join("current.json"), &mut text)?;
    let path = root
        .join("depots")
        .join(build(&text)?)
        .join("pro_headset")
        .join("pro_x_wireless_headset_battery.xml");
    read(&path, &mut text)?;
    from_model(&text, mv)
}

#[derive(Default)]
struct Bin {
    voltage: u16,
    sum: f64,
    count: u32,
}

impl Bin {
    fn include(&mut self, voltage: u16, used: f64) {
        if self.voltage != voltage {
            *self = Self {
                voltage,
                ..Self::default()
            };
        }
        self.sum += used;
        self.count += 1;
    }

    fn average(&self) -> f64 {
        self.sum / f64::from(self.count)
    }
}

fn from_model(xml: &str, mv: u16) -> Option<u8> {
    let (_, model) = xml.split_once(r#"<powermodel vid="0x46d" pid="0x0aba">"#)?;
    let section = model
        .split_once(r#"<discharge format="default">"#)?
        .1
        .split_once("</discharge>")?
        .0;
    let data = section
        .trim()
        .strip_prefix("<![CDATA[")?
        .strip_suffix("]]>")?;
    // Rows contain elapsed minutes, loaded voltage (V), and cumulative mAh used.
    // Average repeated voltages and interpolate between adjacent mV bins.
    // Only the nearest bins on each side can contribute, even for unordered rows.
    let (mut lower, mut upper) = (Bin::default(), Bin::default());
    let (mut min, mut max) = (u16::MAX, 0);
    let (mut minutes, mut total) = (0., 0.);
    for line in data.trim().lines() {
        let mut cols = line.split(',');
        let t = cols.next()?.trim().parse::<f64>().ok()?;
        let v = cols.next()?.trim().parse::<f64>().ok()?;
        let used = cols.next()?.trim().parse::<f64>().ok()?;
        if cols.next().is_some()
            || !t.is_finite()
            || t <= minutes
            || !(2.5..=4.5).contains(&v)
            || !used.is_finite()
            || used <= total
            || used > 10000.
        {
            return None;
        }
        minutes = t;
        total = used;
        let voltage = (v * 1000.).round() as u16;
        min = min.min(voltage);
        max = max.max(voltage);
        if voltage <= mv && (lower.count == 0 || voltage >= lower.voltage) {
            lower.include(voltage, used);
        }
        if voltage >= mv && (upper.count == 0 || voltage <= upper.voltage) {
            upper.include(voltage, used);
        }
    }
    if min > 3500 || max < 4000 || lower.count == 0 || upper.count == 0 {
        return None;
    }
    let (lo, hi) = (lower.voltage, upper.voltage);
    let (low, high) = (lower.average(), upper.average());
    let used = if hi == lo {
        low
    } else {
        low + (high - low) * f64::from(mv - lo) / f64::from(hi - lo)
    };
    Some(((1. - used / total) * 100.).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<powermodel vid="0x46d" pid="0x0aba"><battery><discharge format="default"><![CDATA[
1,4.100,10
2,4.000,100
3,4.000,200
4,3.400,1000
]]></discharge></battery></powermodel>"#;
    #[test]
    fn interpolation() {
        assert_eq!(from_model(XML, 4000), Some(85));
        assert_eq!(from_model(XML, 4050), Some(92));
        assert_eq!(from_model(XML, 3400), Some(0));
        assert_eq!(from_model(XML, 4200), None);
        assert_eq!(from_model(XML, 3300), None);
    }
    #[test]
    fn non_monotonic_voltage() {
        let xml = XML.replace("3,4.000,200", "3,3.990,120\n3.5,4.000,200");
        assert_eq!(from_model(&xml, 4000), Some(85));
        assert_eq!(from_model(&xml, 3995), Some(87));
        assert_eq!(from_model(&xml.replace("3.400", "3.900"), 4000), None);
    }
    #[test]
    fn malformed() {
        for broken in [
            XML.replace("0aba", "0abb"),
            XML.replace("4.100", "NaN"),
            XML.replace("200", "79"),
            XML.replace("]]>", ""),
            XML.replace("discharge", "charging"),
        ] {
            assert_eq!(from_model(&broken, 4000), None)
        }
    }
    #[test]
    fn numeric_id() {
        assert_eq!(build(r#"{"buildId": "123"}"#), Some("123"));
        assert_eq!(build(r#"{"buildId": "../123"}"#), None);
        assert_eq!(build(""), None);
    }
}
