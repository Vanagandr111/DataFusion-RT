//! Цикл сбора данных: весы + печь -> поток отсчётов.

use crate::furnace::{FurnaceConfig, FurnaceReader};
use crate::scale::{ScaleConfig, ScaleReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct Sample {
    pub t: f64,
    pub mass: Option<f64>,
    pub pv: Option<f64>,
    pub sv: Option<f64>,
    pub scale_connected: bool,
    pub furnace_connected: bool,
}

#[derive(Debug, Clone)]
pub struct AcquisitionConfig {
    pub poll_interval_sec: f32,
    pub test_mode: bool,
    pub scale: ScaleConfig,
    pub furnace: FurnaceConfig,
}

impl Default for AcquisitionConfig {
    fn default() -> Self {
        Self {
            poll_interval_sec: 1.0,
            test_mode: true,
            scale: ScaleConfig::default(),
            furnace: FurnaceConfig::default(),
        }
    }
}

pub struct Acquisition {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    started: Instant,
}

impl Acquisition {
    /// Запускает поток опроса. Отсчёты идут в канал.
    pub fn start(config: AcquisitionConfig, tx: Sender<Sample>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let started = Instant::now();
        let interval = Duration::from_secs_f32(config.poll_interval_sec.max(0.05));

        let handle = thread::spawn(move || {
            let mut scale = ScaleReader::new(config.scale.clone(), config.test_mode);
            let mut furnace = FurnaceReader::new(config.furnace.clone(), config.test_mode);
            let t0 = Instant::now();

            while !stop_flag.load(Ordering::Relaxed) {
                let cycle = Instant::now();
                let mass = scale.read_mass();
                let (pv, sv) = furnace.read_temperatures();
                let sample = Sample {
                    t: t0.elapsed().as_secs_f64(),
                    mass,
                    pv,
                    sv,
                    scale_connected: scale.connected(),
                    furnace_connected: furnace.connected(),
                };
                if tx.send(sample).is_err() {
                    break;
                }
                let spent = cycle.elapsed();
                if spent < interval {
                    let rest = interval - spent;
                    let mut waited = Duration::ZERO;
                    while waited < rest && !stop_flag.load(Ordering::Relaxed) {
                        let step = Duration::from_millis(20).min(rest - waited);
                        thread::sleep(step);
                        waited += step;
                    }
                }
            }
            scale.close();
            furnace.close();
        });

        Self {
            stop,
            handle: Some(handle),
            started,
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    pub fn running(&self) -> bool {
        self.handle.is_some()
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

impl Drop for Acquisition {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Канал отсчётов для интерфейса.
pub fn sample_channel() -> (Sender<Sample>, Receiver<Sample>) {
    channel()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mode_produces_samples() {
        let (tx, rx) = sample_channel();
        let mut acq = Acquisition::start(
            AcquisitionConfig {
                poll_interval_sec: 0.1,
                test_mode: true,
                ..Default::default()
            },
            tx,
        );
        std::thread::sleep(Duration::from_millis(650));
        acq.stop();

        let mut n = 0;
        let mut last = None;
        while let Ok(sample) = rx.try_recv() {
            n += 1;
            last = Some(sample);
        }
        assert!(n >= 4, "мало отсчётов: {n}");
        let last = last.expect("нет отсчётов");
        assert!(last.mass.is_some(), "нет массы");
        assert!(last.pv.is_some(), "нет PV");
        assert!(last.scale_connected);
        assert!(last.furnace_connected);
    }

    #[test]
    fn disabled_devices_give_none() {
        let (tx, rx) = sample_channel();
        let mut cfg = AcquisitionConfig {
            poll_interval_sec: 0.1,
            test_mode: false,
            ..Default::default()
        };
        cfg.scale.enabled = false;
        cfg.furnace.enabled = false;
        let mut acq = Acquisition::start(cfg, tx);
        std::thread::sleep(Duration::from_millis(250));
        acq.stop();
        let sample = rx.try_recv().expect("нет отсчёта");
        assert!(sample.mass.is_none());
        assert!(sample.pv.is_none());
        assert!(!sample.scale_connected);
    }
}
