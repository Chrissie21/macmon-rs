use crate::telemetry::types::SystemSnapshot;
use crate::tui::{dashboard::Dashboard, theme::palette};
use arc_swap::ArcSwap;
use ratatui::{
    layout::Rect,
    style::Style,
    widgets::{Block, Clear, Paragraph, Wrap},
    Frame,
};
use std::sync::Arc;

pub struct App {
    samples: Arc<ArcSwap<SystemSnapshot>>,
    snapshot: Arc<SystemSnapshot>,
    dashboard: Dashboard,
    show_help: bool,
    scroll_offset: usize,
    process_rows: usize,
}

impl App {
    pub fn new(samples: Arc<ArcSwap<SystemSnapshot>>) -> Self {
        let snapshot = samples.load_full();
        let mut dashboard = Dashboard::new();
        if snapshot.memory.total_bytes > 0 {
            dashboard.update_history(&snapshot);
        }
        Self {
            samples,
            snapshot,
            dashboard,
            show_help: false,
            scroll_offset: 0,
            process_rows: 0,
        }
    }

    pub fn poll_snapshot(&mut self) -> bool {
        let sample = self.samples.load();
        if Arc::ptr_eq(&sample, &self.snapshot) {
            return false;
        }
        self.dashboard.update_history(&sample);
        self.snapshot = Arc::clone(&sample);
        true
    }

    pub fn render(&mut self, frame: &mut Frame) {
        self.process_rows = Dashboard::process_rows(frame.area().height);
        self.scroll(0);
        self.dashboard
            .render(frame, &self.snapshot, self.scroll_offset);

        if self.show_help {
            let area = frame.area();
            let width = area.width.min(58);
            let height = area.height.min(10);
            let popup = Rect::new(
                area.x + (area.width - width) / 2,
                area.y + (area.height - height) / 2,
                width,
                height,
            );
            frame.render_widget(Clear, popup);
            frame.render_widget(
                Paragraph::new(
                    "q / Esc  Quit\n↑ / ↓    Scroll both process rankings\nPgUp/Dn  First / last rows\nr        Reset chart history\nh        Close help",
                )
                .block(Block::bordered().title(" Keyboard shortcuts "))
                .style(Style::default().fg(palette().text).bg(palette().background))
                .wrap(Wrap { trim: false }),
                popup,
            );
        }
    }

    pub fn reset_history(&mut self) {
        self.dashboard.reset_history();
    }

    pub fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
    }

    pub fn scroll(&mut self, delta: isize) {
        let length = self
            .snapshot
            .top_cpu_processes
            .len()
            .max(self.snapshot.top_mem_processes.len());
        self.scroll_offset = self
            .scroll_offset
            .saturating_add_signed(delta)
            .min(length.saturating_sub(self.process_rows.max(1)));
    }
}
