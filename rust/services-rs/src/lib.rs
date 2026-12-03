//! Python bindings for `app/services/`: generated from the signatures in `port.rs` by rust-anything.
//! Regenerate with `rust-anything refresh` after changing them.

#![allow(clippy::too_many_arguments)]

use pyo3::prelude::*;

pub mod js;
pub mod port;
pub mod pyconv;
pub mod pynum;

#[allow(unused_imports)]
use pynum::Num;

fn error(message: String) -> PyErr {
    use pyo3::exceptions as e;
    /// `Err("Kind: text")` for a `Kind` the match below does not know: a built-in exception's name or
    /// `package.module.Class`, called with the text. None when it names no `Exception` subclass or the
    /// class cannot be made from the text alone (its constructor takes more arguments).
    fn named_error(kind: &str, text: &str) -> Option<PyErr> {
        Python::attach(|py| {
            // Each dotted part must be a Python identifier, by Python's own rules (`str.isidentifier`).
            let identifier = |part: &str| {
                pyo3::types::PyString::new(py, part)
                    .call_method0("isidentifier")
                    .and_then(|ok| ok.extract::<bool>())
                    .unwrap_or(false)
            };
            if !kind.split('.').all(identifier) {
                return None;
            }
            let (module, name) = kind.rsplit_once('.').unwrap_or(("builtins", kind));
            let class = py.import(module).ok()?.getattr(name).ok()?;
            let class = class.cast_into::<pyo3::types::PyType>().ok()?;
            if !class
                .is_subclass_of::<pyo3::exceptions::PyException>()
                .ok()?
            {
                return None;
            }
            let value = class.call1((text,)).ok()?;
            if !value.is_instance(&class).ok()? {
                return None;
            }
            Some(PyErr::from_value(value))
        })
    }
    let (kind, text) = message.split_once(": ").unwrap_or(("", message.as_str()));
    let text = text.to_string();
    match kind {
        "TypeError" => e::PyTypeError::new_err(text),
        "KeyError" => e::PyKeyError::new_err(text),
        "IndexError" => e::PyIndexError::new_err(text),
        "OverflowError" => e::PyOverflowError::new_err(text),
        "ZeroDivisionError" => e::PyZeroDivisionError::new_err(text),
        "AttributeError" => e::PyAttributeError::new_err(text),
        "RuntimeError" => e::PyRuntimeError::new_err(text),
        "NotImplementedError" => e::PyNotImplementedError::new_err(text),
        "LookupError" => e::PyLookupError::new_err(text),
        "ArithmeticError" => e::PyArithmeticError::new_err(text),
        "UnicodeError" => e::PyUnicodeError::new_err(text),
        "ValueError" => e::PyValueError::new_err(text),
        _ => named_error(kind, &text).unwrap_or_else(|| e::PyValueError::new_err(message)),
    }
}

// Excel: обёртка над pandas/openpyxl (оригинальные библиотеки, код не портируем).
fn read_excel_frame_inner(py: Python<'_>, path: Bound<'_, PyAny>) -> Result<Py<PyAny>, String> {
    py.import("openpyxl").map_err(|_| {
        "ImportError: Не найден модуль openpyxl. Установите зависимость для импорта Excel."
            .to_string()
    })?;
    let pandas = py.import("pandas").map_err(|e| e.to_string())?;
    let kwargs = pyo3::types::PyDict::new(py);
    kwargs
        .set_item("engine", "openpyxl")
        .map_err(|e| e.to_string())?;
    pandas
        .getattr("read_excel")
        .map_err(|e| e.to_string())?
        .call((path,), Some(&kwargs))
        .map_err(|e| e.to_string())
        .map(|b| b.unbind())
}

/// `read_excel_frame`.
#[pyfunction]
#[pyo3(name = "read_excel_frame", signature = (path))]
fn read_excel_frame(py: Python<'_>, path: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    read_excel_frame_inner(py, path).map_err(error)
}

fn write_excel_frame_inner(
    py: Python<'_>,
    frame: Bound<'_, PyAny>,
    destination: Bound<'_, PyAny>,
) -> Result<(), String> {
    py.import("openpyxl").map_err(|_| {
        "ImportError: Не найден модуль openpyxl. Установите зависимость для экспорта Excel."
            .to_string()
    })?;
    let kwargs = pyo3::types::PyDict::new(py);
    kwargs.set_item("index", false).map_err(|e| e.to_string())?;
    kwargs
        .set_item("engine", "openpyxl")
        .map_err(|e| e.to_string())?;
    frame
        .call_method("to_excel", (destination,), Some(&kwargs))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// `write_excel_frame`.
#[pyfunction]
#[pyo3(name = "write_excel_frame", signature = (frame, destination))]
fn write_excel_frame(
    py: Python<'_>,
    frame: Bound<'_, PyAny>,
    destination: Bound<'_, PyAny>,
) -> PyResult<()> {
    write_excel_frame_inner(py, frame, destination).map_err(error)
}

fn build_heating_profile_inner(
    timestamps: Bound<'_, PyAny>,
    temperatures: Bound<'_, PyAny>,
    source_series: String,
) -> Result<serde_json::Value, String> {
    let timestamps: Vec<serde_json::Value> = crate::pyconv::FromPy::from_py(&timestamps)?;
    let temperatures: Vec<serde_json::Value> = crate::pyconv::FromPy::from_py(&temperatures)?;
    let out = port::build_heating_profile(timestamps, temperatures, source_series)?;
    Ok(out)
}

/// `build_heating_profile`.
#[pyfunction]
#[pyo3(name = "build_heating_profile", signature = (timestamps, temperatures, *, source_series))]
fn build_heating_profile(
    py: Python<'_>,
    timestamps: Bound<'_, PyAny>,
    temperatures: Bound<'_, PyAny>,
    source_series: String,
) -> PyResult<Py<PyAny>> {
    build_heating_profile_inner(timestamps, temperatures, source_series)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn summarize_furnace_profile_inner(result: Bound<'_, PyAny>) -> Result<serde_json::Value, String> {
    let result: serde_json::Value = crate::pyconv::FromPy::from_py(&result)?;
    let out = port::summarize_furnace_profile(result)?;
    Ok(out)
}

/// `summarize_furnace_profile`.
#[pyfunction]
#[pyo3(name = "summarize_furnace_profile", signature = (result))]
fn summarize_furnace_profile(py: Python<'_>, result: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    summarize_furnace_profile_inner(result)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn auto_noise_reduction_inner(values: Vec<f64>) -> Result<serde_json::Value, String> {
    let out = port::auto_noise_reduction(values)?;
    Ok(out)
}

/// `auto_noise_reduction`.
#[pyfunction]
#[pyo3(name = "auto_noise_reduction", signature = (values))]
fn auto_noise_reduction(py: Python<'_>, values: Vec<f64>) -> PyResult<Py<PyAny>> {
    auto_noise_reduction_inner(values)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn apply_noise_reduction_inner(
    values: Vec<f64>,
    config: Bound<'_, PyAny>,
) -> Result<Vec<f64>, String> {
    let config: serde_json::Value = crate::pyconv::FromPy::from_py(&config)?;
    let out = port::apply_noise_reduction(values, config)?;
    Ok(out)
}

/// `apply_noise_reduction`.
#[pyfunction]
#[pyo3(name = "apply_noise_reduction", signature = (values, config))]
fn apply_noise_reduction(values: Vec<f64>, config: Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
    apply_noise_reduction_inner(values, config).map_err(error)
}

fn coerce_timestamp_inner(
    raw_timestamp: Bound<'_, PyAny>,
) -> Result<Option<serde_json::Value>, String> {
    let raw_timestamp: serde_json::Value = crate::pyconv::FromPy::from_py(&raw_timestamp)?;
    let out = port::coerce_timestamp(raw_timestamp)?;
    Ok(out)
}

/// `coerce_timestamp`.
#[pyfunction]
#[pyo3(name = "coerce_timestamp", signature = (raw_timestamp))]
fn coerce_timestamp(py: Python<'_>, raw_timestamp: Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    coerce_timestamp_inner(raw_timestamp)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn format_timestamp_inner(
    timestamp: Bound<'_, PyAny>,
    start_time: Bound<'_, PyAny>,
    time_format: String,
) -> Result<String, String> {
    let timestamp: serde_json::Value = crate::pyconv::FromPy::from_py(&timestamp)?;
    let start_time: serde_json::Value = crate::pyconv::FromPy::from_py(&start_time)?;
    let out = port::format_timestamp(timestamp, start_time, time_format)?;
    Ok(out)
}

/// `format_timestamp`.
#[pyfunction]
#[pyo3(name = "format_timestamp", signature = (timestamp, start_time, time_format=String::from("absolute")))]
fn format_timestamp(
    timestamp: Bound<'_, PyAny>,
    start_time: Bound<'_, PyAny>,
    time_format: String,
) -> PyResult<String> {
    format_timestamp_inner(timestamp, start_time, time_format).map_err(error)
}

fn smooth_values_inner(values: Vec<f64>, window: i64) -> Result<Vec<f64>, String> {
    let out = port::smooth_values(values, window)?;
    Ok(out)
}

/// `smooth_values`.
#[pyfunction]
#[pyo3(name = "smooth_values", signature = (values, window=5))]
fn smooth_values(values: Vec<f64>, window: i64) -> PyResult<Vec<f64>> {
    smooth_values_inner(values, window).map_err(error)
}

fn first_finite_inner(values: Vec<f64>) -> Result<Option<f64>, String> {
    let out = port::first_finite(values)?;
    Ok(out)
}

/// `first_finite`.
#[pyfunction]
#[pyo3(name = "first_finite", signature = (values))]
fn first_finite(values: Vec<f64>) -> PyResult<Option<f64>> {
    first_finite_inner(values).map_err(error)
}

fn last_finite_inner(values: Vec<f64>) -> Result<Option<f64>, String> {
    let out = port::last_finite(values)?;
    Ok(out)
}

/// `last_finite`.
#[pyfunction]
#[pyo3(name = "last_finite", signature = (values))]
fn last_finite(values: Vec<f64>) -> PyResult<Option<f64>> {
    last_finite_inner(values).map_err(error)
}

fn first_finite_index_inner(values: Vec<f64>) -> Result<Option<i64>, String> {
    let out = port::first_finite_index(values)?;
    Ok(out)
}

/// `first_finite_index`.
#[pyfunction]
#[pyo3(name = "first_finite_index", signature = (values))]
fn first_finite_index(values: Vec<f64>) -> PyResult<Option<i64>> {
    first_finite_index_inner(values).map_err(error)
}

fn last_finite_index_inner(values: Vec<f64>) -> Result<Option<i64>, String> {
    let out = port::last_finite_index(values)?;
    Ok(out)
}

/// `last_finite_index`.
#[pyfunction]
#[pyo3(name = "last_finite_index", signature = (values))]
fn last_finite_index(values: Vec<f64>) -> PyResult<Option<i64>> {
    last_finite_index_inner(values).map_err(error)
}

fn normalize_mass_values_inner(values: Vec<f64>) -> Result<Vec<f64>, String> {
    let out = port::normalize_mass_values(values)?;
    Ok(out)
}

/// `normalize_mass_values`.
#[pyfunction]
#[pyo3(name = "normalize_mass_values", signature = (values))]
fn normalize_mass_values(values: Vec<f64>) -> PyResult<Vec<f64>> {
    normalize_mass_values_inner(values).map_err(error)
}

fn series_values_inner(values: Vec<f64>, smooth: bool) -> Result<Vec<f64>, String> {
    let out = port::series_values(values, smooth)?;
    Ok(out)
}

/// `series_values`.
#[pyfunction]
#[pyo3(name = "series_values", signature = (values, *, smooth))]
fn series_values(values: Vec<f64>, smooth: bool) -> PyResult<Vec<f64>> {
    series_values_inner(values, smooth).map_err(error)
}

fn mass_series_values_inner(
    values: Vec<f64>,
    normalized: bool,
    smooth: bool,
) -> Result<Vec<f64>, String> {
    let out = port::mass_series_values(values, normalized, smooth)?;
    Ok(out)
}

/// `mass_series_values`.
#[pyfunction]
#[pyo3(name = "mass_series_values", signature = (values, *, normalized, smooth))]
fn mass_series_values(values: Vec<f64>, normalized: bool, smooth: bool) -> PyResult<Vec<f64>> {
    mass_series_values_inner(values, normalized, smooth).map_err(error)
}

fn delta_values_inner(values: Vec<f64>, smooth: bool) -> Result<Vec<f64>, String> {
    let out = port::delta_values(values, smooth)?;
    Ok(out)
}

/// `delta_values`.
#[pyfunction]
#[pyo3(name = "delta_values", signature = (values, *, smooth))]
fn delta_values(values: Vec<f64>, smooth: bool) -> PyResult<Vec<f64>> {
    delta_values_inner(values, smooth).map_err(error)
}

fn dtg_values_inner(
    timestamps: Bound<'_, PyAny>,
    values: Vec<f64>,
    smooth: bool,
) -> Result<Vec<f64>, String> {
    let timestamps: Vec<serde_json::Value> = crate::pyconv::FromPy::from_py(&timestamps)?;
    let out = port::dtg_values(timestamps, values, smooth)?;
    Ok(out)
}

/// `dtg_values`.
#[pyfunction]
#[pyo3(name = "dtg_values", signature = (timestamps, values, *, smooth))]
fn dtg_values(timestamps: Bound<'_, PyAny>, values: Vec<f64>, smooth: bool) -> PyResult<Vec<f64>> {
    dtg_values_inner(timestamps, values, smooth).map_err(error)
}

fn cumulative_dtg_values_inner(
    timestamps: Bound<'_, PyAny>,
    values: Vec<f64>,
    window_seconds: f64,
    smooth: bool,
) -> Result<Vec<f64>, String> {
    let timestamps: Vec<serde_json::Value> = crate::pyconv::FromPy::from_py(&timestamps)?;
    let out = port::cumulative_dtg_values(timestamps, values, window_seconds, smooth)?;
    Ok(out)
}

/// `cumulative_dtg_values`.
#[pyfunction]
#[pyo3(name = "cumulative_dtg_values", signature = (timestamps, values, *, window_seconds=60.0, smooth=false))]
fn cumulative_dtg_values(
    timestamps: Bound<'_, PyAny>,
    values: Vec<f64>,
    window_seconds: f64,
    smooth: bool,
) -> PyResult<Vec<f64>> {
    cumulative_dtg_values_inner(timestamps, values, window_seconds, smooth).map_err(error)
}

fn dtg_trend_values_inner(values: Vec<f64>, window: i64) -> Result<Vec<f64>, String> {
    let out = port::dtg_trend_values(values, window)?;
    Ok(out)
}

/// `dtg_trend_values`.
#[pyfunction]
#[pyo3(name = "dtg_trend_values", signature = (values, *, window=9))]
fn dtg_trend_values(values: Vec<f64>, window: i64) -> PyResult<Vec<f64>> {
    dtg_trend_values_inner(values, window).map_err(error)
}

fn detect_dtg_peaks_inner(
    timestamps: Bound<'_, PyAny>,
    values: Vec<f64>,
    max_peaks: i64,
    min_spacing_seconds: f64,
) -> Result<serde_json::Value, String> {
    let timestamps: Vec<serde_json::Value> = crate::pyconv::FromPy::from_py(&timestamps)?;
    let out = port::detect_dtg_peaks(timestamps, values, max_peaks, min_spacing_seconds)?;
    Ok(out)
}

/// `detect_dtg_peaks`.
#[pyfunction]
#[pyo3(name = "detect_dtg_peaks", signature = (timestamps, values, *, max_peaks=6, min_spacing_seconds=75.0))]
fn detect_dtg_peaks(
    py: Python<'_>,
    timestamps: Bound<'_, PyAny>,
    values: Vec<f64>,
    max_peaks: i64,
    min_spacing_seconds: f64,
) -> PyResult<Py<PyAny>> {
    detect_dtg_peaks_inner(timestamps, values, max_peaks, min_spacing_seconds)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn append_series_sample_inner(
    py: Python<'_>,
    target_timestamps: Bound<'_, PyAny>,
    target_values: Bound<'_, PyAny>,
    raw_timestamp: Option<String>,
    raw_value: Option<f64>,
) -> Result<(), String> {
    // Как в источнике: timestamp = coerce_timestamp(raw); if timestamp is None: return.
    let ts_value = match raw_timestamp {
        Some(raw) => port::coerce_timestamp(serde_json::Value::String(raw))?,
        None => None,
    };
    let ts_py = match ts_value {
        Some(v) => crate::pyconv::to_py(py, &v).map_err(|e| e.to_string())?,
        None => return Ok(()),
    };
    // if target_timestamps and target_timestamps[-1] == timestamp: return
    let builtins = py.import("builtins").map_err(|e| e.to_string())?;
    let truthy = builtins
        .getattr("bool")
        .map_err(|e| e.to_string())?
        .call1((&target_timestamps,))
        .map_err(|e| e.to_string())?
        .extract::<bool>()
        .map_err(|e| e.to_string())?;
    if truthy {
        let last = target_timestamps.get_item(-1).map_err(|e| e.to_string())?;
        let equal = last
            .call_method1("__eq__", (&ts_py,))
            .map_err(|e| e.to_string())?
            .extract::<bool>()
            .map_err(|e| e.to_string())?;
        if equal {
            return Ok(());
        }
    }
    // target_timestamps.append(timestamp)
    target_timestamps
        .call_method1("append", (&ts_py,))
        .map_err(|e| e.to_string())?;
    // target_values.append(raw_value if raw_value is not None else nan)
    let value_py = pyo3::types::PyFloat::new(py, raw_value.unwrap_or(f64::NAN))
        .into_any()
        .unbind();
    target_values
        .call_method1("append", (value_py,))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// `append_series_sample`.
#[pyfunction]
#[pyo3(name = "append_series_sample", signature = (target_timestamps, target_values, raw_timestamp, raw_value))]
fn append_series_sample(
    py: Python<'_>,
    target_timestamps: Bound<'_, PyAny>,
    target_values: Bound<'_, PyAny>,
    raw_timestamp: Option<String>,
    raw_value: Option<f64>,
) -> PyResult<()> {
    append_series_sample_inner(
        py,
        target_timestamps,
        target_values,
        raw_timestamp,
        raw_value,
    )
    .map_err(error)
}

fn sanitize_series_style_inner(
    style: Option<Bound<'_, PyAny>>,
) -> Result<serde_json::Value, String> {
    let style: Option<serde_json::Value> = match &style {
        None => None,
        Some(v) => Some(crate::pyconv::FromPy::from_py(v)?),
    };
    let out = port::sanitize_series_style(style)?;
    Ok(out)
}

/// `sanitize_series_style`.
#[pyfunction]
#[pyo3(name = "sanitize_series_style", signature = (style))]
fn sanitize_series_style(py: Python<'_>, style: Option<Bound<'_, PyAny>>) -> PyResult<Py<PyAny>> {
    sanitize_series_style_inner(style)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn series_style_inner(
    plot_theme: Bound<'_, PyAny>,
    series_key: String,
    overrides: Bound<'_, PyAny>,
) -> Result<serde_json::Value, String> {
    let plot_theme: serde_json::Value = crate::pyconv::FromPy::from_py(&plot_theme)?;
    let overrides: serde_json::Value = crate::pyconv::FromPy::from_py(&overrides)?;
    let out = port::series_style(plot_theme, series_key, overrides)?;
    Ok(out)
}

/// `series_style`.
#[pyfunction]
#[pyo3(name = "series_style", signature = (plot_theme, series_key, overrides))]
fn series_style(
    py: Python<'_>,
    plot_theme: Bound<'_, PyAny>,
    series_key: String,
    overrides: Bound<'_, PyAny>,
) -> PyResult<Py<PyAny>> {
    series_style_inner(plot_theme, series_key, overrides)
        .map_err(error)
        .and_then(|v| crate::pyconv::ToPy::to_py(&v, py))
}

fn series_display_name_inner(
    view_mode: String,
    normalization_enabled: bool,
    series_key: String,
    dtg_view: String,
) -> Result<String, String> {
    let out = port::series_display_name(view_mode, normalization_enabled, series_key, dtg_view)?;
    Ok(out)
}

/// `series_display_name`.
#[pyfunction]
#[pyo3(name = "series_display_name", signature = (view_mode, normalization_enabled, series_key, dtg_view))]
fn series_display_name(
    view_mode: String,
    normalization_enabled: bool,
    series_key: String,
    dtg_view: String,
) -> PyResult<String> {
    series_display_name_inner(view_mode, normalization_enabled, series_key, dtg_view).map_err(error)
}

fn legend_label_inner(
    base: String,
    values: Vec<f64>,
    unit: String,
    last_value: Option<f64>,
) -> Result<String, String> {
    let out = port::legend_label(base, values, unit, last_value)?;
    Ok(out)
}

/// `legend_label`.
#[pyfunction]
#[pyo3(name = "legend_label", signature = (base, values, unit, last_value))]
fn legend_label(
    base: String,
    values: Vec<f64>,
    unit: String,
    last_value: Option<f64>,
) -> PyResult<String> {
    legend_label_inner(base, values, unit, last_value).map_err(error)
}

#[pymodule]
#[pyo3(name = "_native")]
fn native_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(read_excel_frame, m)?)?;
    m.add_function(wrap_pyfunction!(write_excel_frame, m)?)?;
    m.add_function(wrap_pyfunction!(build_heating_profile, m)?)?;
    m.add_function(wrap_pyfunction!(summarize_furnace_profile, m)?)?;
    m.add_function(wrap_pyfunction!(auto_noise_reduction, m)?)?;
    m.add_function(wrap_pyfunction!(apply_noise_reduction, m)?)?;
    m.add_function(wrap_pyfunction!(coerce_timestamp, m)?)?;
    m.add_function(wrap_pyfunction!(format_timestamp, m)?)?;
    m.add_function(wrap_pyfunction!(smooth_values, m)?)?;
    m.add_function(wrap_pyfunction!(first_finite, m)?)?;
    m.add_function(wrap_pyfunction!(last_finite, m)?)?;
    m.add_function(wrap_pyfunction!(first_finite_index, m)?)?;
    m.add_function(wrap_pyfunction!(last_finite_index, m)?)?;
    m.add_function(wrap_pyfunction!(normalize_mass_values, m)?)?;
    m.add_function(wrap_pyfunction!(series_values, m)?)?;
    m.add_function(wrap_pyfunction!(mass_series_values, m)?)?;
    m.add_function(wrap_pyfunction!(delta_values, m)?)?;
    m.add_function(wrap_pyfunction!(dtg_values, m)?)?;
    m.add_function(wrap_pyfunction!(cumulative_dtg_values, m)?)?;
    m.add_function(wrap_pyfunction!(dtg_trend_values, m)?)?;
    m.add_function(wrap_pyfunction!(detect_dtg_peaks, m)?)?;
    m.add_function(wrap_pyfunction!(append_series_sample, m)?)?;
    m.add_function(wrap_pyfunction!(sanitize_series_style, m)?)?;
    m.add_function(wrap_pyfunction!(series_style, m)?)?;
    m.add_function(wrap_pyfunction!(series_display_name, m)?)?;
    m.add_function(wrap_pyfunction!(legend_label, m)?)?;
    Ok(())
}
