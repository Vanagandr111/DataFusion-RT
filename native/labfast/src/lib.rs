//! labfast — быстрые числовые ядра DataFusion RT.
//! Без внешних зависимостей. C ABI, f64-массивы, NaN-aware.

use std::slice;

mod kinetics;
mod exports;

fn is_nan(v: f64) -> bool {
    v.is_nan()
}

/// Скользящая медиана. Окно = window, радиус = window/2, как в Python.
#[no_mangle]
pub unsafe extern "C" fn labfast_moving_median(
    src: *const f64,
    len: usize,
    window: usize,
    dst: *mut f64,
) -> i32 {
    if src.is_null() || dst.is_null() || window == 0 {
        return 1;
    }
    let input = slice::from_raw_parts(src, len);
    let out = slice::from_raw_parts_mut(dst, len);
    let radius = window / 2;
    let mut buf: Vec<f64> = Vec::with_capacity(window.max(1));
    for i in 0..len {
        let lo = i.saturating_sub(radius);
        let hi = (i + radius + 1).min(len);
        buf.clear();
        for &v in &input[lo..hi] {
            if !is_nan(v) {
                buf.push(v);
            }
        }
        if buf.is_empty() {
            out[i] = f64::NAN;
            continue;
        }
        buf.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mid = buf.len() / 2;
        out[i] = if buf.len() % 2 == 1 {
            buf[mid]
        } else {
            (buf[mid - 1] + buf[mid]) / 2.0
        };
    }
    0
}

/// Подавление шума: медиана + отбраковка выбросов и ступенек.
#[no_mangle]
pub unsafe extern "C" fn labfast_noise_reduce(
    src: *const f64,
    len: usize,
    window: usize,
    spike_threshold: f64,
    step_threshold: f64,
    dst: *mut f64,
) -> i32 {
    if src.is_null() || dst.is_null() {
        return 1;
    }
    let input = slice::from_raw_parts(src, len);
    let out = slice::from_raw_parts_mut(dst, len);
    if window <= 1 {
        out.copy_from_slice(input);
        return 0;
    }
    let mut medianed = vec![0.0f64; len];
    let rc = labfast_moving_median(src, len, window, medianed.as_mut_ptr());
    if rc != 0 {
        return rc;
    }
    let mut previous_kept = f64::NAN;
    for i in 0..len {
        let raw = input[i];
        if is_nan(raw) {
            out[i] = f64::NAN;
            previous_kept = f64::NAN;
            continue;
        }
        let median = medianed[i];
        let mut candidate = raw;
        if !is_nan(median) && (raw - median).abs() > spike_threshold {
            candidate = median;
        }
        if !is_nan(previous_kept) && (candidate - previous_kept).abs() < step_threshold {
            candidate = previous_kept;
        }
        out[i] = candidate;
        previous_kept = candidate;
    }
    0
}

/// Сглаживание «хвостовым» окном: среднее по window точкам слева, NaN пропускаются.
#[no_mangle]
pub unsafe extern "C" fn labfast_smooth_trailing(
    src: *const f64,
    len: usize,
    window: usize,
    dst: *mut f64,
) -> i32 {
    if src.is_null() || dst.is_null() || window == 0 {
        return 1;
    }
    let input = slice::from_raw_parts(src, len);
    let out = slice::from_raw_parts_mut(dst, len);
    for i in 0..len {
        let lo = (i + 1).saturating_sub(window);
        let mut sum = 0.0f64;
        let mut count = 0usize;
        for &v in &input[lo..=i] {
            if !is_nan(v) {
                sum += v;
                count += 1;
            }
        }
        out[i] = if count == 0 { f64::NAN } else { sum / count as f64 };
    }
    0
}

/// Накопительная DTG: (v[i]-v[base])/(t[i]-t[base]) в минутах, окно window_s секунд.
/// Время — целые микросекунды от начала ряда (точная арифметика).
#[no_mangle]
pub unsafe extern "C" fn labfast_cumulative_dtg(
    times_us: *const i64,
    values: *const f64,
    len: usize,
    window_s: f64,
    smooth: i32,
    dst: *mut f64,
) -> i32 {
    if times_us.is_null() || values.is_null() || dst.is_null() {
        return 1;
    }
    let t = slice::from_raw_parts(times_us, len);
    let v = slice::from_raw_parts(values, len);
    let out = slice::from_raw_parts_mut(dst, len);
    let window = if window_s > 0.0 { window_s } else { 60.0 };
    let window_us = (window * 1_000_000.0) as i64;

    for i in 0..len {
        if is_nan(v[i]) {
            out[i] = f64::NAN;
            continue;
        }
        let mut base: Option<usize> = None;
        if i > 0 {
            let mut probe = i - 1;
            loop {
                if !is_nan(v[probe]) {
                    let elapsed = t[i] - t[probe];
                    if elapsed > 0 {
                        base = Some(probe);
                        if elapsed >= window_us {
                            break;
                        }
                    }
                }
                if probe == 0 {
                    break;
                }
                probe -= 1;
            }
        }
        match base {
            None => out[i] = f64::NAN,
            Some(j) => {
                let delta_min = (t[i] - t[j]) as f64 / 60_000_000.0;
                out[i] = if delta_min <= 0.0 {
                    f64::NAN
                } else {
                    (v[i] - v[j]) / delta_min
                };
            }
        }
    }

    if smooth != 0 && len > 1 {
        let mut tmp = vec![0.0f64; len];
        let rc = labfast_smooth_trailing(out.as_ptr(), len, 5, tmp.as_mut_ptr());
        if rc == 0 {
            out.copy_from_slice(&tmp);
        }
    }
    0
}

/// Сырая производная по соседним точкам, как dtg_values.
#[no_mangle]
pub unsafe extern "C" fn labfast_dtg_raw(
    times_us: *const i64,
    values: *const f64,
    len: usize,
    dst: *mut f64,
) -> i32 {
    if times_us.is_null() || values.is_null() || dst.is_null() {
        return 1;
    }
    let t = slice::from_raw_parts(times_us, len);
    let v = slice::from_raw_parts(values, len);
    let out = slice::from_raw_parts_mut(dst, len);
    for i in 0..len {
        if is_nan(v[i]) {
            out[i] = f64::NAN;
            continue;
        }
        if i == 0 {
            out[i] = f64::NAN;
            continue;
        }
        let delta_min = (t[i] - t[i - 1]) as f64 / 60_000_000.0;
        out[i] = if delta_min <= 0.0 {
            f64::NAN
        } else {
            (v[i] - v[i - 1]) / delta_min
        };
    }
    0
}

/// Версия ядра, чтобы приложение могло проверить совместимость.
#[no_mangle]
pub extern "C" fn labfast_version() -> u32 {
    1
}

/// Прореживание для отрисовки: в каждом бакете сохраняются минимум и максимум.
/// Возвращает число выходных точек или отрицательное значение при ошибке.
#[no_mangle]
pub unsafe extern "C" fn labfast_decimate_minmax(
    times_us: *const i64,
    values: *const f64,
    len: usize,
    buckets: usize,
    out_t: *mut i64,
    out_v: *mut f64,
) -> i32 {
    if times_us.is_null() || values.is_null() || out_t.is_null() || out_v.is_null() {
        return -1;
    }
    if len == 0 {
        return 0;
    }
    let buckets = buckets.max(1).min(len);
    let t = slice::from_raw_parts(times_us, len);
    let v = slice::from_raw_parts(values, len);
    let ot = slice::from_raw_parts_mut(out_t, len * 2);
    let ov = slice::from_raw_parts_mut(out_v, len * 2);
    let mut count = 0usize;

    for b in 0..buckets {
        let start = b * len / buckets;
        let end = ((b + 1) * len / buckets).max(start + 1).min(len);
        let mut min_i = usize::MAX;
        let mut max_i = usize::MAX;
        for i in start..end {
            let value = v[i];
            if is_nan(value) {
                continue;
            }
            if min_i == usize::MAX || value < v[min_i] {
                min_i = i;
            }
            if max_i == usize::MAX || value > v[max_i] {
                max_i = i;
            }
        }
        if min_i == usize::MAX {
            continue;
        }
        let (first, second) = if min_i <= max_i { (min_i, max_i) } else { (max_i, min_i) };
        ot[count] = t[first];
        ov[count] = v[first];
        count += 1;
        if second != first {
            ot[count] = t[second];
            ov[count] = v[second];
            count += 1;
        }
    }
    count as i32
}

