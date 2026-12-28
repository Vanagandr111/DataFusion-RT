//! Статическая замена API, которых нет в Windows 7.
//!
//! Определяет символы `__imp_*`, поэтому линкер не тянет импорт из
//! bcryptprimitives.dll и api-ms-win-core-synch-l1-2-0.dll: exe остаётся
//! самодостаточным, без DLL рядом.
use std::ffi::c_void;

#[link(name = "advapi32")]
extern "system" {
    fn SystemFunction036(buf: *mut c_void, len: u32) -> u8;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount() -> u32;
}

unsafe extern "system" fn process_prng(data: *mut u8, len: usize) -> i32 {
    if data.is_null() {
        return 0;
    }
    let mut left = len;
    let mut ptr = data;
    while left > 0 {
        let chunk = left.min(1024 * 1024);
        if SystemFunction036(ptr as *mut c_void, chunk as u32) == 0 {
            return 0;
        }
        ptr = ptr.add(chunk);
        left -= chunk;
    }
    1
}

fn now_ms() -> u64 {
    unsafe { GetTickCount() as u64 }
}

unsafe extern "system" fn wait_on_address(
    address: *const c_void,
    compare: *const c_void,
    size: usize,
    timeout_ms: u32,
) -> i32 {
    if address.is_null() || compare.is_null() {
        return 0;
    }
    let infinite = timeout_ms == u32::MAX;
    let deadline = now_ms() + timeout_ms as u64;
    loop {
        let mut same = true;
        for i in 0..size {
            let a = core::ptr::read_volatile((address as *const u8).add(i));
            let b = core::ptr::read_volatile((compare as *const u8).add(i));
            if a != b {
                same = false;
                break;
            }
        }
        if !same {
            return 1;
        }
        if !infinite && now_ms() >= deadline {
            return 0;
        }
        core::hint::spin_loop();
    }
}

unsafe extern "system" fn wake_by_address_single(_address: *const c_void) {}

unsafe extern "system" fn wake_by_address_all(_address: *const c_void) {}

#[cfg(target_arch = "x86")]
mod symbols {
    use super::*;

    #[used]
    #[export_name = "_imp__ProcessPrng@8"]
    pub static IMP_PROCESS_PRNG: unsafe extern "system" fn(*mut u8, usize) -> i32 = process_prng;

    #[used]
    #[export_name = "_imp__WaitOnAddress@16"]
    pub static IMP_WAIT: unsafe extern "system" fn(
        *const c_void,
        *const c_void,
        usize,
        u32,
    ) -> i32 = wait_on_address;

    #[used]
    #[export_name = "_imp__WakeByAddressSingle@4"]
    pub static IMP_WAKE_ONE: unsafe extern "system" fn(*const c_void) = wake_by_address_single;

    #[used]
    #[export_name = "_imp__WakeByAddressAll@4"]
    pub static IMP_WAKE_ALL: unsafe extern "system" fn(*const c_void) = wake_by_address_all;
}

#[cfg(target_arch = "x86_64")]
mod symbols {
    use super::*;

    #[used]
    #[export_name = "__imp_ProcessPrng"]
    pub static IMP_PROCESS_PRNG: unsafe extern "system" fn(*mut u8, usize) -> i32 = process_prng;

    #[used]
    #[export_name = "__imp_WaitOnAddress"]
    pub static IMP_WAIT: unsafe extern "system" fn(
        *const c_void,
        *const c_void,
        usize,
        u32,
    ) -> i32 = wait_on_address;

    #[used]
    #[export_name = "__imp_WakeByAddressSingle"]
    pub static IMP_WAKE_ONE: unsafe extern "system" fn(*const c_void) = wake_by_address_single;

    #[used]
    #[export_name = "__imp_WakeByAddressAll"]
    pub static IMP_WAKE_ALL: unsafe extern "system" fn(*const c_void) = wake_by_address_all;
}

/// Держит символы в линковке: возвращает адрес первой замены,
/// поэтому объект нельзя выбросить как неиспользуемый.
#[inline(never)]
pub fn keep_linked() -> usize {
    let addr = core::hint::black_box(&symbols::IMP_PROCESS_PRNG) as *const _ as usize;
    core::hint::black_box(&symbols::IMP_WAIT);
    core::hint::black_box(&symbols::IMP_WAKE_ONE);
    core::hint::black_box(&symbols::IMP_WAKE_ALL);
    addr
}
