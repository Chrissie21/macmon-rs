use crate::ffi::guards::{CFGuard, IOObjectGuard};
use crate::ffi::{
    cf_dict_get_bool, cf_dict_get_f64, cf_dict_get_string, cf_dict_get_u64, cf_dict_get_value,
    core_foundation as cf, iokit, kIOMainPortDefault,
};
use crate::telemetry::types::{GPUMetrics, GPUVendor};
use std::ffi::CStr;

pub struct GPUCollector {
    devices: Vec<GpuDevice>,
}

struct GpuDevice {
    service: IOObjectGuard,
    vendor: GPUVendor,
    name: String,
    vram_total: Option<u64>,
}

impl GPUCollector {
    pub fn new() -> anyhow::Result<Self> {
        let matching = unsafe { iokit::IOServiceMatching(c"IOAccelerator".as_ptr()) };
        anyhow::ensure!(!matching.is_null(), "Failed to match IOAccelerator");
        let mut iterator = 0;
        let status = unsafe {
            iokit::IOServiceGetMatchingServices(kIOMainPortDefault, matching, &mut iterator)
        };
        anyhow::ensure!(
            status == iokit::kIOReturnSuccess,
            "Failed to enumerate IOAccelerator: {status}"
        );
        let iterator = IOObjectGuard::new(iterator);

        let mut devices: Vec<GpuDevice> = Vec::new();
        loop {
            let service = IOObjectGuard::new(unsafe { iokit::IOIteratorNext(*iterator) });
            if service.is_null() {
                break;
            }
            let Some(properties) = Self::properties(*service) else {
                continue;
            };
            let class = unsafe { cf_dict_get_string(*properties, "IOClass") }.unwrap_or_default();
            let (vendor, fallback_name) = if class.contains("Intel") {
                (GPUVendor::Intel, "Intel Graphics")
            } else if class.contains("AMD") {
                (GPUVendor::AMD, "AMD Radeon")
            } else {
                continue;
            };
            if devices.iter().any(|device| *device.service == *service) {
                continue;
            }
            let (model, capacity) = Self::pci_details(*service);
            devices.push(GpuDevice {
                service,
                vendor,
                name: model.unwrap_or_else(|| fallback_name.to_owned()),
                vram_total: capacity.filter(|_| vendor == GPUVendor::AMD),
            });
        }
        devices.sort_by_key(|device| device.vendor != GPUVendor::Intel);
        Ok(Self { devices })
    }

    fn properties(service: iokit::io_service_t) -> Option<CFGuard> {
        let mut properties = std::ptr::null_mut();
        let status = unsafe {
            iokit::IORegistryEntryCreateCFProperties(
                service,
                &mut properties,
                cf::kCFAllocatorDefault,
                0,
            )
        };
        (status == iokit::kIOReturnSuccess && !properties.is_null())
            .then(|| CFGuard::new(properties))
    }

    fn pci_details(service: iokit::io_service_t) -> (Option<String>, Option<u64>) {
        let mut parent = 0;
        let status = unsafe {
            iokit::IORegistryEntryGetParentEntry(service, iokit::kIOServicePlane, &mut parent)
        };
        if status != iokit::kIOReturnSuccess || parent == 0 {
            return (None, None);
        }
        let parent = IOObjectGuard::new(parent);
        let Some(properties) = Self::properties(*parent) else {
            return (None, None);
        };

        unsafe {
            let model = cf_dict_get_string(*properties, "model").or_else(|| {
                let data = cf_dict_get_value(*properties, "model")?;
                if cf::CFGetTypeID(data) != cf::CFDataGetTypeID() {
                    return None;
                }
                let count = cf::CFDataGetLength(data);
                let ptr = cf::CFDataGetBytePtr(data);
                if count <= 0 || ptr.is_null() {
                    return None;
                }
                let bytes = std::slice::from_raw_parts(ptr, count as usize);
                let end = bytes
                    .iter()
                    .position(|&byte| byte == 0)
                    .unwrap_or(bytes.len());
                Some(String::from_utf8_lossy(&bytes[..end]).into_owned())
            });
            let capacity = cf_dict_get_u64(*properties, "VRAM,totalMB")
                .and_then(|mb| mb.checked_mul(1024 * 1024))
                .or_else(|| cf_dict_get_u64(*properties, "ATY,memsize"))
                .filter(|&bytes| bytes > 0);
            (model, capacity)
        }
    }

    pub fn collect(&self) -> Vec<GPUMetrics> {
        self.devices
            .iter()
            .map(|device| {
                let properties = Self::properties(*device.service);
                let agc = properties
                    .as_ref()
                    .and_then(|props| unsafe { cf_dict_get_value(**props, "AGCInfo") });
                let is_active = agc
                    .and_then(|dict| unsafe { cf_dict_get_bool(dict, "poweredOffByAGC") })
                    .map(|powered_off| !powered_off);
                let stats = properties.as_ref().and_then(|props| unsafe {
                    cf_dict_get_value(**props, "PerformanceStatistics")
                });
                let utilization_percent = stats
                    .filter(|_| is_active != Some(false))
                    .and_then(|dict| unsafe {
                        cf_dict_get_f64(dict, "GPU Device Utilization %")
                            .or_else(|| cf_dict_get_f64(dict, "GPU Activity(%)"))
                            .or_else(|| cf_dict_get_f64(dict, "Device Utilization %"))
                            .or_else(|| cf_dict_get_f64(dict, "Render Engine Utilization %"))
                    })
                    .filter(|p| (0.0..=100.0).contains(p));
                let shared_used_bytes = stats.and_then(|dict| unsafe {
                    cf_dict_get_u64(dict, "inUseSysMemoryBytes")
                        .or_else(|| cf_dict_get_u64(dict, "In use system memory"))
                });
                let vram_used_bytes =
                    stats
                        .filter(|_| device.vendor == GPUVendor::AMD)
                        .and_then(|dict| unsafe {
                            cf_dict_get_u64(dict, "inUseVidMemoryBytes")
                                .or_else(|| cf_dict_get_u64(dict, "vramUsedBytes"))
                        });
                let last_pid = agc
                    .filter(|_| is_active == Some(true))
                    .and_then(|dict| unsafe { cf_dict_get_u64(dict, "fLastSubmissionPID") })
                    .and_then(|pid| u32::try_from(pid).ok())
                    .filter(|&pid| pid > 0);
                let awake_stats = stats.filter(|_| is_active == Some(true));
                let clock_mhz = |key, alias| {
                    awake_stats
                        .and_then(|dict| unsafe {
                            cf_dict_get_u64(dict, key).or_else(|| cf_dict_get_u64(dict, alias))
                        })
                        .and_then(|mhz| u32::try_from(mhz).ok())
                        .filter(|&mhz| mhz > 0)
                };
                let driver_temperature = awake_stats
                    .filter(|_| device.vendor == GPUVendor::AMD)
                    .and_then(|dict| unsafe { cf_dict_get_f64(dict, "Temperature(C)") })
                    .filter(|temp| (5.0..=125.0).contains(temp));
                let engine0_percent = stats
                    .filter(|_| is_active != Some(false))
                    .and_then(|dict| unsafe {
                        cf_dict_get_f64(dict, "Device Unit 0 Utilization %")
                    })
                    .filter(|p| (0.0..=100.0).contains(p));
                GPUMetrics {
                    name: device.name.clone(),
                    vendor: device.vendor,
                    is_active,
                    utilization_percent,
                    shared_used_bytes,
                    vram_used_bytes,
                    vram_total_bytes: device.vram_total,
                    engine0_percent,
                    driver_temperature,
                    core_clock_mhz: clock_mhz("Core Clock(MHz)", "Core Clock (MHz)"),
                    memory_clock_mhz: clock_mhz("Memory Clock(MHz)", "Memory Clock (MHz)"),
                    active_process_pid: last_pid,
                    active_process_name: last_pid.and_then(Self::get_process_name),
                }
            })
            .collect()
    }

    fn get_process_name(pid: u32) -> Option<String> {
        let mut name_buf = vec![0u8; libc::MAXPATHLEN as usize];
        let ret = unsafe {
            libc::proc_name(
                pid as libc::c_int,
                name_buf.as_mut_ptr() as *mut std::ffi::c_void,
                name_buf.len() as libc::c_uint,
            )
        };
        if ret > 0 {
            Some(unsafe {
                CStr::from_ptr(name_buf.as_ptr() as *const std::os::raw::c_char)
                    .to_string_lossy()
                    .into_owned()
            })
        } else {
            None
        }
    }
}
