use crate::telemetry::types::{
    CPUMetrics, GPUMetrics, GPUVendor, MemoryMetrics, MemoryPressureLevel, PowerMetrics,
    ProcessInfo, RingBuffer, SensorMetrics, SystemSnapshot,
};
use crate::tui::{theme::palette, widgets::Meter};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Cell, Paragraph, Row, Table},
    Frame,
};

// Each Braille cell holds four independently visible horizontal pairs.
const HISTORY_LEVELS: [&str; 4] = ["⣀", "⣤", "⣶", "⣿"];
static USE_COLOR: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty()));

pub struct Dashboard {
    cpu_history: RingBuffer<f64>,
    radeon_history: RingBuffer<Option<f64>>,
    intel_history: RingBuffer<Option<f64>>,
    severe_thermal_samples: usize,
}

impl Dashboard {
    pub fn new() -> Self {
        Self {
            cpu_history: RingBuffer::new(120),
            radeon_history: RingBuffer::new(120),
            intel_history: RingBuffer::new(120),
            severe_thermal_samples: 0,
        }
    }

    pub fn update_history(&mut self, snapshot: &SystemSnapshot) {
        self.cpu_history.push(snapshot.cpu.aggregate_usage);
        let load = |vendor| {
            snapshot
                .gpus
                .iter()
                .find(|gpu| gpu.vendor == vendor)
                .and_then(|gpu| gpu.utilization_percent)
        };
        self.radeon_history.push(load(GPUVendor::AMD));
        self.intel_history.push(load(GPUVendor::Intel));
        if snapshot.cpu.is_throttled && snapshot.cpu.thermal_speed_limit < 75 {
            self.severe_thermal_samples = self.severe_thermal_samples.saturating_add(1);
        } else {
            self.severe_thermal_samples = 0;
        }
    }

    pub fn reset_history(&mut self) {
        self.cpu_history = RingBuffer::new(self.cpu_history.capacity());
        self.radeon_history = RingBuffer::new(self.radeon_history.capacity());
        self.intel_history = RingBuffer::new(self.intel_history.capacity());
    }

    pub fn render(&self, frame: &mut Frame, snapshot: &SystemSnapshot, process_offset: usize) {
        let area = frame.area();
        frame.render_widget(
            Block::default().style(Style::default().fg(palette().text).bg(palette().background)),
            area,
        );
        if area.width < 76 || area.height < 24 {
            frame.render_widget(
                Paragraph::new("Resize to at least 76 × 24 · q Quit").fg(palette().muted),
                area,
            );
            return;
        }
        let [header, hardware, power, processes, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(4),
            Constraint::Length(Self::process_height(area.height)),
            Constraint::Length(1),
        ])
        .areas(area);

        let active_state = |vendor| {
            snapshot
                .gpus
                .iter()
                .find(|gpu| gpu.vendor == vendor)
                .and_then(|gpu| gpu.is_active)
        };
        let gpu_status = match (active_state(GPUVendor::AMD), active_state(GPUVendor::Intel)) {
            (Some(true), _) => " · dGPU Active",
            (Some(false), Some(true)) => " · iGPU Active",
            (None, Some(true)) if !snapshot.gpus.iter().any(|gpu| gpu.vendor == GPUVendor::AMD) => {
                " · iGPU Active"
            }
            _ => "",
        };
        frame.render_widget(
            Line::from(vec![
                Span::styled(
                    " MACMON ",
                    Style::default()
                        .fg(palette().background)
                        .bg(palette().cpu)
                        .bold(),
                ),
                Span::styled(
                    format!(
                        "  System monitor   ·   Up {}{gpu_status}",
                        uptime(snapshot.uptime_seconds)
                    ),
                    Style::default().fg(palette().muted),
                ),
            ]),
            header,
        );

        let [system, graphics] =
            Layout::horizontal([Constraint::Percentage(43), Constraint::Fill(1)]).areas(hardware);
        let cpu_height = hardware
            .height
            .saturating_sub(match hardware.height {
                25.. => 10,
                22.. => 8,
                _ => 6,
            })
            .min(17);
        let [cpu, ram] =
            Layout::vertical([Constraint::Length(cpu_height), Constraint::Fill(1)]).areas(system);
        self.render_cpu(frame, &snapshot.cpu, &snapshot.sensors, cpu);
        Self::render_ram(frame, &snapshot.memory, ram);
        self.render_gpus(frame, &snapshot.gpus, &snapshot.sensors, graphics);
        self.render_power(
            frame,
            &snapshot.power,
            &snapshot.cpu,
            &snapshot.sensors,
            power,
        );

        let [cpu_processes, ram_processes] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).areas(processes);
        Self::render_processes(
            frame,
            &snapshot.top_cpu_processes,
            process_offset,
            true,
            cpu_processes,
        );
        Self::render_processes(
            frame,
            &snapshot.top_mem_processes,
            process_offset,
            false,
            ram_processes,
        );
        frame.render_widget(
            Paragraph::new(
                " ↑↓ Scroll processes   PgUp/Dn First/last   r Reset history   h Help   q Quit",
            )
            .fg(palette().muted),
            footer,
        );
    }

    fn process_height(height: u16) -> u16 {
        if height >= 30 {
            7
        } else {
            5
        }
    }

    pub fn process_rows(height: u16) -> usize {
        usize::from(Self::process_height(height) - 3)
    }

    fn render_cpu(&self, frame: &mut Frame, cpu: &CPUMetrics, sensors: &SensorMetrics, area: Rect) {
        let cores = cpu
            .physical_cores
            .map(|count| count.to_string())
            .unwrap_or_else(|| "N/A".into());
        let title = format!(
            " CPU · {cores}C / {}T · Die {} ",
            cpu.cores.len(),
            temperature(sensors.cpu_die)
        );
        let inner = draw_panel(frame, area, title, palette().cpu);
        if cpu.cores.is_empty() {
            frame.render_widget(
                Paragraph::new("Waiting for CPU data").fg(palette().muted),
                inner,
            );
            return;
        }
        let thread_count = u16::try_from(cpu.cores.len()).unwrap_or(u16::MAX);
        if inner.height < thread_count.saturating_add(2) {
            let [meter, threads, history] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Fill(1),
                Constraint::Length(u16::from(inner.height >= 3)),
            ])
            .areas(inner);
            draw_meter(
                frame,
                meter,
                Some(cpu.aggregate_usage),
                format!("{:.1}% CPU busy", cpu.aggregate_usage),
                palette().cpu,
            );
            let bar_width = usize::from(threads.width.saturating_sub(2) / 2).saturating_sub(11);
            let lines: Vec<_> = cpu
                .cores
                .chunks(2)
                .map(|pair| {
                    let mut cells = Vec::new();
                    for (index, thread) in pair.iter().enumerate() {
                        if index > 0 {
                            cells.push(Span::raw("  "));
                        }
                        cells.push(Span::raw(format!(
                            "T{:<2} {:>5.1}%",
                            thread.index, thread.usage_percent
                        )));
                        cells.extend(thread_bar(thread.usage_percent, bar_width));
                    }
                    Line::from(cells)
                })
                .collect();
            frame.render_widget(Paragraph::new(lines).fg(palette().text), threads);
            draw_inline_history(frame, history, "CPU history ", &self.cpu_history, |p| {
                Some(*p)
            });
            return;
        }
        let extra = inner.height - thread_count - 1;
        let [meter, summary, headings, rows, history] = Layout::vertical([
            Constraint::Length(match extra {
                5.. => 3,
                4 => 2,
                _ => 1,
            }),
            Constraint::Length(u16::from(extra >= 3)),
            Constraint::Length(u16::from(extra >= 2)),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        draw_meter(
            frame,
            meter,
            Some(cpu.aggregate_usage),
            format!("{:.1}% busy", cpu.aggregate_usage),
            palette().cpu,
        );

        let base = cpu
            .base_frequency_mhz
            .map(|mhz| format!("{:.2} GHz base", f64::from(mhz) / 1000.0))
            .unwrap_or_else(|| "Base clock N/A".into());
        let summary_text = if inner.width >= 45 {
            format!(
                "{base}   U {:.1}%   S {:.1}%   I {:.1}%",
                cpu.aggregate_user, cpu.aggregate_system, cpu.aggregate_idle
            )
        } else {
            format!(
                "{base} U{:.0} S{:.0} I{:.0}%",
                cpu.aggregate_user, cpu.aggregate_system, cpu.aggregate_idle
            )
        };
        frame.render_widget(Paragraph::new(summary_text).fg(palette().text), summary);

        let bar_width = usize::from(inner.width.saturating_sub(30));
        let heading = format!(
            "{:<4} {:>6} {:>5} {:>5} {:>5}",
            "CPU", "Busy%", "User", "Sys", "Idle"
        );
        frame.render_widget(Paragraph::new(heading).fg(palette().muted), headings);
        let lines: Vec<_> = cpu
            .cores
            .iter()
            .take(usize::from(rows.height))
            .map(|thread| {
                let mut cells = vec![
                    Span::raw(format!("{:<4} ", format!("T{}", thread.index))),
                    Span::styled(
                        format!("{:>5.1}%", thread.usage_percent),
                        Style::default().fg(palette().cpu),
                    ),
                    Span::raw(format!(
                        " {:>5.1} {:>5.1} {:>5.1}",
                        thread.user_percent, thread.system_percent, thread.idle_percent
                    )),
                ];
                cells.extend(thread_bar(thread.usage_percent, bar_width));
                Line::from(cells)
            })
            .collect();
        frame.render_widget(Paragraph::new(lines).fg(palette().text), rows);

        draw_inline_history(frame, history, "CPU history ", &self.cpu_history, |p| {
            Some(*p)
        });
    }

    fn render_ram(frame: &mut Frame, ram: &MemoryMetrics, area: Rect) {
        let inner = draw_panel(frame, area, " RAM ", palette().memory);
        if ram.total_bytes == 0 {
            frame.render_widget(
                Paragraph::new("Waiting for memory data").fg(palette().muted),
                inner,
            );
            return;
        }
        let pressure = match ram.pressure_level {
            Some(MemoryPressureLevel::Normal) => "Normal",
            Some(MemoryPressureLevel::Warning) => "Warning",
            Some(MemoryPressureLevel::Critical) => "Critical",
            None => "N/A",
        };
        let color = match ram.pressure_level {
            Some(MemoryPressureLevel::Warning) => palette().gpu,
            Some(MemoryPressureLevel::Critical) => palette().critical,
            _ => palette().memory,
        };
        let [meter, stats] = Layout::vertical([
            Constraint::Length(if inner.height >= 8 { 3 } else { 1 }),
            Constraint::Fill(1),
        ])
        .areas(inner);
        let percent = ratio_percent(ram.used_bytes, ram.total_bytes);
        draw_meter(
            frame,
            meter,
            percent,
            format!("{} / {}", bytes(ram.used_bytes), bytes(ram.total_bytes)),
            color,
        );

        let lines = vec![
            Line::from(format!(
                "{}{pressure} · Swap {}/{}",
                if stats.width >= 46 { "Pressure " } else { "" },
                optional_bytes(ram.swap_used_bytes),
                optional_bytes(ram.swap_total_bytes)
            )),
            Line::from(format!(
                "Swap in {}   out {}",
                rate(ram.swap_in_bytes_per_second),
                rate(ram.swap_out_bytes_per_second)
            )),
            Line::from(format!(
                "App {}   Wired {}   Comp {}",
                bytes(ram.app_bytes),
                bytes(ram.wired_bytes),
                bytes(ram.compressed_bytes)
            )),
            Line::from(format!(
                "Cache {}   Free {}",
                bytes(ram.cached_bytes),
                bytes(ram.free_bytes)
            )),
            Line::from(format!(
                "Active {}   Inactive {}",
                bytes(ram.active_bytes),
                bytes(ram.inactive_bytes)
            )),
        ];
        frame.render_widget(Paragraph::new(lines).fg(palette().text), stats);
    }

    fn render_gpus(
        &self,
        frame: &mut Frame,
        gpus: &[GPUMetrics],
        sensors: &SensorMetrics,
        area: Rect,
    ) {
        let dedicated = gpus.iter().find(|gpu| gpu.vendor == GPUVendor::AMD);
        let integrated = gpus.iter().find(|gpu| gpu.vendor == GPUVendor::Intel);
        let [top, bottom] =
            Layout::vertical([Constraint::Percentage(62), Constraint::Fill(1)]).areas(area);
        self.render_gpu(frame, dedicated, sensors, true, top);
        self.render_gpu(frame, integrated, sensors, false, bottom);
    }

    fn render_gpu(
        &self,
        frame: &mut Frame,
        gpu: Option<&GPUMetrics>,
        sensors: &SensorMetrics,
        dedicated: bool,
        area: Rect,
    ) {
        let (role, color, history) = if dedicated {
            ("dGPU", palette().gpu, &self.radeon_history)
        } else {
            ("iGPU", palette().cpu, &self.intel_history)
        };
        let name = match gpu {
            Some(gpu) => match gpu.hardware_units {
                Some(units) => {
                    let unit = if dedicated { "CUs" } else { "EUs" };
                    format!("{} · {units} {unit}", gpu.name)
                }
                None => gpu.name.clone(),
            },
            None => "Telemetry unavailable".into(),
        };
        let inner = draw_panel(frame, area, format!(" {role} · {name} "), color);
        let Some(gpu) = gpu else {
            let (_, chart) = bottom_history_row(inner);
            draw_gpu_history(frame, chart, history);
            return;
        };
        let sleeping = gpu.is_active == Some(false);
        let meter_height = match (dedicated, inner.height) {
            (true, 9..) => 5,
            (true, 6..) | (false, 7..) => 3,
            (true, 4..) => 2,
            _ => 1,
        };
        let [meter, details] =
            Layout::vertical([Constraint::Length(meter_height), Constraint::Fill(1)]).areas(inner);

        let shared = optional_bytes(gpu.shared_used_bytes);
        let mut lines = Vec::new();
        if dedicated {
            let used = optional_bytes(gpu.vram_used_bytes);
            let total = gpu
                .vram_total_bytes
                .map(|bytes| format!("{:.2} GiB", bytes as f64 / 1024_f64.powi(3)))
                .unwrap_or_else(|| "N/A".into());
            let vram_ratio = gpu
                .vram_used_bytes
                .zip(gpu.vram_total_bytes)
                .and_then(|(used, total)| ratio_percent(used, total));
            let label = vram_ratio
                .map(|p| format!("VRAM {used} / {total} · {p:.0}%"))
                .unwrap_or_else(|| format!("VRAM {used} / {total}"));
            let label = if sleeping && meter.height >= 2 {
                format!("Sleeping\n{label}")
            } else if sleeping {
                "Sleeping".into()
            } else {
                label
            };
            draw_meter(frame, meter, vram_ratio, label, palette().memory);
            let (die, rail) = if sleeping {
                (None, sensors.discrete_gpu_standby_watts)
            } else {
                (
                    sensors.discrete_gpu_die.or(gpu.driver_temperature),
                    sensors.discrete_gpu_watts,
                )
            };
            let rail_label = if sleeping { "Standby rail" } else { "Rail" };
            lines.push(Line::from(format!(
                "Prox {}   GPU {}   {rail_label} {}",
                temperature(sensors.discrete_gpu_proximity),
                temperature(die),
                watts(rail)
            )));

            let (core, memory) = if sleeping {
                (None, None)
            } else {
                (gpu.core_clock_mhz, gpu.memory_clock_mhz)
            };
            lines.push(Line::from(format!(
                "Shared {shared}   Core {}   Mem {}",
                clock(core),
                clock(memory)
            )));
            if let Some((used, total)) = gpu.vram_used_bytes.zip(gpu.vram_total_bytes) {
                lines.push(Line::from(format!(
                    "VRAM headroom {}",
                    bytes(total.saturating_sub(used))
                )));
            }

            let (load, renderer) = if sleeping {
                (None, None)
            } else {
                (gpu.utilization_percent, gpu.renderer_percent)
            };
            let percent = |metric: Option<f64>| {
                metric.map_or_else(|| "N/A".into(), |value| format!("{value:.0}%"))
            };
            lines.push(Line::from(format!(
                "GPU load {}   Renderer {}",
                percent(load),
                percent(renderer)
            )));
        } else {
            let load = match (gpu.is_active, gpu.utilization_percent) {
                (Some(false), _) => "Sleeping".into(),
                (_, Some(load)) => format!("{load:.1}% GPU load"),
                (Some(true), None) => "Awake".into(),
                _ => "GPU load unavailable".into(),
            };
            draw_meter(frame, meter, gpu.utilization_percent, load, color);

            let mut memory = format!("Shared RAM {shared}");
            if let Some(allocated) = gpu.shared_allocated_bytes {
                memory.push_str(&format!(" / {} allocated", bytes(allocated)));
            }
            lines.push(Line::from(memory));

            let mut engines = Vec::new();
            if let Some(renderer) = gpu.renderer_percent {
                engines.push(format!("Renderer {renderer:.0}%"));
            }
            if let Some(tiler) = gpu.tiler_percent {
                engines.push(format!("Tiler {tiler:.0}%"));
            }
            if engines.is_empty() {
                for (index, percent) in gpu.engine_percent.iter().enumerate() {
                    if let Some(percent) = percent {
                        engines.push(format!("Unit {index} {percent:.0}%"));
                    }
                }
            }
            if !engines.is_empty() {
                lines.push(Line::from(engines.join(" · ")));
            }

            let mut live = Vec::new();
            if let Some(frequency) = gpu.gt_frequency_mhz {
                live.push(format!("GT {frequency} MHz"));
            }
            if let Some(power) = sensors.integrated_gpu_watts {
                live.push(format!("GT rail {power:.3}W"));
            } else if let Some(power) = sensors.gt_uncore_watts {
                live.push(format!("GT + uncore {power:.1}W"));
            }
            if let Some(temperature) = sensors.integrated_gpu {
                live.push(format!("GPU {temperature:.0}°C"));
            }
            if !live.is_empty() {
                lines.push(Line::from(live.join(" · ")));
            }
        }
        if !sleeping {
            if let Some(pid) = gpu.active_process_pid {
                let submitter = gpu
                    .active_process_name
                    .as_ref()
                    .map(|name| format!("{pid} · {name}"))
                    .unwrap_or_else(|| format!("PID {pid}"));
                if details.height >= 2 {
                    let available = details.height.saturating_sub(2) as usize;
                    lines.truncate(available);
                    lines.push(Line::from(format!("Last GPU submit {submitter}")));
                }
            }
        }
        let [stats, chart] = Layout::vertical([
            Constraint::Length((lines.len() as u16).min(details.height.saturating_sub(1))),
            Constraint::Fill(1),
        ])
        .areas(details);
        frame.render_widget(Paragraph::new(lines).fg(palette().text), stats);
        draw_gpu_history(frame, chart, history);
    }

    fn render_power(
        &self,
        frame: &mut Frame,
        power: &PowerMetrics,
        cpu: &CPUMetrics,
        sensors: &SensorMetrics,
        area: Rect,
    ) {
        let [electrical, thermal] =
            Layout::horizontal([Constraint::Percentage(48), Constraint::Fill(1)]).areas(area);
        let electrical = draw_panel(frame, electrical, " Power ", palette().memory);
        let color = if cpu.is_throttled {
            palette().warning
        } else {
            palette().cpu
        };
        let thermal = draw_panel(frame, thermal, " Thermals · physical cores ", color);
        let source = match power.is_on_ac {
            Some(true) => "AC",
            Some(false) => "Battery",
            None => "N/A",
        };
        let charge = power
            .battery_percent
            .map(|p| format!("{p:.0}%"))
            .unwrap_or_else(|| "N/A".into());
        let net = power
            .battery_watts
            .map(|watts| format!("{watts:+.1}W"))
            .unwrap_or_else(|| "N/A".into());
        let adapter = power
            .adapter_watts
            .map(|watts| format!("{watts}W"))
            .unwrap_or_else(|| "N/A".into());
        let fans: Vec<_> = sensors
            .fan_rpm
            .iter()
            .flatten()
            .map(|rpm| rpm.to_string())
            .collect();
        let fans = if fans.is_empty() {
            "N/A".into()
        } else {
            format!("{} RPM", fans.join(" / "))
        };
        let cores: Vec<_> = sensors
            .core_temperatures
            .iter()
            .enumerate()
            .filter_map(|(index, &temp)| temp.map(|temp| format!("C{index} {temp:.0}°C")))
            .collect();
        let cores = if cores.is_empty() {
            "Core sensors N/A".into()
        } else {
            cores.join("  ")
        };
        let limit = if cpu.thermal_speed_limit == 0 {
            "N/A".into()
        } else {
            format!("{}%", cpu.thermal_speed_limit)
        };
        let limits = if thermal.width >= 54 {
            format!(
                "CPU limit {limit}   Fans {fans}   Prox {}",
                temperature(sensors.cpu_proximity)
            )
        } else {
            format!("Limit {limit} · Fans {fans}")
        };
        let thermal_line = if self.severe_thermal_samples > 0 {
            Line::styled(
                limits,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )
        } else {
            Line::from(limits)
        };
        let cpu_power = if sensors.cpu_package_watts.is_some() {
            format!("CPU pkg {}", watts(sensors.cpu_package_watts))
        } else {
            format!("CPU rail {}", watts(sensors.cpu_rail_watts))
        };
        let input_power = if sensors.system_watts.is_some() {
            format!("System {}", watts(sensors.system_watts))
        } else {
            format!("DC in {}", watts(sensors.dc_input_watts))
        };
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(if electrical.width < 50 {
                    format!("{source} {adapter} · {charge} · Net {net}")
                } else {
                    format!("{source} · Adapter {adapter}   Charge {charge}   Net {net}")
                }),
                Line::from(format!(
                    "{cpu_power}   {input_power}   Batt {}",
                    temperature(sensors.battery_temperature)
                )),
            ])
            .fg(palette().text),
            electrical,
        );
        frame.render_widget(
            Paragraph::new(vec![Line::from(cores), thermal_line]).fg(palette().text),
            thermal,
        );
    }

    fn render_processes(
        frame: &mut Frame,
        processes: &[ProcessInfo],
        offset: usize,
        cpu: bool,
        area: Rect,
    ) {
        let (title, color) = if cpu {
            (" Top CPU processes ", palette().cpu)
        } else {
            (" Top RAM processes ", palette().memory)
        };
        let inner = draw_panel(frame, area, title, color);
        if processes.is_empty() {
            frame.render_widget(
                Paragraph::new("Sampling processes…").fg(palette().muted),
                inner,
            );
            return;
        }
        let rows_visible = usize::from(inner.height.saturating_sub(1));
        let offset = offset.min(processes.len().saturating_sub(rows_visible));
        let rows = processes
            .iter()
            .skip(offset)
            .take(rows_visible)
            .map(|process| {
                Row::new([
                    Cell::from(process.pid.to_string()).fg(palette().muted),
                    Cell::from(format!("{:.1}", process.cpu_percent)).fg(if cpu {
                        color
                    } else {
                        palette().text
                    }),
                    Cell::from(bytes(process.memory_bytes)).fg(if cpu {
                        palette().text
                    } else {
                        color
                    }),
                    Cell::from(format!("{:.1}", process.memory_percent)).fg(palette().text),
                    Cell::from(process.name.as_str()).fg(palette().text),
                ])
            });

        let widths = [
            Constraint::Length(6),
            Constraint::Length(6),
            Constraint::Length(10),
            Constraint::Length(5),
            Constraint::Fill(1),
        ];
        let header = Row::new(["PID", "CPU%", "RSS", "RAM%", "PROCESS"]).style(
            Style::default()
                .fg(palette().text)
                .bg(palette().track)
                .add_modifier(Modifier::BOLD),
        );
        frame.render_widget(
            Table::new(rows, widths).header(header).column_spacing(1),
            inner,
        );
    }
}

fn draw_panel(
    frame: &mut Frame,
    area: Rect,
    title: impl Into<Line<'static>>,
    accent: Color,
) -> Rect {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(palette().border))
        .title_style(Style::default().fg(accent).bold())
        .title(title);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

fn draw_meter(frame: &mut Frame, area: Rect, percent: Option<f64>, label: String, accent: Color) {
    frame.render_widget(
        Meter {
            percent,
            label: &label,
            accent,
            track: palette().track,
            text: palette().text,
            ink: palette().background,
            use_color: *USE_COLOR,
        },
        area,
    );
}

fn ratio_percent(used: u64, total: u64) -> Option<f64> {
    (total > 0).then(|| 100.0 * used as f64 / total as f64)
}

fn thread_bar(percent: f64, width: usize) -> [Span<'static>; 3] {
    let filled = (percent.clamp(0.0, 100.0) * width as f64 / 100.0).round() as usize;
    let empty = if *USE_COLOR { "▮" } else { "▯" };
    [
        Span::raw(" "),
        Span::styled("▮".repeat(filled), Style::default().fg(palette().cpu)),
        Span::styled(
            empty.repeat(width - filled),
            Style::default().fg(palette().segment_track),
        ),
    ]
}

fn bottom_history_row(area: Rect) -> (Rect, Rect) {
    let [details, history] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    (details, history)
}

fn recent_samples<T: Clone + Default>(
    history: &RingBuffer<T>,
    width: usize,
) -> impl Iterator<Item = &T> {
    let count = history.len().min(width);
    let capacity = history.capacity();
    let start = (history.head + capacity - count) % capacity;
    (0..count).map(move |offset| &history.data[(start + offset) % capacity])
}

fn draw_inline_history<T: Clone + Default>(
    frame: &mut Frame,
    area: Rect,
    label: &str,
    history: &RingBuffer<T>,
    sample: impl Fn(&T) -> Option<f64>,
) {
    if area.is_empty() {
        return;
    }
    let width = usize::from(area.width).saturating_sub(label.len());
    let bars: String = recent_samples(history, width)
        .map(|value| {
            sample(value)
                .filter(|load| load.is_finite())
                .map(history_glyph)
                .unwrap_or(" ")
        })
        .collect();
    draw_history_line(frame, area, label, Span::raw(bars).fg(palette().cpu));
}

fn draw_gpu_history(frame: &mut Frame, area: Rect, history: &RingBuffer<Option<f64>>) {
    const LABEL: &str = "Load history ";
    if area.is_empty() {
        return;
    }
    let width = usize::from(area.width).saturating_sub(LABEL.len());
    let dots_per_cell = HISTORY_LEVELS.len();
    let plot_height = usize::from(area.height) * dots_per_cell;
    let heights: Vec<_> = recent_samples(history, width)
        .map(|sample| {
            sample.filter(|load| load.is_finite()).map(|load| {
                ((load.clamp(0.0, 100.0) * plot_height as f64 / 100.0).ceil() as usize).max(1)
            })
        })
        .collect();
    let padding = width - heights.len();
    let indent = " ".repeat(LABEL.len() + padding);
    let mut rows: Vec<_> = (1..usize::from(area.height))
        .rev()
        .map(|row| {
            let bars: String = heights
                .iter()
                .map(|height| {
                    let dots = height
                        .unwrap_or_default()
                        .saturating_sub(row * dots_per_cell)
                        .min(dots_per_cell);
                    match dots {
                        0 => " ",
                        _ => HISTORY_LEVELS[dots - 1],
                    }
                })
                .collect();
            Line::from(vec![
                Span::raw(indent.as_str()),
                Span::raw(bars).fg(palette().cpu),
            ])
        })
        .collect();
    let mut baseline = vec![
        Span::raw(LABEL).fg(palette().muted),
        Span::raw(HISTORY_LEVELS[0].repeat(padding)).fg(palette().segment_track),
    ];
    baseline.extend(heights.iter().map(|height| match height {
        Some(dots) => Span::raw(HISTORY_LEVELS[(*dots).min(dots_per_cell) - 1]).fg(palette().cpu),
        None => Span::raw(HISTORY_LEVELS[0]).fg(palette().segment_track),
    }));
    rows.push(Line::from(baseline));
    frame.render_widget(Paragraph::new(rows), area);
}

fn history_glyph(load: f64) -> &'static str {
    let level = (load.clamp(0.0, 100.0) * 0.04).ceil() as usize;
    HISTORY_LEVELS[level.saturating_sub(1)]
}

fn draw_history_line(frame: &mut Frame, area: Rect, label: &str, bars: Span<'_>) {
    frame.render_widget(
        Line::from(vec![Span::raw(label).fg(palette().muted), bars]),
        area,
    );
}

fn bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes}B")
    } else {
        format!("{value:.1}{}", UNITS[unit])
    }
}

fn optional_bytes(value: Option<u64>) -> String {
    value.map(bytes).unwrap_or_else(|| "N/A".into())
}

fn rate(value: Option<f64>) -> String {
    value
        .map(|value| format!("{}/s", bytes(value.round() as u64)))
        .unwrap_or_else(|| "N/A".into())
}

fn temperature(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.0}°C"))
        .unwrap_or_else(|| "N/A".into())
}

fn watts(value: Option<f64>) -> String {
    value
        .map(|watts| format!("{watts:.1}W"))
        .unwrap_or_else(|| "N/A".into())
}

fn clock(value: Option<u32>) -> String {
    value
        .map(|value| format!("{value}MHz"))
        .unwrap_or_else(|| "N/A".into())
}

fn uptime(seconds: u64) -> String {
    let (days, hours, mins) = (seconds / 86400, seconds / 3600 % 24, seconds / 60 % 60);
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn inline_history_uses_the_bottom_row_and_leaves_gaps_for_missing_samples() {
        let mut history = RingBuffer::new(5);
        for sample in [Some(0.0), Some(25.0), None, Some(50.0), Some(100.0)] {
            history.push(sample);
        }
        let mut terminal = Terminal::new(TestBackend::new(18, 6)).unwrap();
        terminal
            .draw(|frame| {
                let (_, chart) = bottom_history_row(frame.area());
                draw_inline_history(frame, chart, "Load history ", &history, |p| *p);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row: String = (0..18).map(|x| buffer[(x, 5)].symbol()).collect();
        assert_eq!(row, "Load history ⣀⣀ ⣤⣿");
        assert_eq!(buffer[(13, 4)].symbol(), " ");
    }

    #[test]
    fn dedicated_gpu_scales_history_vertically_below_the_last_submitter() {
        let mut history = RingBuffer::new(4);
        for sample in [Some(25.0), Some(100.0), None, Some(50.0), Some(0.0)] {
            history.push(sample);
        }
        let mut dashboard = Dashboard::new();
        dashboard.radeon_history = history;
        let gpu = GPUMetrics {
            name: "Radeon".into(),
            vendor: GPUVendor::AMD,
            hardware_units: None,
            is_active: Some(true),
            utilization_percent: Some(0.0),
            shared_used_bytes: None,
            shared_allocated_bytes: None,
            vram_used_bytes: None,
            vram_total_bytes: None,
            renderer_percent: None,
            tiler_percent: None,
            engine_percent: [None; 4],
            hardware_wait_ns: None,
            gt_frequency_mhz: None,
            driver_temperature: None,
            core_clock_mhz: None,
            memory_clock_mhz: None,
            active_process_pid: Some(42),
            active_process_name: None,
        };
        let mut terminal = Terminal::new(TestBackend::new(32, 16)).unwrap();
        let render = |dashboard: &Dashboard, frame: &mut Frame| {
            dashboard.render_gpu(
                frame,
                Some(&gpu),
                &SensorMetrics::default(),
                true,
                frame.area(),
            );
        };
        terminal.draw(|frame| render(&dashboard, frame)).unwrap();
        let buffer = terminal.backend().buffer();
        let row: String = (1..31).map(|x| buffer[(x, 14)].symbol()).collect();
        assert_eq!(row, format!("Load history {}⣿⣀⣿⣀", "⣀".repeat(13)));
        let submitter: String = (1..23).map(|x| buffer[(x, 9)].symbol()).collect();
        assert_eq!(submitter, "Last GPU submit PID 42");
        assert_eq!(buffer[(27, 10)].symbol(), "⣿");
        assert_eq!(buffer[(28, 14)].fg, palette().segment_track);
        assert_eq!(buffer[(29, 11)].symbol(), " ");
        assert_eq!(buffer[(29, 12)].symbol(), "⣤");
        assert_eq!(buffer[(30, 13)].symbol(), " ");
        assert_eq!(buffer[(30, 14)].fg, palette().cpu);

        dashboard.radeon_history.push(None);
        terminal.draw(|frame| render(&dashboard, frame)).unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(28, 12)].symbol(), "⣤");
        assert_eq!(buffer[(29, 14)].fg, palette().cpu);
        assert_eq!(buffer[(30, 14)].fg, palette().segment_track);
    }

    #[test]
    fn gpu_cards_keep_telemetry_and_history_in_reference_layout() {
        let mut snapshot = SystemSnapshot::default();
        snapshot.gpus.push(GPUMetrics {
            name: "Radeon Pro 560".into(),
            vendor: GPUVendor::AMD,
            hardware_units: Some(16),
            is_active: Some(true),
            utilization_percent: Some(30.0),
            shared_used_bytes: None,
            shared_allocated_bytes: None,
            vram_used_bytes: Some(1024_u64.pow(3)),
            vram_total_bytes: Some(4 * 1024_u64.pow(3)),
            renderer_percent: Some(25.0),
            tiler_percent: None,
            engine_percent: [None; 4],
            hardware_wait_ns: None,
            gt_frequency_mhz: None,
            driver_temperature: Some(54.0),
            core_clock_mhz: Some(900),
            memory_clock_mhz: Some(1270),
            active_process_pid: Some(42),
            active_process_name: None,
        });
        snapshot.gpus.push(GPUMetrics {
            name: "Intel HD Graphics 630".into(),
            vendor: GPUVendor::Intel,
            hardware_units: Some(24),
            is_active: Some(true),
            utilization_percent: Some(50.0),
            shared_used_bytes: Some(1024_u64.pow(3)),
            shared_allocated_bytes: None,
            vram_used_bytes: None,
            vram_total_bytes: None,
            renderer_percent: None,
            tiler_percent: None,
            engine_percent: [Some(50.0), None, None, None],
            hardware_wait_ns: None,
            gt_frequency_mhz: Some(350),
            driver_temperature: None,
            core_clock_mhz: None,
            memory_clock_mhz: None,
            active_process_pid: None,
            active_process_name: None,
        });
        snapshot.sensors.discrete_gpu_watts = Some(9.0);
        let dashboard = Dashboard::new();
        let mut terminal = Terminal::new(TestBackend::new(130, 40)).unwrap();
        let render = |terminal: &mut Terminal<TestBackend>, snapshot: &SystemSnapshot| {
            terminal
                .draw(|frame| dashboard.render(frame, snapshot, 0))
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
        };
        let awake = render(&mut terminal, &snapshot);
        for label in [
            "dGPU Active",
            "Radeon Pro 560 · 16 CUs",
            "4.00 GiB",
            "GPU load 30%",
            "Renderer 25%",
            "900MHz",
            "1270MHz",
            "54°C",
            "9.0W",
            "Last GPU submit PID 42",
        ] {
            assert!(awake.contains(label), "Missing {label}");
        }
        assert_eq!(awake.matches("Load history").count(), 2);

        snapshot.gpus[0].is_active = Some(false);
        snapshot.sensors.discrete_gpu_proximity = Some(48.0);
        snapshot.sensors.discrete_gpu_standby_watts = Some(0.2);
        let sleeping = render(&mut terminal, &snapshot);
        assert!(sleeping.contains("Sleeping"));
        assert!(sleeping.contains("iGPU Active"));
        let intel_start = sleeping.find("iGPU · Intel HD Graphics 630").unwrap();
        let intel_row = sleeping[..intel_start].chars().count() / 130;
        let awake_intel_start = awake.find("iGPU · Intel HD Graphics 630").unwrap();
        assert_eq!(intel_row, awake[..awake_intel_start].chars().count() / 130);
        assert_eq!(intel_row, 18);
        for label in [
            "Prox 48°C",
            "GPU N/A",
            "Standby rail 0.2W",
            "Shared N/A",
            "Core N/A   Mem N/A",
            "VRAM headroom 3.0GiB",
            "GPU load N/A   Renderer N/A",
        ] {
            assert!(sleeping.contains(label), "Missing {label}");
        }
        assert_eq!(sleeping.matches("Load history").count(), 2);
        for label in [
            "900MHz",
            "1270MHz",
            "54°C",
            "9.0W",
            "Last GPU submit PID 42",
        ] {
            assert!(!sleeping.contains(label), "Stale {label}");
        }
    }
}
