//! Последовательный порт: открытие с параметрами профиля и построчное чтение.

use serialport::{DataBits, Parity, SerialPort, StopBits};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct PortSettings {
    pub port: String,
    pub baudrate: u32,
    pub bytesize: u8,
    pub parity: char,
    pub stopbits: f32,
    pub timeout: Duration,
}

impl PortSettings {
    pub fn scale(port: &str, baudrate: u32, timeout_s: f32) -> Self {
        Self {
            port: port.trim().to_string(),
            baudrate,
            bytesize: 8,
            parity: 'N',
            stopbits: 1.0,
            timeout: Duration::from_secs_f32(timeout_s.max(0.05)),
        }
    }

    pub fn furnace(port: &str, baudrate: u32, bytesize: u8, parity: &str, stopbits: f32, timeout_s: f32) -> Self {
        Self {
            port: port.trim().to_string(),
            baudrate,
            bytesize,
            parity: parity.chars().next().unwrap_or('N'),
            stopbits,
            timeout: Duration::from_secs_f32(timeout_s.max(0.05)),
        }
    }
}

pub struct ComPort {
    inner: Box<dyn SerialPort>,
    line: Vec<u8>,
    settings: PortSettings,
}

impl ComPort {
    pub fn open(settings: PortSettings) -> Result<Self, String> {
        let data_bits = match settings.bytesize {
            5 => DataBits::Five,
            6 => DataBits::Six,
            7 => DataBits::Seven,
            _ => DataBits::Eight,
        };
        let parity = match settings.parity.to_ascii_uppercase() {
            'E' => Parity::Even,
            'O' => Parity::Odd,
            _ => Parity::None,
        };
        let stop_bits = if (settings.stopbits - 1.5).abs() < 0.01 {
            StopBits::Two
        } else if (settings.stopbits - 2.0).abs() < 0.01 {
            StopBits::Two
        } else {
            StopBits::One
        };

        // \.\COMxx собирает сам драйвер serialport; нам важно отдать чистое имя
        // без префикса (иначе он удвоится), а путь проверяем в device_path().
        let name = normalize_port(&settings.port);
        let port = serialport::new(&name, settings.baudrate)
            .data_bits(data_bits)
            .parity(parity)
            .stop_bits(stop_bits)
            .timeout(settings.timeout)
            .dtr_on_open(true)
            .open()
            .map_err(|e| format!("{}: {}", name, e))?;

        Ok(Self {
            inner: port,
            line: Vec::with_capacity(256),
            settings,
        })
    }

    pub fn settings(&self) -> &PortSettings {
        &self.settings
    }

    pub fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        self.inner.write_all(data).map_err(|e| e.to_string())?;
        self.inner.flush().map_err(|e| e.to_string())
    }

    /// Python open_passive_furnace_serial после открытия делает
    /// rts = False, dtr = False; без этого half-duplex RS-485 адаптер
    /// может не слышать входящий трафик печи.
    pub fn release_handshake_lines(&mut self) -> Result<(), String> {
        self.inner.write_request_to_send(false).map_err(|e| e.to_string())?;
        self.inner.write_data_terminal_ready(false).map_err(|e| e.to_string())
    }

    pub fn bytes_available(&mut self) -> usize {
        self.inner.bytes_to_read().unwrap_or(0) as usize
    }

    pub fn set_timeout(&mut self, timeout: Duration) -> Result<(), String> {
        self.inner.set_timeout(timeout).map_err(|e| e.to_string())
    }

    /// Читает сырые байты (для пассивного прослушивания RS-485).
    pub fn read_available(&mut self, max: usize) -> Vec<u8> {
        let waiting = self.bytes_available();
        if waiting == 0 {
            return Vec::new();
        }
        let take = waiting.min(max.max(1));
        let mut buf = vec![0u8; take];
        match self.inner.read(&mut buf) {
            Ok(n) if n > 0 => {
                buf.truncate(n);
                buf
            }
            _ => Vec::new(),
        }
    }

    /// Читает строку до `\n` с ограничением по времени. Возвращает None по таймауту.
    pub fn read_line(&mut self, timeout: Duration) -> Option<String> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(pos) = self.line.iter().position(|b| *b == b'\n') {
                let mut chunk: Vec<u8> = self.line.drain(..=pos).collect();
                while chunk.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
                    chunk.pop();
                }
                return Some(String::from_utf8_lossy(&chunk).trim().to_string());
            }
            if Instant::now() >= deadline {
                // отдаём то, что успело накопиться без перевода строки
                if self.line.is_empty() {
                    return None;
                }
                let chunk = std::mem::take(&mut self.line);
                return Some(String::from_utf8_lossy(&chunk).trim().to_string());
            }
            let mut buf = [0u8; 256];
            match self.inner.read(&mut buf) {
                Ok(0) => {}
                Ok(n) => {
                    self.line.extend_from_slice(&buf[..n]);
                    if self.line.len() > 4096 {
                        let overflow = self.line.len() - 4096;
                        self.line.drain(..overflow);
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(_) => return None,
            }
        }
    }

    pub fn clear_buffer(&mut self) {
        self.line.clear();
        let _ = self.inner.clear(serialport::ClearBuffer::Input);
    }

    pub fn close(self) {
        drop(self);
    }
}

/// Имя порта без префикса \.\ и пробелов.
pub fn normalize_port(name: &str) -> String {
    let t = name.trim();
    let t = t.strip_prefix("\\\\.\\").unwrap_or(t);
    t.trim().to_string()
}

/// Win32-путь для CreateFile: для COMxx — \.\COMxx (обязательно для COM10+).
pub fn device_path(name: &str) -> String {
    let n = normalize_port(name);
    let up = n.to_ascii_uppercase();
    if up.starts_with("COM")
        && up.len() > 3
        && up[3..].chars().all(|c| c.is_ascii_digit())
    {
        format!("\\\\.\\{n}")
    } else {
        n
    }
}

/// "USB Serial Port (COM6)" -> ("COM6", "USB Serial Port").
pub fn split_friendly(friendly: &str) -> Option<(String, String)> {
    let l = friendly.rfind('(')?;
    let r = friendly.rfind(')')?;
    if r <= l {
        return None;
    }
    let inside = friendly[l + 1..r].trim().to_ascii_uppercase();
    if !inside.starts_with("COM") || inside.len() <= 3 {
        return None;
    }
    if !inside[3..].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((inside, friendly[..l].trim().to_string()))
}

#[cfg(windows)]
mod winports {
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Guid {
        pub d1: u32,
        pub d2: u16,
        pub d3: u16,
        pub d4: [u8; 8],
    }

    const GUID_DEVCLASS_PORTS: Guid = Guid {
        d1: 0x4d36e978,
        d2: 0xe325,
        d3: 0x11ce,
        d4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
    };
    const ZERO_GUID: Guid = Guid { d1: 0, d2: 0, d3: 0, d4: [0; 8] };

    #[repr(C)]
    struct SpDevInfoData {
        cb_size: u32,
        class_guid: Guid,
        dev_inst: u32,
        reserved: usize,
    }

    #[link(name = "setupapi")]
    unsafe extern "system" {
        fn SetupDiGetClassDevsW(
            class_guid: *const Guid,
            enumerator: *const u16,
            parent: isize,
            flags: u32,
        ) -> isize;
        fn SetupDiEnumDeviceInfo(set: isize, index: u32, data: *mut SpDevInfoData) -> i32;
        fn SetupDiGetDeviceRegistryPropertyW(
            set: isize,
            data: *mut SpDevInfoData,
            property: u32,
            reg_type: *mut u32,
            buffer: *mut u8,
            size: u32,
            required: *mut u32,
        ) -> i32;
        fn SetupDiDestroyDeviceInfoList(set: isize) -> i32;
    }

    const DIGCF_PRESENT: u32 = 0x2;
    const SPDRP_FRIENDLYNAME: u32 = 0xC;
    const INVALID: isize = -1;

    /// Дружественные имена устройств класса Ports ("USB Serial Port (COM6)").
    pub fn friendly_names() -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let set = SetupDiGetClassDevsW(&GUID_DEVCLASS_PORTS, std::ptr::null(), 0, DIGCF_PRESENT);
            if set == INVALID {
                return out;
            }
            let mut idx = 0u32;
            loop {
                let mut data = SpDevInfoData {
                    cb_size: std::mem::size_of::<SpDevInfoData>() as u32,
                    class_guid: ZERO_GUID,
                    dev_inst: 0,
                    reserved: 0,
                };
                if SetupDiEnumDeviceInfo(set, idx, &mut data) == 0 {
                    break;
                }
                let mut buf = [0u16; 512];
                let mut need = 0u32;
                let ok = SetupDiGetDeviceRegistryPropertyW(
                    set,
                    &mut data,
                    SPDRP_FRIENDLYNAME,
                    std::ptr::null_mut(),
                    buf.as_mut_ptr() as *mut u8,
                    (buf.len() * 2) as u32,
                    &mut need,
                );
                if ok != 0 {
                    let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
                    if len > 0 {
                        let s: std::ffi::OsString =
                            std::ffi::OsString::from_wide(&buf[..len]);
                        out.push(s.to_string_lossy().to_string());
                    }
                }
                idx += 1;
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        out
    }
}

/// Список доступных COM-портов: (имя, описание) для автопоиска и ComboBox.
pub fn list_ports() -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let label = match &p.port_type {
                serialport::SerialPortType::UsbPort(info) => {
                    format!("USB {:04X}:{:04X}", info.vid, info.pid)
                }
                _ => String::new(),
            };
            (normalize_port(&p.port_name), label)
        })
        .collect();

    #[cfg(windows)]
    {
        let names = winports::friendly_names();
        for (name, desc) in list.iter_mut() {
            if let Some((_, d)) = names
                .iter()
                .filter_map(|f| split_friendly(f))
                .find(|(n, _)| n == name)
            {
                if !d.is_empty() {
                    *desc = d;
                }
            }
        }
    }

    list.sort_by_key(|(n, _)| {
        n.to_ascii_uppercase()
            .strip_prefix("COM")
            .and_then(|x| x.parse::<u32>().ok())
            .unwrap_or(u32::MAX)
    });
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_parity_parsing() {
        let s = PortSettings::furnace("COM7", 9600, 7, "E", 1.0, 1.0);
        assert_eq!(s.parity, 'E');
        assert_eq!(s.bytesize, 7);
        let s2 = PortSettings::scale(" COM20 ", 9600, 1.0);
        assert_eq!(s2.port, "COM20");
    }

    #[test]
    fn open_missing_port_returns_error() {
        let s = PortSettings::scale("COM253", 9600, 0.1);
        assert!(ComPort::open(s).is_err());
    }

    #[test]
    fn win_device_path_for_high_com() {
        assert_eq!(device_path("COM20"), "\\\\.\\COM20");
        assert_eq!(device_path("com6"), "\\\\.\\com6");
        assert_eq!(normalize_port(" \\\\.\\COM20 "), "COM20");
        assert_eq!(device_path("ttyUSB0"), "ttyUSB0");
    }

    #[test]
    fn friendly_name_parsing() {
        assert_eq!(
            split_friendly("USB Serial Port (COM6)"),
            Some(("COM6".to_string(), "USB Serial Port".to_string()))
        );
        assert_eq!(
            split_friendly("Prolific USB-to-Serial Comm Port (COM20)"),
            Some(("COM20".to_string(), "Prolific USB-to-Serial Comm Port".to_string()))
        );
        assert_eq!(split_friendly("Bluetooth Link"), None);
        assert_eq!(split_friendly("Port (COM)"), None);
    }

    #[test]
    fn list_ports_does_not_panic() {
        let ports = list_ports();
        for (name, _) in ports {
            assert!(name.to_ascii_uppercase().starts_with("COM") || !name.is_empty());
        }
    }
}
