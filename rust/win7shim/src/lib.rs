//! Шим-библиотека совместимости для Windows 7 / 8.
//!
//! Экспортирует функции, которых нет в старых версиях Windows, чтобы
//! приложение на Rust/egui запускалось на Windows 7:
//!   * ProcessPrng            — из bcryptprimitives.dll (Windows 10+)
//!   * WaitOnAddress          — из api-ms-win-core-synch-l1-2-0 (Windows 8+)
//!   * WakeByAddressSingle    — там же
//!   * WakeByAddressAll       — там же
//!
//! Один и тот же файл копируется под двумя именами:
//!   bcryptprimitives.dll
//!   api-ms-win-core-synch-l1-2-0.dll
//! Лишние экспорты загрузчику не мешают.
//!
//! Реализация WaitOnAddress — опрос с шагом 1 мс: примитив используется
//! только для парковки потоков внутри parking_lot, точность 1 мс достаточна.

#![no_std]

use core::ffi::c_void;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {}
}

type Bool = i32;

extern "system" {
    fn Sleep(ms: u32);
}

#[link(name = "advapi32")]
extern "system" {
    fn SystemFunction036(buf: *mut c_void, len: u32) -> u8;
}

const INFINITE: u32 = 0xFFFF_FFFF;

/// Заполняет буфер псевдослучайными байтами (аналог ProcessPrng из Win10).
#[no_mangle]
pub extern "system" fn ProcessPrng(data: *mut u8, len: usize) -> Bool {
    if data.is_null() || len == 0 {
        return 1;
    }
    let mut left = len;
    let mut p = data;
    while left > 0 {
        let chunk = if left > u32::MAX as usize { u32::MAX } else { left as u32 };
        let rc = unsafe { SystemFunction036(p as *mut c_void, chunk) };
        if rc == 0 {
            return 0;
        }
        p = unsafe { p.add(chunk as usize) };
        left -= chunk as usize;
    }
    1
}

fn same(a: *const c_void, b: *const c_void, size: usize) -> bool {
    let x = unsafe { core::slice::from_raw_parts(a as *const u8, size) };
    let y = unsafe { core::slice::from_raw_parts(b as *const u8, size) };
    x == y
}

/// Ждёт изменения значения по адресу. Возвращает 1, если значение изменилось,
/// и 0 при истечении таймаута.
#[no_mangle]
pub extern "system" fn WaitOnAddress(
    address: *const c_void,
    compare: *const c_void,
    size: usize,
    timeout: u32,
) -> Bool {
    if address.is_null() || compare.is_null() || size == 0 {
        return 0;
    }
    let start = unsafe { GetTickCount() };
    loop {
        if !same(address, compare, size) {
            return 1;
        }
        if timeout != INFINITE {
            let spent = unsafe { GetTickCount() }.wrapping_sub(start);
            if spent >= timeout {
                return 0;
            }
        }
        unsafe { Sleep(1) };
    }
}

#[no_mangle]
pub extern "system" fn WakeByAddressSingle(_address: *const c_void) {
    // Ожидающие просыпаются по таймеру опроса.
}

#[no_mangle]
pub extern "system" fn WakeByAddressAll(_address: *const c_void) {
    // Ожидающие просыпаются по таймеру опроса.
}

#[no_mangle]
pub extern "system" fn DllMain(_inst: *mut c_void, _reason: u32, _reserved: *mut c_void) -> Bool {
    1
}

extern "system" {
    fn GetTickCount() -> u32;
}
