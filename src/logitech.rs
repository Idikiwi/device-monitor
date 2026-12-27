use crate::reading::Reading;
use crate::win::{Channel, Kind};
use std::time::{Duration, Instant};

// A receiver can report this vendor error when the headset sleeps, but
// the code alone does not distinguish sleep from other internal failures.
pub const LOGITECH_ERROR: &str = "HID++ error 0x05";

struct Reader<'a> {
    ch: &'a Channel,
    address: u8,
    trace: bool,
}

fn request(address: u8, index: u8, function: u8, params: [u8; 2]) -> [u8; 20] {
    let mut r = [0; 20];
    r[..6].copy_from_slice(&[
        0x11,
        address,
        index,
        (function << 4) | 0x0d,
        params[0],
        params[1],
    ]);
    r
}
fn reply(q: &[u8; 20], r: &[u8]) -> Result<Option<[u8; 16]>, String> {
    if r.len() != 20 || r[..2] != q[..2] {
        return Ok(None);
    }
    if r[2] == 0xff && r[3..5] == q[2..4] {
        return Err(match r[5] {
            0x05 => LOGITECH_ERROR.into(),
            code => format!("HID++ error 0x{code:02X}"),
        });
    }
    if r[2..4] != q[2..4] {
        return Ok(None);
    }
    let mut data = [0; 16];
    data.copy_from_slice(&r[4..]);
    Ok(Some(data))
}

impl Reader<'_> {
    fn query(&self, index: u8, function: u8, params: [u8; 2]) -> Result<[u8; 16], String> {
        let req = request(self.address, index, function, params);
        if self.trace {
            println!(
                "  HID++ dirección {:02X}, índice {index:02X}, función {function}, parámetros {:02X?}",
                self.address, params
            )
        }
        self.ch.send(req)?;
        let until = Instant::now() + Duration::from_millis(850);
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            if let Some(data) = reply(&req, &self.ch.receive(left)?)? {
                return Ok(data);
            }
        }
        Err("Sin respuesta coincidente".into())
    }
    fn lookup(&self, feature: u16) -> Result<Option<u8>, String> {
        let index = self.query(0, 0, feature.to_be_bytes())?[0];
        if self.trace {
            println!("  Función {feature:04X} → índice {index:02X}")
        }
        match index {
            0 => Ok(None),
            0xff => Err("Índice reservado".into()),
            _ => Ok(Some(index)),
        }
    }
    fn name(&self) -> Result<String, String> {
        let Some(i) = self.lookup(5)? else {
            return Err("No anuncia nombre".into());
        };
        let n = self.query(i, 0, [0; 2])?[0] as usize;
        if !(1..=64).contains(&n) {
            return Err("Longitud de nombre inválida".into());
        }
        let mut bytes = Vec::new();
        for off in (0..n).step_by(16) {
            bytes.extend_from_slice(&self.query(i, 1, [off as u8, 0])?);
        }
        let name = String::from_utf8_lossy(&bytes[..n])
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>();
        Ok(name)
    }
    fn mouse(&self) -> Result<Reading, String> {
        let name = self
            .name()
            .unwrap_or_else(|_| "LIGHTSPEED · posición 1".into());
        if self.trace {
            println!("  Dispositivo: {name}")
        }
        if let Some(i) = self.lookup(0x1004)? {
            let caps = self.query(i, 0, [0; 2])?;
            let status = self.query(i, 1, [0; 2])?;
            let (percent, level) = unified(caps[1], status[0], status[1])?;
            return Ok(mouse(
                name,
                percent,
                state(status[2]),
                format!("HID++ 1004 · {level}"),
            ));
        }
        if let Some(i) = self.lookup(0x1000)? {
            let status = self.query(i, 0, [0; 2])?;
            if (1..=100).contains(&status[0]) {
                return Ok(mouse(
                    name,
                    Some(status[0]),
                    state(status[2]),
                    "HID++ 1000 · reportado".into(),
                ));
            }
        }
        if let Some(i) = self.lookup(0x1001)? {
            let mv = voltage(&self.query(i, 0, [0; 2])?)?;
            return Ok(mouse(
                name,
                None,
                "sin porcentaje",
                format!("HID++ 1001 · {mv} mV"),
            ));
        }
        Err("Sin función de batería compatible".into())
    }
    fn headset(&self) -> Result<Reading, String> {
        let adc = self.lookup(0x1f20)?.ok_or("No anuncia medición ADC 1F20")?;
        let r = self.query(adc, 0, [0; 2])?;
        let mv = voltage(&r)?;
        let (percent, state, source) = match r[2] {
            1 => discharge(mv, crate::ghub::discharge(mv)),
            3 => (None, "cargando", "sin estimación en carga"),
            7 => (Some(100), "carga completa", "estado de carga"),
            _ => return Err("Estado ADC desconocido".into()),
        };
        Ok(Reading {
            name: "PRO X Wireless".into(),
            link: "Receptor USB",
            state,
            percent,
            estimated: r[2] == 1,
            detail: format!("{mv} mV · {source} · HID++ 1F20"),
        })
    }
}

fn mouse(name: String, percent: Option<u8>, state: &'static str, detail: String) -> Reading {
    Reading {
        name,
        link: "LIGHTSPEED",
        state,
        percent,
        estimated: false,
        detail,
    }
}
fn discharge(mv: u16, model: Option<u8>) -> (Option<u8>, &'static str, &'static str) {
    match model {
        Some(n) => (Some(n), "en batería", "curva local G HUB"),
        None => match estimate(mv) {
            Some(n) => (Some(n as u8), "en batería", "curva alternativa"),
            None => (None, "en batería", "fuera de calibración"),
        },
    }
}

fn voltage(data: &[u8; 16]) -> Result<u16, String> {
    let mv = u16::from_be_bytes([data[0], data[1]]);
    if !(2500..=4500).contains(&mv) {
        return Err("Voltaje ausente o inválido".into());
    }
    Ok(mv)
}
fn state(code: u8) -> &'static str {
    match code {
        0 => "en batería",
        1 | 2 => "cargando",
        3 => "carga completa",
        _ => "estado desconocido",
    }
}
fn unified(flags: u8, pct: u8, level: u8) -> Result<(Option<u8>, &'static str), String> {
    if flags & 2 != 0 {
        if pct > 100 {
            return Err("Porcentaje inválido".into());
        }
        return Ok((Some(pct), "reportado"));
    }
    let label = match level {
        1 => "crítico",
        2 => "bajo",
        4 => "bueno",
        8 => "lleno",
        _ => return Err("Nivel no disponible".into()),
    };
    Ok((None, label))
}

fn estimate(mv: u16) -> Option<u32> {
    // G PRO X Wireless reference points, see README. No extrapolation.
    let points: [(u32, u32); 6] = [
        (3320, 0),
        (3670, 5),
        (3740, 20),
        (3780, 30),
        (3830, 50),
        (4150, 100),
    ];
    let x = u32::from(mv);
    for pair in points.windows(2) {
        let (a, low) = pair[0];
        let (b, high) = pair[1];
        if (a..=b).contains(&x) {
            return Some(low + ((x - a) * (high - low) + (b - a) / 2) / (b - a));
        }
    }
    None
}
pub fn read(ch: &Channel, kind: Kind, trace: bool) -> Result<Reading, String> {
    match kind {
        Kind::Receiver => Reader {
            ch,
            address: 1,
            trace,
        }
        .mouse(),
        Kind::Headset => Reader {
            ch,
            address: 0xff,
            trace,
        }
        .headset(),
        Kind::Pad | Kind::HyperX => Err("No es Logitech".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn correlation() {
        let q = request(1, 0, 0, [0x10, 4]);
        assert_eq!(q[..6], [0x11, 1, 0, 13, 16, 4]);
        assert_eq!(q[6..], [0; 14]);
        let mut r = q;
        r[4] = 6;
        assert_eq!(reply(&q, &r).unwrap().unwrap()[0], 6);
        for i in 0..4 {
            let mut other = r;
            other[i] ^= 1;
            assert_eq!(reply(&q, &other).unwrap(), None)
        }
        assert_eq!(reply(&q, &r[..7]).unwrap(), None);
        r[2..6].copy_from_slice(&[0xff, 0, 13, 9]);
        assert!(reply(&q, &r).is_err());
    }
    #[test]
    fn levels() {
        assert_eq!(unified(1, 0, 4).unwrap(), (None, "bueno"));
        assert!(unified(3, 101, 0).is_err());
        assert_eq!(unified(3, 0, 1).unwrap(), (Some(0), "reportado"));
        assert!(voltage(&[0; 16]).is_err());
    }
    #[test]
    fn headset_error_then_valid_reading() {
        let req = request(0xff, 6, 0, [0; 2]);
        let mut response = [0; 20];
        response[..6].copy_from_slice(&[0x11, 0xff, 0xff, 6, 0x0d, 0x05]);
        assert_eq!(reply(&req, &response), Err(LOGITECH_ERROR.into()));
        response[4] = 0x0e;
        assert_eq!(reply(&req, &response), Ok(None));
        let mut valid = req;
        valid[4..7].copy_from_slice(&[0x0f, 0x79, 1]);
        assert_eq!(voltage(&reply(&req, &valid).unwrap().unwrap()), Ok(3961));
    }
    #[test]
    fn headset_query() {
        let req = request(0xff, 6, 0, [0; 2]);
        assert_eq!(&req[..4], &[0x11, 0xff, 6, 0x0d]);
        assert_eq!(req[4..], [0; 16]);
        let mut answer = req;
        answer[4..7].copy_from_slice(&[0x0e, 0xf6, 1]);
        assert_eq!(
            voltage(&reply(&req, &answer).unwrap().unwrap()).unwrap(),
            3830
        );
    }
    #[test]
    fn model_priority() {
        assert_eq!(discharge(3760, Some(28)).0, Some(28));
        assert_eq!(discharge(3760, None).0, Some(25));
        assert_eq!(discharge(4200, None).0, None);
    }
    #[test]
    fn calibration() {
        assert_eq!(estimate(3830), Some(50));
        assert_eq!(estimate(3760), Some(25));
        assert_eq!(estimate(3319), None);
        assert_eq!(estimate(4151), None);
        for x in 3320..4150 {
            assert!(estimate(x) <= estimate(x + 1))
        }
    }
}
