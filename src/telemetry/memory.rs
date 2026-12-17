use crate::ffi::mach;
use crate::telemetry::types::{MemoryMetrics, MemoryPressureLevel};
use std::time::Instant;

pub struct MemoryCollector {
    page_size: u64,
    total_memory: u64,
    previous_swap: Option<(Instant, u64, u64)>,
}

impl MemoryCollector {
    pub fn new() -> anyhow::Result<Self> {
        let mut page_size: libc::vm_size_t = 0;
        unsafe {
            let host = mach::mach_host_self();
            let status = mach::host_page_size(host, &mut page_size);
            mach::mach_port_deallocate_safe(mach::mach_task_self(), host);
            anyhow::ensure!(
                status == mach::KERN_SUCCESS,
                "host_page_size failed: {status}"
            );
        }

        let total_memory = Self::get_total_memory()?;

        Ok(Self {
            page_size: page_size as u64,
            total_memory,
            previous_swap: None,
        })
    }

    fn get_total_memory() -> anyhow::Result<u64> {
        let mut memsize: u64 = 0;
        let mut len = std::mem::size_of_val(&memsize);
        let ret = unsafe {
            libc::sysctlbyname(
                b"hw.memsize\0".as_ptr() as *const std::os::raw::c_char,
                &mut memsize as *mut u64 as *mut std::ffi::c_void,
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if ret == 0 {
            Ok(memsize)
        } else {
            anyhow::bail!("Failed to get hw.memsize")
        }
    }

    pub fn collect(&mut self) -> anyhow::Result<MemoryMetrics> {
        let host = unsafe { mach::mach_host_self() };
        let mut vm_stat = mach::vm_statistics64::default();

        let mut count: mach::mach_msg_type_number_t = std::mem::size_of::<mach::vm_statistics64>()
            as mach::mach_msg_type_number_t
            / std::mem::size_of::<mach::mach_natural_t>() as mach::mach_msg_type_number_t;

        let kr = unsafe {
            mach::host_statistics64(
                host,
                mach::HOST_VM_INFO64,
                &mut vm_stat as *mut _ as *mut mach::mach_natural_t,
                &mut count,
            )
        };

        unsafe { mach::mach_port_deallocate_safe(mach::mach_task_self(), host) };
        if kr != mach::KERN_SUCCESS {
            anyhow::bail!("host_statistics64 failed: {}", kr);
        }

        let free_bytes = vm_stat.free_count as u64 * self.page_size;
        let active_bytes = vm_stat.active_count as u64 * self.page_size;
        let inactive_bytes = vm_stat.inactive_count as u64 * self.page_size;
        let wired_bytes = vm_stat.wire_count as u64 * self.page_size;
        let compressed_bytes = vm_stat.compressor_page_count as u64 * self.page_size;
        let purgeable_bytes = vm_stat.purgeable_count as u64 * self.page_size;
        let external_bytes = vm_stat.external_page_count as u64 * self.page_size;
        let internal_bytes = vm_stat.internal_page_count as u64 * self.page_size;

        let app_bytes = internal_bytes.saturating_sub(purgeable_bytes);
        let cached_bytes = external_bytes + purgeable_bytes;
        let used_bytes = app_bytes + wired_bytes + compressed_bytes;

        let swap = Self::get_swap_usage();
        let now = Instant::now();
        let previous = self
            .previous_swap
            .replace((now, vm_stat.swapins, vm_stat.swapouts));
        let swap_rates = previous.and_then(|(time, pages_in, pages_out)| {
            let seconds = now.duration_since(time).as_secs_f64();
            let read = vm_stat.swapins.checked_sub(pages_in)?;
            let written = vm_stat.swapouts.checked_sub(pages_out)?;
            (seconds > 0.0).then(|| {
                (
                    read as f64 * self.page_size as f64 / seconds,
                    written as f64 * self.page_size as f64 / seconds,
                )
            })
        });

        Ok(MemoryMetrics {
            total_bytes: self.total_memory,
            used_bytes,
            free_bytes,
            wired_bytes,
            active_bytes,
            inactive_bytes,
            compressed_bytes,
            cached_bytes,
            app_bytes,
            swap_used_bytes: swap.map(|(used, _)| used),
            swap_total_bytes: swap.map(|(_, total)| total),
            swap_in_bytes_per_second: swap_rates.map(|(rate, _)| rate),
            swap_out_bytes_per_second: swap_rates.map(|(_, rate)| rate),
            pressure_level: Self::memory_pressure(),
            page_size: self.page_size,
        })
    }

    fn get_swap_usage() -> Option<(u64, u64)> {
        let mut xsw = libc::xsw_usage {
            xsu_total: 0,
            xsu_used: 0,
            xsu_avail: 0,
            xsu_pagesize: 0,
            xsu_encrypted: 0,
        };

        let mut mib: [std::os::raw::c_int; 2] = [libc::CTL_VM, libc::VM_SWAPUSAGE];
        let mut len = std::mem::size_of_val(&xsw);
        let ret = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                2,
                &mut xsw as *mut _ as *mut std::ffi::c_void,
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };

        (ret == 0).then_some((xsw.xsu_used, xsw.xsu_total))
    }

    fn memory_pressure() -> Option<MemoryPressureLevel> {
        let mut value = 0i32;
        let mut size = std::mem::size_of_val(&value);
        let status = unsafe {
            libc::sysctlbyname(
                c"kern.memorystatus_vm_pressure_level".as_ptr(),
                (&mut value as *mut i32).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        match (status, value) {
            (0, 1) => Some(MemoryPressureLevel::Normal),
            (0, 2) => Some(MemoryPressureLevel::Warning),
            (0, 4) => Some(MemoryPressureLevel::Critical),
            _ => None,
        }
    }
}
