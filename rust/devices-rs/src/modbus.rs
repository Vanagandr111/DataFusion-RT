//! Modbus RTU: CRC, разбор потока байт на кадры — перенос `instruments/rs485_listener.py`.

pub const READ_FUNCTIONS: [u8; 2] = [3, 4];
const MAX_RTU_BUFFER: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Request,
    Response,
    Exception,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrcStatus {
    Exact,
    Masked,
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub raw: Vec<u8>,
    pub decoded: Vec<u8>,
    pub slave_id: u8,
    pub function_code: u8,
    pub payload: Vec<u8>,
    pub kind: FrameKind,
    pub crc: CrcStatus,
}

impl Frame {
    pub fn is_read_request(&self) -> bool {
        self.kind == FrameKind::Request && READ_FUNCTIONS.contains(&self.function_code)
    }

    pub fn is_read_response(&self) -> bool {
        self.kind == FrameKind::Response && READ_FUNCTIONS.contains(&self.function_code)
    }

    pub fn is_exception(&self) -> bool {
        self.kind == FrameKind::Exception
    }

    pub fn byte_count(&self) -> Option<usize> {
        if self.is_read_response() && !self.payload.is_empty() {
            Some(self.payload[0] as usize)
        } else {
            None
        }
    }

    pub fn starting_address(&self) -> Option<u16> {
        if self.is_read_request() && self.payload.len() >= 4 {
            Some(((self.payload[0] as u16) << 8) | self.payload[1] as u16)
        } else {
            None
        }
    }

    pub fn quantity(&self) -> Option<u16> {
        if self.is_read_request() && self.payload.len() >= 4 {
            Some(((self.payload[2] as u16) << 8) | self.payload[3] as u16)
        } else {
            None
        }
    }

    pub fn registers(&self) -> Vec<u16> {
        if !self.is_read_response() {
            return Vec::new();
        }
        let Some(count) = self.byte_count() else {
            return Vec::new();
        };
        if self.payload.len() < count + 1 {
            return Vec::new();
        }
        let data = &self.payload[1..1 + count];
        let mut out = Vec::with_capacity(count / 2);
        let mut i = 0;
        while i + 1 < data.len() {
            out.push(((data[i] as u16) << 8) | data[i + 1] as u16);
            i += 2;
        }
        out
    }
}

pub fn crc16_modbus(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= byte as u16;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

pub fn is_valid_crc(frame: &[u8]) -> bool {
    if frame.len() < 4 {
        return false;
    }
    let body = &frame[..frame.len() - 2];
    let received = (frame[frame.len() - 2] as u16) | ((frame[frame.len() - 1] as u16) << 8);
    crc16_modbus(body) == received
}

/// Проверка кадра с допуском на маскированный CRC (профиль 7 бит данных).
pub fn validate_candidate(frame: &[u8], allow_masked: bool) -> Option<(CrcStatus, Vec<u8>)> {
    if frame.len() < 4 {
        return None;
    }
    if is_valid_crc(frame) {
        return Some((CrcStatus::Exact, frame.to_vec()));
    }
    if !allow_masked {
        return None;
    }
    let body = &frame[..frame.len() - 2];
    let lo = frame[frame.len() - 2];
    let hi = frame[frame.len() - 1];
    if body.len() > 16 {
        return None;
    }
    for mask in 0u32..(1u32 << body.len()) {
        let mut candidate = body.to_vec();
        for (i, byte) in candidate.iter_mut().enumerate() {
            if mask & (1 << i) != 0 {
                *byte |= 0x80;
            }
        }
        let crc = crc16_modbus(&candidate);
        if (crc & 0x7F) as u8 == lo && ((crc >> 8) & 0x7F) as u8 == hi {
            let mut decoded = candidate.clone();
            decoded.push((crc & 0xFF) as u8);
            decoded.push((crc >> 8) as u8);
            return Some((CrcStatus::Masked, decoded));
        }
    }
    None
}

pub struct RtuParser {
    buffer: Vec<u8>,
    allow_masked: bool,
}

enum Probe {
    NeedMore,
    Drop,
    Frame {
        kind: FrameKind,
        len: usize,
        decoded: Vec<u8>,
        crc: CrcStatus,
    },
}

impl RtuParser {
    pub fn new(allow_masked: bool) -> Self {
        Self {
            buffer: Vec::with_capacity(512),
            allow_masked,
        }
    }

    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Frame> {
        if chunk.is_empty() {
            return Vec::new();
        }
        self.buffer.extend_from_slice(chunk);
        if self.buffer.len() > MAX_RTU_BUFFER {
            let overflow = self.buffer.len() - MAX_RTU_BUFFER;
            self.buffer.drain(..overflow);
        }
        self.extract()
    }

    pub fn remainder(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.buffer)
    }

    fn extract(&mut self) -> Vec<Frame> {
        let mut frames = Vec::new();
        loop {
            if self.buffer.is_empty() {
                break;
            }
            match self.probe() {
                Probe::NeedMore => break,
                Probe::Drop => {
                    self.buffer.remove(0);
                }
                Probe::Frame {
                    kind,
                    len,
                    decoded,
                    crc,
                } => {
                    let raw: Vec<u8> = self.buffer.drain(..len).collect();
                    let slave_id = raw[0];
                    let function_code = raw[1];
                    let payload = raw[2..raw.len() - 2].to_vec();
                    frames.push(Frame {
                        raw,
                        decoded,
                        slave_id,
                        function_code,
                        payload,
                        kind,
                        crc,
                    });
                }
            }
        }
        frames
    }

    fn probe(&self) -> Probe {
        if self.buffer.len() < 2 {
            return Probe::NeedMore;
        }
        let slave_id = self.buffer[0];
        let function_code = self.buffer[1];
        if slave_id == 0 || slave_id > 247 {
            return Probe::Drop;
        }
        if READ_FUNCTIONS.contains(&function_code) {
            return self.probe_read();
        }
        if READ_FUNCTIONS
            .iter()
            .any(|f| (*f | 0x80) == function_code)
        {
            return self.probe_exception();
        }
        Probe::Drop
    }

    fn probe_exception(&self) -> Probe {
        const LEN: usize = 5;
        if self.buffer.len() < LEN {
            return Probe::NeedMore;
        }
        let candidate = &self.buffer[..LEN];
        match validate_candidate(candidate, self.allow_masked) {
            Some((crc, decoded)) => Probe::Frame {
                kind: FrameKind::Exception,
                len: LEN,
                decoded,
                crc,
            },
            None => Probe::Drop,
        }
    }

    fn probe_read(&self) -> Probe {
        let mut candidates: Vec<(FrameKind, usize)> = Vec::new();
        let mut need_more = false;

        if self.buffer.len() >= 3 {
            let byte_count = self.buffer[2] as usize;
            if byte_count > 0 && byte_count <= 250 && byte_count % 2 == 0 {
                let response_len = 5 + byte_count;
                if self.buffer.len() >= response_len {
                    candidates.push((FrameKind::Response, response_len));
                } else {
                    need_more = true;
                }
            }
        } else {
            need_more = true;
        }

        const REQUEST_LEN: usize = 8;
        if self.buffer.len() >= REQUEST_LEN {
            let quantity = if self.buffer.len() >= 6 {
                ((self.buffer[4] as u16) << 8) | self.buffer[5] as u16
            } else {
                0
            };
            if quantity > 0 && quantity <= 125 {
                candidates.push((FrameKind::Request, REQUEST_LEN));
            }
        } else {
            need_more = true;
        }

        for (kind, len) in candidates {
            if let Some((crc, decoded)) = validate_candidate(&self.buffer[..len], self.allow_masked) {
                return Probe::Frame {
                    kind,
                    len,
                    decoded,
                    crc,
                };
            }
        }

        if need_more { Probe::NeedMore } else { Probe::Drop }
    }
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
    fn crc_known_values() {
        // 01 03 00 00 00 0A -> CRC CD C5 (little endian в кадре)
        let body = hex("01 03 00 00 00 0A");
        assert_eq!(crc16_modbus(&body), 0xCDC5);
    }

    #[test]
    fn split_response_then_request_04_03() {
        let mut p = RtuParser::new(true);
        let frames = p.feed(&hex("01 04 06 02 31 01 74 00 60 5D 4D 01 03 00 15 00 03 14 0F"));
        let raw: Vec<String> = frames
            .iter()
            .map(|f| f.raw.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "))
            .collect();
        assert_eq!(raw, vec![
            "01 04 06 02 31 01 74 00 60 5D 4D".to_string(),
            "01 03 00 15 00 03 14 0F".to_string()
        ]);
        assert_eq!(frames[0].registers(), vec![0x0231, 0x0174, 0x0060]);
        assert_eq!(frames[1].starting_address(), Some(0x15));
        assert_eq!(frames[1].quantity(), Some(3));
    }

    #[test]
    fn split_response_then_request_03_03() {
        let mut p = RtuParser::new(true);
        let frames = p.feed(&hex("01 03 06 00 00 00 01 00 02 71 74 01 03 00 56 00 03 65 5B"));
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].registers(), vec![0, 1, 2]);
        assert_eq!(frames[1].starting_address(), Some(0x56));
    }

    #[test]
    fn split_across_chunks() {
        let mut p = RtuParser::new(true);
        let all = hex("01 03 06 00 03 10 68 00 0A 60 6E");
        assert!(p.feed(&all[..4]).is_empty());
        let frames = p.feed(&all[4..]);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].registers(), vec![0x0003, 0x1068, 0x000A]);
    }

    #[test]
    fn garbage_byte_dropped() {
        let mut p = RtuParser::new(false);
        let mut data = vec![0xFFu8];
        data.extend(hex("01 03 00 15 00 03 14 0F"));
        let frames = p.feed(&data);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].starting_address(), Some(0x15));
    }

    #[test]
    fn masked_crc_accepted_only_when_allowed() {
        let good = hex("01 03 00 15 00 03 14 0F");
        assert!(validate_candidate(&good, false).is_some());
        let mut masked = good.clone();
        // портим старший бит данных и оба байта CRC по маске 0x7F
        masked[4] |= 0x80;
        let body = &masked[..masked.len() - 2];
        let crc = crc16_modbus(&body[..body.len() - 0]);
        let _ = crc;
        // для маскированного CRC соберём кадр вручную
        let mut body2 = good[..6].to_vec();
        body2[4] |= 0x80;
        let crc2 = crc16_modbus(&body2);
        let mut frame2 = body2.clone();
        frame2.push((crc2 & 0x7F) as u8);
        frame2.push(((crc2 >> 8) & 0x7F) as u8);
        assert!(validate_candidate(&frame2, false).is_none());
        assert!(validate_candidate(&frame2, true).is_some());
    }

    #[test]
    fn exception_frame_kind() {
        let mut p = RtuParser::new(false);
        let mut frame = vec![0x01, 0x83, 0x02];
        let crc = crc16_modbus(&frame);
        frame.push((crc & 0xFF) as u8);
        frame.push((crc >> 8) as u8);
        let frames = p.feed(&frame);
        assert_eq!(frames.len(), 1);
        assert!(frames[0].is_exception());
    }
}
