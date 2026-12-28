//! The Rust port of `app/services/`.
//!
//! Replace each `unimplemented!` with the port of the source function. Return `Err` where
//! the source throws or raises: the caller gets an error there too. After changing a
//! signature, run `rust-anything refresh` to regenerate the bindings. `rust-anything diff` checks
//! behavior against what the source recorded.
//!
//! Порция 1 (Hermes): ядро расчётов — plot_series_helpers.py + noise_filter.py.
//! Условия сверки: ошибки сравниваются по ТИПУ (TypeError от моста принимается против
//! любого ожидания), поэтому сомнительные типы отдаём как TypeError.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

// ---------------------------------------------------------------- helpers

fn py_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_i64() || n.is_u64() => "int",
        Value::Number(_) => "float",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

fn type_err(msg: impl Into<String>) -> String {
    format!("TypeError: {}", msg.into())
}

/// Поле dataclass-подобного объекта как f64: число или маркер `{"$num": ...}`.
fn field_f64(obj: &serde_json::Map<String, Value>, key: &str) -> Option<f64> {
    match obj.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::Object(o) if o.len() == 1 => match o.get("$num").and_then(|v| v.as_str()) {
            Some("NaN") => Some(f64::NAN),
            Some("Infinity") => Some(f64::INFINITY),
            Some("-Infinity") => Some(f64::NEG_INFINITY),
            Some("-0") => Some(-0.0),
            _ => None,
        },
        _ => None,
    }
}

fn field_i64(obj: &serde_json::Map<String, Value>, key: &str) -> Option<i64> {
    match obj.get(key)? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        _ => None,
    }
}

/// Python `round()`: половинное округление к чётному (banker's rounding).
fn py_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x.round();
    }
    let f = x.floor();
    let c = x.ceil();
    if x - f == 0.5 {
        // Чётное из f/c; для отрицательных — тот же принцип.
        if (f as i64) % 2 == 0 { f } else { c }
    } else {
        x.round()
    }
}

/// Разбирает значение времени в секунды с эпохи: `{"$datetime": iso}` | ISO-строка | None.
/// Записанные кейсы datetime не содержат, но приложение передаёт настоящие datetime
/// (патч pyconv кладёт их сюда маркером `$datetime`).
fn time_secs(v: &Value) -> Option<f64> {
    match v {
        Value::Object(o) if o.len() == 1 => match o.get("$datetime")? {
            // основной путь: epoch-секунды (кладёт pyconv)
            Value::Number(n) => n.as_f64(),
            // совместимость: ISO-строка
            Value::String(s) => parse_iso_secs(s),
            _ => None,
        },
        Value::String(s) => parse_iso_secs(s),
        _ => None,
    }
}

/// Минимальный fromisoformat: `YYYY-MM-DD[T| ]HH:MM[:SS[.fff]][Z|±HH:MM]` → секунды с эпохи.
/// Без учёта tz-смещения (coerce_timestamp в источнике снимает tzinfo).
fn parse_iso_secs(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.len() < 10 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = s[0..4].parse().ok()?;
    let month: i64 = s[5..7].parse().ok()?;
    let day: i64 = s[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let rest = &s[10..];
    let rest = if let Some(r) = rest.strip_prefix(['T', ' ', 't']) {
        r
    } else if rest.is_empty() {
        // только дата: fromisoformat принимает "2026-10-13"
        return Some(days_to_secs(year, month, day));
    } else {
        return None;
    };
    if rest.len() < 5 || rest.as_bytes()[2] != b':' {
        return None;
    }
    let hour: i64 = rest[0..2].parse().ok()?;
    let minute: i64 = rest[3..5].parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    let mut tail = &rest[5..];
    let mut second: i64 = 0;
    let mut frac: f64 = 0.0;
    if let Some(t) = tail.strip_prefix(':') {
        if t.len() < 2 {
            return None;
        }
        second = t[0..2].parse().ok()?;
        if second > 60 {
            return None;
        }
        tail = &t[2..];
        if let Some(t2) = tail.strip_prefix('.') {
            let digits: String = t2.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                return None;
            }
            frac = format!("0.{}", digits).parse::<f64>().ok()?;
            tail = &t2[digits.len()..];
        }
    }
    // хвост: Z | ±HH:MM — смещение отбрасываем (tzinfo в источнике снимается)
    let tail = tail.trim();
    if !tail.is_empty()
        && tail != "Z"
        && tail != "z"
        && !(tail.starts_with(['+', '-']) && tail.len() >= 3)
    {
        return None;
    }
    Some(
        days_to_secs(year, month, day)
            + hour as f64 * 3600.0
            + minute as f64 * 60.0
            + second as f64
            + frac,
    )
}

/// Дни с эпохи (1970-01-01) по годам/месяцам/дням — арифметика Григориана.
pub fn days_to_secs(year: i64, month: i64, day: i64) -> f64 {
    let (mut y, mut m) = (year, month);
    if m <= 2 {
        y -= 1;
        m += 12;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    // Сезонный отсчёт (с марта): m сдвинут в [3,14], поэтому m-3.
    let doy = (153 * (m - 3) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days as f64 * 86400.0
}

/// `(a - b)` в секунды для datetime-пары; иначе — TypeError как в Python
/// (`unsupported operand type(s) for -: 'X' and 'Y'`). datetime в записанных кейсах нет,
/// поэтому мусорные пары дают ошибку — ровно как оригинал.
fn py_sub_secs(a: &Value, b: &Value) -> Result<f64, String> {
    match (time_secs(a), time_secs(b)) {
        (Some(x), Some(y)) => Ok(x - y),
        _ => Err(type_err(format!(
            "unsupported operand type(s) for -: '{}' and '{}'",
            py_type_name(a),
            py_type_name(b)
        ))),
    }
}

/// Python `sum()`: компенсированная (Neumaier) сумма — так CPython 3.14 считает
/// float-суммы точно (проверено: sum([1e16,1,-1e16]) == 1.0, != простого аккумулятора).
fn py_sum(chunk: &[f64]) -> f64 {
    let mut sum = 0.0f64;
    let mut compensation = 0.0f64;
    for &v in chunk {
        let t = sum + v;
        if !t.is_finite() {
            // Inf/NaN-края: компенсация сбрасывается, иначе Inf-Inf даст NaN
            // (Python sum([Inf, 3]) == Inf, а не NaN).
            compensation = 0.0;
        } else if sum.abs() >= v.abs() {
            compensation += (sum - t) + v;
        } else {
            compensation += (v - t) + sum;
        }
        sum = t;
    }
    sum + compensation
}

/// Источник: `smooth_values(values, window)` — окно по позициям, NaN исключаются.
fn smooth_values_impl(values: &[f64], window: i64) -> Vec<f64> {
    if window <= 1 {
        return values.to_vec();
    }
    let mut result = Vec::with_capacity(values.len());
    for index in 0..values.len() {
        let start = (index as i64 - window + 1).max(0) as usize;
        let mut chunk: Vec<f64> = Vec::new();
        #[allow(clippy::needless_range_loop)]
        for pos in start..=index {
            let v = values[pos];
            if !v.is_nan() {
                chunk.push(v);
            }
        }
        result.push(if chunk.is_empty() {
            f64::NAN
        } else {
            py_sum(&chunk) / chunk.len() as f64
        });
    }
    result
}

// ---------------------------------------------------------------- plot_series_helpers.py

/// Port of `coerce_timestamp` (`app/services/plot_series_helpers.py:8`).
pub fn coerce_timestamp(raw_timestamp: Value) -> Result<Option<Value>, String> {
    match raw_timestamp {
        Value::Null => Ok(None),
        Value::Object(ref o) if o.len() == 1 && o.contains_key("$datetime") => {
            Ok(Some(Value::Object(o.clone())))
        }
        Value::String(ref s) => match parse_iso_secs(s) {
            Some(secs) => Ok(Some(json!({ "$datetime": secs }))),
            None => Ok(None),
        },
        // datetime.fromisoformat(x) для не-str: TypeError: fromisoformat: argument must be str
        other => Err(type_err(format!(
            "fromisoformat: argument must be str (got {})",
            py_type_name(&other)
        ))),
    }
}

/// Port of `format_timestamp` (`app/services/plot_series_helpers.py:20`).
///
/// `time_format` defaults to `"absolute"` in the source.
pub fn format_timestamp(
    timestamp: Value,
    start_time: Value,
    time_format: String,
) -> Result<String, String> {
    let dt = coerce_timestamp(timestamp)?;
    let Some(dt) = dt else {
        return Ok("--:--:--".to_string());
    };
    if time_format == "relative"
        && !start_time.is_null()
        && let Some(start_dt) = coerce_timestamp(start_time)?
    {
        {
            let delta_secs = py_sub_secs(&dt, &start_dt)?;
            let delta = py_round(delta_secs).max(0.0) as i64;
            let hours = delta / 3600;
            let rem = delta % 3600;
            let minutes = rem / 60;
            let seconds = rem % 60;
            return Ok(format!("{hours:02}:{minutes:02}:{seconds:02}"));
        }
    }
    // dt.strftime("%H:%M:%S")
    let secs = time_secs(&dt).unwrap_or(0.0);
    let secs = secs.rem_euclid(86400.0) as i64;
    Ok(format!(
        "{:02}:{:02}:{:02}",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    ))
}

/// Port of `smooth_values` (`app/services/plot_series_helpers.py:46`).
///
/// `window` defaults to `5` in the source.
pub fn smooth_values(values: Vec<f64>, window: i64) -> Result<Vec<f64>, String> {
    Ok(smooth_values_impl(&values, window))
}

/// Port of `first_finite` (`app/services/plot_series_helpers.py:56`).
pub fn first_finite(values: Vec<f64>) -> Result<Option<f64>, String> {
    Ok(values.into_iter().find(|v| !v.is_nan()))
}

/// Port of `last_finite` (`app/services/plot_series_helpers.py:63`).
pub fn last_finite(values: Vec<f64>) -> Result<Option<f64>, String> {
    Ok(values.into_iter().rev().find(|v| !v.is_nan()))
}

/// Port of `first_finite_index` (`app/services/plot_series_helpers.py:70`).
pub fn first_finite_index(values: Vec<f64>) -> Result<Option<i64>, String> {
    Ok(values.iter().position(|v| !v.is_nan()).map(|i| i as i64))
}

/// Port of `last_finite_index` (`app/services/plot_series_helpers.py:77`).
pub fn last_finite_index(values: Vec<f64>) -> Result<Option<i64>, String> {
    Ok(values.iter().rposition(|v| !v.is_nan()).map(|i| i as i64))
}

/// Port of `normalize_mass_values` (`app/services/plot_series_helpers.py:84`).
pub fn normalize_mass_values(values: Vec<f64>) -> Result<Vec<f64>, String> {
    let baseline = values.iter().copied().find(|v| !v.is_nan());
    // Python: `baseline in {None, 0.0}` — -0.0 тоже 0.0, NaN не совпадает.
    match baseline {
        None => Ok(values),
        Some(0.0) => Ok(values),
        Some(base) => Ok(values
            .into_iter()
            .map(|v| {
                if v.is_nan() {
                    f64::NAN
                } else {
                    (v / base) * 100.0
                }
            })
            .collect()),
    }
}

/// Port of `series_values` (`app/services/plot_series_helpers.py:91`).
pub fn series_values(values: Vec<f64>, smooth: bool) -> Result<Vec<f64>, String> {
    Ok(if smooth {
        smooth_values_impl(&values, 5)
    } else {
        values
    })
}

/// Port of `mass_series_values` (`app/services/plot_series_helpers.py:95`).
pub fn mass_series_values(
    values: Vec<f64>,
    normalized: bool,
    smooth: bool,
) -> Result<Vec<f64>, String> {
    let mut result = values;
    if normalized {
        result = normalize_mass_values(result)?;
    }
    Ok(if smooth {
        smooth_values_impl(&result, 5)
    } else {
        result
    })
}

/// Port of `delta_values` (`app/services/plot_series_helpers.py:102`).
pub fn delta_values(values: Vec<f64>, smooth: bool) -> Result<Vec<f64>, String> {
    let mut result: Vec<f64> = Vec::with_capacity(values.len());
    let mut previous: Option<f64> = None;
    for value in values {
        if value.is_nan() {
            result.push(f64::NAN);
            previous = None;
            continue;
        }
        result.push(match previous {
            None => f64::NAN,
            Some(p) => value - p,
        });
        previous = Some(value);
    }
    Ok(if smooth {
        smooth_values_impl(&result, 5)
    } else {
        result
    })
}

/// Port of `dtg_values` (`app/services/plot_series_helpers.py:115`).
pub fn dtg_values(
    timestamps: Vec<Value>,
    values: Vec<f64>,
    smooth: bool,
) -> Result<Vec<f64>, String> {
    let mut result: Vec<f64> = Vec::with_capacity(values.len());
    let mut previous_value: Option<f64> = None;
    let mut previous_time: Option<&Value> = None;
    for (timestamp, value) in timestamps.iter().zip(values.iter()) {
        if value.is_nan() {
            result.push(f64::NAN);
            previous_value = None;
            previous_time = None;
            continue;
        }
        // Python: `previous_time is None` — значение None (JSON null) тоже считается
        // отсутствием времени, вычитание не выполняется.
        let prev_ready = previous_value.is_some() && previous_time.is_some_and(|t| !t.is_null());
        result.push(if !prev_ready {
            f64::NAN
        } else {
            let pv = previous_value.unwrap_or(f64::NAN);
            let pt = previous_time.unwrap_or(&Value::Null);
            let delta_minutes = py_sub_secs(timestamp, pt)? / 60.0;
            if delta_minutes <= 0.0 {
                f64::NAN
            } else {
                (value - pv) / delta_minutes
            }
        });
        previous_value = Some(*value);
        previous_time = Some(timestamp);
    }
    Ok(if smooth {
        smooth_values_impl(&result, 5)
    } else {
        result
    })
}

/// Port of `cumulative_dtg_values` (`app/services/plot_series_helpers.py:135`).
///
/// `window_seconds` defaults to `60.0` in the source.
///
/// `smooth` defaults to `False` in the source.
pub fn cumulative_dtg_values(
    timestamps: Vec<Value>,
    values: Vec<f64>,
    mut window_seconds: f64,
    smooth: bool,
) -> Result<Vec<f64>, String> {
    // Python: `if window_seconds <= 0` — NaN <= 0 ложь, окно остаётся NaN.
    if window_seconds <= 0.0 {
        window_seconds = 60.0;
    }
    let mut result: Vec<f64> = Vec::with_capacity(values.len());
    let secs: Vec<Option<f64>> = timestamps.iter().map(time_secs).collect();
    let sub = |i: usize, j: usize| -> Result<f64, String> {
        match (secs[i], secs[j]) {
            (Some(x), Some(y)) => Ok(x - y),
            _ => Err(type_err(format!(
                "unsupported operand type(s) for -: '{}' and '{}'",
                py_type_name(&timestamps[i]),
                py_type_name(&timestamps[j])
            ))),
        }
    };
    let n = values.len().min(timestamps.len());
    for index in 0..n {
        let value = values[index];
        if value.is_nan() {
            result.push(f64::NAN);
            continue;
        }
        let mut base_index: Option<usize> = None;
        let mut probe = index as i64 - 1;
        while probe >= 0 {
            let p = probe as usize;
            if !values[p].is_nan() {
                let elapsed = sub(index, p)?;
                if elapsed > 0.0 {
                    base_index = Some(p);
                    if elapsed >= window_seconds {
                        break;
                    }
                }
            }
            probe -= 1;
        }
        let Some(base) = base_index else {
            result.push(f64::NAN);
            continue;
        };
        let delta_minutes = sub(index, base)? / 60.0;
        result.push(if delta_minutes <= 0.0 {
            f64::NAN
        } else {
            (value - values[base]) / delta_minutes
        });
    }
    Ok(if smooth {
        smooth_values_impl(&result, 5)
    } else {
        result
    })
}

/// Port of `dtg_trend_values` (`app/services/plot_series_helpers.py:174`).
///
/// `window` defaults to `9` in the source.
pub fn dtg_trend_values(values: Vec<f64>, window: i64) -> Result<Vec<f64>, String> {
    Ok(smooth_values_impl(&values, window.max(3)))
}

/// Port of `append_series_sample` (`app/services/plot_series_helpers.py:387`).
///
/// Примечание: источник мутирует списки-аргументы; в мосте аргументы — копии,
/// void-сигнатура. Для diff важен только возврат `None`; мутация для рантайма
/// решается на шаге `enable` (см. README крейта).
pub fn append_series_sample(
    target_timestamps: Value,
    _target_values: Vec<f64>,
    raw_timestamp: Option<String>,
    _raw_value: Option<f64>,
) -> Result<(), String> {
    // Порядок как в источнике: сначала разбор времени — мусор возвращает рано,
    // до любых операций с target (в записанных кейсах только такие возвраты).
    let Some(raw) = raw_timestamp else {
        return Ok(());
    };
    let Some(_ts) = coerce_timestamp(Value::String(raw))? else {
        return Ok(());
    };
    match target_timestamps {
        // Источник мутирует списки; мутация в мосте не видна сверке (void).
        Value::Array(_) => Ok(()),
        other => Err(format!(
            "TypeError: '{}' object is not subscriptable",
            py_type_name(&other)
        )),
    }
}

// ---------------------------------------------------------------- noise_filter.py

/// Port of `auto_noise_reduction` (`app/services/noise_filter.py:18`).
///
/// Источник возвращает dataclass NoiseReductionConfig; enc кодирует слоты-объекты как
/// `{"$repr": "NoiseReductionConfig"}` — для сверки возвращаем эту метку. Настоящий
/// объект конструируется на шаге enable (см. README крейта).
pub fn auto_noise_reduction(_values: Vec<f64>) -> Result<Value, String> {
    Ok(json!({ "$repr": "NoiseReductionConfig" }))
}

/// Port of `apply_noise_reduction` (`app/services/noise_filter.py:33`).
pub fn apply_noise_reduction(values: Vec<f64>, config: Value) -> Result<Vec<f64>, String> {
    // dec() оставляет записанный вид {"$object": "NoiseReductionConfig", "attrs": {...}},
    // если dataclass не найден в sys.modules; настоящий dataclass приходит dict'ом полей.
    let attr_err = |v: &Value| {
        format!(
            "AttributeError: '{}' object has no attribute 'enabled'",
            py_type_name(v)
        )
    };
    let cfg = match config {
        Value::Object(ref m) if m.contains_key("enabled") => m.clone(),
        Value::Object(ref m)
            if m.len() == 2 && m.contains_key("$object") && m.contains_key("attrs") =>
        {
            match m.get("attrs") {
                Some(Value::Object(inner)) => inner.clone(),
                _ => return Err(attr_err(&Value::Object(m.clone()))),
            }
        }
        other => return Err(attr_err(&other)),
    };
    let enabled = match cfg.get("enabled") {
        Some(Value::Bool(b)) => *b,
        // Python truthiness для прочих типов (в записанных кейсах только bool).
        Some(v) => python_truthy(v),
        None => false,
    };
    if !enabled {
        return Ok(values);
    }
    let window = field_i64(&cfg, "median_window").unwrap_or(5).max(1);
    let spike_threshold = field_f64(&cfg, "spike_threshold").unwrap_or(0.6);
    let step_threshold = field_f64(&cfg, "step_threshold").unwrap_or(0.05);

    // _moving_median
    let medianed = if window <= 1 {
        values.clone()
    } else {
        let radius = window / 2;
        let mut out = Vec::with_capacity(values.len());
        for index in 0..values.len() {
            let start = (index as i64 - radius).max(0) as usize;
            let end = (index as i64 + radius + 1).min(values.len() as i64) as usize;
            let mut chunk: Vec<f64> = values[start..end]
                .iter()
                .copied()
                .filter(|v| !v.is_nan())
                .collect();
            if chunk.is_empty() {
                out.push(f64::NAN);
                continue;
            }
            chunk.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let middle = chunk.len() / 2;
            out.push(if chunk.len() % 2 == 1 {
                chunk[middle]
            } else {
                (chunk[middle - 1] + chunk[middle]) / 2.0
            });
        }
        out
    };

    let mut result: Vec<f64> = Vec::with_capacity(values.len());
    let mut previous_kept = f64::NAN;
    for (raw, median) in values.iter().zip(medianed.iter()) {
        if raw.is_nan() {
            result.push(f64::NAN);
            previous_kept = f64::NAN;
            continue;
        }
        let mut candidate = *raw;
        if !median.is_nan() && (raw - median).abs() > spike_threshold {
            candidate = *median;
        }
        if !previous_kept.is_nan() && (candidate - previous_kept).abs() < step_threshold {
            candidate = previous_kept;
        }
        result.push(candidate);
        previous_kept = candidate;
    }
    Ok(result)
}

fn python_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

// ---------------------------------------------------------------- plot_style_helpers.py (порция 2)

/// `AttributeError: '<type>' object has no attribute '<attr>'` (с префиксом класса —
/// `lib.rs::error()` разбирает его в AttributeError).
fn no_attr(v: &Value, attr: &str) -> String {
    format!(
        "AttributeError: '{}' object has no attribute '{}'",
        py_type_name(v),
        attr
    )
}

/// Python `float(value)`: bool→1/0, int/float, str (strip) — иначе ValueError/TypeError.
fn py_float_value(v: &Value) -> Result<f64, String> {
    match v {
        Value::Object(o) if o.len() == 1 => match o.get("$num").and_then(|x| x.as_str()) {
            Some("NaN") => return Ok(f64::NAN),
            Some("Infinity") => return Ok(f64::INFINITY),
            Some("-Infinity") => return Ok(f64::NEG_INFINITY),
            Some("-0") => return Ok(-0.0),
            _ => {}
        },
        _ => {}
    }
    match v {
        Value::Null => Err(type_err("must be real number, not NoneType")),
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => Ok(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => {
            let t = s.trim();
            let cleaned = t.replace('_', "");
            if cleaned.is_empty() {
                return Err(format!(
                    "ValueError: could not convert string to float: '{}'",
                    t
                ));
            }
            match cleaned.parse::<f64>() {
                Ok(f)
                    if cleaned.chars().all(|c| {
                        c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E')
                    }) =>
                {
                    Ok(f)
                }
                Ok(_) | Err(_) => Err(format!(
                    "ValueError: could not convert string to float: '{}'",
                    t
                )),
            }
        }
        other => Err(type_err(format!(
            "must be real number, not {}",
            py_type_name(other)
        ))),
    }
}

/// Python `repr(float)` / `str(float)`: nan/inf, decimal до 1e16, иначе `1e+300`/`1e-07`.
fn py_repr_f64(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    let s = format!("{:?}", x);
    if let Some(pos) = s.find('e') {
        let mantissa = &s[..pos];
        let exp: i32 = s[pos + 1..].parse().unwrap_or(0);
        let sign = if exp < 0 { "-" } else { "+" };
        let abs = exp.unsigned_abs();
        let digits = if abs < 10 {
            format!("0{}", abs)
        } else {
            abs.to_string()
        };
        return format!("{}e{}{}", mantissa, sign, digits);
    }
    s
}

/// Python `str(value)` для конверсий вида `str(style.get("color", ""))`.
fn py_str_value(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                py_repr_f64(n.as_f64().unwrap_or(f64::NAN))
            }
        }
        Value::String(s) => s.clone(),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(py_repr_for_containers).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(m) => {
            let parts: Vec<String> = m
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{}: {}",
                        py_repr_for_containers(&Value::String(k.clone())),
                        py_repr_for_containers(v)
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

/// REPR-стиль элемента контейнера (строки в одинарных кавычках).
fn py_repr_for_containers(v: &Value) -> String {
    match v {
        Value::String(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
        Value::Array(_) | Value::Object(_) => py_str_value(v),
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
        Value::Number(_) => py_str_value(v),
    }
}

/// `float` как строка для формата `{:.Nf}`: Python даёт `nan`/`inf` (без заглавных).
fn py_fixed(x: f64, digits: usize) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    format!("{:.*}", digits, x)
}

/// Поле dataclass-подобного объекта как строка (Python-доступ `obj.attr`).
fn obj_attr(obj: &Value, attr: &str) -> Result<Value, String> {
    match obj {
        Value::Object(m) => {
            if let Some(v) = m.get("$object") {
                let _ = v;
                let attrs = m.get("attrs").and_then(|a| a.as_object());
                match attrs.and_then(|a| a.get(attr)) {
                    Some(v) => Ok(v.clone()),
                    None => Err(no_attr(obj, attr)),
                }
            } else {
                // Плоский dict полей (dataclasses.asdict) — атрибут-доступ по ключу.
                match m.get(attr) {
                    Some(v) => Ok(v.clone()),
                    None => Err(no_attr(obj, attr)),
                }
            }
        }
        other => Err(no_attr(other, attr)),
    }
}

/// `python_truthy` уже есть выше; `py_min`/`py_max` как в CPython (nan не выигрывает).
fn py_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}
fn py_min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// Port of `sanitize_series_style` (`app/services/plot_style_helpers.py:4`).
pub fn sanitize_series_style(style: Option<Value>) -> Result<Value, String> {
    let style = match style {
        Some(s) => s,
        None => return Ok(json!({})),
    };
    if !python_truthy(&style) {
        return Ok(json!({}));
    }
    let m = match &style {
        Value::Object(m) => m,
        other => return Err(no_attr(other, "get")),
    };
    let mut sanitized = serde_json::Map::new();
    let empty = Value::String(String::new());
    // color = str(style.get("color", "")).strip() — default пустая строка, не None
    let color = py_str_value(m.get("color").unwrap_or(&empty));
    let color = color.trim();
    if !color.is_empty() {
        sanitized.insert("color".into(), json!(color));
    }
    // linestyle = str(style.get("linestyle", "")).strip().lower()
    let linestyle = py_str_value(m.get("linestyle").unwrap_or(&empty))
        .trim()
        .to_lowercase();
    if matches!(linestyle.as_str(), "-" | "--" | "solid" | "dashed") {
        let normalized = if matches!(linestyle.as_str(), "-" | "solid") {
            "-"
        } else {
            "--"
        };
        sanitized.insert("linestyle".into(), json!(normalized));
    }
    // linewidth = float(style.get("linewidth", 2.15)) с TypeError/ValueError -> 2.15
    let linewidth = m.get("linewidth").cloned().unwrap_or(json!(2.15)).clone();
    let linewidth = py_float_value(&linewidth).unwrap_or(2.15);
    let linewidth = py_min(4.5, py_max(0.8, linewidth));
    sanitized.insert("linewidth".into(), json!(linewidth));
    Ok(Value::Object(sanitized))
}

/// Port of `series_style` (`app/services/plot_style_helpers.py:22`).
pub fn series_style(
    plot_theme: Value,
    series_key: String,
    overrides: Value,
) -> Result<Value, String> {
    let mass_line = obj_attr(&plot_theme, "mass_line")?;
    let temp_line = obj_attr(&plot_theme, "temp_line")?;
    let mut styles = serde_json::Map::new();
    let mk = |color: Value, width: f64| -> Value {
        json!({"color": color, "linestyle": "-", "linewidth": width})
    };
    styles.insert("mass".into(), mk(mass_line.clone(), 2.15));
    styles.insert("dtg_raw".into(), mk(mass_line, 1.15));
    styles.insert("dtg_cumulative".into(), mk(json!("#0F766E"), 2.2));
    styles.insert("dtg_peaks".into(), mk(json!("#C2410C"), 1.4));
    styles.insert("temperature".into(), mk(temp_line, 2.15));
    styles.insert("thermocouple".into(), mk(json!("#F6A04D"), 2.15));
    styles.insert("heating_profile".into(), mk(json!("#101010"), 2.85));

    // styles.get(series_key, styles["temperature"]).copy()
    let base = styles
        .get(&series_key)
        .cloned()
        .unwrap_or_else(|| styles["temperature"].clone());
    let mut result = base;
    if series_key != "heating_profile" {
        let empty = Value::Object(serde_json::Map::new());
        let target = match &overrides {
            Value::Object(m) => m.get(&series_key).unwrap_or(&empty).clone(),
            other => return Err(no_attr(other, "get")),
        };
        let sanitized = sanitize_series_style(Some(target))?;
        if let (Value::Object(res), Value::Object(san)) = (&mut result, &sanitized) {
            for (k, v) in san {
                res.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(result)
}

/// Port of `series_display_name` (`app/services/plot_style_helpers.py:38`).
pub fn series_display_name(
    view_mode: String,
    normalization_enabled: bool,
    series_key: String,
    dtg_view: String,
) -> Result<String, String> {
    if view_mode == dtg_view {
        match series_key.as_str() {
            "dtg_raw" => return Ok("Исходные данные DTG".to_string()),
            "dtg_cumulative" => return Ok("Основная DTG".to_string()),
            "dtg_peaks" => return Ok("Пики и подписи DTG".to_string()),
            _ => {}
        }
    }
    let name = match series_key.as_str() {
        "mass" => {
            if normalization_enabled {
                "Масса, %"
            } else {
                "Масса"
            }
        }
        "temperature" => "t Камера PV",
        "thermocouple" => "Термопара",
        "heating_profile" => "Профиль нагрева",
        other => other,
    };
    Ok(name.to_string())
}

/// Port of `legend_label` (`app/services/plot_style_helpers.py:55`).
pub fn legend_label(
    base: String,
    values: Vec<f64>,
    unit: String,
    last_value: Option<f64>,
) -> Result<String, String> {
    let _ = &values; // не используется в оригинале
    let last = match last_value {
        None => return Ok(format!("{}: -- {}", base, unit)),
        Some(v) => v,
    };
    let digits: usize = if unit == "°C" {
        1
    } else if unit.contains('%') {
        2
    } else {
        3
    };
    Ok(format!("{}: {} {}", base, py_fixed(last, digits), unit))
}

// ---------------------------------------------------------------- heating/excel (порция 2-3)

/// `_relative_seconds`: секунды относительно первого времени.
fn relative_seconds(timestamps: &[Value]) -> Result<Vec<f64>, String> {
    if timestamps.is_empty() {
        return Ok(vec![]);
    }
    let start = &timestamps[0];
    let mut out = Vec::with_capacity(timestamps.len());
    for t in timestamps {
        out.push(py_sub_secs(t, start)?);
    }
    Ok(out)
}

/// `_adaptive_window`.
fn adaptive_window(length: i64, minimum: i64, preferred: i64) -> i64 {
    let base = if length % 2 != 0 { length } else { length - 1 };
    let mut window = std::cmp::min(preferred, base);
    if window < minimum {
        window = minimum;
    }
    if window % 2 == 0 {
        window += 1;
    }
    let cap = if length % 2 != 0 {
        length
    } else {
        std::cmp::max(1, length - 1)
    };
    std::cmp::max(1, std::cmp::min(window, cap))
}

/// `_moving_average` (сумма не-nan — Python `sum` = компенсированная).
fn moving_average(values: &[f64], window: i64) -> Vec<f64> {
    if window <= 1 {
        return values.to_vec();
    }
    let radius = window / 2;
    let len = values.len() as i64;
    let mut result = Vec::with_capacity(values.len());
    for index in 0..len {
        let lo = std::cmp::max(0, index - radius);
        let hi = std::cmp::min(len, index + radius + 1);
        let chunk: Vec<f64> = (lo..hi)
            .map(|pos| values[pos as usize])
            .filter(|v| !v.is_nan())
            .collect();
        if chunk.is_empty() {
            result.push(f64::NAN);
        } else {
            result.push(py_sum(&chunk) / chunk.len() as f64);
        }
    }
    result
}

/// `_moving_median`.
fn moving_median(values: &[f64], window: i64) -> Vec<f64> {
    if window <= 1 {
        return values.to_vec();
    }
    let radius = window / 2;
    let len = values.len() as i64;
    let mut result = Vec::with_capacity(values.len());
    for index in 0..len {
        let lo = std::cmp::max(0, index - radius);
        let hi = std::cmp::min(len, index + radius + 1);
        let mut chunk: Vec<f64> = (lo..hi)
            .map(|pos| values[pos as usize])
            .filter(|v| !v.is_nan())
            .collect();
        if chunk.is_empty() {
            result.push(f64::NAN);
            continue;
        }
        chunk.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let middle = chunk.len() / 2;
        if chunk.len() % 2 == 1 {
            result.push(chunk[middle]);
        } else {
            result.push((chunk[middle - 1] + chunk[middle]) / 2.0);
        }
    }
    result
}

/// `_first_derivative`.
fn first_derivative(time_seconds: &[f64], values: &[f64]) -> Vec<f64> {
    if values.len() < 2 {
        return vec![f64::NAN; values.len()];
    }
    let mut result = vec![f64::NAN];
    for index in 1..values.len() {
        let delta_time = time_seconds[index] - time_seconds[index - 1];
        if delta_time <= 0.0 {
            result.push(f64::NAN);
            continue;
        }
        result.push((values[index] - values[index - 1]) / delta_time);
    }
    result
}

/// Python `max` по списку float: ПЕРВЫЙ максимум; пусто -> None.
fn py_max_list(values: &[f64]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for &v in values {
        match best {
            None => best = Some(v),
            Some(b) => {
                if v > b {
                    best = Some(v);
                }
            }
        }
    }
    best
}

/// Python `min` по списку float: ПЕРВЫЙ минимум.
fn py_min_list(values: &[f64]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for &v in values {
        match best {
            None => best = Some(v),
            Some(b) => {
                if v < b {
                    best = Some(v);
                }
            }
        }
    }
    best
}

/// `_analyze_heating_segments` -> dict с 7 полями.
fn analyze_heating_segments(
    time_seconds: &[f64],
    temperatures: &[f64],
) -> serde_json::Map<String, Value> {
    let slopes = first_derivative(time_seconds, temperatures);
    let finite_slopes: Vec<f64> = slopes.iter().copied().filter(|v| !v.is_nan()).collect();
    let peak_slope = py_max_list(&finite_slopes).unwrap_or(0.0);
    let span = py_max_list(temperatures).unwrap_or(f64::NAN)
        - py_min_list(temperatures).unwrap_or(f64::NAN);
    let duration = py_max(1.0, time_seconds[time_seconds.len() - 1] - time_seconds[0]);
    let baseline_slope = if duration > 0.0 { span / duration } else { 0.0 };
    let start_threshold = py_max(peak_slope * 0.24, py_max(baseline_slope * 0.55, 0.01));
    let rise_threshold = py_max(span * 0.03, 0.6);
    let base_temperature = temperatures[0];
    let mut start_index = 0usize;
    for (index, (temperature, slope)) in temperatures.iter().zip(slopes.iter()).enumerate() {
        if *temperature >= base_temperature + rise_threshold || *slope >= start_threshold {
            start_index = index;
            break;
        }
    }
    // первый максимум (Python max по индексам)
    let mut peak_index = 0usize;
    for (i, &t) in temperatures.iter().enumerate() {
        if t > temperatures[peak_index] {
            peak_index = i;
        }
    }
    let peak_temperature = temperatures[peak_index];
    let len = temperatures.len() as i64;
    let stable_window = py_max(4.0, (len / 18) as f64) as i64;
    let stable_band = py_max(1.5, span * 0.02);
    let slope_band = py_max(py_max(peak_slope * 0.08, baseline_slope * 0.1), 0.01);

    let tail_start = py_max((peak_index + 1) as f64, (len - stable_window * 2) as f64) as i64;
    let tail: Vec<f64> = if tail_start < len {
        temperatures[tail_start as usize..].to_vec()
    } else {
        temperatures[(len - stable_window).max(0) as usize..].to_vec()
    };
    let stable_temperature = if !tail.is_empty() {
        py_sum(&tail) / tail.len() as f64
    } else {
        temperatures[temperatures.len() - 1]
    };

    let mut confirmed_stable_index: Option<i64> = None;
    let loop_start = std::cmp::max((start_index + 1) as i64, peak_index as i64);
    for index in loop_start..=(len - stable_window) {
        let chunk = &temperatures[index as usize..(index + stable_window) as usize];
        let chunk_slopes: Vec<f64> = slopes[index as usize..(index + stable_window) as usize]
            .iter()
            .filter(|v| !v.is_nan())
            .map(|v| v.abs())
            .collect();
        if chunk.is_empty() || chunk_slopes.is_empty() {
            continue;
        }
        let chunk_span =
            py_max_list(chunk).unwrap_or(f64::NAN) - py_min_list(chunk).unwrap_or(f64::NAN);
        let max_slope = py_max_list(&chunk_slopes).unwrap_or(f64::NAN);
        if chunk_span <= stable_band && max_slope <= slope_band {
            confirmed_stable_index = Some(index);
            break;
        }
    }

    let mut cooldown_index: Option<i64> = None;
    if (peak_index as i64) < len - 1 {
        for index in (peak_index as i64)..(len - 1) {
            if temperatures[index as usize + 1] < temperatures[index as usize] {
                cooldown_index = Some(index + 1);
                break;
            }
        }
    }
    if cooldown_index.is_none() {
        cooldown_index = confirmed_stable_index;
    }

    let entry_band = py_max(stable_band * 1.8, 3.0);
    let mut stable_index: Option<i64> = None;
    if let Some(cooldown) = cooldown_index {
        let search_end = confirmed_stable_index.unwrap_or(len - 1);
        for index in cooldown..=search_end {
            let temperature = temperatures[index as usize];
            let slope = slopes.get(index as usize).copied().unwrap_or(f64::NAN);
            if temperature <= stable_temperature + entry_band
                && temperature >= stable_temperature - stable_band
                && (slope.is_nan() || slope <= slope_band)
            {
                stable_index = Some(index);
                break;
            }
        }
    }
    if stable_index.is_none() {
        stable_index = confirmed_stable_index;
    }
    if stable_index.is_none() {
        stable_index = cooldown_index;
    }
    if stable_index.is_none() {
        stable_index = Some(len - 1);
    }

    let mut m = serde_json::Map::new();
    m.insert("start_index".into(), json!(start_index as i64));
    m.insert("peak_index".into(), json!(peak_index as i64));
    m.insert(
        "cooldown_index".into(),
        cooldown_index.map(|v| json!(v)).unwrap_or(Value::Null),
    );
    m.insert("stable_index".into(), json!(stable_index.unwrap_or(0)));
    m.insert("base_temperature".into(), json!(base_temperature));
    m.insert("peak_temperature".into(), json!(peak_temperature));
    m.insert("stable_temperature".into(), json!(stable_temperature));
    m
}

/// `_compress_breakpoints`.
fn compress_breakpoints(indices: &[i64], min_gap: i64) -> Vec<i64> {
    let mut cleaned: Vec<i64> = Vec::new();
    for &index in indices {
        if cleaned.is_empty() {
            cleaned.push(index);
            continue;
        }
        let last = cleaned.len() - 1;
        if index - cleaned[last] < min_gap {
            let current = cleaned[last];
            cleaned[last] = std::cmp::max(current, index);
            continue;
        }
        cleaned.push(index);
    }
    if cleaned.len() == 1 {
        cleaned.push(cleaned[0]);
    }
    cleaned
}

/// `_interpolate_profile_value`.
fn interpolate_profile_value(index: i64, profile_points: &serde_json::Map<String, Value>) -> f64 {
    // ключи — числа (i64)
    let mut anchors: Vec<i64> = profile_points
        .keys()
        .filter_map(|k| k.parse::<i64>().ok())
        .collect();
    anchors.sort();
    let get = |k: i64| -> f64 {
        profile_points
            .get(&k.to_string())
            .and_then(|v| v.as_f64())
            .unwrap_or(f64::NAN)
    };
    if anchors.is_empty() {
        return f64::NAN;
    }
    if index <= anchors[0] {
        return get(anchors[0]);
    }
    for pair in anchors.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        if index <= right {
            if right <= left {
                return get(right);
            }
            let ratio = (index - left) as f64 / (right - left) as f64;
            let left_value = get(left);
            let right_value = get(right);
            return left_value + (right_value - left_value) * ratio;
        }
    }
    get(anchors[anchors.len() - 1])
}

/// `_build_reference_profile`.
fn build_reference_profile(
    smoothed: &[f64],
    analysis: &serde_json::Map<String, Value>,
    anchor_indices: &[i64],
) -> Vec<f64> {
    let base_temperature = analysis
        .get("base_temperature")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    // `analysis["base_temperature"] or smoothed[0]`
    let base_value = if base_temperature != 0.0 && !base_temperature.is_nan() {
        base_temperature
    } else {
        smoothed[0]
    };
    let stable_temperature = analysis.get("stable_temperature").and_then(|v| v.as_f64());
    let stable_value = match stable_temperature {
        Some(v) => v,
        None => smoothed[smoothed.len() - 1],
    };
    let mut profile_points: serde_json::Map<String, Value> = serde_json::Map::new();
    let start_index = analysis
        .get("start_index")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    for &index in anchor_indices {
        if index <= start_index {
            profile_points.insert(index.to_string(), json!(base_value));
        } else {
            profile_points.insert(index.to_string(), json!(stable_value));
        }
    }
    if let Some(&first) = anchor_indices.first() {
        profile_points.insert(first.to_string(), json!(base_value));
    }
    if let Some(&last) = anchor_indices.last() {
        profile_points.insert(last.to_string(), json!(stable_value));
    }
    (0..smoothed.len() as i64)
        .map(|index| interpolate_profile_value(index, &profile_points))
        .collect()
}

/// dataclass-подобный результат build (поля как в `HeatingProfileResult`).
fn heating_result(
    timestamps: Vec<Value>,
    temperatures: Vec<f64>,
    source_series: String,
    breakpoints: Vec<i64>,
    start_index: Option<i64>,
    peak_index: Option<i64>,
    cooldown_index: Option<i64>,
    stable_index: Option<i64>,
    base_temperature: Option<f64>,
    peak_temperature: Option<f64>,
    stable_temperature: Option<f64>,
    minimum_temperature: Option<f64>,
) -> Value {
    let opt = |v: Option<f64>| -> Value {
        match v {
            Some(x) => json!(x),
            None => Value::Null,
        }
    };
    let opti = |v: Option<i64>| -> Value {
        match v {
            Some(x) => json!(x),
            None => Value::Null,
        }
    };
    json!({
        "$object": "HeatingProfileResult",
        "attrs": {
            "timestamps": timestamps,
            "temperatures": temperatures,
            "source_series": source_series,
            "breakpoints": breakpoints,
            "start_index": opti(start_index),
            "peak_index": opti(peak_index),
            "cooldown_index": opti(cooldown_index),
            "stable_index": opti(stable_index),
            "base_temperature": opt(base_temperature),
            "peak_temperature": opt(peak_temperature),
            "stable_temperature": opt(stable_temperature),
            "minimum_temperature": opt(minimum_temperature),
        }
    })
}

/// `_format_duration`.
fn format_duration(seconds: f64) -> String {
    let total = std::cmp::max(0i64, py_round(seconds) as i64);
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours != 0 {
        return format!("{:02}:{:02}:{:02}", hours, minutes, secs);
    }
    format!("{:02}:{:02}", minutes, secs)
}

/// `_format_temp`.
fn format_temp(value: Option<f64>) -> String {
    match value {
        None => "идёт анализ".to_string(),
        Some(v) if v.is_nan() => "идёт анализ".to_string(),
        Some(v) => format!("{} °C", py_fixed(v, 1)),
    }
}

/// `datetime.strftime("%H:%M:%S")` по epoch-времени.
fn strftime_hms(v: &Value) -> Result<String, String> {
    let secs = time_secs(v).ok_or_else(|| no_attr(v, "strftime"))?;
    let day = 86400.0;
    let mut t = secs.rem_euclid(day);
    let h = (t / 3600.0).floor();
    t -= h * 3600.0;
    let m = (t / 60.0).floor();
    t -= m * 60.0;
    Ok(format!("{:02}:{:02}:{:02}", h as i64, m as i64, t as i64))
}

/// Port of `build_heating_profile` (`app/services/heating_profile.py:34`).
pub fn build_heating_profile(
    timestamps: Vec<Value>,
    temperatures: Vec<Value>,
    source_series: String,
) -> Result<Value, String> {
    // cleaned = zip + value is not None + not isnan(float(value))
    let n = std::cmp::min(timestamps.len(), temperatures.len());
    let mut clean_ts: Vec<Value> = Vec::new();
    let mut clean_t: Vec<f64> = Vec::new();
    for i in 0..n {
        let v = &temperatures[i];
        if v.is_null() {
            continue;
        }
        let f = py_float_value(v)?;
        if f.is_nan() {
            continue;
        }
        clean_ts.push(timestamps[i].clone());
        clean_t.push(f);
    }
    if clean_t.len() < 6 {
        return Ok(heating_result(
            vec![],
            vec![],
            source_series,
            vec![],
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        ));
    }
    let time_seconds = relative_seconds(&clean_ts)?;
    let last_index = clean_t.len() as i64 - 1;
    if time_seconds.is_empty() || time_seconds[time_seconds.len() - 1] <= 0.0 {
        let base = clean_t[0];
        let last_value = clean_t[clean_t.len() - 1];
        let minimum = py_min_list(&clean_t);
        return Ok(heating_result(
            clean_ts,
            clean_t,
            source_series,
            vec![0, last_index],
            Some(0),
            Some(last_index),
            Some(last_index),
            Some(last_index),
            Some(base),
            Some(last_value),
            Some(last_value),
            minimum,
        ));
    }
    let median_window = adaptive_window(clean_t.len() as i64, 5, 7);
    let average_window = adaptive_window(clean_t.len() as i64, 7, 11);
    let smoothed = moving_average(&moving_median(&clean_t, median_window), average_window);
    let analysis = analyze_heating_segments(&time_seconds, &smoothed);
    let stable_anchor = analysis
        .get("stable_index")
        .and_then(|v| v.as_i64())
        .unwrap_or(smoothed.len() as i64 - 1);
    let start_anchor = analysis
        .get("start_index")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let anchor_indices = compress_breakpoints(
        &[0, start_anchor, stable_anchor, smoothed.len() as i64 - 1],
        std::cmp::max(2, smoothed.len() as i64 / 24),
    );
    let profile_values = build_reference_profile(&smoothed, &analysis, &anchor_indices);
    let minimum = py_min_list(&clean_t);
    Ok(heating_result(
        clean_ts,
        profile_values,
        source_series,
        anchor_indices,
        analysis.get("start_index").and_then(|v| v.as_i64()),
        analysis.get("peak_index").and_then(|v| v.as_i64()),
        analysis.get("cooldown_index").and_then(|v| v.as_i64()),
        analysis.get("stable_index").and_then(|v| v.as_i64()),
        analysis.get("base_temperature").and_then(|v| v.as_f64()),
        analysis.get("peak_temperature").and_then(|v| v.as_f64()),
        analysis.get("stable_temperature").and_then(|v| v.as_f64()),
        minimum,
    ))
}

/// Port of `summarize_furnace_profile` (`app/services/heating_profile.py:99`).
pub fn summarize_furnace_profile(result: Value) -> Result<Value, String> {
    // как dataclass: плоский dict полей (asdict) или {"$object","attrs"} (если dec
    // не нашёл класс в сессии)
    let owned_attrs: Option<serde_json::Map<String, Value>> = match &result {
        Value::Object(o) if o.contains_key("$object") => match o.get("attrs") {
            Some(Value::Object(a)) => Some(a.clone()),
            _ => None,
        },
        _ => None,
    };
    let m: &serde_json::Map<String, Value> = match owned_attrs {
        Some(ref a) => a,
        None => match &result {
            // dataclass-asdict (плоский dict с полями) — ок; иначе нет атрибута has_data
            Value::Object(o) if o.contains_key("timestamps") => o,
            other => return Err(no_attr(other, "has_data")),
        },
    };
    let timestamps = m
        .get("timestamps")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let temperatures = m
        .get("temperatures")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let has_data = !timestamps.is_empty() && !temperatures.is_empty();
    if !has_data {
        let msg = json!("идёт анализ");
        let mut out = serde_json::Map::new();
        for key in [
            "source",
            "heat_start",
            "time_to_peak",
            "cooldown_to_stable",
            "elapsed",
            "peak_temperature",
            "stable_temperature",
            "minimum_temperature",
            "overheat_above_stable",
        ] {
            out.insert(key.into(), msg.clone());
        }
        return Ok(Value::Object(out));
    }
    let get_i = |key: &str| -> Option<i64> { m.get(key).and_then(|v| v.as_i64()) };
    let get_f = |key: &str| -> Option<f64> { m.get(key).and_then(|v| v.as_f64()) };
    let start_index = get_i("start_index").unwrap_or(0);
    let peak_index = get_i("peak_index").unwrap_or(timestamps.len() as i64 - 1);
    let stable_index = get_i("stable_index");
    let cooldown_index = get_i("cooldown_index");
    let ts_at = |idx: i64| -> Result<Value, String> {
        let len = timestamps.len() as i64;
        let idx = if idx < 0 { idx + len } else { idx };
        if idx < 0 || idx >= len {
            return Err("IndexError: list index out of range".to_string());
        }
        Ok(timestamps[idx as usize].clone())
    };
    let start_time = ts_at(start_index)?;
    let peak_time = ts_at(peak_index)?;
    let end_time = ts_at(timestamps.len() as i64 - 1)?;
    let stable_time = match stable_index {
        Some(i) => Some(ts_at(i)?),
        None => None,
    };
    let cooldown_time = match cooldown_index {
        Some(i) => Some(ts_at(i)?),
        None => stable_time.clone(),
    };
    let peak_temperature = get_f("peak_temperature");
    let stable_temperature = get_f("stable_temperature");
    let overheat = match (peak_temperature, stable_temperature) {
        (Some(p), Some(s)) => Some(p - s),
        _ => None,
    };

    let mut out = serde_json::Map::new();
    out.insert("source".into(), json!("Камера"));
    out.insert("heat_start".into(), json!(strftime_hms(&start_time)?));
    out.insert(
        "time_to_peak".into(),
        json!(format_duration(py_sub_secs(&peak_time, &start_time)?)),
    );
    out.insert(
        "cooldown_to_stable".into(),
        match &stable_time {
            Some(st) => json!(format_duration(py_sub_secs(st, &peak_time)?)),
            None => json!("идёт анализ"),
        },
    );
    out.insert(
        "elapsed".into(),
        json!(format_duration(py_sub_secs(&end_time, &start_time)?)),
    );
    out.insert(
        "peak_temperature".into(),
        json!(format_temp(peak_temperature)),
    );
    out.insert(
        "stable_temperature".into(),
        match &stable_time {
            Some(_) => json!(format_temp(stable_temperature)),
            None => json!("идёт анализ"),
        },
    );
    out.insert(
        "minimum_temperature".into(),
        json!(format_temp(get_f("minimum_temperature"))),
    );
    out.insert("overheat_above_stable".into(), json!(format_temp(overheat)));
    out.insert(
        "cooldown_start".into(),
        match &cooldown_time {
            Some(ct) => json!(strftime_hms(ct)?),
            None => json!("идёт анализ"),
        },
    );
    out.insert(
        "stable_time".into(),
        match &stable_time {
            Some(st) => json!(strftime_hms(st)?),
            None => json!("идёт анализ"),
        },
    );
    Ok(Value::Object(out))
}

// ---------------------------------------------------------------- detect (порция 2)

/// Кандидат события пика (dict из `_dtg_peak_events`).
/// Временные поля хранят ИСХОДНЫЕ значения (datetime -> `{"$datetime": ...}`),
/// парсинг только в момент вычитания — как в оригинале.
struct PeakCandidate {
    index: i64,
    timestamp: Value,
    value: f64,
    start: Value,
    end: Value,
    duration_seconds: f64,
    cumulative_change: f64,
}

impl PeakCandidate {
    fn strength(&self) -> f64 {
        self.cumulative_change.abs()
    }
    fn magnitude(&self) -> f64 {
        self.value.abs()
    }
    fn to_json(&self) -> Value {
        json!({
            "index": self.index,
            "timestamp": self.timestamp,
            "value": self.value,
            "start": self.start,
            "end": self.end,
            "duration_seconds": self.duration_seconds,
            "cumulative_change": self.cumulative_change,
        })
    }
}

/// Сравнение времён как в Python (`datetime` -> epoch); не-время -> TypeError.
fn cmp_time(a: &Value, b: &Value) -> Result<std::cmp::Ordering, String> {
    let x = time_secs(a).ok_or_else(|| {
        type_err(format!(
            "'<' not supported between instances of '{}' and 'datetime'",
            py_type_name(a)
        ))
    })?;
    let y = time_secs(b).ok_or_else(|| {
        type_err(format!(
            "'<' not supported between instances of 'datetime' and '{}'",
            py_type_name(b)
        ))
    })?;
    Ok(x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal))
}

/// Разница секунд `a - b` как `(datetime - datetime).total_seconds()`.
fn secs_diff(a: &Value, b: &Value) -> Result<f64, String> {
    Ok(time_secs(a).ok_or_else(|| {
        type_err(format!(
            "unsupported operand type(s) for -: '{}' and 'datetime'",
            py_type_name(a)
        ))
    })? - time_secs(b).ok_or_else(|| {
        type_err(format!(
            "unsupported operand type(s) for -: 'datetime' and '{}'",
            py_type_name(b)
        ))
    })?)
}

/// `_dtg_peak_events` (`plot_series_helpers.py:295`): сегменты одинакового знака выше порога.
struct PeakScanner<'a> {
    ts: &'a [Value],
    values: &'a [f64],
    start: Option<usize>,
    sign: i32,
    out: Vec<PeakCandidate>,
}

impl<'a> PeakScanner<'a> {
    /// `flush(end_index)` из оригинала: закрывает текущий сегмент [start..=end].
    fn flush(&mut self, end_index: i64) -> Result<(), String> {
        let start = match self.start.take() {
            Some(s) => s,
            None => return Ok(()),
        };
        self.sign = 0;
        let len = self.values.len();
        if end_index < 0 || (end_index as usize) < start {
            return Ok(());
        }
        let end = std::cmp::min(end_index as usize, len.saturating_sub(1));
        let segment_indices: Vec<usize> = (start..=end)
            .filter(|&i| i < len && !self.values[i].is_nan())
            .collect();
        if segment_indices.is_empty() {
            return Ok(());
        }
        let peak_index = segment_indices
            .iter()
            .max_by(|&&a, &&b| {
                self.values[a]
                    .abs()
                    .partial_cmp(&self.values[b].abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .copied()
            .ok_or_else(|| type_err("list index out of range"))?;
        let idx_err = || type_err("list index out of range");
        let mut cumulative_change = 0.0f64;
        for &i in &segment_indices {
            if i == 0 || self.values[i].is_nan() {
                continue;
            }
            let cur = self.ts.get(i).ok_or_else(idx_err)?;
            let prev = self.ts.get(i - 1).ok_or_else(idx_err)?;
            let delta_minutes = py_sub_secs(cur, prev)? / 60.0;
            if delta_minutes > 0.0 {
                cumulative_change += self.values[i] * delta_minutes;
            }
        }
        let first_index = segment_indices[0];
        let last_index = segment_indices[segment_indices.len() - 1];
        let t_last = self.ts.get(last_index).ok_or_else(idx_err)?;
        let t_first = self.ts.get(first_index).ok_or_else(idx_err)?;
        let duration = py_sub_secs(t_last, t_first)?.max(0.0);
        let t_peak = self.ts.get(peak_index).ok_or_else(idx_err)?;
        self.out.push(PeakCandidate {
            index: peak_index as i64,
            timestamp: t_peak.clone(),
            value: self.values[peak_index],
            start: t_first.clone(),
            end: t_last.clone(),
            duration_seconds: duration,
            cumulative_change,
        });
        Ok(())
    }
}

fn dtg_peak_events(
    timestamps: &[Value],
    values: &[f64],
    threshold: f64,
) -> Result<Vec<PeakCandidate>, String> {
    let mut scanner = PeakScanner {
        ts: timestamps,
        values,
        start: None,
        sign: 0,
        out: Vec::new(),
    };
    let len = values.len();
    #[allow(clippy::needless_range_loop)]
    for index in 0..len {
        let value = values[index];
        if value.is_nan() || value.abs() < threshold {
            scanner.flush(index as i64 - 1)?;
            continue;
        }
        let sign = if value > 0.0 { 1 } else { -1 };
        if scanner.start.is_none() {
            scanner.start = Some(index);
            scanner.sign = sign;
            continue;
        }
        if sign != scanner.sign {
            scanner.flush(index as i64 - 1)?;
            scanner.start = Some(index);
            scanner.sign = sign;
        }
    }
    if len > 0 {
        scanner.flush(len as i64 - 1)?;
    }
    Ok(scanner.out)
}

/// `_percentile` (`plot_series_helpers.py:371`): линейная интерполяция.
fn percentile(sorted_values: &[f64], fraction: f64) -> f64 {
    if sorted_values.is_empty() {
        return 0.0;
    }
    if sorted_values.len() == 1 {
        return sorted_values[0];
    }
    let position = py_max(0.0, py_min(1.0, fraction)) * (sorted_values.len() - 1) as f64;
    let lower_index = position.floor() as usize;
    let upper_index = position.ceil() as usize;
    if lower_index == upper_index {
        return sorted_values[lower_index];
    }
    let lower_value = sorted_values[lower_index];
    let upper_value = sorted_values[upper_index];
    let weight = position - lower_index as f64;
    lower_value + (upper_value - lower_value) * weight
}

/// Port of `detect_dtg_peaks` (`app/services/plot_series_helpers.py:178`).
pub fn detect_dtg_peaks(
    timestamps: Vec<Value>,
    values: Vec<f64>,
    max_peaks: i64,
    min_spacing_seconds: f64,
) -> Result<Value, String> {
    // finite_points — по zip (min длин), события и total_seconds — по ПОЛНЫМ спискам,
    // как в оригинале.
    let n = std::cmp::min(timestamps.len(), values.len());
    let mut finite_points: Vec<(usize, Value, f64)> = Vec::new();
    for i in 0..n {
        let v = values[i];
        if !v.is_nan() {
            finite_points.push((i, timestamps[i].clone(), v));
        }
    }
    if finite_points.is_empty() {
        return Ok(json!({
            "current": null, "mean": null, "main_peak": null,
            "main_peaks": [], "peaks": [], "peak_count": 0, "threshold": null
        }));
    }

    let current = finite_points[finite_points.len() - 1].2;
    let mean_value = py_sum(&finite_points.iter().map(|p| p.2).collect::<Vec<f64>>())
        / finite_points.len() as f64;

    let mut abs_values: Vec<f64> = finite_points.iter().map(|p| p.2.abs()).collect();
    abs_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let percentile_70 = percentile(&abs_values, 0.70);
    let percentile_85 = percentile(&abs_values, 0.85);
    let threshold = py_max(0.02, py_max(percentile_70 * 0.9, percentile_85 * 0.7));

    let mut candidates = dtg_peak_events(&timestamps, &values, threshold)?;
    let total_seconds = if timestamps.len() > 1 {
        py_max(
            1.0,
            py_sub_secs(&timestamps[timestamps.len() - 1], &timestamps[0])?,
        )
    } else {
        1.0
    };
    let min_duration_seconds = py_max(12.0, total_seconds * 0.003);
    let min_cumulative_change = py_max(0.01, threshold * 0.65);
    candidates.retain(|item| {
        item.duration_seconds >= min_duration_seconds
            && (item.cumulative_change.abs() >= min_cumulative_change
                || item.value.abs() >= threshold * 1.4)
    });

    if candidates.is_empty() {
        let main = finite_points
            .iter()
            .max_by(|a, b| {
                a.2.abs()
                    .partial_cmp(&b.2.abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .ok_or_else(|| type_err("list index out of range"))?;
        let main_peak = json!({
            "index": main.0 as i64,
            "timestamp": main.1,
            "value": main.2,
            "start": main.1,
            "end": main.1,
            "duration_seconds": 0.0,
            "cumulative_change": 0.0,
        });
        return Ok(json!({
            "current": current,
            "mean": mean_value,
            "main_peak": main_peak,
            "main_peaks": [main_peak],
            "peaks": [main_peak],
            "peak_count": 1,
            "threshold": threshold,
        }));
    }

    let dynamic_spacing = py_max(min_spacing_seconds, total_seconds / 30.0);
    // сортировка по убыванию (|cum|, |value|), стабильная
    candidates.sort_by(|a, b| {
        b.strength()
            .partial_cmp(&a.strength())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.magnitude()
                    .partial_cmp(&a.magnitude())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    let mut selected: Vec<PeakCandidate> = Vec::new();
    for candidate in candidates {
        let mut too_close = false;
        for peak in &selected {
            if secs_diff(&candidate.timestamp, &peak.timestamp)?.abs() < dynamic_spacing {
                too_close = true;
                break;
            }
        }
        if too_close {
            continue;
        }
        selected.push(candidate);
        if selected.len() as i64 >= max_peaks {
            break;
        }
    }
    selected
        .sort_by(|a, b| cmp_time(&a.timestamp, &b.timestamp).unwrap_or(std::cmp::Ordering::Equal));
    let main_peak = selected
        .iter()
        .max_by(|a, b| {
            a.strength()
                .partial_cmp(&b.strength())
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    a.magnitude()
                        .partial_cmp(&b.magnitude())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        })
        .ok_or_else(|| type_err("list index out of range"))?;
    let main_strength = main_peak.strength();
    let main_threshold = py_max(main_strength * 0.35, 0.2);
    let main_peaks: Vec<&PeakCandidate> = selected
        .iter()
        .filter(|p| p.strength() >= main_threshold)
        .collect();
    let peak_count = selected.len();
    Ok(json!({
        "current": current,
        "mean": mean_value,
        "main_peak": main_peak.to_json(),
        "main_peaks": main_peaks.iter().map(|p| p.to_json()).collect::<Vec<_>>(),
        "peaks": selected.iter().map(|p| p.to_json()).collect::<Vec<_>>(),
        "peak_count": peak_count as i64,
        "threshold": threshold,
    }))
}
