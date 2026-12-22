pub mod cpu;
pub mod gpu;
pub mod memory;
pub mod power;
pub(crate) mod powermetrics;
pub mod process;
mod sensors;
pub mod types;

use crate::telemetry::{
    cpu::CPUCollector, gpu::GPUCollector, memory::MemoryCollector, power::PowerCollector,
    process::ProcessCollector, types::SystemSnapshot,
};
use arc_swap::ArcSwap;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct TelemetryEngine {
    cpu: CPUCollector,
    memory: MemoryCollector,
    gpu: GPUCollector,
    power: PowerCollector,
    process: ProcessCollector,
    sensors: Option<sensors::SensorCollector>,
    snapshot: Arc<ArcSwap<SystemSnapshot>>,
    interval: Duration,
    gpu_readings: Option<powermetrics::GpuReadings>,
}

impl TelemetryEngine {
    pub fn new(interval_ms: u64) -> anyhow::Result<Self> {
        Ok(Self {
            cpu: CPUCollector::new()?,
            memory: MemoryCollector::new()?,
            gpu: GPUCollector::new()?,
            power: PowerCollector::new(),
            process: ProcessCollector::new(),
            sensors: sensors::SensorCollector::new(),
            snapshot: Arc::new(ArcSwap::new(Arc::new(SystemSnapshot::default()))),
            interval: Duration::from_millis(interval_ms),
            gpu_readings: None,
        })
    }

    pub(crate) fn set_powermetrics(&mut self, reader: &powermetrics::PowerMetricsReader) {
        self.gpu_readings = Some(reader.readings());
    }

    pub fn start(mut self) -> Arc<ArcSwap<SystemSnapshot>> {
        let samples = self.snapshot.clone();
        std::thread::spawn(move || self.run_loop());
        samples
    }

    fn run_loop(&mut self) {
        let mut next_tick = Instant::now();
        while Arc::strong_count(&self.snapshot) > 1 {
            if let Ok(snapshot) = self.collect_all() {
                self.snapshot.store(Arc::new(snapshot));
            }
            next_tick += self.interval;
            let now = Instant::now();
            if next_tick <= now {
                next_tick = now + self.interval;
            }
            std::thread::sleep(next_tick - now);
        }
    }

    fn collect_all(&mut self) -> anyhow::Result<SystemSnapshot> {
        let cpu = self.cpu.collect()?;
        let memory = self.memory.collect()?;
        let mut gpus = self.gpu.collect();
        if let Some(gpu) = gpus
            .iter_mut()
            .find(|gpu| gpu.vendor == types::GPUVendor::Intel && gpu.is_active != Some(false))
        {
            gpu.gt_frequency_mhz = self
                .gpu_readings
                .as_ref()
                .and_then(powermetrics::GpuReadings::frequency_mhz);
        }
        let power = self.power.collect();
        let discrete_active = gpus
            .iter()
            .find(|gpu| gpu.vendor == types::GPUVendor::AMD)
            .and_then(|gpu| gpu.is_active);
        let sensors = self
            .sensors
            .as_ref()
            .map(|collector| collector.collect(discrete_active))
            .unwrap_or_default();
        let (top_cpu, top_mem) = self.process.collect(memory.total_bytes);

        let uptime = Self::get_uptime();

        Ok(SystemSnapshot {
            timestamp: Instant::now(),
            cpu,
            memory,
            gpus,
            power,
            sensors,
            top_cpu_processes: top_cpu,
            top_mem_processes: top_mem,
            uptime_seconds: uptime,
        })
    }

    fn get_uptime() -> u64 {
        let mut boottime = libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        let mut mib: [std::os::raw::c_int; 2] = [libc::CTL_KERN, libc::KERN_BOOTTIME];
        let mut len = std::mem::size_of_val(&boottime);
        unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                2,
                &mut boottime as *mut _ as *mut std::ffi::c_void,
                &mut len,
                std::ptr::null_mut(),
                0,
            );
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        now.saturating_sub(boottime.tv_sec as u64)
    }
}
