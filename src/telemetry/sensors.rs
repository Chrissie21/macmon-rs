use crate::ffi::smc::{SensorKey, Smc};
use crate::telemetry::types::SensorMetrics;

pub struct SensorCollector {
    smc: Smc,
    cores: [Option<SensorKey>; 10],
    cpu_die: Option<SensorKey>,
    cpu_proximity: Option<SensorKey>,
    integrated_gpu: Option<SensorKey>,
    integrated_gpu_watts: Option<SensorKey>,
    gt_uncore_inputs: [Option<SensorKey>; 2],
    discrete_gpu_die: [Option<SensorKey>; 2],
    discrete_gpu_proximity: Option<SensorKey>,
    discrete_gpu_watts: [Option<SensorKey>; 2],
    discrete_gpu_high_side_watts: Option<SensorKey>,
    cpu_package_watts: Option<SensorKey>,
    cpu_rail_watts: Option<SensorKey>,
    dc_input_watts: Option<SensorKey>,
    battery_temperature: Option<SensorKey>,
    system_watts: Option<SensorKey>,
    fans: [Option<SensorKey>; 8],
}

impl SensorCollector {
    pub fn new() -> Option<Self> {
        let smc = Smc::open()?;
        let fan_count = smc
            .key(*b"FNum")
            .and_then(|key| smc.read(key))
            .unwrap_or(0.0) as usize;
        Some(Self {
            cores: std::array::from_fn(|index| {
                let digit = b'0' + index as u8;
                smc.key([b'T', b'C', digit, b'C'])
                    .or_else(|| smc.key([b'T', b'C', digit, b'c']))
            }),
            cpu_die: smc.key(*b"TCXC"),
            cpu_proximity: smc.key(*b"TC0P"),
            integrated_gpu: smc.key(*b"TCGC"),
            integrated_gpu_watts: smc.key(*b"IG0R"),
            gt_uncore_inputs: [smc.key(*b"PCPT"), smc.key(*b"PCPC")],
            discrete_gpu_die: [smc.key(*b"TG0D"), smc.key(*b"TGDD")],
            discrete_gpu_proximity: smc.key(*b"TG0P"),
            // PG0R is the discrete GPU high-side rail on MacBookPro14,3.
            discrete_gpu_watts: [smc.key(*b"PG0C"), smc.key(*b"CG0R")],
            discrete_gpu_high_side_watts: smc.key(*b"PG0R"),
            cpu_package_watts: smc.key(*b"PCPR").or_else(|| smc.key(*b"PCPT")),
            cpu_rail_watts: smc.key(*b"PC0R"),
            dc_input_watts: smc.key(*b"PDTR"),
            battery_temperature: smc.key(*b"TB0T"),
            system_watts: smc.key(*b"PSTR"),
            fans: std::array::from_fn(|index| {
                (index < fan_count)
                    .then(|| smc.key([b'F', b'0' + index as u8, b'A', b'c']))
                    .flatten()
            }),
            smc,
        })
    }

    pub fn collect(&self, discrete_active: Option<bool>) -> SensorMetrics {
        let temperature = |key: Option<SensorKey>| {
            key.and_then(|key| self.smc.read(key))
                .filter(|temp| (5.0..=125.0).contains(temp))
        };
        let power = |key: Option<SensorKey>| {
            key.and_then(|key| self.smc.read(key))
                .filter(|watts| (0.0..=500.0).contains(watts))
        };
        let integrated_gpu_watts = power(self.integrated_gpu_watts).filter(|watts| *watts > 0.0);
        let gt_uncore_watts = if integrated_gpu_watts.is_none() {
            let [package, cores] = self.gt_uncore_inputs.map(power);
            package
                .zip(cores)
                .map(|(package, cores)| package - cores)
                .filter(|watts| *watts >= 0.0)
        } else {
            None
        };
        SensorMetrics {
            core_temperatures: self.cores.map(temperature),
            cpu_die: temperature(self.cpu_die),
            cpu_proximity: temperature(self.cpu_proximity),
            integrated_gpu: temperature(self.integrated_gpu),
            integrated_gpu_watts,
            gt_uncore_watts,
            discrete_gpu_die: (discrete_active == Some(true))
                .then(|| self.discrete_gpu_die.into_iter().find_map(temperature))
                .flatten(),
            discrete_gpu_proximity: temperature(self.discrete_gpu_proximity),
            discrete_gpu_watts: (discrete_active == Some(true))
                .then(|| {
                    self.discrete_gpu_watts
                        .into_iter()
                        .find_map(power)
                        .or_else(|| power(self.discrete_gpu_high_side_watts))
                })
                .flatten(),
            discrete_gpu_standby_watts: (discrete_active == Some(false))
                .then(|| power(self.discrete_gpu_high_side_watts))
                .flatten(),
            cpu_package_watts: power(self.cpu_package_watts),
            cpu_rail_watts: power(self.cpu_rail_watts),
            dc_input_watts: power(self.dc_input_watts),
            battery_temperature: temperature(self.battery_temperature),
            system_watts: power(self.system_watts),
            fan_rpm: self.fans.map(|key| {
                key.and_then(|key| self.smc.read(key))
                    .filter(|rpm| (0.0..=15000.0).contains(rpm))
                    .map(|rpm| rpm.round() as u32)
            }),
        }
    }
}
