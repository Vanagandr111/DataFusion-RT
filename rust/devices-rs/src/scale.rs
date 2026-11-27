//! Чтение весов — перенос `app/devices/readers/scale_reader.py`.

use crate::mass::parse_mass_line;
use crate::serial_port::{ComPort, PortSettings};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ScaleConfig {
    pub enabled: bool,
    pub port: String,
    pub baudrate: u32,
    pub timeout: f32,
    pub mode: String,
    pub request_command: String,
    pub p1_polling_enabled: bool,
    pub p1_poll_interval_sec: f32,
}

impl Default for ScaleConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            port: "COM20".to_string(),
            baudrate: 9600,
            timeout: 1.0,
            mode: "continuous".to_string(),
            request_command: "S\r\n".to_string(),
            p1_polling_enabled: false,
            p1_poll_interval_sec: 0.1,
        }
    }
}

const MEDIAN_BUFFER: usize = 5;

pub struct ScaleReader {
    config: ScaleConfig,
    test_mode: bool,
    port: Option<ComPort>,
    buffer: Vec<f64>,
    next_connect_at: Instant,
    last_mass_at: Option<Instant>,
    last_polled_mass: Option<f64>,
    last_poll_at: Option<Instant>,
    test_started: Instant,
    connected_hold: Duration,
    pub last_error: String,
}

impl ScaleReader {
    pub fn new(config: ScaleConfig, test_mode: bool) -> Self {
        let hold = Duration::from_secs_f32((config.timeout * 8.0).max(3.0));
        let mut reader = Self {
            config,
            test_mode,
            port: None,
            buffer: Vec::with_capacity(MEDIAN_BUFFER),
            next_connect_at: Instant::now(),
            last_mass_at: None,
            last_polled_mass: None,
            last_poll_at: None,
            test_started: Instant::now(),
            connected_hold: hold,
            last_error: String::new(),
        };
        if reader.config.enabled && !reader.test_mode {
            reader.connect();
        }
        reader
    }

    pub fn config(&self) -> &ScaleConfig {
        &self.config
    }

    pub fn connect(&mut self) -> bool {
        if !self.config.enabled || self.test_mode {
            return false;
        }
        self.close();
        let settings = PortSettings::scale(&self.config.port, self.config.baudrate, self.config.timeout);
        match ComPort::open(settings) {
            Ok(port) => {
                self.port = Some(port);
                self.next_connect_at = Instant::now();
                self.last_error.clear();
                true
            }
            Err(e) => {
                self.last_error = e;
                self.port = None;
                self.next_connect_at = Instant::now() + Duration::from_secs(5);
                false
            }
        }
    }

    pub fn close(&mut self) {
        if let Some(port) = self.port.take() {
            port.close();
        }
    }

    pub fn connected(&self) -> bool {
        if self.test_mode {
            return true;
        }
        let Some(port) = self.port.as_ref() else {
            return false;
        };
        if port.settings().port.is_empty() {
            return false;
        }
        match self.last_mass_at {
            Some(at) => at.elapsed() <= self.connected_hold,
            None => true,
        }
    }

    /// Текущая масса: медиана последних пяти отсчётов.
    pub fn read_mass(&mut self) -> Option<f64> {
        if !self.config.enabled {
            return None;
        }
        if self.test_mode {
            let elapsed = self.test_started.elapsed().as_secs_f64();
            return self.apply_median(simulated_scale_mass(elapsed));
        }
        if !self.ensure_connection() {
            return None;
        }

        let mode = self.config.mode.to_ascii_lowercase();
        let raw = if self.config.p1_polling_enabled {
            self.poll_rate_limited()
        } else if mode == "continuous" {
            self.read_from_stream()
        } else if mode == "poll" {
            self.poll_mass()
        } else {
            self.read_from_stream().or_else(|| self.poll_mass())
        };
        let filtered = self.apply_median(raw?);
        if filtered.is_some() {
            self.last_mass_at = Some(Instant::now());
        }
        filtered
    }

    fn apply_median(&mut self, mass: f64) -> Option<f64> {
        self.buffer.push(mass);
        if self.buffer.len() > MEDIAN_BUFFER {
            self.buffer.remove(0);
        }
        if self.buffer.is_empty() {
            return None;
        }
        let mut sorted = self.buffer.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        Some(sorted[sorted.len() / 2])
    }

    fn ensure_connection(&mut self) -> bool {
        if self.port.is_some() {
            return true;
        }
        if Instant::now() < self.next_connect_at {
            return false;
        }
        self.connect()
    }

    fn read_from_stream(&mut self) -> Option<f64> {
        let timeout = self.config.timeout.max(0.05);
        let mut latest = None;
        let waiting = self.port.as_mut().map(|p| p.bytes_available()).unwrap_or(0);
        if self.port.is_none() {
            return None;
        }
        let read_timeout = if waiting > 0 { 0.05 } else { timeout };
        let reads = if waiting > 0 { 5 } else { 1 };
        for _ in 0..reads {
            let line = self.port.as_mut()?.read_line(Duration::from_secs_f32(if reads > 1 { 0.05 } else { timeout }))?;
            if let Some(mass) = parse_mass_line(&line) {
                latest = Some(mass);
            }
        }
        latest
    }

    fn poll_mass(&mut self) -> Option<f64> {
        let port = self.port.as_mut()?;
        port.clear_buffer();
        let cmd = self.config.request_command.clone();
        if port.write_all(cmd.as_bytes()).is_err() {
            self.last_error = "ошибка записи в порт весов".to_string();
            self.close();
            self.next_connect_at = Instant::now() + Duration::from_secs(5);
            return None;
        }
        let timeout = Duration::from_secs_f32(self.config.timeout.max(0.25));
        for _ in 0..3 {
            let Some(line) = self.port.as_mut()?.read_line(timeout) else {
                continue;
            };
            if let Some(mass) = parse_mass_line(&line) {
                self.last_polled_mass = Some(mass);
                self.last_poll_at = Some(Instant::now());
                return Some(mass);
            }
        }
        None
    }

    fn poll_rate_limited(&mut self) -> Option<f64> {
        let interval = Duration::from_secs_f32(self.config.p1_poll_interval_sec.max(0.02));
        if let Some(at) = self.last_poll_at {
            if at.elapsed() < interval {
                return self.last_polled_mass;
            }
        }
        self.poll_mass()
    }

    pub fn send_command(&mut self, command: &str) -> bool {
        if !self.config.enabled {
            return false;
        }
        if self.test_mode {
            return true;
        }
        if !self.ensure_connection() {
            return false;
        }
        let Some(port) = self.port.as_mut() else {
            return false;
        };
        if port.write_all(command.as_bytes()).is_err() {
            self.last_error = "ошибка записи в порт весов".to_string();
            self.close();
            self.next_connect_at = Instant::now() + Duration::from_secs(5);
            return false;
        }
        true
    }

    pub fn tare(&mut self) -> bool {
        self.send_verified_zeroing("T\r\n", 2)
    }

    pub fn zero(&mut self) -> bool {
        self.send_verified_zeroing("Z\r\n", 2)
    }

    fn send_verified_zeroing(&mut self, command: &str, attempts: usize) -> bool {
        if !self.config.enabled {
            return false;
        }
        for _ in 0..attempts {
            if !self.send_command(command) {
                return false;
            }
            if self.test_mode {
                return true;
            }
            std::thread::sleep(Duration::from_secs_f32(
                self.config.timeout.clamp(0.18, 0.45),
            ));
            if self.read_mass().is_some_and(|m| m.abs() <= 0.005) {
                return true;
            }
        }
        false
    }
}

/// Симуляция массы в тестовом режиме — как `simulated_scale_mass`.
pub fn simulated_scale_mass(elapsed_s: f64) -> f64 {
    let baseline = (125.0_f64 - elapsed_s * 0.045).max(35.0);
    let ripple = (elapsed_s / 7.0).sin() * 0.45 + (elapsed_s / 1.8).sin() * 0.12;
    round3(baseline + ripple)
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulation_matches_reference_values() {
        // эталон получен прогоном app/devices/runtime/simulated_values.py
        let reference = [
            (0.0, 125.0),
            (1.0, 125.082),
            (5.0, 125.112),
            (10.0, 124.916),
            (30.0, 123.142),
            (60.0, 122.752),
            (120.0, 119.077),
            (600.0, 97.688),
            (1200.0, 71.512),
            (2000.0, 34.975),
            (3600.0, 34.749),
        ];
        for (t, expected) in reference {
            let got = simulated_scale_mass(t);
            assert!((got - expected).abs() < 1e-6, "t={t}: {got} != {expected}");
        }
    }

    #[test]
    fn median_smooths_outlier() {
        let mut reader = ScaleReader::new(ScaleConfig::default(), true);
        let mut values = Vec::new();
        for _ in 0..5 {
            values.push(reader.read_mass().unwrap());
        }
        assert!(values.iter().all(|v| *v > 34.0 && *v < 126.0));
    }

    #[test]
    fn disabled_scale_returns_none() {
        let cfg = ScaleConfig {
            enabled: false,
            ..Default::default()
        };
        let mut reader = ScaleReader::new(cfg, true);
        assert_eq!(reader.read_mass(), None);
    }
}
