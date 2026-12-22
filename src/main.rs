mod app;
mod ffi;
mod telemetry;
mod tui;

use anyhow::Result;
use clap::Parser;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::Terminal;
use std::io;
use std::time::Duration;

use crate::app::App;
use crate::telemetry::{powermetrics::PowerMetricsReader, TelemetryEngine};
use crate::tui::theme::Theme;

#[derive(Parser, Debug)]
#[command(name = "macmon", version, about = "Native macOS Resource Monitor TUI")]
struct Args {
    /// Refresh interval in milliseconds
    #[arg(short, long, default_value = "1000")]
    interval: u64,

    /// Minimum refresh interval
    #[arg(long, default_value = "250")]
    min_interval: u64,
}

fn main() -> Result<()> {
    let args = Args::parse();

    let interval = args.interval.max(args.min_interval).max(1);

    let mut telemetry = TelemetryEngine::new(interval)?;
    let powermetrics = PowerMetricsReader::start(interval);
    if let Some(reader) = &powermetrics {
        telemetry.set_powermetrics(reader);
    }
    let samples = telemetry.start();

    enable_raw_mode()?;
    let mut stdout = io::BufWriter::new(io::stdout());
    execute!(stdout, EnterAlternateScreen)?;
    let backend = ratatui::backend::CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(samples);

    let res = run_app(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    res
}

fn run_app<B: ratatui::backend::Backend>(terminal: &mut Terminal<B>, app: &mut App) -> Result<()> {
    let mut redraw = true;
    let mut theme = Theme::new();
    loop {
        let changed = app.poll_snapshot();
        let theme_changed = theme.refresh();
        if redraw || changed || theme_changed {
            terminal.draw(|frame| app.render(frame))?;
        }
        redraw = false;

        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        match event::read()? {
            Event::Resize(..) => redraw = true,
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        return Ok(())
                    }
                    KeyCode::Char('r') => app.reset_history(),
                    KeyCode::Char('h') => app.toggle_help(),
                    KeyCode::Up => app.scroll(-1),
                    KeyCode::Down => app.scroll(1),
                    KeyCode::PageUp => app.scroll(isize::MIN),
                    KeyCode::PageDown => app.scroll(isize::MAX),
                    _ => continue,
                }
                redraw = true;
            }
            _ => (),
        }
    }
}
