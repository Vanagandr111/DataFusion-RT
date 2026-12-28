"""Кинетические модели Аврами (Пейдж) и Мидилли: обёртка над Rust и Python-fallback.

Математика:
    y(t) = A * (1 - exp(-(k*t)^n)) + b * t,  t в минутах, y в процентах потери массы.
Аврами — это b = 0.
"""

from __future__ import annotations

import math
from typing import Sequence

from app.services import fastmath

MODEL_AVRAMI = 0
MODEL_MIDILLI = 1
MODEL_AUTO = 2


def model_value(t_min: float, a: float, k: float, n: float, b: float) -> float:
    if t_min <= 0.0:
        return b * t_min
    kt = max(0.0, k * t_min)
    p = kt ** n
    val = a * (1.0 - math.exp(-p)) + b * t_min
    return val if math.isfinite(val) else float("nan")


def model_dtg(t_min: float, a: float, k: float, n: float, b: float) -> float:
    if t_min <= 0.0:
        return b
    kt = max(0.0, k * t_min)
    p = kt ** n
    val = a * n * k * (kt ** (n - 1.0)) * math.exp(-p) + b
    return val if math.isfinite(val) else float("nan")


def _sse(params: Sequence[float], ts: Sequence[float], ys: Sequence[float]) -> float:
    a, k, n, b = params
    acc = 0.0
    for t, y in zip(ts, ys):
        v = model_value(t, a, k, n, b)
        if v != v or v in (float("inf"), float("-inf")):
            return 1e30
        d = v - y
        acc += d * d
    return acc if math.isfinite(acc) else 1e30


def _linreg(xs: Sequence[float], ys: Sequence[float]) -> tuple[float, float]:
    n = len(xs)
    if n < 2:
        return 0.0, 0.0
    mx = sum(xs) / n
    my = sum(ys) / n
    num = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    den = sum((x - mx) ** 2 for x in xs)
    if abs(den) < 1e-18:
        return 0.0, my
    slope = num / den
    return slope, my - slope * mx


def _nelder_mead(func, start: Sequence[float], max_iter: int = 300) -> tuple[list[float], float]:
    dim = len(start)
    simplex = [list(start)]
    for i in range(dim):
        p = list(start)
        p[i] += p[i] * 0.2 if p[i] != 0.0 else 0.1
        simplex.append(p)
    values = [func(p) for p in simplex]
    alpha, gamma, rho, sigma = 1.0, 2.0, 0.5, 0.5
    for _ in range(max_iter):
        order = sorted(range(dim + 1), key=lambda i: values[i])
        simplex = [simplex[i] for i in order]
        values = [values[i] for i in order]
        if abs(values[-1] - values[0]) < 1e-9:
            break
        centroid = [sum(simplex[i][j] for i in range(dim)) / dim for j in range(dim)]
        worst = simplex[dim]
        xr = [centroid[j] + alpha * (centroid[j] - worst[j]) for j in range(dim)]
        fr = func(xr)
        if fr < values[0]:
            xe = [centroid[j] + gamma * (xr[j] - centroid[j]) for j in range(dim)]
            fe = func(xe)
            if fe < fr:
                simplex[dim], values[dim] = xe, fe
            else:
                simplex[dim], values[dim] = xr, fr
        elif fr < values[dim - 1]:
            simplex[dim], values[dim] = xr, fr
        else:
            if fr < values[dim]:
                xc = [centroid[j] + rho * (xr[j] - centroid[j]) for j in range(dim)]
            else:
                xc = [centroid[j] + rho * (worst[j] - centroid[j]) for j in range(dim)]
            fc = func(xc)
            if fc < values[dim]:
                simplex[dim], values[dim] = xc, fc
            else:
                best = simplex[0]
                for i in range(1, dim + 1):
                    simplex[i] = [best[j] + sigma * (simplex[i][j] - best[j]) for j in range(dim)]
                    values[i] = func(simplex[i])
    k = min(range(dim + 1), key=lambda i: values[i])
    return simplex[k], values[k]


def _fit_python(times_s, masses_g, t_start_s, t_end_s, model_id, non_negative_b=True) -> dict:
    pts = [(t, m) for t, m in zip(times_s, masses_g)
           if math.isfinite(t) and math.isfinite(m) and t_start_s <= t <= t_end_s]
    if len(pts) < 6:
        return {"status": -2}
    m0 = pts[0][1]
    if m0 <= 0:
        return {"status": -3}
    t0 = pts[0][0]
    tmin = [(t - t0) / 60.0 for t, _ in pts]
    ypct = [(m0 - m) / m0 * 100.0 for _, m in pts]
    if max(ypct) < 0.05:
        return {"status": -4}

    if len(tmin) > 400:
        count = 260
        idx = [k * (len(tmin) - 1) // (count - 1) for k in range(count)]
        to = [tmin[i] for i in idx]
        yo = [ypct[i] for i in idx]
    else:
        to, yo = tmin, ypct
    ymax = max(yo)

    # Этап 1: Аврами
    best_a, best_sse = (1.0, 0.01, 1.0, 0.0), float("inf")
    for ri in range(25):
        r = 1.02 + (3.50 - 1.02) * ri / 24.0
        a_cand = ymax * r
        xs, ys = [], []
        for t, y in zip(to, yo):
            if t > 0.0 and 0.05 * a_cand < y < 0.92 * a_cand:
                arg = 1.0 - y / a_cand
                if 0.0 < arg < 1.0:
                    xs.append(math.log(t))
                    ys.append(math.log(-math.log(arg)))
        if len(xs) < 3:
            continue
        slope, intercept = _linreg(xs, ys)
        if not (0.2 <= slope <= 8.0):
            continue
        k_cand = math.exp(intercept / slope)
        if not (1e-5 <= k_cand <= 2.0):
            continue
        s = _sse((a_cand, k_cand, slope, 0.0), to, yo)
        if s < best_sse:
            best_sse, best_a = s, (a_cand, k_cand, slope, 0.0)

    # Этап 1: Мидилли
    from_idx = int(len(to) * 0.65)
    b_slope, _ = _linreg(to[from_idx:], yo[from_idx:])
    b0 = max(0.0, b_slope)
    best_m, best_sse_m = (1.0, 0.01, 1.0, 0.0), float("inf")
    for bm in (0.0, 0.25, 0.50, 0.70, 0.85, 0.95, 1.00, 1.08):
        b_cand = b0 * bm
        yfast = [y - b_cand * t for t, y in zip(to, yo)]
        mf = max(yfast)
        if mf <= 0:
            continue
        for am in (1.005, 1.03, 1.08, 1.18, 1.35):
            a_cand = max(0.2, mf) * am
            xs, ys = [], []
            for t, yf in zip(to, yfast):
                if t > 0.0 and 0.05 * a_cand < yf < 0.92 * a_cand:
                    arg = 1.0 - yf / a_cand
                    if 0.0 < arg < 1.0:
                        xs.append(math.log(t))
                        ys.append(math.log(-math.log(arg)))
            if len(xs) < 3:
                continue
            slope, intercept = _linreg(xs, ys)
            if not (0.2 <= slope <= 8.0):
                continue
            k_cand = math.exp(intercept / slope)
            if not (1e-5 <= k_cand <= 2.0):
                continue
            s = _sse((a_cand, k_cand, slope, b_cand), to, yo)
            if s < best_sse_m:
                best_sse_m, best_m = s, (a_cand, k_cand, slope, b_cand)

    lower_b = 0.0 if non_negative_b else -0.5

    def fit_avrami(p):
        a, k, n = p
        if a < 0.05 or a > 100.0 or k < 1e-5 or k > 2.0 or n < 0.15 or n > 8.0:
            return 1e25 + abs(a + k + n)
        return _sse((a, k, n, 0.0), to, yo)

    def fit_midilli(p):
        a, k, n, b = p
        if a < 0.05 or a > 100.0 or k < 1e-5 or k > 2.0 or n < 0.15 or n > 8.0 or b < lower_b or b > 0.5:
            return 1e25 + abs(a + k + n + b)
        return _sse((a, k, n, b), to, yo)

    pa, _ = _nelder_mead(fit_avrami, best_a[:3])
    pm, _ = _nelder_mead(fit_midilli, best_m)
    fa = (pa[0], pa[1], pa[2], 0.0)
    fm = (pm[0], pm[1], pm[2], pm[3])

    if model_id == 0:
        used, params = 0, fa
    elif model_id == 1:
        used, params = 1, fm
    else:
        s_av = _sse(fa, to, yo)
        s_mid = _sse(fm, to, yo)
        if fm[3] * 60.0 >= 0.15 and s_mid < 0.9 * s_av:
            used, params = 1, fm
        else:
            used, params = 0, fa

    s_all = _sse(params, tmin, ypct)
    n_f = len(tmin)
    mean = sum(ypct) / n_f
    sst = sum((y - mean) ** 2 for y in ypct)
    r2 = 1.0 - s_all / sst if sst > 0 else 1.0
    rmse_pct = math.sqrt(s_all / n_f)
    return {
        "status": 0, "a": params[0], "k": params[1], "n": params[2], "b": params[3],
        "r2": r2, "rmse_pct": rmse_pct, "rmse_g": rmse_pct / 100.0 * m0,
        "m0": m0, "t_start_s": t0, "model": used, "points": n_f, "source": "python",
    }


def fit_kinetics(
    times_s: Sequence[float],
    masses_g: Sequence[float],
    t_start_s: float,
    t_end_s: float,
    model_id: int = MODEL_AUTO,
    *,
    auto_skip: bool = True,
    non_negative_b: bool = True,
    pv: Sequence[float] | None = None,
    sv: Sequence[float] | None = None,
) -> dict:
    """Подгонка: сначала Rust-ядро, при его отсутствии — чистый Python."""
    res = fastmath.fit_kinetics(
        times_s, masses_g, t_start_s, t_end_s, model_id,
        auto_skip=auto_skip, non_negative_b=non_negative_b, pv=pv, sv=sv,
    )
    if res is not None and res.get("status") == 0:
        res["source"] = "rust"
        return res
    # авто-пропуск холодного старта в Python-ветке
    start = t_start_s
    if auto_skip and len(masses_g) > 2 and masses_g[0] > 0:
        m0 = masses_g[0]
        for t, m in zip(times_s, masses_g):
            if (m0 - m) / m0 * 100.0 >= 0.10 and t >= t_start_s:
                start = t
                break
    return _fit_python(times_s, masses_g, start, t_end_s, model_id, non_negative_b)


def eval_curve(
    t_start_s: float,
    t_end_s: float,
    n_points: int,
    m0: float,
    a: float,
    k: float,
    n: float,
    b: float,
):
    """Прогнозная кривая: (время с, масса г, потеря %, |DTG| %/мин)."""
    res = fastmath.eval_kinetics(t_start_s, t_end_s, n_points, m0, a, k, n, b)
    if res is not None:
        return res
    ts, ms, dms, dtgs = [], [], [], []
    span = max(1e-9, t_end_s - t_start_s)
    for i in range(n_points):
        t_s = t_start_s + span * i / (n_points - 1)
        t_min = (t_s - t_start_s) / 60.0
        y = model_value(t_min, a, k, n, b)
        ts.append(t_s)
        dms.append(y)
        ms.append(m0 * (1.0 - y / 100.0))
        dtgs.append(model_dtg(t_min, a, k, n, b))
    return ts, ms, dms, dtgs
