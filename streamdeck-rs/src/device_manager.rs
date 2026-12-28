use crossbeam_channel::{Receiver, Sender};
use nusb::transfer::RequestBuffer;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::config::{AssignedDevice, DeviceRole, DeviceSettings, UniversalDeviceSettings};
use crate::keycodes::{diff_report, parse_boot_report, usage_to_name};
use crate::logger;

/// Tipo de backend/driver con el que el sistema operativo expone el dispositivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverBackend {
    /// Driver WinUSB (exclusivo, ideal para Stream Deck: las teclas no escriben en Windows).
    WinUsb,
    /// Driver HID estándar de Windows (teclado normal para escribir).
    WindowsHid,
}

impl DriverBackend {
    pub fn as_str(&self) -> &'static str {
        match self {
            DriverBackend::WinUsb => "WinUSB",
            DriverBackend::WindowsHid => "Windows HID",
        }
    }
}

/// Representa un teclado o interfaz USB de teclado detectada en tiempo real.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedDevice {
    pub device_id: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub interface: u8,
    pub endpoint: u8,
    pub report_size: usize,
    pub serial_number: String,
    pub port_chain: String,
    pub device_path: String,
    pub manufacturer: String,
    pub name: String,
    pub driver: DriverBackend,
    pub is_openable_winusb: bool,
}

impl DetectedDevice {
    pub fn short_id(&self) -> String {
        if !self.serial_number.is_empty() {
            format!("SN:{}", self.serial_number)
        } else if !self.port_chain.is_empty() {
            format!("Puerto:{}", self.port_chain)
        } else if !self.device_path.is_empty() {
            let tail = self
                .device_path
                .split('#')
                .nth(2)
                .unwrap_or(&self.device_path);
            let short: String = tail.chars().take(14).collect();
            format!("Inst:{short}")
        } else {
            format!("IF:{}", self.interface)
        }
    }

    pub fn display_label(&self) -> String {
        format!(
            "{} ({:04X}:{:04X} · {} · {})",
            self.name,
            self.vendor_id,
            self.product_id,
            self.driver.as_str(),
            self.short_id()
        )
    }

    pub fn to_assigned(&self, role: DeviceRole) -> AssignedDevice {
        AssignedDevice {
            device_id: self.device_id.clone(),
            vendor_id: self.vendor_id,
            product_id: self.product_id,
            interface: self.interface,
            endpoint: self.endpoint,
            report_size: self.report_size,
            serial_number: self.serial_number.clone(),
            port_chain: self.port_chain.clone(),
            device_path: self.device_path.clone(),
            name: self.name.clone(),
            driver: self.driver.as_str().to_string(),
            role,
            enabled: matches!(role, DeviceRole::Secondary),
            profile_override: None,
        }
    }
}

/// Eventos emitidos por el gestor universal hacia el daemon o la UI.
#[derive(Debug, Clone)]
pub enum UniversalHidEvent {
    Status {
        connected_count: usize,
        total_assigned: usize,
        detail: String,
    },
    KeyDown {
        device_id: String,
        key: String,
        profile_override: Option<String>,
    },
    KeyUp {
        _device_id: String,
        _key: String,
    },
    DevicesChanged {
        devices: Vec<DetectedDevice>,
    },
}

/// Enumera todos los dispositivos de teclado accesibles:
/// 1. Dispositivos WinUSB abiertos vía `nusb` (exclusivos, compatibles con Stream Deck).
/// 2. Teclados HID registrados por Windows vía Raw Input API (permite ver el teclado principal
///    y distinguir múltiples teclados idénticos por ruta de instancia física).
pub fn enumerate_all_devices() -> Vec<DetectedDevice> {
    let mut devices = enumerate_winusb_devices();
    let hid_keyboards = enumerate_raw_input_keyboards();
    devices.extend(hid_keyboards);

    // Orden determinista: primero WinUSB, luego Windows HID; después VID:PID e ID.
    devices.sort_by(|a, b| {
        let rank = |d: &DetectedDevice| match d.driver {
            DriverBackend::WinUsb => 0u8,
            DriverBackend::WindowsHid => 1u8,
        };
        rank(a)
            .cmp(&rank(b))
            .then(a.vendor_id.cmp(&b.vendor_id))
            .then(a.product_id.cmp(&b.product_id))
            .then(a.interface.cmp(&b.interface))
            .then(a.device_id.cmp(&b.device_id))
    });
    devices
}

/// Enumera dispositivos USB accesibles mediante WinUSB (`nusb`).
/// Solo incluye interfaces que respondan a WinUSB o expongan clase HID teclado/vendor.
pub fn enumerate_winusb_devices() -> Vec<DetectedDevice> {
    let mut out = Vec::new();
    let Ok(list) = nusb::list_devices() else {
        return out;
    };

    for info in list {
        let vid = info.vendor_id();
        let pid = info.product_id();
        let serial = info.serial_number().unwrap_or("").trim().to_string();
        let manufacturer = info.manufacturer_string().unwrap_or("").trim().to_string();
        let product = info
            .product_string()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Dispositivo USB {:04X}:{:04X}", vid, pid));
        let port_chain = format!("bus{}-addr{}", info.bus_number(), info.device_address());

        // Detectar interfaces candidatas desde el descriptor de nusb
        let mut candidate_ifaces: Vec<(u8, u8, u8, u8)> = Vec::new();
        let prod_lower = product.to_ascii_lowercase();
        let is_likely_serial = prod_lower.contains("serial")
            || prod_lower.contains("uart")
            || prod_lower.contains("ch340")
            || prod_lower.contains("cp210");
        for iface in info.interfaces() {
            // (interface_number, class, subclass, protocol)
            let cls = iface.class();
            let sub = iface.subclass();
            let proto = iface.protocol();
            let is_hid_kbd = cls == 0x03 && sub == 0x01 && proto == 0x01;
            let is_hid_generic = cls == 0x03 && proto == 0x01;
            let is_vendor_kbd = cls == 0xFF && !is_likely_serial;
            if is_hid_kbd || is_hid_generic || is_vendor_kbd {
                candidate_ifaces.push((iface.interface_number(), cls, sub, proto));
            }
        }

        // Si no se listan interfaces específicas pero se puede abrir como WinUSB directo,
        // incluir interfaz 0 solo cuando sea un dispositivo HID conocido o vendor no-serial.
        if candidate_ifaces.is_empty() {
            if info.class() == 0x03 || (info.class() == 0xFF && !is_likely_serial) {
                candidate_ifaces.push((0, info.class(), info.subclass(), info.protocol()));
            } else {
                continue;
            }
        }

        for (iface_num, cls, sub, proto) in candidate_ifaces {
            let unique_suffix = if !serial.is_empty() {
                serial.clone()
            } else {
                port_chain.clone()
            };
            let device_id = format!("winusb:{vid:04X}:{pid:04X}:i{iface_num}:{unique_suffix}");

            // Filtrar usando el servicio real de PnP en Windows (WinUSB vs HidUsb):
            // así no aparecen el teclado principal ni dongles HID en el grupo WinUSB.
            if is_interface_bound_to_winusb(vid, pid, iface_num) == Some(false) {
                continue;
            }

            // NO reclamar la interfaz durante la enumeración: si otro proceso
            // (p.ej. el daemon activo) ya la está usando, claim_interface fallaría
            // y el teclado desaparecería de la lista en la UI o en hot-plug.
            let can_open = info.open().is_ok();
            let is_hid_kbd = cls == 0x03 && sub == 0x01 && proto == 0x01;
            if !can_open && !is_hid_kbd {
                continue;
            }
            if !can_open {
                continue;
            }

            // Buscar endpoint interrupt IN real si está disponible en los descriptores
            let (endpoint, report_size) = detect_interrupt_in_endpoint(&info, iface_num)
                .unwrap_or((0x81, 8));

            out.push(DetectedDevice {
                device_id,
                vendor_id: vid,
                product_id: pid,
                interface: iface_num,
                endpoint,
                report_size,
                serial_number: serial.clone(),
                port_chain: port_chain.clone(),
                device_path: String::new(),
                manufacturer: manufacturer.clone(),
                name: product.clone(),
                driver: DriverBackend::WinUsb,
                is_openable_winusb: true,
            });
        }
    }

    out
}

fn detect_interrupt_in_endpoint(info: &nusb::DeviceInfo, iface_num: u8) -> Option<(u8, usize)> {
    let dev = info.open().ok()?;
    let cfg = dev.active_configuration().ok()?;
    for iface in cfg.interfaces() {
        if iface.interface_number() != iface_num {
            continue;
        }
        for alt in iface.alt_settings() {
            for ep in alt.endpoints() {
                if ep.direction() == nusb::transfer::Direction::In
                    && ep.transfer_type() == nusb::transfer::EndpointType::Interrupt
                {
                    let size = (ep.max_packet_size() as usize).clamp(8, 64);
                    return Some((ep.address(), size));
                }
            }
        }
    }
    None
}

/// Consulta el registro de PnP de Windows para saber si la interfaz USB usa realmente `WinUSB`.
/// Devuelve:
/// - `Some(true)` si el servicio registrado es `WinUSB`.
/// - `Some(false)` si el servicio registrado es otro (p.ej. `HidUsb`, `usbser`, `usbccgp`).
/// - `None` si no se pudo determinar.
#[cfg(windows)]
fn is_interface_bound_to_winusb(vid: u16, pid: u16, iface_num: u8) -> Option<bool> {
    let mi_key = format!(
        r"SYSTEM\CurrentControlSet\Enum\USB\VID_{vid:04X}&PID_{pid:04X}&MI_{iface_num:02X}"
    );
    if let Some(res) = check_usb_enum_service(&mi_key) {
        return Some(res);
    }
    if iface_num == 0 {
        let root_key = format!(r"SYSTEM\CurrentControlSet\Enum\USB\VID_{vid:04X}&PID_{pid:04X}");
        return check_usb_enum_service(&root_key);
    }
    None
}

#[cfg(not(windows))]
fn is_interface_bound_to_winusb(_vid: u16, _pid: u16, _iface_num: u8) -> Option<bool> {
    None
}

#[cfg(windows)]
fn check_usb_enum_service(parent_subkey: &str) -> Option<bool> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE,
        KEY_READ, REG_SZ,
    };

    let to_wide = |s: &str| -> Vec<u16> { OsStr::new(s).encode_wide().chain(Some(0)).collect() };

    unsafe {
        let mut hparent: HKEY = std::ptr::null_mut();
        let wide_parent = to_wide(parent_subkey);
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide_parent.as_ptr(), 0, KEY_READ, &mut hparent) != 0 {
            return None;
        }

        let mut saw_any = false;
        let mut found_winusb = false;
        let mut idx = 0u32;

        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let rc = RegEnumKeyExW(
                hparent,
                idx,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if rc != 0 {
                break;
            }
            idx += 1;
            let inst_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let full = format!(r"{parent_subkey}\{inst_name}");
            let wide_full = to_wide(&full);
            let mut hinst: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide_full.as_ptr(), 0, KEY_READ, &mut hinst) != 0 {
                continue;
            }

            let val_name = to_wide("Service");
            let mut val_type = 0u32;
            let mut data = [0u16; 128];
            let mut data_bytes = (data.len() * 2) as u32;
            let qrc = RegQueryValueExW(
                hinst,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                &mut val_type,
                data.as_mut_ptr() as *mut u8,
                &mut data_bytes,
            );
            RegCloseKey(hinst);

            if qrc == 0 && val_type == REG_SZ && data_bytes >= 2 {
                let u16_len = (data_bytes as usize / 2).min(data.len());
                let raw = &data[..u16_len];
                let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
                let svc = String::from_utf16_lossy(&raw[..end]);
                saw_any = true;
                if svc.eq_ignore_ascii_case("WinUSB") {
                    found_winusb = true;
                    break;
                }
            }
        }

        RegCloseKey(hparent);
        if saw_any {
            Some(found_winusb)
        } else {
            None
        }
    }
}

/// Enumera todos los teclados HID vistos por Windows usando Raw Input API.
/// Distingue teclados idénticos porque `device_path` contiene el ID de instancia único.
#[cfg(windows)]
pub fn enumerate_raw_input_keyboards() -> Vec<DetectedDevice> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Input::{
        GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICENAME,
        RIM_TYPEKEYBOARD,
    };

    let mut out = Vec::new();
    let mut num_devices: u32 = 0;
    let struct_size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;

    let res = unsafe { GetRawInputDeviceList(std::ptr::null_mut(), &mut num_devices, struct_size) };
    if res == u32::MAX || num_devices == 0 {
        return out;
    }

    let mut list: Vec<RAWINPUTDEVICELIST> = vec![
        RAWINPUTDEVICELIST {
            hDevice: std::ptr::null_mut(),
            dwType: 0,
        };
        num_devices as usize
    ];

    let count =
        unsafe { GetRawInputDeviceList(list.as_mut_ptr(), &mut num_devices, struct_size) };
    if count == u32::MAX {
        return out;
    }

    for item in list.into_iter().take(count as usize) {
        if item.dwType != RIM_TYPEKEYBOARD {
            continue;
        }
        let mut char_count: u32 = 0;
        unsafe {
            GetRawInputDeviceInfoW(
                item.hDevice,
                RIDI_DEVICENAME,
                std::ptr::null_mut(),
                &mut char_count,
            );
        }
        if char_count == 0 {
            continue;
        }
        let mut buf: Vec<u16> = vec![0u16; char_count as usize + 1];
        let got = unsafe {
            GetRawInputDeviceInfoW(
                item.hDevice,
                RIDI_DEVICENAME,
                buf.as_mut_ptr() as *mut _,
                &mut char_count,
            )
        };
        if got == u32::MAX || got == 0 {
            continue;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path = OsString::from_wide(&buf[..end]).to_string_lossy().to_string();
        if path.is_empty() {
            continue;
        }

        let (vid, pid, iface) = parse_vid_pid_iface_from_path(&path);
        let name = format_friendly_hid_name(vid, pid, &path);
        let device_id = format!("hid:{}", path.to_ascii_uppercase());

        out.push(DetectedDevice {
            device_id,
            vendor_id: vid,
            product_id: pid,
            interface: iface,
            endpoint: 0,
            report_size: 8,
            serial_number: String::new(),
            port_chain: String::new(),
            device_path: path,
            manufacturer: String::new(),
            name,
            driver: DriverBackend::WindowsHid,
            is_openable_winusb: false,
        });
    }

    out
}

#[cfg(not(windows))]
pub fn enumerate_raw_input_keyboards() -> Vec<DetectedDevice> {
    Vec::new()
}

/// Extrae VID, PID e interfaz (MI_xx) de una ruta Raw Input / PnP de Windows.
pub fn parse_vid_pid_iface_from_path(path: &str) -> (u16, u16, u8) {
    let upper = path.to_ascii_uppercase();
    let parse_hex = |marker: &str, len: usize| -> Option<u16> {
        let idx = upper.find(marker)?;
        let start = idx + marker.len();
        let slice = upper.get(start..start + len)?;
        u16::from_str_radix(slice, 16).ok()
    };
    let vid = parse_hex("VID_", 4).unwrap_or(0);
    let pid = parse_hex("PID_", 4).unwrap_or(0);
    let iface = parse_hex("MI_", 2).unwrap_or(0) as u8;
    (vid, pid, iface)
}

fn format_friendly_hid_name(vid: u16, pid: u16, path: &str) -> String {
    if vid == 0 && pid == 0 {
        if path.to_ascii_uppercase().contains("ACPI") {
            return "Teclado integrado (PS/2 / ACPI)".to_string();
        }
        return "Teclado HID del sistema".to_string();
    }
    format!("Teclado HID {:04X}:{:04X}", vid, pid)
}

/// Empareja de forma segura una asignación guardada con un dispositivo físico conectado.
/// Prioridad estricta para evitar confundir dos teclados idénticos:
/// 1. Coincidencia exacta de `device_id`.
/// 2. Mismo `VID:PID:interface` + `serial_number` idéntico (si no está vacío).
/// 3. Mismo `VID:PID:interface` + `port_chain` idéntico (si no está vacío).
/// 4. Único dispositivo `VID:PID:interface` disponible (nunca adivina si hay 2 o más iguales).
pub fn match_assigned_to_detected(
    assigned: &AssignedDevice,
    detected: &[DetectedDevice],
) -> Option<usize> {
    // 1. Exacto por device_id
    if let Some(idx) = detected
        .iter()
        .position(|d| d.is_openable_winusb && d.device_id == assigned.device_id)
    {
        return Some(idx);
    }

    // 2. VID:PID:iface + serial_number
    if !assigned.serial_number.is_empty() {
        if let Some(idx) = detected.iter().position(|d| {
            d.is_openable_winusb
                && d.vendor_id == assigned.vendor_id
                && d.product_id == assigned.product_id
                && d.interface == assigned.interface
                && d.serial_number == assigned.serial_number
        }) {
            return Some(idx);
        }
    }

    // 3. VID:PID:iface + port_chain
    if !assigned.port_chain.is_empty() {
        if let Some(idx) = detected.iter().position(|d| {
            d.is_openable_winusb
                && d.vendor_id == assigned.vendor_id
                && d.product_id == assigned.product_id
                && d.interface == assigned.interface
                && d.port_chain == assigned.port_chain
        }) {
            return Some(idx);
        }
    }

    // 4. Fallback seguro solo si existe EXACTAMENTE UNO con ese VID:PID:iface
    let matches: Vec<usize> = detected
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.is_openable_winusb
                && d.vendor_id == assigned.vendor_id
                && d.product_id == assigned.product_id
                && d.interface == assigned.interface
        })
        .map(|(i, _)| i)
        .collect();

    if matches.len() == 1 {
        Some(matches[0])
    } else {
        None
    }
}

enum ManagerCmd {
    UpdateConfig {
        universal: UniversalDeviceSettings,
        legacy: DeviceSettings,
    },
    Stop,
}

struct ReaderWorker {
    stop: Arc<AtomicBool>,
}

impl ReaderWorker {
    fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for ReaderWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Gestor universal multi-teclado con detección hot-plug y cambio en caliente sin reiniciar.
pub struct UniversalHidManager {
    cmd_tx: Sender<ManagerCmd>,
    devices_cache: Arc<Mutex<Vec<DetectedDevice>>>,
}

impl UniversalHidManager {
    pub fn start(
        universal: UniversalDeviceSettings,
        legacy: DeviceSettings,
        tx: Sender<UniversalHidEvent>,
        repaint: Sender<()>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded::<ManagerCmd>();
        let devices_cache = Arc::new(Mutex::new(Vec::new()));
        let cache_clone = Arc::clone(&devices_cache);

        thread::Builder::new()
            .name("universal-hid-mgr".into())
            .spawn(move || {
                run_manager_loop(universal, legacy, cmd_rx, tx, repaint, cache_clone);
            })
            .expect("No se pudo iniciar gestor universal HID");

        Self {
            cmd_tx,
            devices_cache,
        }
    }

    pub fn update_config(&self, universal: UniversalDeviceSettings, legacy: DeviceSettings) {
        let _ = self
            .cmd_tx
            .send(ManagerCmd::UpdateConfig { universal, legacy });
    }

    #[allow(dead_code)]
    pub fn cached_devices(&self) -> Vec<DetectedDevice> {
        self.devices_cache.lock().unwrap().clone()
    }

    pub fn stop(&self) {
        let _ = self.cmd_tx.send(ManagerCmd::Stop);
    }
}

impl Drop for UniversalHidManager {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_manager_loop(
    mut universal: UniversalDeviceSettings,
    mut legacy: DeviceSettings,
    cmd_rx: Receiver<ManagerCmd>,
    tx: Sender<UniversalHidEvent>,
    repaint: Sender<()>,
    devices_cache: Arc<Mutex<Vec<DetectedDevice>>>,
) {
    let mut workers: BTreeMap<String, ReaderWorker> = BTreeMap::new();
    let mut last_snapshot_ids: Vec<String> = Vec::new();
    let mut last_status_sig: Option<(usize, usize)> = None;

    loop {
        let detected = enumerate_all_devices();
        let snapshot_ids: Vec<String> = detected.iter().map(|d| d.device_id.clone()).collect();
        if snapshot_ids != last_snapshot_ids {
            *devices_cache.lock().unwrap() = detected.clone();
            let _ = tx.send(UniversalHidEvent::DevicesChanged {
                devices: detected.clone(),
            });
            let _ = repaint.send(());
            last_snapshot_ids = snapshot_ids;
        }

        // Calcular qué dispositivos secundarios deben estar escuchándose ahora mismo
        let assigned_list = universal.effective_secondary_devices(&legacy);
        let enabled_assigned: Vec<AssignedDevice> = assigned_list
            .into_iter()
            .filter(|a| a.enabled && a.role == DeviceRole::Secondary)
            .collect();

        let mut desired_ids: BTreeSet<String> = BTreeSet::new();
        for assigned in &enabled_assigned {
            if let Some(idx) = match_assigned_to_detected(assigned, &detected) {
                let dev = &detected[idx];
                // No abrir jamás el teclado marcado explícitamente como principal
                if universal.primary_device_id.as_deref() == Some(dev.device_id.as_str()) {
                    continue;
                }
                desired_ids.insert(dev.device_id.clone());
                if !workers.contains_key(&dev.device_id) {
                    let worker = spawn_winusb_reader(
                        dev.clone(),
                        assigned.profile_override.clone(),
                        tx.clone(),
                        repaint.clone(),
                    );
                    workers.insert(dev.device_id.clone(), worker);
                }
            }
        }

        // Detener lectores cuyos dispositivos se desconectaron o se desasignaron
        let stale: Vec<String> = workers
            .keys()
            .filter(|id| !desired_ids.contains(*id))
            .cloned()
            .collect();
        for id in stale {
            if let Some(w) = workers.remove(&id) {
                w.stop();
                logger::info("hid-univ", &format!("Lector detenido para {id}"));
            }
        }

        let status_sig = (workers.len(), enabled_assigned.len());
        if last_status_sig != Some(status_sig) {
            let detail = if enabled_assigned.is_empty() {
                "Sin teclados secundarios asignados".to_string()
            } else if workers.is_empty() {
                "Buscando teclado(s) secundario(s) WinUSB…".to_string()
            } else {
                format!(
                    "{}/{} teclado(s) secundario(s) activo(s) (WinUSB)",
                    workers.len(),
                    enabled_assigned.len()
                )
            };
            let _ = tx.send(UniversalHidEvent::Status {
                connected_count: workers.len(),
                total_assigned: enabled_assigned.len(),
                detail,
            });
            let _ = repaint.send(());
            last_status_sig = Some(status_sig);
        }

        let poll = Duration::from_millis(universal.poll_hotplug_ms.clamp(500, 10_000));
        match cmd_rx.recv_timeout(poll) {
            Ok(ManagerCmd::UpdateConfig {
                universal: new_u,
                legacy: new_l,
            }) => {
                universal = new_u;
                legacy = new_l;
                last_status_sig = None;
                // Reiniciar el bucle inmediatamente para aplicar el cambio en caliente
            }
            Ok(ManagerCmd::Stop) | Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                for (_, w) in std::mem::take(&mut workers) {
                    w.stop();
                }
                break;
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
        }
    }
}

fn spawn_winusb_reader(
    dev: DetectedDevice,
    profile_override: Option<String>,
    tx: Sender<UniversalHidEvent>,
    repaint: Sender<()>,
) -> ReaderWorker {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let thread_name = format!("hid-u-{:04x}{:04x}", dev.vendor_id, dev.product_id);

    thread::Builder::new()
        .name(thread_name)
        .spawn(move || {
            if let Err(err) = read_winusb_device(&dev, profile_override, &tx, &repaint, &stop_flag)
            {
                if !stop_flag.load(Ordering::Relaxed) {
                    logger::warn(
                        "hid-univ",
                        &format!("Lectura detenida en {}: {err}", dev.display_label()),
                    );
                }
            }
        })
        .ok();

    ReaderWorker { stop }
}

fn read_winusb_device(
    dev: &DetectedDevice,
    profile_override: Option<String>,
    tx: &Sender<UniversalHidEvent>,
    repaint: &Sender<()>,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    let info = nusb::list_devices()
        .map_err(|e| format!("Error enumerando USB: {e}"))?
        .find(|d| {
            d.vendor_id() == dev.vendor_id
                && d.product_id() == dev.product_id
                && (dev.serial_number.is_empty()
                    || d.serial_number().unwrap_or("") == dev.serial_number)
                && (dev.port_chain.is_empty()
                    || format!("bus{}-addr{}", d.bus_number(), d.device_address()) == dev.port_chain)
        })
        .ok_or_else(|| format!("Dispositivo no encontrado: {}", dev.device_id))?;

    let handle = info
        .open()
        .map_err(|e| format!("No se pudo abrir dispositivo WinUSB: {e}"))?;
    let interface = handle
        .claim_interface(dev.interface)
        .map_err(|e| format!("No se pudo reclamar interfaz {}: {e}", dev.interface))?;

    logger::info(
        "hid-univ",
        &format!(
            "Abierto (universal WinUSB): {} | iface {} | ep 0x{:02X} | pkt {}",
            dev.display_label(),
            dev.interface,
            dev.endpoint,
            dev.report_size
        ),
    );

    let mut prev_keys: BTreeSet<u8> = BTreeSet::new();
    let pkt_size = dev.report_size.max(8);
    let mut queue = interface.interrupt_in_queue(dev.endpoint);
    queue.submit(RequestBuffer::new(pkt_size));

    while !stop.load(Ordering::Relaxed) {
        let completion = block_on_once_stoppable(queue.next_complete(), stop);
        let Some(completion) = completion else {
            break;
        };
        match completion.status {
            Ok(()) => {
                let curr = parse_boot_report(&completion.data);
                let (down, up) = diff_report(&prev_keys, &curr);
                prev_keys = curr;
                for usage in up {
                    if let Some(name) = usage_to_name(usage) {
                        let _ = tx.send(UniversalHidEvent::KeyUp {
                            _device_id: dev.device_id.clone(),
                            _key: name.to_string(),
                        });
                        let _ = repaint.send(());
                    }
                }
                for usage in down {
                    if let Some(name) = usage_to_name(usage) {
                        let _ = tx.send(UniversalHidEvent::KeyDown {
                            device_id: dev.device_id.clone(),
                            key: name.to_string(),
                            profile_override: profile_override.clone(),
                        });
                        let _ = repaint.send(());
                    }
                }
                queue.submit(RequestBuffer::new(pkt_size));
            }
            Err(e) => return Err(format!("Lectura USB interrumpida: {e}")),
        }
    }

    Ok(())
}

fn block_on_once_stoppable<F: std::future::Future>(
    fut: F,
    stop: &Arc<AtomicBool>,
) -> Option<F::Output> {
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    fn clone(ptr: *const ()) -> RawWaker {
        RawWaker::new(ptr, &VTABLE)
    }
    fn wake(ptr: *const ()) {
        let th = unsafe { &*(ptr as *const thread::Thread) };
        th.unpark();
    }
    fn wake_by_ref(ptr: *const ()) {
        let th = unsafe { &*(ptr as *const thread::Thread) };
        th.unpark();
    }
    fn drop_waker(_: *const ()) {}

    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, wake, wake_by_ref, drop_waker);

    let th = thread::current();
    let waker = unsafe { Waker::from_raw(RawWaker::new(&th as *const _ as *const (), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = std::pin::pin!(fut);
    loop {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(val) => return Some(val),
            Poll::Pending => thread::park_timeout(Duration::from_millis(50)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn parse_vid_pid_iface_standard_windows_path() {
        let p = r"\\?\HID#VID_0C45&PID_8009&MI_01&Col03#8&ef21f2a&0&0002#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}";
        assert_eq!(parse_vid_pid_iface_from_path(p), (0x0C45, 0x8009, 1));
    }

    #[test]
    fn identical_keyboards_match_by_port_not_confused() {
        let kbd_a = DetectedDevice {
            device_id: "winusb:2A7A:6A23:i0:bus1-addr2".into(),
            vendor_id: 0x2A7A,
            product_id: 0x6A23,
            interface: 0,
            endpoint: 0x81,
            report_size: 8,
            serial_number: String::new(),
            port_chain: "bus1-addr2".into(),
            device_path: String::new(),
            manufacturer: String::new(),
            name: "USB KB".into(),
            driver: DriverBackend::WinUsb,
            is_openable_winusb: true,
        };
        let kbd_b = DetectedDevice {
            device_id: "winusb:2A7A:6A23:i0:bus1-addr5".into(),
            port_chain: "bus1-addr5".into(),
            ..kbd_a.clone()
        };
        let assigned_b = kbd_b.to_assigned(DeviceRole::Secondary);
        assert_eq!(
            match_assigned_to_detected(&assigned_b, &[kbd_a, kbd_b]),
            Some(1)
        );
    }

    #[test]
    fn match_refuses_ambiguous_identical_keyboards() {
        let kbd_a = DetectedDevice {
            device_id: "winusb:1111:2222:i0:bus1-addr2".into(),
            vendor_id: 0x1111,
            product_id: 0x2222,
            interface: 0,
            endpoint: 0x81,
            report_size: 8,
            serial_number: String::new(),
            port_chain: "bus1-addr2".into(),
            device_path: String::new(),
            manufacturer: String::new(),
            name: "Generic KB".into(),
            driver: DriverBackend::WinUsb,
            is_openable_winusb: true,
        };
        let kbd_b = DetectedDevice {
            device_id: "winusb:1111:2222:i0:bus1-addr7".into(),
            port_chain: "bus1-addr7".into(),
            ..kbd_a.clone()
        };
        let legacy_assigned = AssignedDevice {
            device_id: "legacy:1111:2222:i0".into(),
            vendor_id: 0x1111,
            product_id: 0x2222,
            interface: 0,
            endpoint: 0x81,
            report_size: 8,
            serial_number: String::new(),
            port_chain: String::new(),
            device_path: String::new(),
            name: "Generic KB".into(),
            driver: "WinUSB".into(),
            role: DeviceRole::Secondary,
            enabled: true,
            profile_override: None,
        };
        assert_eq!(
            match_assigned_to_detected(&legacy_assigned, &[kbd_a, kbd_b]),
            None
        );
    }

    #[test]
    fn legacy_config_json_deserializes_with_universal_defaults() {
        let json = r#"{
            "version": 1,
            "active_profile": "Principal",
            "settings": {
                "device": { "vendor_id": 10874, "product_id": 27171, "interface": 0, "endpoint": 129, "report_size": 8, "name": "Test KB", "driver": "WinUSB" }
            },
            "profiles": {}
        }"#;
        let cfg: Config = serde_json::from_str(json).expect("Config legacy debe cargar");
        let eff = cfg
            .settings
            .universal_devices
            .effective_secondary_devices(&cfg.settings.device);
        assert_eq!(eff.len(), 1);
        assert_eq!(eff[0].vendor_id, 10874);
        assert_eq!(eff[0].product_id, 27171);
    }
}
