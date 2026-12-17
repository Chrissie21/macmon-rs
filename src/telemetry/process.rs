use crate::telemetry::types::ProcessInfo;
use sysinfo::{Process, ProcessRefreshKind, ProcessesToUpdate, System};

pub struct ProcessCollector {
    system: System,
    has_baseline: bool,
}

impl ProcessCollector {
    pub fn new() -> Self {
        Self {
            system: System::new(),
            has_baseline: false,
        }
    }

    pub fn collect(&mut self, total_memory: u64) -> (Vec<ProcessInfo>, Vec<ProcessInfo>) {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::new().with_cpu().with_memory(),
        );

        let mut processes: Vec<&Process> = self.system.processes().values().collect();
        let process_info = |process: &&Process| ProcessInfo {
            pid: process.pid().as_u32(),
            name: process.name().to_string_lossy().into_owned(),
            cpu_percent: f64::from(process.cpu_usage()),
            memory_bytes: process.memory(),
            memory_percent: 100.0 * process.memory() as f64 / total_memory.max(1) as f64,
        };

        let top_cpu = if self.has_baseline {
            processes.sort_unstable_by(|a, b| {
                b.cpu_usage()
                    .total_cmp(&a.cpu_usage())
                    .then_with(|| a.pid().cmp(&b.pid()))
            });
            processes.iter().take(10).map(process_info).collect()
        } else {
            self.has_baseline = true;
            Vec::new()
        };

        processes.sort_unstable_by(|a, b| {
            b.memory()
                .cmp(&a.memory())
                .then_with(|| a.pid().cmp(&b.pid()))
        });
        let top_memory = processes.iter().take(10).map(process_info).collect();

        (top_cpu, top_memory)
    }
}
