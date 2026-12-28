//! Кинетика термогравиметрии: модели Аврами (Пейдж) и Мидилли.
//! Чистый std Rust. Экспорт через C ABI (ctypes), см. lib.rs.

#[derive(Clone, Copy, Debug, Default)]
pub struct FitResult {
    pub status: i32,
    pub a: f64,
    pub k: f64,
    pub n: f64,
    pub b: f64,
    pub r2: f64,
    pub rmse_pct: f64,
    pub rmse_g: f64,
    pub m0: f64,
    pub t_start_s: f64,
    pub used_model: i32,
    pub points: i32,
}

pub fn model_value(a: f64, k: f64, n: f64, b: f64, t: f64) -> f64 {
    if t <= 0.0 {
        return b * t;
    }
    let kt = (k * t).max(0.0);
    let p = kt.powf(n);
    let v = a * (1.0 - (-p).exp()) + b * t;
    if v.is_finite() { v } else { f64::NAN }
}

fn sse(a: f64, k: f64, n: f64, b: f64, ts: &[f64], ys: &[f64]) -> f64 {
    let mut acc = 0.0f64;
    for (t, y) in ts.iter().zip(ys.iter()) {
        let v = model_value(a, k, n, b, *t);
        if !v.is_finite() {
            return 1e30;
        }
        let d = v - *y;
        acc += d * d;
        if !acc.is_finite() || acc > 1e30 {
            return 1e30;
        }
    }
    acc
}

/// Линейная регрессия по точкам (x, y): возвращает (slope, intercept).
fn linreg(xs: &[f64], ys: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    if n < 2.0 {
        return (0.0, 0.0);
    }
    let mx: f64 = xs.iter().sum::<f64>() / n;
    let my: f64 = ys.iter().sum::<f64>() / n;
    let mut num = 0.0;
    let mut den = 0.0;
    for (x, y) in xs.iter().zip(ys.iter()) {
        num += (x - mx) * (y - my);
        den += (x - mx) * (x - mx);
    }
    if den.abs() < 1e-18 {
        return (0.0, my);
    }
    let slope = num / den;
    (slope, my - slope * mx)
}

fn nelder_mead<F: Fn(&[f64]) -> f64>(f: F, start: &[f64], max_iter: usize) -> (Vec<f64>, f64) {
    let dim = start.len();
    let mut simplex: Vec<Vec<f64>> = Vec::with_capacity(dim + 1);
    simplex.push(start.to_vec());
    for i in 0..dim {
        let mut p = start.to_vec();
        let step = if p[i] != 0.0 { p[i] * 0.2 } else { 0.1 };
        p[i] += step;
        simplex.push(p);
    }
    let mut values: Vec<f64> = simplex.iter().map(|p| f(p)).collect();
    let alpha = 1.0f64;
    let gamma = 2.0f64;
    let rho = 0.5f64;
    let sigma = 0.5f64;

    for _ in 0..max_iter {
        let mut order: Vec<usize> = (0..=dim).collect();
        order.sort_by(|&i, &j| values[i].partial_cmp(&values[j]).unwrap_or(std::cmp::Ordering::Equal));
        simplex = order.iter().map(|&i| simplex[i].clone()).collect();
        values = order.iter().map(|&i| values[i]).collect();

        let spread = values.last().unwrap() - values[0];
        if spread.abs() < 1e-9 {
            break;
        }
        let mut centroid = vec![0.0f64; dim];
        for i in 0..dim {
            for j in 0..dim {
                centroid[j] += simplex[i][j] / dim as f64;
            }
        }
        let worst = &simplex[dim];
        let mut xr = vec![0.0f64; dim];
        for j in 0..dim {
            xr[j] = centroid[j] + alpha * (centroid[j] - worst[j]);
        }
        let fr = f(&xr);
        if fr < values[0] {
            let mut xe = vec![0.0f64; dim];
            for j in 0..dim {
                xe[j] = centroid[j] + gamma * (xr[j] - centroid[j]);
            }
            let fe = f(&xe);
            if fe < fr {
                simplex[dim] = xe;
                values[dim] = fe;
            } else {
                simplex[dim] = xr;
                values[dim] = fr;
            }
        } else if fr < values[dim - 1] {
            simplex[dim] = xr;
            values[dim] = fr;
        } else {
            let mut xc = vec![0.0f64; dim];
            if fr < values[dim] {
                for j in 0..dim {
                    xc[j] = centroid[j] + rho * (xr[j] - centroid[j]);
                }
            } else {
                for j in 0..dim {
                    xc[j] = centroid[j] + rho * (worst[j] - centroid[j]);
                }
            }
            let fc = f(&xc);
            if fc < values[dim] {
                simplex[dim] = xc;
                values[dim] = fc;
            } else {
                let best = simplex[0].clone();
                for i in 1..=dim {
                    for j in 0..dim {
                        simplex[i][j] = best[j] + sigma * (simplex[i][j] - best[j]);
                    }
                    values[i] = f(&simplex[i]);
                }
            }
        }
    }
    let mut best_i = 0;
    for i in 1..=dim {
        if values[i] < values[best_i] {
            best_i = i;
        }
    }
    (simplex[best_i].clone(), values[best_i])
}

/// Подгонка Аврами/Мидилли по массивам времени (с) и массы (г).
pub fn fit(
    times_s: &[f64],
    masses: &[f64],
    t_start_s: f64,
    t_end_s: f64,
    model: i32,
    non_negative_b: bool,
) -> FitResult {
    let mut res = FitResult::default();
    let n_all = times_s.len().min(masses.len());
    if n_all < 6 {
        res.status = -1;
        return res;
    }
    // отбор валидных точек в окне
    let mut tt: Vec<f64> = Vec::new();
    let mut mm: Vec<f64> = Vec::new();
    for i in 0..n_all {
        let t = times_s[i];
        let m = masses[i];
        if !t.is_finite() || !m.is_finite() {
            continue;
        }
        if t < t_start_s || t > t_end_s {
            continue;
        }
        tt.push(t);
        mm.push(m);
    }
    if tt.len() < 6 {
        res.status = -2;
        return res;
    }
    let m0 = mm[0];
    if m0 <= 0.0 {
        res.status = -3;
        return res;
    }
    let t0 = tt[0];
    let mut tmin: Vec<f64> = tt.iter().map(|t| (t - t0) / 60.0).collect();
    let mut ypct: Vec<f64> = mm.iter().map(|m| (m0 - m) / m0 * 100.0).collect();
    let ymax_all = ypct.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    if !(ymax_all >= 0.05) {
        res.status = -4;
        return res;
    }

    // подвыборка для оптимизации
    let n = tmin.len();
    let (to, yo): (Vec<f64>, Vec<f64>) = if n > 400 {
        let count = 260usize;
        let mut vt = Vec::with_capacity(count);
        let mut vy = Vec::with_capacity(count);
        for k in 0..count {
            let idx = if k + 1 == count { n - 1 } else { k * (n - 1) / (count - 1) };
            vt.push(tmin[idx]);
            vy.push(ypct[idx]);
        }
        (vt, vy)
    } else {
        (tmin.clone(), ypct.clone())
    };

    let ymax = yo.iter().cloned().fold(f64::NEG_INFINITY, f64::max);

    // --- Этап 1: перебор Аврами
    let mut best_a = FitResult { status: 0, a: 1.0, k: 0.01, n: 1.0, b: 0.0, ..Default::default() };
    let mut best_sse = f64::INFINITY;
    for ri in 0..25 {
        let r = 1.02 + (3.50 - 1.02) * ri as f64 / 24.0;
        let a_cand = ymax * r;
        if a_cand <= 0.0 {
            continue;
        }
        let mut xs: Vec<f64> = Vec::new();
        let mut ys: Vec<f64> = Vec::new();
        for (t, y) in to.iter().zip(yo.iter()) {
            if *t > 0.0 && *y > 0.05 * a_cand && *y < 0.92 * a_cand {
                let arg = 1.0 - y / a_cand;
                if arg > 0.0 && arg < 1.0 {
                    xs.push(t.ln());
                    ys.push((-arg.ln()).ln());
                }
            }
        }
        if xs.len() < 3 {
            continue;
        }
        let (slope, intercept) = linreg(&xs, &ys);
        if !(slope >= 0.2 && slope <= 8.0) {
            continue;
        }
        let k_cand = (intercept / slope).exp();
        if !(k_cand >= 1e-5 && k_cand <= 2.0) {
            continue;
        }
        let s = sse(a_cand, k_cand, slope, 0.0, &to, &yo);
        if s < best_sse {
            best_sse = s;
            best_a = FitResult { status: 0, a: a_cand, k: k_cand, n: slope, b: 0.0, ..Default::default() };
        }
    }

    // --- Этап 1: перебор Мидилли
    let mut best_m = FitResult { status: 0, a: 1.0, k: 0.01, n: 1.0, b: 0.0, ..Default::default() };
    let mut best_sse_m = f64::INFINITY;
    // b0: наклон на последних 30-35% окон
    let mut tail_x: Vec<f64> = Vec::new();
    let mut tail_y: Vec<f64> = Vec::new();
    let from = (to.len() as f64 * 0.65) as usize;
    for i in from..to.len() {
        tail_x.push(to[i]);
        tail_y.push(yo[i]);
    }
    let (b_slope, _) = linreg(&tail_x, &tail_y);
    let b0 = b_slope.max(0.0);
    let b_mults = [0.0, 0.25, 0.50, 0.70, 0.85, 0.95, 1.00, 1.08];
    let a_mults = [1.005, 1.03, 1.08, 1.18, 1.35];
    for &bm in b_mults.iter() {
        for &am in a_mults.iter() {
            let b_cand = b0 * bm;
            let mut yfast: Vec<f64> = yo.iter().enumerate().map(|(i, y)| y - b_cand * to[i]).collect();
            let mf = yfast.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            if !(mf > 0.0) {
                continue;
            }
            let a_cand = (mf.max(0.2)) * am;
            let mut xs: Vec<f64> = Vec::new();
            let mut ys: Vec<f64> = Vec::new();
            for (t, yf) in to.iter().zip(yfast.iter()) {
                if *t > 0.0 && *yf > 0.05 * a_cand && *yf < 0.92 * a_cand {
                    let arg = 1.0 - yf / a_cand;
                    if arg > 0.0 && arg < 1.0 {
                        xs.push(t.ln());
                        ys.push((-arg.ln()).ln());
                    }
                }
            }
            if xs.len() < 3 {
                continue;
            }
            let (slope, intercept) = linreg(&xs, &ys);
            if !(slope >= 0.2 && slope <= 8.0) {
                continue;
            }
            let k_cand = (intercept / slope).exp();
            if !(k_cand >= 1e-5 && k_cand <= 2.0) {
                continue;
            }
            let s = sse(a_cand, k_cand, slope, b_cand, &to, &yo);
            if s < best_sse_m {
                best_sse_m = s;
                best_m = FitResult { status: 0, a: a_cand, k: k_cand, n: slope, b: b_cand, ..Default::default() };
            }
            yfast.clear();
        }
    }
    if !best_sse.is_finite() || best_sse >= 1e29 {
        best_a = FitResult { status: 0, a: ymax * 1.05, k: 0.05, n: 1.2, b: 0.0, ..Default::default() };
        best_sse = sse(best_a.a, best_a.k, best_a.n, 0.0, &to, &yo);
    }
    if !best_sse_m.is_finite() || best_sse_m >= 1e29 {
        best_m = FitResult { status: 0, a: ymax * 1.05, k: 0.05, n: 1.2, b: 0.0, ..Default::default() };
        best_sse_m = sse(best_m.a, best_m.k, best_m.n, 0.0, &to, &yo);
    }

    // --- Этап 2: Nelder-Mead
    let lower_b = if non_negative_b { 0.0 } else { -0.5 };
    let fit_avrami = |p: &[f64]| -> f64 {
        let (a, k, nn) = (p[0], p[1], p[2]);
        if a < 0.05 || a > 100.0 || k < 1e-5 || k > 2.0 || nn < 0.15 || nn > 8.0 {
            return 1e25 + (a + k + nn).abs();
        }
        sse(a, k, nn, 0.0, &to, &yo)
    };
    let fit_midilli = |p: &[f64]| -> f64 {
        let (a, k, nn, b) = (p[0], p[1], p[2], p[3]);
        if a < 0.05 || a > 100.0 || k < 1e-5 || k > 2.0 || nn < 0.15 || nn > 8.0 || b < lower_b || b > 0.5 {
            return 1e25 + (a + k + nn + b).abs();
        }
        sse(a, k, nn, b, &to, &yo)
    };

    let (pa, sa) = nelder_mead(fit_avrami, &[best_a.a, best_a.k, best_a.n], 300);
    let (pm, sm) = nelder_mead(fit_midilli, &[best_m.a, best_m.k, best_m.n, best_m.b], 300);

    let (mut fa, mut fm) = (best_a, best_m);
    fa.a = pa[0];
    fa.k = pa[1];
    fa.n = pa[2];
    fa.b = 0.0;
    fm.a = pm[0];
    fm.k = pm[1];
    fm.n = pm[2];
    fm.b = pm[3];
    let _ = (sa, sm);

    // выбор модели
    let use_model = if model == 0 {
        0
    } else if model == 1 {
        1
    } else {
        let s_av = sse(fa.a, fa.k, fa.n, 0.0, &to, &yo);
        let s_mid = sse(fm.a, fm.k, fm.n, fm.b, &to, &yo);
        if fm.b * 60.0 >= 0.15 && s_mid < 0.9 * s_av {
            1
        } else {
            0
        }
    };
    let mut out = if use_model == 1 { fm } else { fa };
    out.used_model = use_model;
    out.m0 = m0;
    out.t_start_s = t0;
    out.points = n as i32;

    // финальные метрики по всем точкам
    let s_all = sse(out.a, out.k, out.n, out.b, &tmin, &ypct);
    let n_f = n as f64;
    let mean = ypct.iter().sum::<f64>() / n_f;
    let sst: f64 = ypct.iter().map(|y| (y - mean) * (y - mean)).sum();
    out.r2 = if sst > 0.0 { 1.0 - s_all / sst } else { 1.0 };
    out.rmse_pct = (s_all / n_f).sqrt();
    out.rmse_g = out.rmse_pct / 100.0 * m0;
    out.status = 0;
    tmin.clear();
    ypct.clear();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth(a: f64, k: f64, n: f64, b: f64, range_s: f64, steps: usize) -> (Vec<f64>, Vec<f64>) {
        let mut ts = Vec::new();
        let mut ms = Vec::new();
        let m0 = 40.0;
        for i in 0..=steps {
            let t_s = range_s * i as f64 / steps as f64;
            ts.push(t_s);
            let y = model_value(a, k, n, b, t_s / 60.0);
            ms.push(m0 * (1.0 - y / 100.0));
        }
        (ts, ms)
    }

    #[test]
    fn restores_avrami() {
        let (ts, ms) = synth(10.0, 0.05, 1.5, 0.0, 3600.0, 240);
        let r = fit(&ts, &ms, 0.0, 3600.0, 0, true);
        assert_eq!(r.status, 0);
        assert!(r.r2 > 0.9999, "r2={}", r.r2);
        assert!((r.a - 10.0).abs() / 10.0 < 0.01, "a={}", r.a);
        assert!((r.k - 0.05).abs() / 0.05 < 0.01, "k={}", r.k);
        assert!((r.n - 1.5).abs() / 1.5 < 0.01, "n={}", r.n);
    }

    #[test]
    fn restores_midilli() {
        let (ts, ms) = synth(12.0, 0.045, 1.4, 0.03, 3600.0, 240);
        let r = fit(&ts, &ms, 0.0, 3600.0, 1, true);
        assert_eq!(r.status, 0);
        assert!(r.r2 > 0.9999, "r2={}", r.r2);
        assert!((r.a - 12.0).abs() / 12.0 < 0.01, "a={}", r.a);
        assert!((r.k - 0.045).abs() / 0.045 < 0.01, "k={}", r.k);
        assert!((r.n - 1.4).abs() / 1.4 < 0.01, "n={}", r.n);
        assert!((r.b - 0.03).abs() / 0.03 < 0.01, "b={}", r.b);
    }

    #[test]
    fn edge_cases() {
        let short: Vec<f64> = (0..5).map(|i| i as f64).collect();
        assert_ne!(fit(&short, &short, 0.0, 100.0, 0, true).status, 0);
        let (ts, _) = synth(10.0, 0.05, 1.5, 0.0, 600.0, 50);
        let nan_mass = vec![f64::NAN; ts.len()];
        assert_ne!(fit(&ts, &nan_mass, 0.0, 600.0, 0, true).status, 0);
        let flat = vec![40.0f64; ts.len()];
        assert_ne!(fit(&ts, &flat, 0.0, 600.0, 0, true).status, 0);
        // non_negative_b
        let (ts2, ms2) = synth(10.0, 0.05, 1.5, 0.0, 3600.0, 120);
        let r = fit(&ts2, &ms2, 0.0, 3600.0, 1, true);
        assert_eq!(r.status, 0);
        assert!(r.b >= -1e-9, "b={}", r.b);
    }

    #[test]
    fn dtg_derivative_matches_numeric() {
        let (a, k, n, b) = (9.0, 0.04, 1.3, 0.02);
        let t = 25.0;
        let h = 1e-4;
        let num = (model_value(a, k, n, b, t + h) - model_value(a, k, n, b, t - h)) / (2.0 * h);
        let kt = (k * t).max(0.0);
        let ana = a * n * k * kt.powf(n - 1.0) * (-kt.powf(n)).exp() + b;
        assert!((num - ana).abs() < 1e-6, "num={} ana={}", num, ana);
    }
}
