#[link(name = "cfgmgr32")]
unsafe extern "system" {
    fn CM_Get_Device_Interface_List_SizeW(
        len: *mut u32,
        class: *const [u32; 4],
        id: *const u16,
        flags: u32,
    ) -> u32;
    fn CM_Get_Device_Interface_ListW(
        class: *const [u32; 4],
        id: *const u16,
        buf: *mut u16,
        len: u32,
        flags: u32,
    ) -> u32;
}

pub fn interfaces() -> Result<Vec<u16>, String> {
    // GUID_DEVINTERFACE_HID in Windows little-endian memory order.
    let guid = [0x4d1e55b2, 0x11cf_f16f, 0x1100_cb88, 0x3000_0011];
    for _ in 0..3 {
        let mut n = 0;
        // Use the same GUID and present-device filter for both calls.
        let status =
            unsafe { CM_Get_Device_Interface_List_SizeW(&mut n, &guid, std::ptr::null(), 0) };
        if status != 0 {
            return Err(format!("Error de Configuration Manager {status:#x}"));
        }
        if !(1..=1_048_576).contains(&n) {
            return Err("Tamaño de lista HID inválido".into());
        }
        let mut buf = vec![0u16; n as usize];
        // SAFETY: aligned 16-byte GUID, null device filter and n writable UTF-16 units.
        let status = unsafe {
            CM_Get_Device_Interface_ListW(&guid, std::ptr::null(), buf.as_mut_ptr(), n, 0)
        };
        if status == 0x1a {
            // CR_BUFFER_SMALL after a hotplug
            continue;
        }
        if status != 0 {
            return Err(format!("Error de Configuration Manager {status:#x}"));
        }
        return Ok(buf);
    }
    Err("La lista HID cambió durante la detección".into())
}

pub fn paths(buf: &[u16]) -> impl Iterator<Item = String> + '_ {
    buf.split(|v| *v == 0)
        .take_while(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
}

#[test]
fn paths_stop_at_double_nul() {
    let raw: Vec<_> = "a\0b\0\0unused".encode_utf16().collect();
    assert!(paths(&raw).eq(["a", "b"]));
    assert_eq!(paths(&[0]).next(), None);
}
