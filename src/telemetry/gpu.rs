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
    hardware_units: Option<u8>,
    vram_total: Option<u64>,
    parent: IOObjectGuard,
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
            let bundle = unsafe { cf_dict_get_string(*properties, "CFBundleIdentifier") }
                .unwrap_or_default();
            let (vendor, fallback_name) =
                if bundle.ends_with("AppleIntelKBLGraphics") || class.contains("Intel") {
                    (GPUVendor::Intel, "Intel Graphics")
                } else if bundle.ends_with("AMDRadeonX4000") || class.contains("AMD") {
                    (GPUVendor::AMD, "AMD Radeon")
                } else {
                    continue;
                };
            if devices.iter().any(|device| *device.service == *service) {
                continue;
            }
            let parent = Self::parent(*service);
            let (model, capacity, pci_id) = Self::pci_details(*parent);
            let (model, hardware_units, capacity) = match pci_id {
                Some((0x8086, 0x591b)) => {
                    (Some("Intel HD Graphics 630".into()), Some(24), capacity)
                }
                Some((0x1002, 0x67ef)) if model.as_deref() == Some("Radeon Pro 560") => {
                    (model, Some(16), capacity.or(Some(4 * 1024_u64.pow(3))))
                }
                _ => (model, None, capacity),
            };
            devices.push(GpuDevice {
                service,
                vendor,
                name: model.unwrap_or_else(|| fallback_name.to_owned()),
                hardware_units,
                vram_total: capacity.filter(|_| vendor == GPUVendor::AMD),
                parent,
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

    fn parent(service: iokit::io_service_t) -> IOObjectGuard {
        let mut parent = 0;
        unsafe {
            iokit::IORegistryEntryGetParentEntry(service, iokit::kIOServicePlane, &mut parent);
        }
        IOObjectGuard::new(parent)
    }

    fn pci_details(
        service: iokit::io_service_t,
    ) -> (Option<String>, Option<u64>, Option<(u32, u32)>) {
        let Some(properties) = Self::properties(service) else {
            return (None, None, None);
        };
        unsafe {
            let data = |key| {
                let value = cf_dict_get_value(*properties, key)?;
                if cf::CFGetTypeID(value) != cf::CFDataGetTypeID() {
                    return None;
                }
                let count = cf::CFDataGetLength(value);
                let ptr = cf::CFDataGetBytePtr(value);
                (count > 0 && !ptr.is_null())
                    .then(|| std::slice::from_raw_parts(ptr, count as usize))
            };
            let model = cf_dict_get_string(*properties, "model").or_else(|| {
                let bytes = data("model")?.split(|&byte| byte == 0).next()?;
                Some(String::from_utf8_lossy(bytes).into_owned())
            });
            let pci_number = |key| Some(u32::from_le_bytes(data(key)?.try_into().ok()?));
            let pci_id = pci_number("vendor-id").zip(pci_number("device-id"));
            let capacity = cf_dict_get_u64(*properties, "VRAM,totalMB")
                .and_then(|mb| mb.checked_mul(1024 * 1024))
                .or_else(|| cf_dict_get_u64(*properties, "ATY,memsize"))
                .filter(|&bytes| bytes > 0);
            (model, capacity, pci_id)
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
                let powered_off =
                    agc.and_then(|dict| unsafe { cf_dict_get_bool(dict, "poweredOffByAGC") });
                let power_state = properties
                    .as_ref()
                    .and_then(|props| Self::power_state(**props));
                let power_state = power_state.or_else(|| {
                    if powered_off == Some(true) || device.vendor != GPUVendor::AMD {
                        return None;
                    }
                    Self::parent_power_state(*device.parent)
                });
                // AGC can power down the GPU while its PCI parent stays in D0.
                let is_active = match (power_state, powered_off) {
                    (Some(0), _) | (_, Some(true)) => Some(false),
                    (Some(_), _) | (_, Some(false)) => Some(true),
                    _ => None,
                };
                let stats = properties.as_ref().and_then(|props| unsafe {
                    cf_dict_get_value(**props, "PerformanceStatistics")
                });
                let percent = |keys: &[&str]| {
                    stats.filter(|_| is_active != Some(false)).and_then(|dict| {
                        keys.iter().find_map(|key| unsafe {
                            cf_dict_get_f64(dict, key).filter(|p| (0.0..=100.0).contains(p))
                        })
                    })
                };
                let utilization_percent = percent(&[
                    "Device Utilization %",
                    "GPU Device Utilization %",
                    "GPU Activity(%)",
                ]);
                let counter = |keys: &[&str]| {
                    stats.and_then(|dict| {
                        keys.iter().find_map(|key| unsafe {
                            cf_dict_get_u64(dict, key).filter(|value| *value <= i64::MAX as u64)
                        })
                    })
                };
                let shared_used_bytes = counter(&[
                    "inUseSystemMemory",
                    "inUseSysMemoryBytes",
                    "In use system memory",
                ]);
                let shared_allocated_bytes = counter(&["allocSystemMemory", "allocSysMemoryBytes"]);
                let vram_used_bytes = if device.vendor == GPUVendor::AMD {
                    counter(&["vramUsedBytes", "inUseVidMemoryBytes"])
                        .or_else(|| device.vram_total?.checked_sub(counter(&["vramFreeBytes"])?))
                } else {
                    None
                };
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
                GPUMetrics {
                    name: device.name.clone(),
                    vendor: device.vendor,
                    hardware_units: device.hardware_units,
                    is_active,
                    utilization_percent,
                    shared_used_bytes,
                    shared_allocated_bytes,
                    vram_used_bytes,
                    vram_total_bytes: device.vram_total,
                    renderer_percent: percent(&[
                        "Renderer Utilization %",
                        "Render Engine Utilization %",
                    ]),
                    tiler_percent: percent(&["Tiler Utilization %"]),
                    engine_percent: [
                        percent(&["Device Unit 0 Utilization %"]),
                        percent(&["Device Unit 1 Utilization %"]),
                        percent(&["Device Unit 2 Utilization %"]),
                        percent(&["Device Unit 3 Utilization %"]),
                    ],
                    hardware_wait_ns: (is_active != Some(false))
                        .then(|| counter(&["hardwareWaitTime"]))
                        .flatten(),
                    gt_frequency_mhz: None,
                    driver_temperature,
                    core_clock_mhz: clock_mhz("Core Clock(MHz)", "Core Clock (MHz)"),
                    memory_clock_mhz: clock_mhz("Memory Clock(MHz)", "Memory Clock (MHz)"),
                    active_process_pid: last_pid,
                    active_process_name: last_pid.and_then(Self::get_process_name),
                }
            })
            .collect()
    }

    fn power_state(properties: cf::CFDictionaryRef) -> Option<u64> {
        unsafe { cf_dict_get_value(properties, "IOPowerManagement") }
            .and_then(Self::current_power_state)
    }

    fn current_power_state(power: cf::CFDictionaryRef) -> Option<u64> {
        unsafe { cf_dict_get_u64(power, "CurrentPowerState") }
            .filter(|state| *state <= i64::MAX as u64)
    }

    fn parent_power_state(parent: iokit::io_service_t) -> Option<u64> {
        if parent == 0 {
            return None;
        }
        let key = CFGuard::new(unsafe {
            cf::CFStringCreateWithCString(
                cf::kCFAllocatorDefault,
                c"IOPowerManagement".as_ptr(),
                cf::kCFStringEncodingUTF8,
            )
        });
        if key.is_null() {
            return None;
        }
        let power = CFGuard::new(unsafe {
            iokit::IORegistryEntryCreateCFProperty(parent, *key, cf::kCFAllocatorDefault, 0)
        });
        Self::current_power_state(*power)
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
