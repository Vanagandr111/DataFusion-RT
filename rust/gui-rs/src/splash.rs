//! Окно предварительной загрузки: тёмный градиент, логотип-круг с вращающейся
//! дугой, заголовок и подпись. Только Win32 (user32/gdi32), без библиотек,
//! без OpenGL — рисуется до создания главного окна и до инициализации Mesa.

#![cfg(windows)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

static HWND: AtomicIsize = AtomicIsize::new(0);
static THREAD: AtomicIsize = AtomicIsize::new(0);
static SHOWN: AtomicBool = AtomicBool::new(false);
static ANGLE: AtomicI32 = AtomicI32::new(0);

const CLASS: &str = "DataFusionSplash\0";
const W_W: i32 = 460;
const W_H: i32 = 260;
const CIRCLE: i32 = 96; // диаметр круга-логотипа

unsafe extern "system" {
    fn RegisterClassExW(wc: *const c_void) -> u16;
    fn CreateWindowExW(
        ex: u32,
        cls: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        inst: isize,
        param: *mut c_void,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wp: usize, lp: isize) -> isize;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: isize) -> i32;
    fn PostMessageW(hwnd: isize, msg: u32, wp: usize, lp: isize) -> i32;
    fn PostQuitMessage(code: i32);
    fn SetTimer(hwnd: isize, id: usize, ms: u32, timer: isize) -> usize;
    fn KillTimer(hwnd: isize, id: usize) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn BeginPaint(hwnd: isize, ps: *mut PaintStruct) -> isize;
    fn EndPaint(hwnd: isize, ps: *const PaintStruct) -> i32;
    fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
    fn FillRect(hdc: isize, rect: *const Rect, brush: isize) -> i32;
    fn RoundRect(hdc: isize, l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> i32;
    fn MoveToEx(hdc: isize, x: i32, y: i32, p: *mut Point) -> i32;
    fn LineTo(hdc: isize, x: i32, y: i32) -> i32;
    fn Arc(
        hdc: isize,
        l: i32,
        t: i32,
        r: i32,
        b: i32,
        sx: i32,
        sy: i32,
        ex: i32,
        ey: i32,
    ) -> i32;
    fn SetBkMode(hdc: isize, mode: i32) -> i32;
    fn SetTextColor(hdc: isize, color: u32) -> u32;
    fn CreateSolidBrush(color: u32) -> isize;
    fn CreatePen(style: i32, width: i32, color: u32) -> isize;
    fn SelectObject(hdc: isize, obj: isize) -> isize;
    fn DeleteObject(obj: isize) -> i32;
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        or: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        outp: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> isize;
    fn DrawTextW(
        hdc: isize,
        text: *const u16,
        count: i32,
        rect: *mut Rect,
        format: u32,
    ) -> i32;
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn SetWindowPos(
        hwnd: isize,
        after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn InvalidateRect(hwnd: isize, rect: *const Rect, erase: i32) -> i32;
    fn GetMessageW(msg: *mut usize, hwnd: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const usize) -> i32;
    fn DispatchMessageW(msg: *const usize) -> isize;
    fn GetStockObject(index: i32) -> isize;
}

#[repr(C)]
struct Rect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct PaintStruct {
    hdc: isize,
    erase: i32,
    rc_paint: Rect,
    restore: i32,
    inc_update: i32,
    rgb_reserved: [u8; 32],
}

const WM_PAINT: u32 = 0x000F;
const WM_TIMER: u32 = 0x0113;
const WM_DESTROY: u32 = 0x0002;
const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
const WS_POPUP: u32 = 0x8000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const SW_SHOW: i32 = 5;
const TRANSPARENT: i32 = 1;
const PS_SOLID: i32 = 0;
const FW_BOLD: i32 = 700;
const FW_NORMAL: i32 = 400;
const OUT_DEFAULT_PRECIS: u32 = 0;
const CLIP_DEFAULT_PRECIS: u32 = 0;
const CLEARTYPE_QUALITY: u32 = 5;
const DEFAULT_PITCH: u32 = 0;
const FF_DONTCARE: u32 = 0;
const DT_CENTER: u32 = 0x0000_0001;
const DT_VCENTER: u32 = 0x0000_0004;
const DT_SINGLELINE: u32 = 0x0000_0020;
const DT_NOPREFIX: u32 = 0x0000_0800;
const HWND_TOPMOST: isize = -1;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn wnd_proc(
    hwnd: isize,
    msg: u32,
    wp: usize,
    lp: isize,
) -> isize {
    match msg {
        WM_TIMER => {
            ANGLE.fetch_add(7, Ordering::Relaxed);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_PAINT => {
            let mut ps = PaintStruct {
                hdc: 0,
                erase: 0,
                rc_paint: Rect { l: 0, t: 0, r: 0, b: 0 },
                restore: 0,
                inc_update: 0,
                rgb_reserved: [0; 32],
            };
            let hdc = BeginPaint(hwnd, &mut ps);
            paint(hdc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            HWND.store(0, Ordering::Relaxed);
            SHOWN.store(false, Ordering::Relaxed);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Рисует всё содержимое окна: фон-градиент, рамка, круг-логотип, дуга, текст.
unsafe fn paint(hdc: isize) {
    let mut rc = Rect { l: 0, t: 0, r: 0, b: 0 };
    GetClientRect(HWND.load(Ordering::Relaxed), &mut rc);
    let w = rc.r - rc.l;
    let h = rc.b - rc.t;

    // фон: вертикальный градиент тёмно-синего в почти чёрный, полосками
    let top = (0x12u32, 0x1Eu32, 0x2Bu32);
    let bot = (0x07u32, 0x0Bu32, 0x10u32);
    let bands = 90;
    for i in 0..bands {
        let t = i as f32 / bands as f32;
        let col = ((top.0 as f32 + (bot.0 as f32 - top.0 as f32) * t) as u32)
            | (((top.1 as f32 + (bot.1 as f32 - top.1 as f32) * t) as u32) << 8)
            | (((top.2 as f32 + (bot.2 as f32 - top.2 as f32) * t) as u32) << 16);
        let y0 = rc.t + h * i / bands;
        let y1 = rc.t + h * (i + 1) / bands + 1;
        let br = CreateSolidBrush(col);
        let band = Rect { l: rc.l, t: y0, r: rc.r, b: y1 };
        FillRect(hdc, &band, br);
        DeleteObject(br);
    }

    // рамка окна: тонкая бирюзовая обводка внутри
    let pen = CreatePen(PS_SOLID, 1, 0x2B_B3_A3);
    let old_pen = SelectObject(hdc, pen);
    let null_brush = GetStockObject(5); // NULL_BRUSH: только обводка
    let old_br = SelectObject(hdc, null_brush);
    RoundRect(hdc, rc.l + 1, rc.t + 1, rc.r - 1, rc.b - 1, 10, 10);
    SelectObject(hdc, old_br);
    SelectObject(hdc, old_pen);
    DeleteObject(pen);

    // круг-логотип по центру-сверху
    let cx = w / 2;
    let cy = 74;
    let rad = CIRCLE / 2;
    let lr = cx - rad;
    let lt = cy - rad;
    let rr = cx + rad;
    let rb = cy + rad;

    // подложка круга
    let disc = CreateSolidBrush(0x0F_18_21);
    let p2 = CreatePen(PS_SOLID, 1, 0x1E_2C_3A);
    let op = SelectObject(hdc, p2);
    SelectObject(hdc, disc);
    Arc(hdc, lr, lt, rr, rb, cx, lt, cx, lt + 1);
    SelectObject(hdc, op);
    DeleteObject(disc);
    DeleteObject(p2);

    // вращающаяся дуга-индикатор
    let ang = ANGLE.load(Ordering::Relaxed).rem_euclid(360);
    let a1 = ang as f32 * std::f32::consts::PI / 180.0;
    let a2 = a1 + 2.4; // дуга ~137 градусов
    let sx = cx + ((rad - 3) as f32 * a1.cos()) as i32;
    let sy = cy + ((rad - 3) as f32 * a1.sin()) as i32;
    let ex = cx + ((rad - 3) as f32 * a2.cos()) as i32;
    let ey = cy + ((rad - 3) as f32 * a2.sin()) as i32;
    let arc_pen = CreatePen(PS_SOLID, 4, 0x2B_B3_A3);
    let oap = SelectObject(hdc, arc_pen);
    Arc(hdc, lr + 3, lt + 3, rr - 3, rb - 3, sx, sy, ex, ey);
    SelectObject(hdc, oap);
    DeleteObject(arc_pen);

    // буквы внутри круга
    let face_w = wide("Segoe UI");
    let f_big = CreateFontW(
        26, 0, 0, 0, FW_BOLD, 0, 0, 0, 0, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY, DEFAULT_PITCH | FF_DONTCARE, face_w.as_ptr(),
    );
    let old_f = SelectObject(hdc, f_big);
    SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, 0xE6_F4_F1);
    let mut tr = Rect { l: lr, t: cy - 16, r: rr, b: cy + 18 };
    DrawTextW(hdc, wide("DF").as_ptr(), 2, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(hdc, old_f);
    DeleteObject(f_big);

    // заголовок
    let f_h = CreateFontW(
        24, 0, 0, 0, FW_BOLD, 0, 0, 0, 0, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY, DEFAULT_PITCH | FF_DONTCARE, face_w.as_ptr(),
    );
    let oh = SelectObject(hdc, f_h);
    SetTextColor(hdc, 0xFF_FF_FF);
    let mut hr = Rect { l: 0, t: cy + rad + 8, r: w, b: cy + rad + 42 };
    DrawTextW(hdc, wide("DataFusion RT").as_ptr(), -1, &mut hr, DT_CENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(hdc, oh);
    DeleteObject(f_h);

    // разделительная линия
    let lp = CreatePen(PS_SOLID, 1, 0x24_35_46);
    let olp = SelectObject(hdc, lp);
    MoveToEx(hdc, cx - 90, cy + rad + 50, std::ptr::null_mut());
    LineTo(hdc, cx + 90, cy + rad + 50);
    SelectObject(hdc, olp);
    DeleteObject(lp);

    // подпись
    let f_s = CreateFontW(
        13, 0, 0, 0, FW_NORMAL, 0, 0, 0, 0, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY, DEFAULT_PITCH | FF_DONTCARE, face_w.as_ptr(),
    );
    let os = SelectObject(hdc, f_s);
    SetTextColor(hdc, 0x8F_A3_B8);
    let mut sr = Rect { l: 0, t: cy + rad + 58, r: w, b: cy + rad + 84 };
    DrawTextW(hdc, wide("Подготовка к запуску…").as_ptr(), -1, &mut sr, DT_CENTER | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(hdc, os);
    DeleteObject(f_s);
}

/// Показывает окно в отдельном потоке с вращающимся индикатором.
/// Возвращает true, если окно создано.
pub fn show() -> bool {
    if SHOWN.swap(true, Ordering::SeqCst) {
        return true;
    }
    let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ready2 = ready.clone();
    let tid = std::thread::spawn(move || unsafe {
        SetProcessDPIAware();
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls = wide(CLASS);
        #[repr(C)]
        struct Wcex {
            cb_size: u32,
            style: u32,
            wnd_proc: usize,
            cls_extra: i32,
            wnd_extra: i32,
            h_inst: isize,
            h_icon: isize,
            h_cursor: isize,
            hbr_bg: isize,
            menu: *const u16,
            class: *const u16,
            h_icon_sm: isize,
        }
        let wc = Wcex {
            cb_size: std::mem::size_of::<Wcex>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            wnd_proc: wnd_proc as usize,
            cls_extra: 0,
            wnd_extra: 0,
            h_inst: hinst,
            h_icon: 0,
            h_cursor: 0,
            hbr_bg: 0,
            menu: std::ptr::null(),
            class: cls.as_ptr(),
            h_icon_sm: 0,
        };
        RegisterClassExW(&wc as *const Wcex as *const c_void);

        // центр экрана
        let sw = GetSystemMetrics(0);
        let sh = GetSystemMetrics(1);
        let x = (sw - W_W) / 2;
        let y = (sh - W_H) / 2;

        let name = wide("DataFusion RT");
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            name.as_ptr(),
            WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN,
            x,
            y,
            W_W,
            W_H,
            0,
            0,
            hinst,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            SHOWN.store(false, Ordering::Relaxed);
            ready2.store(true, Ordering::SeqCst);
            return;
        }
        HWND.store(hwnd, Ordering::Relaxed);
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        SetTimer(hwnd, 1, 33, 0); // ~30 кадров в секунду
        ready2.store(true, Ordering::SeqCst);

        // цикл сообщений: закрывается из другого потока через WM_CLOSE
        let mut msg = [0usize; 12]; // MSG: 28 байт на x86, 48 на x64
        loop {
            let got = GetMessageW(msg.as_mut_ptr(), 0, 0, 0);
            if got <= 0 {
                break;
            }
            TranslateMessage(msg.as_ptr());
            DispatchMessageW(msg.as_ptr());
            if HWND.load(Ordering::Relaxed) == 0 {
                break;
            }
        }
        SHOWN.store(false, Ordering::Relaxed);
    });
    std::mem::forget(tid);

    let start = Instant::now();
    while !ready.load(Ordering::SeqCst) && start.elapsed() < Duration::from_millis(1500) {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(30));
    true
}

/// Закрывает окно загрузки, если оно открыто.
pub fn close() {
    if !SHOWN.load(Ordering::SeqCst) {
        return;
    }
    let hwnd = HWND.load(Ordering::Relaxed);
    if hwnd != 0 {
        unsafe {
            PostMessageW(hwnd, 0x0010 /* WM_CLOSE */, 0, 0); // WM_CLOSE
        }
    }
    let start = Instant::now();
    while SHOWN.load(Ordering::SeqCst) && start.elapsed() < Duration::from_millis(1200) {
        std::thread::sleep(Duration::from_millis(10));
    }
}
