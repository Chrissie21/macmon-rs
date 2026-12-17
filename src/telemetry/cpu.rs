use crate::ffi::cf_dict_get_u64;
use crate::ffi::guards::{CFGuard, MachVMGuard};
use crate::ffi::{iokit, mach};
use crate::telemetry::types::{CPUCore, CPUMetrics, CPUTickSnapshot};
use std::time::Instant;

pub struct CPUCollector {
    prev_snapshots: Vec<CPUTickSnapshot>,
    physical_cores: Option<u32>,
    base_frequency_mhz: Option<u32>,
}

impl CPUCollector {
    pub fn new() -> anyhow::Result<Self> {
        let mut count = 0u32;
        let mut size = std::mem::size_of_val(&count);
        let status = unsafe {
            libc::sysctlbyname(
                c"hw.physicalcpu".as_ptr(),
                (&mut count as *mut u32).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        Ok(Self {
            prev_snapshots: Vec::new(),
            physical_cores: (status == 0 && count != 0).then_some(count),
            base_frequency_mhz: Self::get_base_frequency(),
        })
    }

    pub fn collect(&mut self) -> anyhow::Result<CPUMetrics> {
        let host = unsafe { mach::mach_host_self() };
        let mut processor_count: mach::mach_natural_t = 0;
        let mut processor_info: *mut mach::mach_natural_t = std::ptr::null_mut();
        let mut processor_info_count: mach::mach_msg_type_number_t = 0;

        let kr = unsafe {
            mach::host_processor_info(
                host,
                mach::PROCESSOR_CPU_LOAD_INFO,
                &mut processor_count,
                &mut processor_info,
                &mut processor_info_count,
            )
        };

        unsafe { mach::mach_port_deallocate_safe(mach::mach_task_self(), host) };
        if kr != mach::KERN_SUCCESS {
            anyhow::bail!("host_processor_info failed: {}", kr);
        }

        let _info_guard = MachVMGuard::new(
            processor_info as libc::vm_address_t,
            processor_info_count as libc::vm_size_t
                * std::mem::size_of::<mach::mach_natural_t>() as libc::vm_size_t,
        );

        let cores_count = processor_count as usize;
        let mut cores = Vec::with_capacity(cores_count);

        let ticks_ptr = processor_info as *const mach::processor_cpu_load_info;
        let now = Instant::now();

        for i in 0..cores_count {
            let ticks = unsafe { &*ticks_ptr.add(i) };
            let current = CPUTickSnapshot {
                user: ticks.cpu_ticks[mach::processor_cpu_load_info::CPU_STATE_USER] as u64,
                system: ticks.cpu_ticks[mach::processor_cpu_load_info::CPU_STATE_SYSTEM] as u64,
                idle: ticks.cpu_ticks[mach::processor_cpu_load_info::CPU_STATE_IDLE] as u64,
                nice: ticks.cpu_ticks[mach::processor_cpu_load_info::CPU_STATE_NICE] as u64,
                timestamp: now,
            };

            let prev = self
                .prev_snapshots
                .get(i)
                .cloned()
                .unwrap_or_else(|| current.clone());

            let usage = current.usage_percent(&prev);
            let total_delta = current.total().saturating_sub(prev.total());

            let (user_pct, system_pct, idle_pct) = if total_delta > 0 {
                (
                    (current.user.saturating_sub(prev.user)) as f64 / total_delta as f64 * 100.0,
                    (current.system.saturating_sub(prev.system)) as f64 / total_delta as f64
                        * 100.0,
                    (current.idle.saturating_sub(prev.idle)) as f64 / total_delta as f64 * 100.0,
                )
            } else {
                (0.0, 0.0, 100.0)
            };

            if i < self.prev_snapshots.len() {
                self.prev_snapshots[i] = current;
            } else {
                self.prev_snapshots.push(current);
            }

            cores.push(CPUCore {
                index: i,
                usage_percent: usage,
                user_percent: user_pct,
                system_percent: system_pct,
                idle_percent: idle_pct,
            });
        }

        let aggregate_usage: f64 =
            cores.iter().map(|c| c.usage_percent).sum::<f64>() / cores.len().max(1) as f64;
        let aggregate_user: f64 =
            cores.iter().map(|c| c.user_percent).sum::<f64>() / cores.len().max(1) as f64;
        let aggregate_system: f64 =
            cores.iter().map(|c| c.system_percent).sum::<f64>() / cores.len().max(1) as f64;
        let aggregate_idle: f64 =
            cores.iter().map(|c| c.idle_percent).sum::<f64>() / cores.len().max(1) as f64;

        let thermal = Self::get_thermal_status();

        Ok(CPUMetrics {
            cores,
            physical_cores: self.physical_cores,
            base_frequency_mhz: self.base_frequency_mhz,
            aggregate_usage,
            aggregate_user,
            aggregate_system,
            aggregate_idle,
            thermal_speed_limit: thermal.speed_limit,
            available_cpus: thermal.available_cpus,
            scheduler_limit: thermal.scheduler_limit,
            is_throttled: thermal.is_throttled,
            throttle_deficit: thermal.throttle_deficit,
        })
    }

    fn get_base_frequency() -> Option<u32> {
        let mut freq: u64 = 0;
        let mut len = std::mem::size_of_val(&freq);
        let ret = unsafe {
            libc::sysctlbyname(
                b"hw.cpufrequency\0".as_ptr() as *const std::os::raw::c_char,
                &mut freq as *mut u64 as *mut std::ffi::c_void,
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if ret == 0 && freq > 0 {
            Some((freq / 1_000_000) as u32)
        } else {
            None
        }
    }

    fn get_thermal_status() -> ThermalStatus {
        let mut dict = std::ptr::null();
        let status = unsafe { iokit::IOPMCopyCPUPowerStatus(&mut dict) };
        if status != iokit::kIOReturnSuccess || dict.is_null() {
            return ThermalStatus::default();
        }

        let _dict_guard = CFGuard::new(dict);

        let speed_limit = unsafe { cf_dict_get_u64(dict, "CPU_Speed_Limit").unwrap_or(100) as u8 };
        let available_cpus =
            unsafe { cf_dict_get_u64(dict, "CPU_Available_CPUs").unwrap_or(0) as u32 };
        let scheduler_limit =
            unsafe { cf_dict_get_u64(dict, "CPU_Scheduler_Limit").unwrap_or(100) as u8 };

        let is_throttled = speed_limit < 100 || scheduler_limit < 100;
        let throttle_deficit = if is_throttled { 100 - speed_limit } else { 0 };

        ThermalStatus {
            speed_limit,
            available_cpus,
            scheduler_limit,
            is_throttled,
            throttle_deficit,
        }
    }
}

#[derive(Default)]
struct ThermalStatus {
    speed_limit: u8,
    available_cpus: u32,
    scheduler_limit: u8,
    is_throttled: bool,
    throttle_deficit: u8,
}
