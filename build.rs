use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=device-monitor.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=WindowsSdkVerBinPath");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join(r"Windows Kits\10\bin");
    let rc = env::var_os("WindowsSdkVerBinPath")
        .map(PathBuf::from)
        .map(|v| v.join(r"x64\rc.exe"))
        .filter(|p| p.is_file())
        .or_else(|| {
            fs::read_dir(&sdk)
                .ok()?
                .flatten()
                .map(|v| v.path().join(r"x64\rc.exe"))
                .filter(|p| p.is_file())
                .max()
        })
        .expect("Falta rc.exe del SDK de Windows x64");
    let version = env!("CARGO_PKG_VERSION");
    let parts = version.replace('.', ",");
    let script = format!(
        r#"
101 ICON "device-monitor.ico"
1 VERSIONINFO
 FILEVERSION {parts},0
 PRODUCTVERSION {parts},0
 FILEOS 0x40004
 FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Device Monitor\0"
   VALUE "FileVersion", "{version}\0"
   VALUE "InternalName", "device-monitor\0"
   VALUE "OriginalFilename", "device-monitor.exe\0"
   VALUE "ProductName", "Device Monitor\0"
   VALUE "ProductVersion", "{version}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409,1200
 END
END
"#
    );
    fs::copy("device-monitor.ico", out.join("device-monitor.ico")).unwrap();
    fs::write(out.join("device-monitor.rc"), script).unwrap();
    let status = Command::new(rc)
        .current_dir(&out)
        .args(["/nologo", "/fo", "device-monitor.res", "device-monitor.rc"])
        .status()
        .expect("No se pudo ejecutar rc.exe");
    assert!(status.success(), "Error de compilación de recursos");
    println!(
        "cargo:rustc-link-arg={}",
        out.join("device-monitor.res").display()
    );
}
