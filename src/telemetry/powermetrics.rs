use crate::ffi::{
    cf_dict_get_f64, cf_dict_get_string, cf_dict_get_value, core_foundation as cf,
    parse_property_list,
};
use parking_lot::Mutex;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
struct GpuSample {
    frequency_mhz: Option<u32>,
    // Some OS versions report an energy counter without declaring its unit.
    // Keep it in the sample without treating it as watts.
    _energy: Option<f64>,
}

type Latest = Arc<Mutex<Option<(Instant, GpuSample)>>>;

#[derive(Clone)]
pub(super) struct GpuReadings {
    latest: Latest,
    max_age: Duration,
}

impl GpuReadings {
    pub(super) fn frequency_mhz(&self) -> Option<u32> {
        let (timestamp, sample) = (*self.latest.lock())?;
        (timestamp.elapsed() <= self.max_age)
            .then_some(sample.frequency_mhz)
            .flatten()
    }
}

pub(crate) struct PowerMetricsReader {
    child: Child,
    worker: Option<JoinHandle<()>>,
    readings: GpuReadings,
}

impl PowerMetricsReader {
    pub(crate) fn start(interval_ms: u64) -> Option<Self> {
        if !cfg!(target_arch = "x86_64") || unsafe { libc::geteuid() } != 0 {
            return None;
        }
        // Keep the privileged sampler at a reasonable rate even if the TUI
        // interval is overridden, and keep its value fresh across TUI ticks.
        let interval_ms = interval_ms.clamp(250, i32::MAX as u64);
        let mut child = Command::new("/usr/bin/powermetrics")
            .args(["-s", "gpu_power", "-f", "plist", "-b", "0", "-i"])
            .arg(interval_ms.to_string())
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let latest: Latest = Arc::default();
        let samples = latest.clone();
        let stdout = child.stdout.take().expect("powermetrics stdout is piped");
        let worker = thread::Builder::new()
            .name("powermetrics".into())
            .spawn(move || {
                let mut stream = BufReader::new(stdout);
                let mut frame = Vec::new();
                while let Ok(1..) = stream.read_until(0, &mut frame) {
                    if frame.last() == Some(&0) {
                        let sample = parse_gpu_sample(&frame[..frame.len() - 1]);
                        *samples.lock() = sample.map(|sample| (Instant::now(), sample));
                    }
                    frame.clear();
                }
                *samples.lock() = None;
            });
        match worker {
            Ok(worker) => Some(Self {
                child,
                worker: Some(worker),
                readings: GpuReadings {
                    latest,
                    max_age: Duration::from_millis(interval_ms * 3),
                },
            }),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                None
            }
        }
    }

    pub(super) fn readings(&self) -> GpuReadings {
        self.readings.clone()
    }
}

impl Drop for PowerMetricsReader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn parse_gpu_sample(frame: &[u8]) -> Option<GpuSample> {
    let plist = parse_property_list(frame)?;
    let gpu = unsafe {
        if let Some(gpus) = cf_dict_get_value(*plist, "GPU")
            .filter(|&array| cf::CFGetTypeID(array) == cf::CFArrayGetTypeID())
        {
            (0..cf::CFArrayGetCount(gpus))
                .map(|index| cf::CFArrayGetValueAtIndex(gpus, index))
                .find(|&gpu| {
                    cf_dict_get_string(gpu, "name").is_some_and(|name| {
                        let name = name.to_ascii_lowercase();
                        name.contains("intel") || name == "igpu"
                    })
                })?
        } else {
            let gpu = cf_dict_get_value(*plist, "gpu")?;
            if cf_dict_get_string(gpu, "name").is_some_and(|name| {
                let name = name.to_ascii_lowercase();
                !name.contains("intel") && name != "igpu"
            }) {
                return None;
            }
            gpu
        }
    };
    let frequency_mhz = unsafe {
        cf_dict_get_f64(gpu, "freq_hz")
            .map(|hz| hz / 1_000_000.0)
            .or_else(|| cf_dict_get_f64(gpu, "freq_mhz"))
            .filter(|mhz| (1.0..=10_000.0).contains(mhz))
            .map(|mhz| mhz.round() as u32)
    };
    let energy = unsafe { cf_dict_get_f64(gpu, "gpu_energy") }
        .filter(|value| value.is_finite() && *value >= 0.0);
    Some(GpuSample {
        frequency_mhz,
        _energy: energy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(contents: &str) -> Option<GpuSample> {
        let plist = format!("<?xml version=\"1.0\"?><plist version=\"1.0\">{contents}</plist>");
        parse_gpu_sample(plist.as_bytes())
    }

    #[test]
    fn intel_ventura_array_selects_intel_over_amd() {
        let reading = sample(concat!(
            "<dict><key>GPU</key><array>",
            "<dict><key>name</key><string>AMD Radeon Pro 560</string>",
            "<key>freq_hz</key><real>1200000000</real></dict>",
            "<dict><key>name</key><string>Intel HD Graphics 630</string>",
            "<key>freq_hz</key><real>450000000</real><key>freq_mhz</key><real>450</real></dict>",
            "</array></dict>"
        ))
        .unwrap();
        assert_eq!(reading.frequency_mhz, Some(450));
    }

    #[test]
    fn fallback_schema_parses_energy_and_ignores_invalid_frequencies() {
        let reading = sample(concat!(
            "<dict><key>gpu</key><dict><key>freq_hz</key><integer>0</integer>",
            "<key>gpu_energy</key><real>1.25</real></dict></dict>"
        ))
        .unwrap();
        assert_eq!(reading.frequency_mhz, None);
        assert_eq!(reading._energy, Some(1.25));
        assert!(parse_gpu_sample(b"invalid XML").is_none());
    }
}
