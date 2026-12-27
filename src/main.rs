#![windows_subsystem = "windows"]
mod reading;
mod ui;
use reading::{DEVICES, Snapshot};
mod ghub;
mod hid;
mod hyperx;
mod logitech;
mod pad;
mod win;
use std::{
    env, thread,
    time::{Duration, Instant},
};
use win::{Device, Kind};

fn scan(trace: bool, include: impl Fn(Kind) -> bool, enhanced: bool) -> Result<Snapshot, String> {
    let mut results = Vec::with_capacity(DEVICES.len());
    let mut devices = Vec::with_capacity(DEVICES.len());
    let interfaces = hid::interfaces()?;
    for result in hid::paths(&interfaces).filter_map(|path| Device::inspect(path, &include)) {
        match result {
            Ok(d) => {
                let c = d.caps;
                if trace {
                    println!(
                        "  {:?} {:04X}:{:04X} uso={:04X}:{:04X} entrada={} salida={} feature={}",
                        d.kind, d.ids.0, d.ids.1, c.page, c.usage, c.input, c.output, c.feature
                    );
                }
                if d.supported() {
                    devices.push(d)
                }
            }
            Err(e) => eprintln!("Descriptor: {e}"),
        }
    }
    drop(interfaces);
    for (kind, _) in DEVICES {
        if !include(kind) {
            continue;
        }
        let reading = match Device::select(&devices, kind) {
            Ok(d) => {
                if trace && kind == Kind::Pad {
                    let link = if d.caps.input == 64 {
                        "USB"
                    } else {
                        "Bluetooth"
                    };
                    println!("  DualSense · conexión seleccionada: {link}");
                }
                d.open().and_then(|ch| match kind {
                    Kind::Pad => pad::read(&ch, enhanced),
                    Kind::HyperX => hyperx::read(&ch),
                    _ => logitech::read(&ch, kind, trace),
                })
            }
            Err(reason) => Err(reason.into()),
        };
        results.push((kind, reading));
    }
    Ok(results)
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn AttachConsole(pid: u32) -> i32;
}

fn main() -> Result<(), String> {
    if env::args().len() == 1 {
        return ui::run();
    }
    // ATTACH_PARENT_PROCESS preserves the command-line diagnostics.
    unsafe {
        AttachConsole(u32::MAX);
    }
    let mut only = None;
    let mut watch = false;
    let mut remaining = None;
    let mut trace = false;
    let mut enhanced = true;
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--watch" => watch = true,
            "--once" => watch = false,
            s if s.starts_with("--watch=") => {
                remaining = Some(
                    s[8..]
                        .parse::<std::num::NonZeroU32>()
                        .map_err(|_| "Se requiere un número de lecturas positivo")?
                        .get(),
                );
                watch = true;
            }
            "--diagnostico" => trace = true,
            "--pasivo" => enhanced = false,
            "--hyperx" => only = Some(Kind::HyperX),
            "--mouse" => only = Some(Kind::Receiver),
            "--audifonos" => only = Some(Kind::Headset),
            "--dualsense" => only = Some(Kind::Pad),
            "--help" => {
                println!(
                    "device-monitor [--diagnostico] [--pasivo] [--once | --watch | --watch=N] [--mouse | --audifonos | --hyperx | --dualsense]"
                );
                return Ok(());
            }
            _ => return Err("Opción desconocida, usa --help".into()),
        }
    }
    let start = Instant::now();
    loop {
        if watch {
            println!("\n+{} s · Ctrl+C para terminar", start.elapsed().as_secs())
        }
        let result = scan(trace, |kind| only.is_none_or(|k| k == kind), enhanced).map(|rows| {
            for (kind, row) in rows {
                match row {
                    Ok(r) => println!("{r}"),
                    Err(e) => println!("{kind:?} · Sin datos ({e})"),
                }
            }
        });
        if !watch {
            return result;
        }
        if let Err(e) = result {
            eprintln!("Sin datos: {e}")
        }
        if let Some(n) = &mut remaining {
            *n -= 1;
            if *n == 0 {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_secs(30));
    }
}
