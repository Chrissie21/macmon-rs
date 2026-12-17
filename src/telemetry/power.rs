use crate::ffi::core_foundation::kCFAllocatorDefault;
use crate::ffi::guards::{CFGuard, IOObjectGuard};
use crate::ffi::{cf_dict_get_bool, cf_dict_get_u64, cf_dict_get_value, iokit, kIOMainPortDefault};
use crate::telemetry::types::PowerMetrics;

pub struct PowerCollector {
    battery: IOObjectGuard,
}

impl PowerCollector {
    pub fn new() -> Self {
        let battery = unsafe {
            let matching = iokit::IOServiceMatching(c"AppleSmartBattery".as_ptr());
            if matching.is_null() {
                0
            } else {
                iokit::IOServiceGetMatchingService(kIOMainPortDefault, matching)
            }
        };
        Self {
            battery: IOObjectGuard::new(battery),
        }
    }

    pub fn collect(&self) -> PowerMetrics {
        if self.battery.is_null() {
            return PowerMetrics::default();
        }

        let mut properties = std::ptr::null_mut();
        let status = unsafe {
            iokit::IORegistryEntryCreateCFProperties(
                *self.battery,
                &mut properties,
                kCFAllocatorDefault,
                0,
            )
        };
        if status != iokit::kIOReturnSuccess || properties.is_null() {
            return PowerMetrics::default();
        }

        let _properties = CFGuard::new(properties);
        let (voltage, amperage, current, capacity, adapter, is_on_ac) = unsafe {
            (
                cf_dict_get_u64(properties, "Voltage"),
                cf_dict_get_u64(properties, "InstantAmperage"),
                cf_dict_get_u64(properties, "CurrentCapacity"),
                cf_dict_get_u64(properties, "MaxCapacity"),
                cf_dict_get_value(properties, "AdapterDetails"),
                cf_dict_get_bool(properties, "ExternalConnected"),
            )
        };

        PowerMetrics {
            battery_watts: voltage
                .zip(amperage)
                .map(|(mv, ma)| mv as f64 * (ma as i64) as f64 / 1_000_000.0),
            adapter_watts: adapter
                .and_then(|details| unsafe { cf_dict_get_u64(details, "Watts") })
                .filter(|&watts| watts > 0),
            is_on_ac,
            battery_percent: current
                .zip(capacity)
                .filter(|&(_, max)| max > 0)
                .map(|(current, max)| 100.0 * current as f64 / max as f64),
        }
    }
}
