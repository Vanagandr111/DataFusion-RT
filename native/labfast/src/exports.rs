//! C ABI для кинетики: подгонка Аврами/Мидилли, прогнозная кривая, сглаживание.

use std::slice;

use crate::kinetics;

/// Подгонка кинетической модели.
/// times_s, masses_g — массивы длины len (секунды, граммы).
/// pv, sv — опциональные массивы температуры (для авто-пропуска холодного старта).
/// out — массив f64 из 12 элементов:
/// [0] status, [1] A, [2] k, [3] n, [4] b, [5] r2, [6] rmse_pct, [7] rmse_g,
/// [8] m0, [9] t_start_s, [10] used_model, [11] points
#[no_mangle]
pub unsafe extern "C" fn labfast_fit_kinetics(
    times_s: *const f64,
    masses_g: *const f64,
    len: usize,
    t_start_s: f64,
    t_end_s: f64,
    model_id: i32,
    auto_skip: i32,
    non_negative_b: i32,
    pv: *const f64,
    sv: *const f64,
    out: *mut f64,
) -> i32 {
    if times_s.is_null() || masses_g.is_null() || out.is_null() || len < 6 {
        return -1;
    }
    let times = slice::from_raw_parts(times_s, len);
    let masses = slice::from_raw_parts(masses_g, len);
    let mut start = t_start_s;

    // Авто-пропуск холодного старта: первая точка, где потеря >= 0.10% или PV >= SV - 5.
    if auto_skip != 0 && len > 2 {
        let m0 = masses[0];
        if m0 > 0.0 {
            let has_temps = !pv.is_null() && !sv.is_null();
            let pv_s = if has_temps { slice::from_raw_parts(pv, len) } else { &[] };
            let sv_s = if has_temps { slice::from_raw_parts(sv, len) } else { &[] };
            // устойчивое падение: 3 подряд точки с dm >= 0.15%, либо
            // PV >= SV - 10 C (при SV > 50) и dm >= 0.10%
            let mut run = 0usize;
            for i in 0..len {
                let m = masses[i];
                let dm = (m0 - m) / m0 * 100.0;
                let mut hot = false;
                if dm >= 0.15 {
                    run += 1;
                    if run >= 3 {
                        hot = true;
                    }
                } else {
                    run = 0;
                }
                if !hot && has_temps && dm >= 0.10 {
                    let p = pv_s[i];
                    let s = sv_s[i];
                    if p.is_finite() && s.is_finite() && s > 50.0 && p >= s - 10.0 {
                        hot = true;
                    }
                }
                if hot && times[i] >= t_start_s {
                    start = times[i];
                    break;
                }
            }
        }
    }

    let r = kinetics::fit(times, masses, start, t_end_s, model_id, non_negative_b != 0);
    let o = slice::from_raw_parts_mut(out, 12);
    o[0] = r.status as f64;
    o[1] = r.a;
    o[2] = r.k;
    o[3] = r.n;
    o[4] = r.b;
    o[5] = r.r2;
    o[6] = r.rmse_pct;
    o[7] = r.rmse_g;
    o[8] = r.m0;
    o[9] = r.t_start_s;
    o[10] = r.used_model as f64;
    o[11] = r.points as f64;
    if r.status == 0 { 0 } else { r.status }
}

/// Прогнозная кривая модели: равномерные точки от t_start_s до t_end_s.
/// Возвращает число точек или отрицательное значение.
#[no_mangle]
pub unsafe extern "C" fn labfast_eval_kinetics(
    t_start_s: f64,
    t_end_s: f64,
    n_points: usize,
    m0: f64,
    a: f64,
    k: f64,
    n: f64,
    b: f64,
    out_t: *mut f64,
    out_mass: *mut f64,
    out_dm: *mut f64,
    out_dtg: *mut f64,
) -> i32 {
    if out_t.is_null() || out_mass.is_null() || out_dm.is_null() || out_dtg.is_null() || n_points < 2 {
        return -1;
    }
    if m0 <= 0.0 {
        return -2;
    }
    let ot = slice::from_raw_parts_mut(out_t, n_points);
    let om = slice::from_raw_parts_mut(out_mass, n_points);
    let od = slice::from_raw_parts_mut(out_dm, n_points);
    let og = slice::from_raw_parts_mut(out_dtg, n_points);
    let span = (t_end_s - t_start_s).max(1e-9);
    for i in 0..n_points {
        let t_s = t_start_s + span * i as f64 / (n_points - 1) as f64;
        let t_min = (t_s - t_start_s) / 60.0;
        let y = kinetics::model_value(a, k, n, b, t_min);
        ot[i] = t_s;
        od[i] = y;
        om[i] = m0 * (1.0 - y / 100.0);
        // аналитическая производная, %/мин
        let dtg = if t_min <= 0.0 {
            b
        } else {
            let kt = (k * t_min).max(0.0);
            let p = kt.powf(n);
            let base = a * n * k * kt.powf(n - 1.0) * (-p).exp();
            base + b
        };
        og[i] = if dtg.is_finite() { dtg } else { f64::NAN };
    }
    n_points as i32
}

/// Центрированное скользящее среднее (с сохранением длины). NaN пропускаются.
#[no_mangle]
pub unsafe extern "C" fn labfast_smooth_centered(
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
    let half = window / 2;
    for i in 0..len {
        let lo = i.saturating_sub(half);
        let hi = (i + half + 1).min(len);
        let mut sum = 0.0f64;
        let mut count = 0usize;
        for &v in &input[lo..hi] {
            if v.is_finite() {
                sum += v;
                count += 1;
            }
        }
        out[i] = if count == 0 { f64::NAN } else { sum / count as f64 };
    }
    0
}

/// Центрированная оконная DTG: (v(t+W/2) - v(t-W/2)) / (W/60), на краях односторонняя.
#[no_mangle]
pub unsafe extern "C" fn labfast_cumulative_dtg_centered(
    times_us: *const i64,
    values: *const f64,
    len: usize,
    window_s: f64,
    dst: *mut f64,
) -> i32 {
    if times_us.is_null() || values.is_null() || dst.is_null() {
        return 1;
    }
    let t = slice::from_raw_parts(times_us, len);
    let v = slice::from_raw_parts(values, len);
    let out = slice::from_raw_parts_mut(dst, len);
    let w_us = ((if window_s > 0.0 { window_s } else { 60.0 }) * 1_000_000.0) as i64;
    let half = w_us / 2;
    for i in 0..len {
        if !v[i].is_finite() {
            out[i] = f64::NAN;
            continue;
        }
        // назад до t - W/2
        let mut j = i;
        while j > 0 && t[i] - t[j] < half {
            j -= 1;
        }
        // вперёд до t + W/2
        let mut k = i;
        while k + 1 < len && t[k + 1] - t[i] <= half {
            k += 1;
        }
        if j == k {
            out[i] = f64::NAN;
            continue;
        }
        let dt_min = (t[k] - t[j]) as f64 / 60_000_000.0;
        out[i] = if dt_min <= 0.0 { f64::NAN } else { (v[k] - v[j]) / dt_min };
    }
    0
}
