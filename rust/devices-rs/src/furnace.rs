//! Чтение печи по Modbus RTU: активный опрос и пассивное прослушивание RS-485.

use crate::modbus::{crc16_modbus, Frame, RtuParser};
use crate::serial_port::{ComPort, PortSettings};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct FurnaceConfig {
    pub enabled: bool,
    pub port: String,
    pub baudrate: u32,
    pub bytesize: u8,
    pub parity: String,
    pub stopbits: f32,
    pub timeout: f32,
    pub slave_id: u8,
    pub register_pv: u16,
    pub register_sv: u16,
    pub scale_factor: f64,
    pub register_mode_pv: u8,
    pub register_mode_sv: u8,
    pub read_only: bool,
}

impl Default for FurnaceConfig {
    fn default() -> Self {
        Self {
            // ровно как config.yaml / Python-оригинал: dk518, 7E1, FC4, регистры 90/91
            enabled: true,
            port: "COM20".to_string(),
            baudrate: 9600,
            bytesize: 7,
            parity: "E".to_string(),
            stopbits: 1.0,
            timeout: 1.5,
            slave_id: 1,
            register_pv: 90,
            register_sv: 91,
            scale_factor: 0.1,
            register_mode_pv: 4,
            register_mode_sv: 4,
            read_only: true,
        }
    }
}

/// Кадр запроса чтения регистров (функции 3 и 4).
pub fn build_read_request(slave_id: u8, function_code: u8, address: u16, quantity: u16) -> Vec<u8> {
    let mut frame = vec![
        slave_id,
        function_code,
        (address >> 8) as u8,
        (address & 0xFF) as u8,
        (quantity >> 8) as u8,
        (quantity & 0xFF) as u8,
    ];
    let crc = crc16_modbus(&frame);
    frame.push((crc & 0xFF) as u8);
    frame.push((crc >> 8) as u8);
    frame
}

/// Разбирает ответ на запрос чтения: возвращает регистры.
pub fn parse_read_response(frame: &[u8], slave_id: u8, function_code: u8) -> Option<Vec<u16>> {
    if frame.len() < 5 {
        return None;
    }
    if frame[0] != slave_id || frame[1] != function_code {
        return None;
    }
    if !crate::modbus::is_valid_crc(frame) {
        return None;
    }
    let byte_count = frame[2] as usize;
    if byte_count % 2 != 0 || frame.len() < 3 + byte_count + 2 {
        return None;
    }
    let data = &frame[3..3 + byte_count];
    let mut out = Vec::with_capacity(byte_count / 2);
    let mut i = 0;
    while i + 1 < data.len() {
        out.push(((data[i] as u16) << 8) | data[i + 1] as u16);
        i += 2;
    }
    Some(out)
}

pub struct FurnaceReader {
    config: FurnaceConfig,
    test_mode: bool,
    port: Option<ComPort>,
    next_connect_at: Instant,
    test_started: Instant,
    pub last_error: String,
}

impl FurnaceReader {
    pub fn new(config: FurnaceConfig, test_mode: bool) -> Self {
        let mut reader = Self {
            config,
            test_mode,
            port: None,
            next_connect_at: Instant::now(),
            test_started: Instant::now(),
            last_error: String::new(),
        };
        if reader.config.enabled && !reader.test_mode {
            reader.connect();
        }
        reader
    }

    pub fn config(&self) -> &FurnaceConfig {
        &self.config
    }

    pub fn connect(&mut self) -> bool {
        if !self.config.enabled || self.test_mode {
            return false;
        }
        self.close();
        let settings = PortSettings::furnace(
            &self.config.port,
            self.config.baudrate,
            self.config.bytesize,
            &self.config.parity,
            self.config.stopbits,
            self.config.timeout,
        );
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
        self.port.is_some()
    }

    pub fn read_pv(&mut self) -> Option<f64> {
        if self.test_mode {
            let t = self.test_started.elapsed().as_secs_f64();
            return Some(simulated_furnace_pv(t));
        }
        self.read_register_scaled(self.config.register_pv, self.config.register_mode_pv)
    }

    pub fn read_sv(&mut self) -> Option<f64> {
        if self.test_mode {
            let t = self.test_started.elapsed().as_secs_f64();
            return Some(simulated_furnace_sv(t));
        }
        self.read_register_scaled(self.config.register_sv, self.config.register_mode_sv)
    }

    /// Одно чтение пары регистров, если они соседние и с одинаковой функцией.
    pub fn read_temperatures(&mut self) -> (Option<f64>, Option<f64>) {
        if self.test_mode {
            return (self.read_pv(), self.read_sv());
        }
        if self.config.register_sv == self.config.register_pv.wrapping_add(1)
            && self.config.register_mode_pv == self.config.register_mode_sv
        {
            if let Some(values) = self.read_block(self.config.register_pv, 2, self.config.register_mode_pv) {
                if values.len() >= 2 {
                    let scale = self.config.scale_factor;
                    return (
                        Some(values[0] as f64 * scale),
                        Some(values[1] as f64 * scale),
                    );
                }
            }
        }
        (self.read_pv(), self.read_sv())
    }

    fn read_register_scaled(&mut self, address: u16, function_code: u8) -> Option<f64> {
        if !self.config.enabled {
            return None;
        }
        let values = self.read_block(address, 1, function_code)?;
        values.first().map(|v| *v as f64 * self.config.scale_factor)
    }

    fn read_block(&mut self, address: u16, count: u16, function_code: u8) -> Option<Vec<u16>> {
        if !self.ensure_connection() {
            return None;
        }
        let request = build_read_request(self.config.slave_id, function_code, address, count);
        let timeout = Duration::from_secs_f32(self.config.timeout.max(0.05));

        let Some(port) = self.port.as_mut() else {
            return None;
        };
        port.clear_buffer();
        if let Err(e) = port.write_all(&request) {
            self.last_error = format!("запись в порт печи: {e}");
            self.close();
            self.next_connect_at = Instant::now() + Duration::from_secs(5);
            return None;
        }

        let expected = 5 + (count as usize) * 2;
        let deadline = Instant::now() + timeout;
        let mut buf: Vec<u8> = Vec::with_capacity(expected);
        while Instant::now() < deadline {
            let chunk = self.port.as_mut()?.read_available(256);
            if chunk.is_empty() {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            buf.extend_from_slice(&chunk);
            if let Some(regs) = parse_read_response(&buf, self.config.slave_id, function_code) {
                return Some(regs);
            }
            if buf.len() > 300 {
                buf.clear();
            }
        }
        self.last_error = format!("нет ответа по регистру {address}");
        None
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
}

struct PendingRequest {
    at: Instant,
    slave_id: u8,
    function_code: u8,
    address: u16,
    quantity: u16,
}

/// Пассивный читатель: слушает обмен RS-485 и вытаскивает значения PV/SV.
pub struct PassiveFurnaceReader {
    config: FurnaceConfig,
    test_mode: bool,
    port: Option<ComPort>,
    parser: RtuParser,
    pending: VecDeque<PendingRequest>,
    next_connect_at: Instant,
    test_started: Instant,
    pv: Option<(f64, Instant)>,
    sv: Option<(f64, Instant)>,
    pub last_error: String,
}

const MAX_PENDING_AGE: Duration = Duration::from_secs(10);

impl PassiveFurnaceReader {
    pub fn new(config: FurnaceConfig, test_mode: bool) -> Self {
        let allow_masked = config.bytesize == 7;
        let mut reader = Self {
            config,
            test_mode,
            port: None,
            parser: RtuParser::new(allow_masked),
            pending: VecDeque::new(),
            next_connect_at: Instant::now(),
            test_started: Instant::now(),
            pv: None,
            sv: None,
            last_error: String::new(),
        };
        if reader.config.enabled && !reader.test_mode {
            reader.connect();
        }
        reader
    }

    pub fn connect(&mut self) -> bool {
        if !self.config.enabled || self.test_mode {
            return false;
        }
        self.close();
        let settings = PortSettings::furnace(
            &self.config.port,
            self.config.baudrate,
            self.config.bytesize,
            &self.config.parity,
            self.config.stopbits,
            self.config.timeout,
        );
        match ComPort::open(settings) {
            Ok(mut port) => {
                // python open_passive_furnace_serial: rts = False, dtr = False
                let _ = port.release_handshake_lines();
                self.port = Some(port);
                self.next_connect_at = Instant::now();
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
        let hold = Duration::from_secs_f32((self.config.timeout * 8.0).max(3.0));
        [self.pv, self.sv]
            .iter()
            .flatten()
            .any(|(_, at)| at.elapsed() <= hold)
    }

    pub fn read_pv(&mut self) -> Option<f64> {
        self.read_temperatures().0
    }

    pub fn read_sv(&mut self) -> Option<f64> {
        self.read_temperatures().1
    }

    pub fn read_temperatures(&mut self) -> (Option<f64>, Option<f64>) {
        if self.test_mode {
            let t = self.test_started.elapsed().as_secs_f64();
            return (Some(simulated_furnace_pv(t)), Some(simulated_furnace_sv(t)));
        }
        self.drain_serial();
        (self.pv.map(|v| v.0), self.sv.map(|v| v.0))
    }

    fn drain_serial(&mut self) {
        if !self.config.enabled {
            return;
        }
        if self.port.is_none() && Instant::now() >= self.next_connect_at && !self.connect() {
            return;
        }
        let Some(port) = self.port.as_mut() else {
            return;
        };
        let chunk = port.read_available(4096);
        if chunk.is_empty() {
            return;
        }
        for frame in self.parser.feed(&chunk) {
            self.process_frame(frame);
        }
    }

    fn process_frame(&mut self, frame: Frame) {
        let now = Instant::now();
        while let Some(front) = self.pending.front() {
            if now.saturating_duration_since(front.at) <= MAX_PENDING_AGE {
                break;
            }
            self.pending.pop_front();
        }

        if frame.slave_id != self.config.slave_id {
            return;
        }
        if frame.is_read_request() {
            let (Some(address), Some(quantity)) = (frame.starting_address(), frame.quantity()) else {
                return;
            };
            let end = address.saturating_add(quantity).saturating_sub(1);
            let covers = (address <= self.config.register_pv && self.config.register_pv <= end)
                || (address <= self.config.register_sv && self.config.register_sv <= end);
            if covers {
                self.pending.push_back(PendingRequest {
                    at: now,
                    slave_id: frame.slave_id,
                    function_code: frame.function_code,
                    address,
                    quantity,
                });
            }
            return;
        }
        if !frame.is_read_response() {
            return;
        }
        let registers = frame.registers();
        if registers.is_empty() {
            return;
        }
        let mut matched = None;
        let mut rest = VecDeque::new();
        while let Some(req) = self.pending.pop_front() {
            if matched.is_none()
                && req.slave_id == frame.slave_id
                && req.function_code == frame.function_code
                && req.quantity as usize == registers.len()
            {
                matched = Some(req);
                continue;
            }
            rest.push_back(req);
        }
        self.pending = rest;
        let Some(req) = matched else {
            return;
        };
        let scale = self.config.scale_factor;
        for (index, raw) in registers.iter().enumerate() {
            let address = req.address.saturating_add(index as u16);
            let value = *raw as f64 * scale;
            if address == self.config.register_pv {
                self.pv = Some((value, now));
            } else if address == self.config.register_sv {
                self.sv = Some((value, now));
            }
        }
    }
}

pub fn simulated_furnace_pv(elapsed_s: f64) -> f64 {
    let base = (25.0 + elapsed_s * 2.4).min(650.0);
    round2(base + (elapsed_s / 6.0).sin() * 3.0)
}

pub fn simulated_furnace_sv(elapsed_s: f64) -> f64 {
    if elapsed_s >= 30.0 { 650.0 } else { 400.0 }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    #[test]
    fn request_frame_matches_reference() {
        // эталон из instruments/test_rs485_listener_parser.py
        assert_eq!(build_read_request(1, 3, 0x15, 3), hex("01 03 00 15 00 03 14 0F"));
    }

    #[test]
    fn response_parsed_to_registers() {
        let frame = hex("01 03 06 00 03 10 68 00 0A 60 6E");
        assert_eq!(parse_read_response(&frame, 1, 3), Some(vec![3, 4200, 10]));
    }

    #[test]
    fn bad_crc_rejected() {
        let mut frame = hex("01 03 06 00 03 10 68 00 0A 60 6E");
        frame[3] ^= 0xFF;
        assert_eq!(parse_read_response(&frame, 1, 3), None);
    }

    #[test]
    fn wrong_slave_rejected() {
        let frame = hex("01 03 06 00 03 10 68 00 0A 60 6E");
        assert_eq!(parse_read_response(&frame, 2, 3), None);
    }

    #[test]
    fn simulation_reference_values() {
        // эталон посчитан по app/devices/runtime/simulated_values.py
        assert!((simulated_furnace_pv(0.0) - 25.0).abs() < 1e-9);
        assert!((simulated_furnace_sv(29.9) - 400.0).abs() < 1e-9);
        assert!((simulated_furnace_sv(30.0) - 650.0).abs() < 1e-9);
        assert!((simulated_furnace_pv(1000.0) - 6500.0_f64.min(650.0 + (1000.0_f64 / 6.0).sin() * 3.0)).abs() < 5.0);
    }

    #[test]
    fn passive_reader_pairs_request_with_response() {
        let mut reader = PassiveFurnaceReader::new(
            FurnaceConfig {
                enabled: true,
                register_pv: 0x15,
                register_sv: 0x17,
                scale_factor: 0.1,
                ..Default::default()
            },
            true,
        );
        // прямой вызов разбора кадров (без порта)
        let mut parser = RtuParser::new(true);
        for frame in parser.feed(&hex("01 03 00 15 00 03 14 0F 01 03 06 00 03 10 68 00 0A 60 6E")) {
            reader.process_frame(frame);
        }
        assert!((reader.pv.unwrap().0 - 0.3).abs() < 1e-9);
        assert!((reader.sv.unwrap().0 - 1.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod dk518_tests {
    use super::*;

    #[test]
    fn dk518_request_matches_python() {
        // config.yaml: function 4, address 90, count 2
        let q = build_read_request(1, 4, 90, 2);
        assert_eq!(
            q,
            vec![0x01, 0x04, 0x00, 0x5A, 0x00, 0x02, 0x51, 0xD8]
        );
    }

    #[test]
    fn dk518_response_parses_and_scales() {
        let resp = [0x01u8, 0x04, 0x04, 0x10, 0x69, 0x10, 0x68, 0x23, 0x76];
        let regs = parse_read_response(&resp, 1, 4).expect("ответ должен разобраться");
        assert_eq!(regs, vec![4201, 4200]);
        let cfg = FurnaceConfig::default();
        assert_eq!(regs[0] as f64 * cfg.scale_factor, 420.1);
        assert_eq!(regs[1] as f64 * cfg.scale_factor, 420.0);
    }

    #[test]
    fn dk518_port_is_7e1() {
        let cfg = FurnaceConfig::default();
        assert_eq!(cfg.bytesize, 7);
        assert_eq!(cfg.parity, "E");
        assert_eq!(cfg.register_mode_pv, 4);
        assert_eq!(cfg.register_pv, 90);
    }
}
