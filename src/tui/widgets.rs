use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};

pub struct Meter<'a> {
    pub percent: Option<f64>,
    pub label: &'a str,
    pub accent: Color,
    pub track: Color,
    pub text: Color,
    pub ink: Color,
    pub use_color: bool,
}

impl Widget for Meter<'_> {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let ratio = self
            .percent
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 100.0)
            / 100.0;
        let filled = (ratio * f64::from(area.width)).round() as u16;

        for y in area.top()..area.bottom() {
            for x in 0..area.width {
                let (fg, bg) = if x < filled {
                    (self.ink, self.accent)
                } else {
                    (self.text, self.track)
                };
                let cell = &mut buffer[(area.left() + x, y)];
                cell.reset();
                if self.use_color {
                    cell.set_style(Style::default().fg(fg).bg(bg));
                } else if x < filled {
                    cell.set_char('█');
                }
            }
        }
        let labels = self.label.lines().rev().take(usize::from(area.height));
        let label_count = labels.clone().count() as u16;
        let last_row = area.top() + area.height / 2 + label_count.saturating_sub(1) / 2;
        for (offset, label) in labels.enumerate() {
            let width = u16::try_from(label.chars().count())
                .unwrap_or(u16::MAX)
                .min(area.width);
            let start = area.left() + (area.width - width) / 2;
            for (index, character) in label.chars().take(usize::from(width)).enumerate() {
                buffer[(start + index as u16, last_row - offset as u16)].set_char(character);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_repaints_every_cell_after_load_drops() {
        let area = Rect::new(0, 0, 12, 3);
        let mut buffer = Buffer::empty(area);
        let render = |percent, label, buffer: &mut Buffer| {
            Meter {
                percent,
                label,
                accent: Color::Indexed(81),
                track: Color::Indexed(236),
                text: Color::Indexed(253),
                ink: Color::Indexed(233),
                use_color: true,
            }
            .render(area, buffer)
        };
        render(Some(100.0), "100%", &mut buffer);
        assert_eq!(buffer[(11, 2)].bg, Color::Indexed(81));
        render(Some(50.0), "50%", &mut buffer);
        assert_eq!(buffer[(5, 1)].fg, Color::Indexed(233));
        assert_eq!(buffer[(6, 1)].fg, Color::Indexed(253));
        render(None, "Sleeping\nVRAM 0%", &mut buffer);
        assert!(buffer
            .content()
            .iter()
            .all(|cell| cell.bg == Color::Indexed(236)));
        assert_eq!(buffer[(11, 2)].symbol(), " ");
        assert_eq!(buffer[(2, 0)].symbol(), "S");
        assert_eq!(buffer[(2, 1)].symbol(), "V");
        render(Some(50.0), "VRAM 50%", &mut buffer);
        assert_eq!(buffer[(2, 0)].symbol(), " ");
        assert_eq!(buffer[(2, 1)].symbol(), "V");
    }
    #[test]
    fn monochrome_meter_keeps_the_fill_visible() {
        let area = Rect::new(0, 0, 12, 1);
        let mut buffer = Buffer::empty(area);
        Meter {
            percent: Some(75.0),
            label: "75%",
            accent: Color::Indexed(81),
            track: Color::Indexed(236),
            text: Color::Indexed(253),
            ink: Color::Indexed(233),
            use_color: false,
        }
        .render(area, &mut buffer);
        assert_eq!(buffer[(0, 0)].symbol(), "█");
        assert_eq!(buffer[(8, 0)].symbol(), "█");
        assert_eq!(buffer[(9, 0)].symbol(), " ");
        assert_eq!(buffer[(4, 0)].symbol(), "7");
    }
}
