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

        let port = serialport::new(&settings.port, settings.baudrate)
            .data_bits(data_bits)
            .parity(parity)
            .stop_bits(stop_bits)
            .timeout(settings.timeout)
            .open()
            .map_err(|e| format!("{}: {}", settings.port, e))?;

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

/// Список доступных COM-портов (для автопоиска и подсказок в интерфейсе).
pub fn list_ports() -> Vec<(String, String)> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let label = match &p.port_type {
                serialport::SerialPortType::UsbPort(info) => {
                    let vid = info.vid;
                    let pid = info.pid;
                    format!("USB {:04X}:{:04X}", vid, pid)
                }
                _ => String::new(),
            };
            (p.port_name, label)
        })
        .collect()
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
}
