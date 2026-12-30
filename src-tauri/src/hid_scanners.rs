use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use crate::carts::{self, CartStore};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedHidDevice {
    pub device_code: String,
    pub vid: Option<String>,
    pub pid: Option<String>,
    pub instance_id: String,
    pub manufacturer: Option<String>,
    pub product_name: Option<String>,
    pub serial_number: Option<String>,
    pub likely_scanner: bool,
    pub device_kind_label: String,
    pub display_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedUsbDeviceDto {
    pub device_code: String,
    pub vid: Option<String>,
    pub pid: Option<String>,
    pub instance_id: String,
    pub manufacturer: Option<String>,
    pub product_name: Option<String>,
    pub serial_number: Option<String>,
    pub likely_scanner: bool,
    pub device_kind_label: String,
    pub display_label: String,
    pub already_linked: bool,
    pub linked_scanner_id: Option<String>,
    pub linked_scanner_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanFeedbackEvent {
    pub scanner_id: String,
    pub scanner_name: String,
    pub code: String,
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingDetectedEvent {
    pub device_code: String,
    pub vid: Option<String>,
    pub pid: Option<String>,
    pub scanned_sample: String,
}

#[derive(Default)]
pub struct HidScannerState {
    pub connected_devices: Mutex<HashMap<String, ConnectedHidDevice>>,
    pub pairing_mode: AtomicBool,
}

impl HidScannerState {
    pub fn connected_codes_set(&self) -> HashSet<String> {
        self.connected_devices
            .lock()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn connected_list(&self) -> Vec<ConnectedHidDevice> {
        let mut items: Vec<ConnectedHidDevice> = self
            .connected_devices
            .lock()
            .map(|map| map.values().cloned().collect())
            .unwrap_or_default();
        items.sort_by(|a, b| {
            b.likely_scanner
                .cmp(&a.likely_scanner)
                .then_with(|| a.display_label.cmp(&b.display_label))
        });
        items
    }

    pub fn replace_connected(&self, devices: Vec<ConnectedHidDevice>) {
        if let Ok(mut map) = self.connected_devices.lock() {
            map.clear();
            for dev in devices {
                map.insert(dev.device_code.clone(), dev);
            }
        }
    }

    pub fn set_pairing_mode(&self, enabled: bool) {
        self.pairing_mode.store(enabled, Ordering::Relaxed);
    }

    pub fn is_pairing_mode(&self) -> bool {
        self.pairing_mode.load(Ordering::Relaxed)
    }
}

/// Normalizes a Windows Raw Input device interface path into a stable PnP-style ID:
/// e.g. `\\?\HID#VID_0581&PID_0215&MI_00#b&77bcbdf&0&0000#{884b96c3-...}`
/// -> `HID\VID_0581&PID_0215&MI_00\B&77BCBDF&0&0000`
pub fn normalize_device_path(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        s = rest.to_string();
    } else if let Some(rest) = s.strip_prefix(r"\??\") {
        s = rest.to_string();
    }

    if let Some(idx) = s.find("#{") {
        s.truncate(idx);
    }

    s.replace('#', "\\").to_uppercase()
}

/// Extracts `(VID, PID, instance_id)` from a normalized device path.
pub fn parse_vid_pid(normalized: &str) -> (Option<String>, Option<String>, String) {
    let vid = extract_hex_tag(normalized, "VID_");
    let pid = extract_hex_tag(normalized, "PID_");
    let instance_id = normalized
        .rsplit('\\')
        .next()
        .unwrap_or(normalized)
        .to_string();
    (vid, pid, instance_id)
}

fn extract_hex_tag(haystack: &str, prefix: &str) -> Option<String> {
    let idx = haystack.find(prefix)?;
    let start = idx + prefix.len();
    let code: String = haystack[start..]
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    if code.is_empty() {
        None
    } else {
        Some(code)
    }
}

fn known_vendor_name(vid: &str) -> Option<(&'static str, bool)> {
    match vid {
        // Barcode scanners / POS readers
        "0581" => Some(("Lector de códigos USB", true)),
        "05E0" => Some(("Symbol / Zebra", true)),
        "0C2E" => Some(("Honeywell / Metrologic", true)),
        "05F9" => Some(("Datalogic", true)),
        "1EAB" => Some(("Newland", true)),
        "2DD6" => Some(("Netum / Eyoyo", true)),
        "13BA" => Some(("Lector USB", true)),
        "0483" => Some(("Lector USB (STMicro)", true)),
        "28E9" => Some(("Lector USB", true)),
        "0801" => Some(("MagTek", true)),
        "04B4" => Some(("Lector USB (Cypress)", true)),
        // PC keyboards & wireless receivers
        "046D" => Some(("Logitech", false)),
        "05AC" => Some(("Teclado / Receptor 2.4G", false)),
        "1532" => Some(("Razer", false)),
        "045E" => Some(("Microsoft", false)),
        "04F2" => Some(("Chicony", false)),
        "413C" => Some(("Dell", false)),
        "03F0" => Some(("HP", false)),
        "17EF" => Some(("Lenovo", false)),
        "0B05" => Some(("ASUS", false)),
        "1B1C" => Some(("Corsair", false)),
        "1038" => Some(("SteelSeries", false)),
        "0951" => Some(("HyperX", false)),
        "258A" => Some(("Teclado USB", false)),
        "320F" => Some(("Teclado USB", false)),
        _ => None,
    }
}

pub struct DeviceClassification {
    pub likely_scanner: bool,
    pub device_kind_label: String,
    pub display_label: String,
}

/// Classifies a USB HID device into scanner vs PC keyboard and builds a human-readable label.
pub fn classify_device(
    vid: &Option<String>,
    pid: &Option<String>,
    manufacturer: &Option<String>,
    product_name: &Option<String>,
    device_code: &str,
) -> DeviceClassification {
    let prod_lower = product_name
        .as_deref()
        .unwrap_or("")
        .to_lowercase();
    let mfg_lower = manufacturer
        .as_deref()
        .unwrap_or("")
        .to_lowercase();

    let name_hints_scanner = ["scan", "barcode", "pos", "reader", "lector", "2d", "1d"]
        .iter()
        .any(|kw| prod_lower.contains(kw) || mfg_lower.contains(kw));

    let vendor_info = vid.as_deref().and_then(known_vendor_name);

    let (likely_scanner, device_kind_label) = if name_hints_scanner {
        (true, "Posible scanner".to_string())
    } else if let Some((_, is_scanner_vendor)) = vendor_info {
        if is_scanner_vendor {
            (true, "Posible scanner".to_string())
        } else {
            (false, "Teclado / Receptor PC".to_string())
        }
    } else {
        (false, "Dispositivo USB HID".to_string())
    };

    let vid_pid_suffix = match (vid, pid) {
        (Some(v), Some(p)) => format!("{v}:{p}"),
        _ => String::new(),
    };

    let display_label = match (manufacturer.as_deref(), product_name.as_deref()) {
        (Some(mfg), Some(prod)) if !mfg.eq_ignore_ascii_case(prod) => {
            if prod_lower.contains(&mfg_lower) {
                prod.to_string()
            } else {
                format!("{mfg} · {prod}")
            }
        }
        (_, Some(prod)) => {
            if let Some((vendor, _)) = vendor_info {
                if prod_lower.contains(&vendor.to_lowercase()) {
                    prod.to_string()
                } else {
                    format!("{vendor} · {prod}")
                }
            } else {
                prod.to_string()
            }
        }
        (Some(mfg), None) => {
            if vid_pid_suffix.is_empty() {
                mfg.to_string()
            } else {
                format!("{mfg} ({vid_pid_suffix})")
            }
        }
        (None, None) => {
            if let Some((vendor, _)) = vendor_info {
                if vid_pid_suffix.is_empty() {
                    vendor.to_string()
                } else {
                    format!("{vendor} ({vid_pid_suffix})")
                }
            } else if !vid_pid_suffix.is_empty() {
                format!("Dispositivo USB ({vid_pid_suffix})")
            } else {
                device_code.to_string()
            }
        }
    };

    DeviceClassification {
        likely_scanner,
        device_kind_label,
        display_label,
    }
}

/// Routes a completed scan line from a physical device to its registered scanner cart.
/// Returns `None` if `device_code` is NOT linked to an active scanner (so regular keyboards are ignored).
pub fn dispatch_scanned_code(
    conn: &mut Connection,
    cart_store: &CartStore,
    device_code: &str,
    scanned_code: &str,
) -> Option<ScanFeedbackEvent> {
    let trimmed = scanned_code.trim();
    if trimmed.is_empty() {
        return None;
    }

    let scanner: Option<(String, String)> = conn
        .query_row(
            "SELECT id, name FROM scanner WHERE code = ?1 AND is_deleted = 0",
            [device_code],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();

    let (scanner_id, scanner_name) = scanner?;
    let upper = trimmed.to_uppercase();

    let (ok, message) = match upper.as_str() {
        "CMD:CERRAR" => match carts::checkout_cart(conn, cart_store, &scanner_id) {
            Ok(res) => (
                true,
                format!(
                    "{scanner_name}: venta cerrada por ${:.2}",
                    res.total_cents as f64 / 100.0
                ),
            ),
            Err(err) => (false, format!("{scanner_name}: {err}")),
        },
        "CMD:CANCELAR" => match carts::clear_cart(cart_store, &scanner_id) {
            Ok(()) => (true, format!("{scanner_name}: carrito cancelado.")),
            Err(err) => (false, format!("{scanner_name}: {err}")),
        },
        "CMD:QUITAR_ULTIMO" => match carts::remove_last_cart_item(cart_store, &scanner_id) {
            Ok(true) => (true, format!("{scanner_name}: último ítem quitado.")),
            Ok(false) => (false, format!("{scanner_name}: el carrito ya está vacío.")),
            Err(err) => (false, format!("{scanner_name}: {err}")),
        },
        _ => match carts::add_barcode_to_cart(conn, cart_store, &scanner_id, trimmed, None) {
            Ok(()) => (true, format!("{scanner_name}: escaneado '{trimmed}'.")),
            Err(err) => (false, format!("{scanner_name}: {err}")),
        },
    };

    Some(ScanFeedbackEvent {
        scanner_id,
        scanner_name,
        code: trimmed.to_string(),
        ok,
        message,
    })
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::ptr;
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    use tauri::{Emitter, Manager};

    use crate::db::Db;

    type Hwnd = isize;
    type Hinstance = isize;
    type Hrawinput = isize;
    type Hicon = isize;
    type Hcursor = isize;
    type Hbrush = isize;
    type Atom = u16;
    type Lresult = isize;
    type Wparam = usize;
    type Lparam = isize;

    const RIM_TYPEKEYBOARD: u32 = 1;
    const RIDI_DEVICENAME: u32 = 0x2000_0007;
    const RID_INPUT: u32 = 0x1000_0003;
    const RIDEV_INPUTSINK: u32 = 0x0000_0100;
    const RIDEV_DEVNOTIFY: u32 = 0x0000_2000;

    const WM_INPUT: u32 = 0x00FF;
    const WM_INPUT_DEVICE_CHANGE: u32 = 0x00FE;
    const HWND_MESSAGE: Hwnd = -3;

    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE_VALUE: isize = -1;
    const GUID_DEVINTERFACE_HID: &str = "{4d1e55b2-f16f-11cf-88cb-001111000030}";

    const RI_KEY_BREAK: u16 = 0x0001;
    const VK_RETURN: u16 = 0x0D;
    const VK_SHIFT: u16 = 0x10;
    const VK_LSHIFT: u16 = 0xA0;
    const VK_RSHIFT: u16 = 0xA1;

    #[repr(C)]
    struct RawInputDeviceList {
        h_device: isize,
        dw_type: u32,
    }

    #[repr(C)]
    struct RawInputDevice {
        us_usage_page: u16,
        us_usage: u16,
        dw_flags: u32,
        hwnd_target: Hwnd,
    }

    #[repr(C)]
    struct RawInputHeader {
        dw_type: u32,
        dw_size: u32,
        h_device: isize,
        w_param: usize,
    }

    #[repr(C)]
    struct RawKeyboard {
        make_code: u16,
        flags: u16,
        reserved: u16,
        v_key: u16,
        message: u32,
        extra_information: u32,
    }

    #[repr(C)]
    struct RawInputKeyboard {
        header: RawInputHeader,
        keyboard: RawKeyboard,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: Hicon,
        h_cursor: Hcursor,
        hbr_background: Hbrush,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: Wparam,
        l_param: Lparam,
        time: u32,
        pt: Point,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;

        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *mut c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: isize,
        ) -> isize;

        fn CloseHandle(h_object: isize) -> i32;
    }

    #[link(name = "hid")]
    unsafe extern "system" {
        fn HidD_GetManufacturerString(
            hid_device_object: isize,
            buffer: *mut c_void,
            buffer_length: u32,
        ) -> u8;

        fn HidD_GetProductString(
            hid_device_object: isize,
            buffer: *mut c_void,
            buffer_length: u32,
        ) -> u8;

        fn HidD_GetSerialNumberString(
            hid_device_object: isize,
            buffer: *mut c_void,
            buffer_length: u32,
        ) -> u8;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetRawInputDeviceList(
            p_raw_input_device_list: *mut RawInputDeviceList,
            pui_num_devices: *mut u32,
            cb_size: u32,
        ) -> u32;

        fn GetRawInputDeviceInfoW(
            h_device: isize,
            ui_command: u32,
            p_data: *mut c_void,
            pcb_size: *mut u32,
        ) -> u32;

        fn RegisterRawInputDevices(
            p_raw_input_devices: *const RawInputDevice,
            ui_num_devices: u32,
            cb_size: u32,
        ) -> i32;

        fn GetRawInputData(
            h_raw_input: Hrawinput,
            ui_command: u32,
            p_data: *mut c_void,
            pcb_size: *mut u32,
            cb_size_header: u32,
        ) -> u32;

        fn ToUnicode(
            w_virt_key: u32,
            w_scan_code: u32,
            lp_key_state: *const u8,
            pwsz_buff: *mut u16,
            cch_buff: i32,
            w_flags: u32,
        ) -> i32;

        fn RegisterClassW(lp_wnd_class: *const WndClassW) -> Atom;

        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            hwnd_parent: Hwnd,
            h_menu: isize,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;

        fn GetMessageW(
            lp_msg: *mut Msg,
            hwnd: Hwnd,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;

        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> Lresult;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, w_param: Wparam, l_param: Lparam) -> Lresult;
    }

    struct DeviceBuffer {
        text: String,
        shift_down: bool,
        last_key: Instant,
    }

    impl Default for DeviceBuffer {
        fn default() -> Self {
            Self {
                text: String::new(),
                shift_down: false,
                last_key: Instant::now(),
            }
        }
    }

    struct ListenerContext {
        app_handle: tauri::AppHandle,
        buffers: Mutex<HashMap<isize, DeviceBuffer>>,
        device_paths: Mutex<HashMap<isize, String>>,
    }

    static LISTENER_CTX: OnceLock<ListenerContext> = OnceLock::new();

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn get_raw_device_path(h_device: isize) -> Option<(String, String)> {
        if h_device == 0 {
            return None;
        }
        unsafe {
            let mut char_count: u32 = 0;
            let rc = GetRawInputDeviceInfoW(
                h_device,
                RIDI_DEVICENAME,
                ptr::null_mut(),
                &mut char_count,
            );
            if rc == u32::MAX || char_count == 0 {
                return None;
            }
            let mut buf: Vec<u16> = vec![0; char_count as usize];
            let written = GetRawInputDeviceInfoW(
                h_device,
                RIDI_DEVICENAME,
                buf.as_mut_ptr() as *mut c_void,
                &mut char_count,
            );
            if written == u32::MAX {
                return None;
            }
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let raw = String::from_utf16_lossy(&buf[..end]);
            let normalized = normalize_device_path(&raw);
            if normalized.is_empty() || normalized.starts_with("ROOT\\RDP_KBD") {
                None
            } else {
                Some((raw, normalized))
            }
        }
    }

    fn read_hid_string(
        handle: isize,
        getter: unsafe extern "system" fn(isize, *mut c_void, u32) -> u8,
    ) -> Option<String> {
        let mut buf = [0u16; 128];
        let byte_len = (buf.len() * size_of::<u16>()) as u32;
        let ok = unsafe { getter(handle, buf.as_mut_ptr() as *mut c_void, byte_len) };
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    fn open_hid_handle(path: &str) -> Option<isize> {
        let wide = to_wide_null(path);
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null_mut(),
                OPEN_EXISTING,
                0,
                0,
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle == 0 {
            None
        } else {
            Some(handle)
        }
    }

    fn query_hid_strings(raw_device_path: &str) -> (Option<String>, Option<String>, Option<String>) {
        let hid_interface_path = raw_device_path
            .find("#{")
            .map(|idx| format!("{}{}", &raw_device_path[..idx + 1], GUID_DEVINTERFACE_HID));

        let handle = hid_interface_path
            .as_deref()
            .and_then(open_hid_handle)
            .or_else(|| open_hid_handle(raw_device_path));

        let Some(h) = handle else {
            return (None, None, None);
        };

        let manufacturer = read_hid_string(h, HidD_GetManufacturerString);
        let product = read_hid_string(h, HidD_GetProductString);
        let serial = read_hid_string(h, HidD_GetSerialNumberString);

        unsafe {
            CloseHandle(h);
        }

        (manufacturer, product, serial)
    }

    pub fn enumerate_connected_hid_keyboards() -> Result<Vec<ConnectedHidDevice>, String> {
        unsafe {
            let mut count: u32 = 0;
            let entry_size = size_of::<RawInputDeviceList>() as u32;
            if GetRawInputDeviceList(ptr::null_mut(), &mut count, entry_size) == u32::MAX {
                return Err("No se pudo consultar la lista de dispositivos Raw Input.".to_string());
            }
            if count == 0 {
                return Ok(Vec::new());
            }

            let mut list: Vec<RawInputDeviceList> = Vec::with_capacity(count as usize);
            list.resize_with(count as usize, || RawInputDeviceList {
                h_device: 0,
                dw_type: 0,
            });

            let actual = GetRawInputDeviceList(list.as_mut_ptr(), &mut count, entry_size);
            if actual == u32::MAX {
                return Err("Error al leer la lista de dispositivos Raw Input.".to_string());
            }
            list.truncate(actual as usize);

            let mut seen = HashSet::new();
            let mut raw_devices = Vec::new();

            for entry in list {
                if entry.dw_type != RIM_TYPEKEYBOARD || entry.h_device == 0 {
                    continue;
                }
                if let Some((raw_path, device_code)) = get_raw_device_path(entry.h_device) {
                    if !seen.insert(device_code.clone()) {
                        continue;
                    }
                    let (vid, pid, instance_id) = parse_vid_pid(&device_code);
                    let (manufacturer, product_name, serial_number) = query_hid_strings(&raw_path);
                    let cls = classify_device(
                        &vid,
                        &pid,
                        &manufacturer,
                        &product_name,
                        &device_code,
                    );

                    raw_devices.push(ConnectedHidDevice {
                        device_code,
                        vid,
                        pid,
                        instance_id,
                        manufacturer,
                        product_name,
                        serial_number,
                        likely_scanner: cls.likely_scanner,
                        device_kind_label: cls.device_kind_label,
                        display_label: cls.display_label,
                    });
                }
            }

            // Collapse duplicate secondary `&COL` sub-collections of known PC keyboards
            // when a primary keyboard entry with the same VID:PID is already present.
            let primary_keyboard_pairs: HashSet<(String, String)> = raw_devices
                .iter()
                .filter(|d| !d.likely_scanner && !d.device_code.contains("&COL"))
                .filter_map(|d| Some((d.vid.clone()?, d.pid.clone()?)))
                .collect();

            raw_devices.retain(|d| {
                if d.likely_scanner || !d.device_code.contains("&COL") {
                    return true;
                }
                match (&d.vid, &d.pid) {
                    (Some(v), Some(p)) => !primary_keyboard_pairs.contains(&(v.clone(), p.clone())),
                    _ => true,
                }
            });

            raw_devices.sort_by(|a, b| {
                b.likely_scanner
                    .cmp(&a.likely_scanner)
                    .then_with(|| a.display_label.cmp(&b.display_label))
            });

            Ok(raw_devices)
        }
    }

    fn decode_key_to_chars(vkey: u16, make_code: u16, shift_down: bool) -> String {
        unsafe {
            let mut key_state = [0u8; 256];
            if shift_down {
                key_state[VK_SHIFT as usize] = 0x80;
            }
            let mut out = [0u16; 8];
            let count = ToUnicode(
                vkey as u32,
                make_code as u32,
                key_state.as_ptr(),
                out.as_mut_ptr(),
                out.len() as i32,
                0,
            );
            if count <= 0 {
                return String::new();
            }
            String::from_utf16_lossy(&out[..count as usize])
                .chars()
                .filter(|c| !c.is_control())
                .collect()
        }
    }

    fn handle_wm_input(l_param: Lparam) {
        let Some(ctx) = LISTENER_CTX.get() else {
            return;
        };

        let mut raw_kb: RawInputKeyboard = unsafe { zeroed() };
        let mut size = size_of::<RawInputKeyboard>() as u32;
        let header_size = size_of::<RawInputHeader>() as u32;

        let copied = unsafe {
            GetRawInputData(
                l_param as Hrawinput,
                RID_INPUT,
                (&mut raw_kb as *mut RawInputKeyboard) as *mut c_void,
                &mut size,
                header_size,
            )
        };

        if copied == u32::MAX || (copied as usize) < size_of::<RawInputKeyboard>() {
            return;
        }
        if raw_kb.header.dw_type != RIM_TYPEKEYBOARD || raw_kb.header.h_device == 0 {
            return;
        }

        let h_device = raw_kb.header.h_device;
        let vkey = raw_kb.keyboard.v_key;
        let is_key_up = (raw_kb.keyboard.flags & RI_KEY_BREAK) != 0;

        let completed_line: Option<String> = {
            let Ok(mut buffers) = ctx.buffers.lock() else {
                return;
            };
            let entry = buffers.entry(h_device).or_default();

            if entry.last_key.elapsed() > Duration::from_millis(1500) {
                entry.text.clear();
            }
            entry.last_key = Instant::now();

            if vkey == VK_SHIFT || vkey == VK_LSHIFT || vkey == VK_RSHIFT {
                entry.shift_down = !is_key_up;
                return;
            }

            if is_key_up {
                return;
            }

            if vkey == VK_RETURN {
                if entry.text.trim().is_empty() {
                    entry.text.clear();
                    None
                } else {
                    Some(std::mem::take(&mut entry.text))
                }
            } else {
                let chs = decode_key_to_chars(vkey, raw_kb.keyboard.make_code, entry.shift_down);
                if !chs.is_empty() && entry.text.len() < 256 {
                    entry.text.push_str(&chs);
                }
                None
            }
        };

        let Some(scanned_code) = completed_line else {
            return;
        };

        let device_code = {
            if let Ok(mut cache) = ctx.device_paths.lock() {
                if let Some(cached) = cache.get(&h_device) {
                    cached.clone()
                } else if let Some((_, resolved)) = get_raw_device_path(h_device) {
                    cache.insert(h_device, resolved.clone());
                    resolved
                } else {
                    return;
                }
            } else {
                return;
            }
        };

        let db = ctx.app_handle.state::<Db>();
        let cart_store = ctx.app_handle.state::<CartStore>();
        let hid_state = ctx.app_handle.state::<HidScannerState>();

        let dispatch_result = {
            let Ok(mut conn) = db.0.lock() else {
                return;
            };
            dispatch_scanned_code(&mut conn, &cart_store, &device_code, &scanned_code)
        };

        if let Some(feedback) = dispatch_result {
            let _ = ctx.app_handle.emit("carts-updated", ());
            let _ = ctx.app_handle.emit("scanner-scan-feedback", feedback);
        } else if hid_state.is_pairing_mode() && scanned_code.trim().len() >= 2 {
            let (vid, pid, _) = parse_vid_pid(&device_code);
            let _ = ctx.app_handle.emit(
                "scanner-pairing-detected",
                PairingDetectedEvent {
                    device_code,
                    vid,
                    pid,
                    scanned_sample: scanned_code.trim().to_string(),
                },
            );
        }
    }

    fn handle_device_change() {
        let Some(ctx) = LISTENER_CTX.get() else {
            return;
        };
        if let Ok(mut cache) = ctx.device_paths.lock() {
            cache.clear();
        }
        if let Ok(devices) = enumerate_connected_hid_keyboards() {
            let hid_state = ctx.app_handle.state::<HidScannerState>();
            let prev_codes = hid_state.connected_codes_set();

            let newly_arrived: Vec<ConnectedHidDevice> = devices
                .iter()
                .filter(|d| !prev_codes.contains(&d.device_code))
                .cloned()
                .collect();

            hid_state.replace_connected(devices);

            if !newly_arrived.is_empty() {
                let db = ctx.app_handle.state::<Db>();
                if let Ok(conn) = db.0.lock() {
                    for dev in newly_arrived {
                        let is_linked: bool = conn
                            .query_row(
                                "SELECT EXISTS(SELECT 1 FROM scanner WHERE code = ?1 AND is_deleted = 0)",
                                [&dev.device_code],
                                |r| r.get(0),
                            )
                            .unwrap_or(false);
                        if !is_linked {
                            let _ = ctx.app_handle.emit("usb-device-arrived", dev);
                        }
                    }
                }
            }

            let _ = ctx.app_handle.emit("scanners-changed", ());
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        w_param: Wparam,
        l_param: Lparam,
    ) -> Lresult {
        match msg {
            WM_INPUT => {
                handle_wm_input(l_param);
                0
            }
            WM_INPUT_DEVICE_CHANGE => {
                handle_device_change();
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) },
        }
    }

    pub fn start_listener(app_handle: tauri::AppHandle) {
        if let Ok(devices) = enumerate_connected_hid_keyboards() {
            let hid_state = app_handle.state::<HidScannerState>();
            hid_state.replace_connected(devices);
        }

        if LISTENER_CTX
            .set(ListenerContext {
                app_handle,
                buffers: Mutex::new(HashMap::new()),
                device_paths: Mutex::new(HashMap::new()),
            })
            .is_err()
        {
            return;
        }

        let _ = std::thread::Builder::new()
            .name("hid-scanner-listener".to_string())
            .spawn(|| unsafe {
                let h_instance = GetModuleHandleW(ptr::null());
                let class_name = to_wide_null("MaquinaStockearHidListener");
                let wc = WndClassW {
                    style: 0,
                    lpfn_wnd_proc: wnd_proc,
                    cb_cls_extra: 0,
                    cb_wnd_extra: 0,
                    h_instance,
                    h_icon: 0,
                    h_cursor: 0,
                    hbr_background: 0,
                    lpsz_menu_name: ptr::null(),
                    lpsz_class_name: class_name.as_ptr(),
                };
                RegisterClassW(&wc);

                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    0,
                    h_instance,
                    ptr::null_mut(),
                );
                if hwnd == 0 {
                    return;
                }

                let rid = RawInputDevice {
                    us_usage_page: 0x01,
                    us_usage: 0x06,
                    dw_flags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
                    hwnd_target: hwnd,
                };
                if RegisterRawInputDevices(&rid, 1, size_of::<RawInputDevice>() as u32) == 0 {
                    return;
                }

                let mut msg: Msg = zeroed();
                while GetMessageW(&mut msg, hwnd, 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;

    pub fn enumerate_connected_hid_keyboards() -> Result<Vec<ConnectedHidDevice>, String> {
        Ok(Vec::new())
    }

    pub fn start_listener(_app_handle: tauri::AppHandle) {}
}

pub use platform::{enumerate_connected_hid_keyboards, start_listener};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{self, Db};

    #[test]
    fn normalize_device_path_and_vid_pid() {
        let raw = r"\\?\HID#VID_0581&PID_0215&MI_00#b&77bcbdf&0&0000#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}";
        let norm = normalize_device_path(raw);
        assert_eq!(norm, r"HID\VID_0581&PID_0215&MI_00\B&77BCBDF&0&0000");

        let (vid, pid, instance) = parse_vid_pid(&norm);
        assert_eq!(vid.as_deref(), Some("0581"));
        assert_eq!(pid.as_deref(), Some("0215"));
        assert_eq!(instance, "B&77BCBDF&0&0000");
    }

    #[test]
    fn classify_device_distinguishes_scanner_and_keyboards() {
        let scanner = classify_device(
            &Some("0581".to_string()),
            &Some("0215".to_string()),
            &None,
            &None,
            r"HID\VID_0581&PID_0215&MI_00\B&77BCBDF&0&0000",
        );
        assert!(scanner.likely_scanner);
        assert_eq!(scanner.device_kind_label, "Posible scanner");
        assert!(scanner.display_label.contains("0581:0215"));

        let logitech = classify_device(
            &Some("046D".to_string()),
            &Some("C53F".to_string()),
            &None,
            &Some("USB Receiver".to_string()),
            r"HID\VID_046D&PID_C53F&MI_00\B&1C53E1CA&0&0000",
        );
        assert!(!logitech.likely_scanner);
        assert_eq!(logitech.device_kind_label, "Teclado / Receptor PC");
        assert_eq!(logitech.display_label, "Logitech · USB Receiver");
    }

    #[test]
    fn dispatch_scanned_code_handles_products_and_control_commands() {
        let db = Db::open_in_memory().expect("open db");
        let mut conn = db.0.lock().expect("lock");
        let now = db::now_utc_iso(&conn).unwrap();
        let unit_id: String = conn
            .query_row("SELECT id FROM unit WHERE code = 'UNIT'", [], |r| r.get(0))
            .unwrap();

        let device_code = r"HID\VID_0581&PID_0215&MI_00\B&77BCBDF&0&0000";
        let scanner_id = db::new_id();
        conn.execute(
            "INSERT INTO scanner (id, name, code, is_deleted, created_at) VALUES (?1, 'Scanner Mano', ?2, 0, ?3)",
            (&scanner_id, device_code, &now),
        )
        .unwrap();

        let prod_id = db::new_id();
        let pres_id = db::new_id();
        conn.execute(
            "INSERT INTO product (id, name, barcode, unit_id, is_perishable, min_stock, is_deleted, created_at, updated_at)
             VALUES (?1, 'Yerba 1kg', '7790001112223', ?2, 0, 0, 0, ?3, ?3)",
            (&prod_id, &unit_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Unidad', 1, NULL, 1, 0, ?3)",
            (&pres_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 420_000, ?3, NULL)",
            (db::new_id(), &pres_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO batch (id, product_id, expiry_date, quantity, unit_cost_mcents, received_at)
             VALUES (?1, ?2, NULL, 10, 280_000_000, ?3)",
            (db::new_id(), &prod_id, &now),
        )
        .unwrap();

        let store = CartStore::default();

        // Unregistered keyboard must be ignored
        assert!(dispatch_scanned_code(&mut conn, &store, r"HID\VID_046D&PID_C53F\MAIN", "7790001112223").is_none());

        // Scan twice, remove last, re-scan, then checkout via CMD:CERRAR
        let ev1 = dispatch_scanned_code(&mut conn, &store, device_code, "7790001112223").unwrap();
        assert!(ev1.ok);
        let ev_rem = dispatch_scanned_code(&mut conn, &store, device_code, "CMD:QUITAR_ULTIMO").unwrap();
        assert!(ev_rem.ok);
        let ev_cancel = dispatch_scanned_code(&mut conn, &store, device_code, "CMD:CANCELAR").unwrap();
        assert!(ev_cancel.ok);
        let ev2 = dispatch_scanned_code(&mut conn, &store, device_code, "7790001112223").unwrap();
        assert!(ev2.ok);
        let ev_close = dispatch_scanned_code(&mut conn, &store, device_code, "CMD:CERRAR").unwrap();
        assert!(ev_close.ok);

        let sale_total: i64 = conn
            .query_row("SELECT total_cents FROM sale", [], |r| r.get(0))
            .unwrap();
        assert_eq!(sale_total, 420_000);

        // Scan a box presentation barcode (Caja x 6) and checkout with CMD:CERRAR
        let box_pres_id = db::new_id();
        conn.execute(
            "INSERT INTO product_presentation (id, product_id, name, units_per_pack, barcode, is_base, is_deleted, created_at)
             VALUES (?1, ?2, 'Caja x 6', 6, '17790001112223', 0, 0, ?3)",
            (&box_pres_id, &prod_id, &now),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_price (id, presentation_id, price_cents, start_date, end_date)
             VALUES (?1, ?2, 2_200_000, ?3, NULL)",
            (db::new_id(), &box_pres_id, &now),
        )
        .unwrap();

        let ev_box = dispatch_scanned_code(&mut conn, &store, device_code, "17790001112223").unwrap();
        assert!(ev_box.ok);
        let ev_close2 = dispatch_scanned_code(&mut conn, &store, device_code, "CMD:CERRAR").unwrap();
        assert!(ev_close2.ok);

        let remaining_stock: i64 = conn
            .query_row(
                "SELECT SUM(quantity) FROM batch WHERE product_id = ?1",
                [&prod_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(remaining_stock, 3); // 10 - 1 - 6
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn win32_enumerate_hid_keyboards_succeeds() {
        let devices = enumerate_connected_hid_keyboards().expect("Win32 Raw Input enumeration");
        assert!(devices.iter().all(|d| !d.device_code.is_empty() && !d.display_label.is_empty()));
    }
}
