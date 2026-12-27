use crate::win::Kind;

pub struct Reading {
    pub name: String,
    pub link: &'static str,
    pub state: &'static str,
    pub percent: Option<u8>,
    pub estimated: bool,
    pub detail: String,
}
impl Reading {
    pub fn value(&self) -> String {
        match self.percent {
            Some(n) if self.estimated => format!("≈{n}%"),
            Some(n) => format!("{n}%"),
            None => "—".into(),
        }
    }
}
impl std::fmt::Display for Reading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} · {} · {} · {} · {}",
            self.name,
            self.link,
            self.value(),
            self.state,
            self.detail
        )
    }
}
pub const DEVICES: [(Kind, &str); 4] = [
    (Kind::Receiver, "Mouse LIGHTSPEED"),
    (Kind::Headset, "PRO X Wireless"),
    (Kind::Pad, "DualSense"),
    (Kind::HyperX, "HyperX Cloud II Wireless"),
];
pub type Snapshot = Vec<(Kind, Result<Reading, String>)>;
