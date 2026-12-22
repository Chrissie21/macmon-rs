use std::time::Instant;

#[derive(Debug, Clone)]
pub struct CPUTickSnapshot {
    pub user: u64,
    pub system: u64,
    pub idle: u64,
    pub nice: u64,
    pub timestamp: Instant,
}

impl CPUTickSnapshot {
    pub fn total(&self) -> u64 {
        self.user + self.system + self.idle + self.nice
    }

    pub fn usage_percent(&self, prev: &Self) -> f64 {
        let total_delta = self.total().saturating_sub(prev.total());
        if total_delta == 0 {
            return 0.0;
        }
        let busy_delta = (self.user + self.system + self.nice)
            .saturating_sub(prev.user + prev.system + prev.nice);
        (busy_delta as f64 / total_delta as f64) * 100.0
    }
}

#[derive(Debug, Clone)]
pub struct CPUCore {
    pub index: usize,
    pub usage_percent: f64,
    pub user_percent: f64,
    pub system_percent: f64,
    pub idle_percent: f64,
}

#[derive(Debug, Clone)]
pub struct CPUMetrics {
    pub cores: Vec<CPUCore>,
    pub physical_cores: Option<u32>,
    pub base_frequency_mhz: Option<u32>,
    pub aggregate_usage: f64,
    pub aggregate_user: f64,
    pub aggregate_system: f64,
    pub aggregate_idle: f64,
    pub thermal_speed_limit: u8,
    pub available_cpus: u32,
    pub scheduler_limit: u8,
    pub is_throttled: bool,
    pub throttle_deficit: u8,
}

#[derive(Debug, Clone)]
pub struct MemoryMetrics {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub wired_bytes: u64,
    pub active_bytes: u64,
    pub inactive_bytes: u64,
    pub compressed_bytes: u64,
    pub cached_bytes: u64,
    pub app_bytes: u64,
    pub swap_used_bytes: Option<u64>,
    pub swap_total_bytes: Option<u64>,
    pub swap_in_bytes_per_second: Option<f64>,
    pub swap_out_bytes_per_second: Option<f64>,
    pub pressure_level: Option<MemoryPressureLevel>,
    pub page_size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MemoryPressureLevel {
    Normal,
    Warning,
    Critical,
}

#[derive(Debug, Clone)]
pub struct GPUMetrics {
    pub name: String,
    pub vendor: GPUVendor,
    pub hardware_units: Option<u8>,
    pub is_active: Option<bool>,
    pub utilization_percent: Option<f64>,
    pub shared_used_bytes: Option<u64>,
    pub shared_allocated_bytes: Option<u64>,
    pub vram_used_bytes: Option<u64>,
    pub vram_total_bytes: Option<u64>,
    pub renderer_percent: Option<f64>,
    pub tiler_percent: Option<f64>,
    pub engine_percent: [Option<f64>; 4],
    pub hardware_wait_ns: Option<u64>,
    pub gt_frequency_mhz: Option<u32>,
    pub driver_temperature: Option<f64>,
    pub core_clock_mhz: Option<u32>,
    pub memory_clock_mhz: Option<u32>,
    pub active_process_pid: Option<u32>,
    pub active_process_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GPUVendor {
    Intel,
    AMD,
    Nvidia,
    Apple,
    Unknown,
}

#[derive(Debug, Clone, Default)]
pub struct PowerMetrics {
    pub battery_watts: Option<f64>,
    pub adapter_watts: Option<u64>,
    pub is_on_ac: Option<bool>,
    pub battery_percent: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    pub memory_percent: f64,
}

#[derive(Debug, Clone, Default)]
pub struct SensorMetrics {
    pub core_temperatures: [Option<f64>; 10],
    pub cpu_die: Option<f64>,
    pub cpu_proximity: Option<f64>,
    pub integrated_gpu: Option<f64>,
    pub integrated_gpu_watts: Option<f64>,
    pub gt_uncore_watts: Option<f64>,
    pub discrete_gpu_die: Option<f64>,
    pub discrete_gpu_proximity: Option<f64>,
    pub discrete_gpu_watts: Option<f64>,
    pub discrete_gpu_standby_watts: Option<f64>,
    pub cpu_package_watts: Option<f64>,
    pub cpu_rail_watts: Option<f64>,
    pub dc_input_watts: Option<f64>,
    pub battery_temperature: Option<f64>,
    pub system_watts: Option<f64>,
    pub fan_rpm: [Option<u32>; 8],
}

#[derive(Debug, Clone)]
pub struct SystemSnapshot {
    pub timestamp: Instant,
    pub cpu: CPUMetrics,
    pub memory: MemoryMetrics,
    pub gpus: Vec<GPUMetrics>,
    pub power: PowerMetrics,
    pub sensors: SensorMetrics,
    pub top_cpu_processes: Vec<ProcessInfo>,
    pub top_mem_processes: Vec<ProcessInfo>,
    pub uptime_seconds: u64,
}

impl Default for SystemSnapshot {
    fn default() -> Self {
        Self {
            timestamp: Instant::now(),
            cpu: CPUMetrics::default(),
            memory: MemoryMetrics::default(),
            gpus: Vec::new(),
            power: PowerMetrics::default(),
            sensors: SensorMetrics::default(),
            top_cpu_processes: Vec::new(),
            top_mem_processes: Vec::new(),
            uptime_seconds: 0,
        }
    }
}

impl Default for CPUMetrics {
    fn default() -> Self {
        Self {
            cores: Vec::new(),
            physical_cores: None,
            base_frequency_mhz: None,
            aggregate_usage: 0.0,
            aggregate_user: 0.0,
            aggregate_system: 0.0,
            aggregate_idle: 100.0,
            thermal_speed_limit: 0,
            available_cpus: 0,
            scheduler_limit: 100,
            is_throttled: false,
            throttle_deficit: 0,
        }
    }
}

impl Default for MemoryMetrics {
    fn default() -> Self {
        Self {
            total_bytes: 0,
            used_bytes: 0,
            free_bytes: 0,
            wired_bytes: 0,
            active_bytes: 0,
            inactive_bytes: 0,
            compressed_bytes: 0,
            cached_bytes: 0,
            app_bytes: 0,
            swap_used_bytes: None,
            swap_total_bytes: None,
            swap_in_bytes_per_second: None,
            swap_out_bytes_per_second: None,
            pressure_level: None,
            page_size: 4096,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RingBuffer<T> {
    pub data: Vec<T>,
    pub capacity: usize,
    pub head: usize,
    pub len: usize,
}

impl<T: Clone + Default> RingBuffer<T> {
    pub fn new(capacity: usize) -> Self {
        Self {
            data: vec![T::default(); capacity],
            capacity,
            head: 0,
            len: 0,
        }
    }

    pub fn push(&mut self, value: T) {
        self.data[self.head] = value;
        self.head = (self.head + 1) % self.capacity;
        if self.len < self.capacity {
            self.len += 1;
        }
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        if index >= self.len {
            return None;
        }
        let idx = (self.head + index) % self.capacity;
        Some(&self.data[idx])
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        (0..self.len).map(move |i| {
            let idx = (self.head + i) % self.capacity;
            &self.data[idx]
        })
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn latest(&self) -> Option<&T> {
        if self.len == 0 {
            None
        } else {
            let idx = (self.head + self.capacity - 1) % self.capacity;
            Some(&self.data[idx])
        }
    }

    pub fn as_slice(&self) -> Vec<T> {
        if self.len == 0 {
            return Vec::new();
        }
        let mut result = Vec::with_capacity(self.len);
        for i in 0..self.len {
            let idx = (self.head + i) % self.capacity;
            result.push(self.data[idx].clone());
        }
        result
    }
}
