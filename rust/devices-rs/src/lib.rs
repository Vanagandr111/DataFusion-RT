//! Слой приборов: разбор строк весов и кадров Modbus RTU.

pub mod acquisition;
pub mod furnace;
pub mod mass;
pub mod modbus;
pub mod scale;
pub mod serial_port;

pub use mass::{parse_mass_line, sanitize_ascii_line};
pub use modbus::{crc16_modbus, Frame, FrameKind, RtuParser};
pub use acquisition::{sample_channel, Acquisition, AcquisitionConfig, Sample};
pub use furnace::{build_read_request, parse_read_response, FurnaceConfig, FurnaceReader, PassiveFurnaceReader};
pub use scale::{simulated_scale_mass, ScaleConfig, ScaleReader};
pub use serial_port::{list_ports, ComPort, PortSettings};
