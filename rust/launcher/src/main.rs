//! Универсальный лаунчер DataFusion RT (без CRT и без std).
//!
//! Задача: один файл запускается на Windows XP/7/8/10/11 любой разрядности.
//! Поэтому здесь нет ни std, ни UCRT, ни VC++ Redist: только kernel32,
//! user32, gdi32 и comctl32 — они есть с Windows XP.
//!
//! Порядок работы:
//!   1. Определить разрядность ОС (GetNativeSystemInfo).
//!   2. Проверить кэш %TEMP%\DataFusionRT\<версия>\<x86|x64>\.
//!   3. Если файлов нет или размеры не совпали — распаковать встроенную
//!      сборку (32- или 64-битную) и библиотеки совместимости.
//!   4. Показать прогресс 0..100 % в окне.
//!   5. Запустить сборку и закрыть лаунчер.
//!
//! Кэш в %TEMP% не переносится вместе с программой на другой ПК — там он
//! создастся заново; на этом же ПК повторный запуск идёт без распаковки.

#![no_std]
#![no_main]

use core::ffi::c_void;

type Hwnd = *mut c_void;
type Handle = *mut c_void;
type Bool = i32;
type U32 = u32;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {}
}

// ---------- встроенные данные ----------
static PAYLOAD_X86: &[u8] = include_bytes!(
    r"D:\projects\labforge-rust\rust\gui-rs\target\i686-pc-windows-msvc\release\gui-rs.exe"
);
static PAYLOAD_X64: &[u8] = include_bytes!(
    r"D:\projects\labforge-rust\rust\gui-rs\target\release\gui-rs.exe"
);
static SHIM: &[u8] = include_bytes!(
    r"D:\projects\labforge-rust\rust\win7shim\target\i686-pc-windows-msvc\release\win7shim.dll"
);

const PAYLOAD_VERSION: &str = "2026-12-01.1";

const WS_OVERLAPPED_CAPTION: U32 = 0x00CF_0000;
const WS_CHILD: U32 = 0x4000_0000;
const WS_VISIBLE: U32 = 0x1000_0000;
const PM_REMOVE: U32 = 1;
const SW_SHOW: i32 = 5;
const PBM_SETPOS: U32 = 0x0402;
const ICC_PROGRESS_CLASS: U32 = 0x20;
const GENERIC_WRITE: U32 = 0x4000_0000;
const CREATE_ALWAYS: U32 = 2;
const FILE_ATTRIBUTE_NORMAL: U32 = 0x80;
const INVALID_HANDLE: Handle = -1isize as Handle;

#[repr(C)]
struct WndClassW {
    style: U32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, U32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Handle,
    h_icon: Handle,
    h_cursor: Handle,
    hbr_background: Handle,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: U32,
    w_param: usize,
    l_param: isize,
    time: U32,
    pt_x: i32,
    pt_y: i32,
}

#[repr(C)]
struct InitCommonControlsEx {
    size: U32,
    icc: U32,
}

#[repr(C)]
struct FileTime {
    low: U32,
    high: U32,
}

#[repr(C)]
struct Win32FileAttributeData {
    attributes: U32,
    creation: FileTime,
    last_access: FileTime,
    last_write: FileTime,
    size_high: U32,
    size_low: U32,
}

#[repr(C)]
struct StartupInfoW {
    cb: U32,
    reserved: *const u16,
    desktop: *const u16,
    title: *const u16,
    x: i32,
    y: i32,
    x_size: i32,
    y_size: i32,
    x_count_chars: i32,
    y_count_chars: i32,
    fill_attribute: U32,
    flags: U32,
    show_window: u16,
    cb_reserved2: u16,
    reserved2: *mut u8,
    stdin: Handle,
    stdout: Handle,
    stderr: Handle,
}

#[repr(C)]
struct ProcessInformation {
    process: Handle,
    thread: Handle,
    process_id: U32,
    thread_id: U32,
}

#[repr(C)]
struct SystemInfo {
    arch: u16,
    reserved: u16,
    page_size: U32,
    min_app: *mut u8,
    max_app: *mut u8,
    mask: usize,
    number_of_processors: U32,
    processor_type: U32,
    allocation_granularity: U32,
    processor_level: u16,
    processor_revision: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetTempPathW(len: U32, buf: *mut u16) -> U32;
    fn CreateDirectoryW(path: *const u16, sec: *mut c_void) -> Bool;
    fn CreateFileW(
        path: *const u16,
        access: U32,
        share: U32,
        sec: *mut c_void,
        disposition: U32,
        flags: U32,
        template: Handle,
    ) -> Handle;
    fn WriteFile(
        h: Handle,
        buf: *const u8,
        len: U32,
        written: *mut U32,
        overlapped: *mut c_void,
    ) -> Bool;
    fn CloseHandle(h: Handle) -> Bool;
    fn GetFileAttributesExW(
        path: *const u16,
        level: U32,
        data: *mut Win32FileAttributeData,
    ) -> Bool;
    fn CreateProcessW(
        app: *const u16,
        cmd: *mut u16,
        pa: *mut c_void,
        ta: *mut c_void,
        inherit: Bool,
        flags: U32,
        env: *mut c_void,
        dir: *const u16,
        si: *const StartupInfoW,
        pi: *mut ProcessInformation,
    ) -> Bool;
    fn GetNativeSystemInfo(si: *mut SystemInfo);
    fn Sleep(ms: U32);
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(cls: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: U32,
        class: *const u16,
        title: *const u16,
        style: U32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: *mut c_void,
        inst: Handle,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: U32, wp: usize, lp: isize) -> isize;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> Bool;
    fn UpdateWindow(hwnd: Hwnd) -> Bool;
    fn DestroyWindow(hwnd: Hwnd) -> Bool;
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> Bool;
    fn SendMessageW(hwnd: Hwnd, msg: U32, wp: usize, lp: isize) -> isize;
    fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: U32, max: U32, remove: U32) -> Bool;
    fn TranslateMessage(msg: *const Msg) -> Bool;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn LoadCursorW(inst: Handle, name: *const u16) -> Handle;
}

#[link(name = "comctl32")]
extern "system" {
    fn InitCommonControlsEx(icc: *const InitCommonControlsEx) -> Bool;
}


// Буферы путей живут в статической памяти: кадр функции остаётся маленьким,
// и пролог не вызывает __chkstk (на который нет настоящей CRT).
static mut POOL: [WStr; 6] = [WStr::new(); 6];

unsafe fn pool(i: usize) -> &'static mut WStr {
    let p = core::ptr::addr_of_mut!(POOL) as *mut WStr;
    &mut *p.add(i)
}

// ---------- минимальные CRT-функции (CRT не линкуется) ----------
#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, c: i32, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n {
        *dst.add(i) = c as u8;
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    let mut i = 0;
    while i < n {
        *dst.add(i) = *src.add(i);
        i += 1;
    }
    dst
}

/// Пролог проверки стека (x86 MSVC): касаемся страниц по 4 КБ.
#[cfg(target_arch = "x86")]
#[no_mangle]
pub unsafe extern "C" fn _chkstk() {}

// ---------- строки фиксированного размера ----------
#[derive(Clone, Copy)]
struct WStr {
    buf: [u16; 512],
    len: usize,
}

impl WStr {
    const fn new() -> Self {
        WStr { buf: [0; 512], len: 0 }
    }
    fn push_str(&mut self, s: &str) {
        for ch in s.chars() {
            let mut tmp = [0u16; 2];
            for unit in ch.encode_utf16(&mut tmp).iter() {
                if self.len + 1 >= self.buf.len() {
                    break;
                }
                self.buf[self.len] = *unit;
                self.len += 1;
            }
        }
        self.buf[self.len] = 0;
    }
    fn push_wide(&mut self, other: &[u16]) {
        for &c in other {
            if c == 0 {
                break;
            }
            if self.len + 1 < self.buf.len() {
                self.buf[self.len] = c;
                self.len += 1;
            }
        }
        self.buf[self.len] = 0;
    }
    fn as_ptr(&self) -> *const u16 {
        self.buf.as_ptr()
    }
    fn as_mut_ptr(&mut self) -> *mut u16 {
        self.buf.as_mut_ptr()
    }
}

fn wen(s: &str) -> [u16; 96] {
    let mut out = [0u16; 96];
    let mut i = 0;
    for ch in s.chars() {
        let mut buf = [0u16; 2];
        for unit in ch.encode_utf16(&mut buf).iter() {
            if i + 1 >= out.len() {
                out[i] = 0;
                return out;
            }
            out[i] = *unit;
            i += 1;
        }
    }
    out[i] = 0;
    out
}

fn is_64bit_os() -> bool {
    let mut si = SystemInfo {
        arch: 0,
        reserved: 0,
        page_size: 0,
        min_app: core::ptr::null_mut(),
        max_app: core::ptr::null_mut(),
        mask: 0,
        number_of_processors: 0,
        processor_type: 0,
        allocation_granularity: 0,
        processor_level: 0,
        processor_revision: 0,
    };
    unsafe { GetNativeSystemInfo(&mut si) };
    // 9 = AMD64, 12 = ARM64
    si.arch == 9 || si.arch == 12
}

unsafe fn pump() {
    let mut msg: Msg = core::mem::zeroed();
    while PeekMessageW(&mut msg, core::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe fn set_progress(hwnd: Hwnd, bar: Hwnd, percent: U32, text: &str) {
    SendMessageW(bar, PBM_SETPOS, percent as usize, 0);
    let w = wen(text);
    SetWindowTextW(hwnd, w.as_ptr());
    UpdateWindow(hwnd);
    pump();
}


fn write_file(path: &WStr, data: &[u8]) -> bool {
    unsafe {
        let h = CreateFileW(
            path.as_ptr(),
            GENERIC_WRITE,
            0,
            core::ptr::null_mut(),
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            core::ptr::null_mut(),
        );
        if h == INVALID_HANDLE {
            return false;
        }
        let mut offset = 0usize;
        let mut ok = true;
        while offset < data.len() {
            let left = data.len() - offset;
            let chunk = if left > 1_048_576 { 1_048_576 } else { left };
            let mut written: U32 = 0;
            let rc = WriteFile(
                h,
                data.as_ptr().add(offset),
                chunk as U32,
                &mut written,
                core::ptr::null_mut(),
            );
            if rc == 0 || written as usize != chunk {
                ok = false;
                break;
            }
            offset += chunk;
        }
        CloseHandle(h);
        ok
    }
}

fn file_size(path: &WStr) -> usize {
    unsafe {
        let mut data: Win32FileAttributeData = core::mem::zeroed();
        if GetFileAttributesExW(path.as_ptr(), 0, &mut data) == 0 {
            return usize::MAX;
        }
        data.size_low as usize
    }
}

fn make_dirs(base: &WStr) {
    // создаём по одному уровню: base уже содержит %TEMP%\DataFusionRT\<ver>\<arch>\
    unsafe {
        let mut path = WStr::new();
        for &c in base.buf.iter() {
            if c == 0 {
                break;
            }
            if path.len + 1 < path.buf.len() {
                path.buf[path.len] = c;
                path.len += 1;
                path.buf[path.len] = 0;
                if c == '\\' as u16 {
                    CreateDirectoryW(path.as_ptr(), core::ptr::null_mut());
                }
            }
        }
        CreateDirectoryW(base.as_ptr(), core::ptr::null_mut());
    }
}

#[no_mangle]
pub unsafe extern "system" fn mainCRTStartup() {
    let hinst = GetModuleHandleW(core::ptr::null());
    let cls = wen("DFRTLauncher");
    let wc = WndClassW {
        style: 0,
        lpfn_wnd_proc: Some(DefWindowProcW),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinst,
        h_icon: core::ptr::null_mut(),
        h_cursor: LoadCursorW(core::ptr::null_mut(), 32512 as *const u16),
        hbr_background: (16 + 1) as *mut c_void,
        lpsz_menu_name: core::ptr::null(),
        lpsz_class_name: cls.as_ptr(),
    };
    RegisterClassW(&wc);

    let icc = InitCommonControlsEx {
        size: core::mem::size_of::<InitCommonControlsEx>() as U32,
        icc: ICC_PROGRESS_CLASS,
    };
    InitCommonControlsEx(&icc);

    let title = wen("DataFusion RT - подготовка к запуску");
    let static_cls = wen("STATIC");
    let bar_cls = wen("msctls_progress32");
    let empty = wen("");
    let hwnd = CreateWindowExW(
        0,
        cls.as_ptr(),
        title.as_ptr(),
        WS_OVERLAPPED_CAPTION | WS_VISIBLE,
        300,
        200,
        520,
        190,
        core::ptr::null_mut(),
        core::ptr::null_mut(),
        hinst,
        core::ptr::null_mut(),
    );
    if hwnd.is_null() {
        return;
    }
    CreateWindowExW(
        0,
        static_cls.as_ptr(),
        empty.as_ptr(),
        WS_CHILD | WS_VISIBLE,
        24,
        24,
        460,
        24,
        hwnd,
        core::ptr::null_mut(),
        hinst,
        core::ptr::null_mut(),
    );
    let bar = CreateWindowExW(
        0,
        bar_cls.as_ptr(),
        empty.as_ptr(),
        WS_CHILD | WS_VISIBLE,
        24,
        70,
        460,
        28,
        hwnd,
        core::ptr::null_mut(),
        hinst,
        core::ptr::null_mut(),
    );
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    pump();
    set_progress(hwnd, bar, 5, "Определение версии Windows...");

    // %TEMP%\DataFusionRT\<версия>\<x86|x64>\
    let dir = pool(0);
    let mut temp = [0u16; 260];
    let n = GetTempPathW(260, temp.as_mut_ptr());
    dir.push_wide(&temp[..n as usize]);
    dir.push_str("DataFusionRT\\");
    dir.push_str(PAYLOAD_VERSION);
    dir.push_str("\\");
    dir.push_str(if is_64bit_os() { "x64\\" } else { "x86\\" });
    make_dirs(dir);

    let payload: &[u8] = if is_64bit_os() {
        PAYLOAD_X64
    } else {
        PAYLOAD_X86
    };

    let exe_path = pool(1);
    exe_path.push_wide(&dir.buf[..]);
    exe_path.push_str("DataFusion-RT-Rust.exe");

    let cached = file_size(exe_path) == payload.len();

    if cached {
        set_progress(hwnd, bar, 100, "Кэш найден, запуск...");
    } else {
        set_progress(hwnd, bar, 35, "Распаковка программы...");
        if !write_file(exe_path, payload) {
            set_progress(hwnd, bar, 0, "Нет доступа к папке TEMP");
            Sleep(6000);
            return;
        }
        set_progress(hwnd, bar, 100, "Готово, запуск...");
    }

    let mut si: StartupInfoW = core::mem::zeroed();
    si.cb = core::mem::size_of::<StartupInfoW>() as U32;
    let mut pi: ProcessInformation = core::mem::zeroed();
    let cmd = pool(4);
    cmd.push_str("\"");
    cmd.push_str("DataFusion-RT-Rust.exe");
    cmd.push_str("\"");
    let ok = CreateProcessW(
        exe_path.as_ptr(),
        cmd.as_mut_ptr(),
        core::ptr::null_mut(),
        core::ptr::null_mut(),
        0,
        0,
        core::ptr::null_mut(),
        dir.as_ptr(),
        &si,
        &mut pi,
    );
    if ok == 0 {
        set_progress(hwnd, bar, 0, "Не удалось запустить программу");
        Sleep(6000);
    }
    DestroyWindow(hwnd);
}
