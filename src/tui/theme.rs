use crate::ffi::{core_foundation::*, guards::CFGuard};
use ratatui::style::Color;
use std::sync::LazyLock;

pub(crate) struct Palette {
    pub background: Color,
    pub text: Color,
    pub muted: Color,
    pub border: Color,
    pub track: Color,
    pub segment_track: Color,
    pub cpu: Color,
    pub memory: Color,
    pub gpu: Color,
    pub warning: Color,
    pub critical: Color,
}

const DARK: Palette = Palette {
    background: Color::Indexed(233),
    text: Color::Indexed(253),
    muted: Color::Indexed(248),
    border: Color::Indexed(67),
    track: Color::Indexed(236),
    segment_track: Color::Indexed(239),
    cpu: Color::Indexed(80),
    memory: Color::Indexed(110),
    gpu: Color::Indexed(81),
    warning: Color::Indexed(215),
    critical: Color::LightRed,
};

const LIGHT: Palette = Palette {
    background: Color::Indexed(255),
    text: Color::Indexed(235),
    muted: Color::Indexed(240),
    border: Color::Indexed(67),
    track: Color::Indexed(252),
    segment_track: Color::Indexed(249),
    cpu: Color::Indexed(24),
    memory: Color::Indexed(25),
    gpu: Color::Indexed(23),
    warning: Color::Indexed(94),
    critical: Color::Indexed(124),
};

pub(crate) static PALETTE: LazyLock<Palette> = LazyLock::new(|| {
    let terminal_colors = std::env::var("COLORFGBG").ok();
    if terminal_colors
        .as_deref()
        .and_then(terminal_uses_light_background)
        .unwrap_or_else(|| !system_uses_dark_appearance())
    {
        LIGHT
    } else {
        DARK
    }
});

fn terminal_uses_light_background(colors: &str) -> Option<bool> {
    match colors.rsplit(';').next()?.parse::<u8>().ok()? {
        0..=6 | 8 => Some(false),
        7 | 9..=15 => Some(true),
        _ => None,
    }
}

fn system_uses_dark_appearance() -> bool {
    unsafe {
        let key = CFGuard::new(CFStringCreateWithCString(
            kCFAllocatorDefault,
            c"AppleInterfaceStyle".as_ptr(),
            kCFStringEncodingUTF8,
        ));
        let dark = CFGuard::new(CFStringCreateWithCString(
            kCFAllocatorDefault,
            c"Dark".as_ptr(),
            kCFStringEncodingUTF8,
        ));
        if key.is_null() || dark.is_null() {
            return false;
        }
        let appearance = CFGuard::new(CFPreferencesCopyValue(
            key.as_ptr(),
            kCFPreferencesAnyApplication,
            kCFPreferencesCurrentUser,
            kCFPreferencesAnyHost,
        ));
        !appearance.is_null() && CFEqual(appearance.as_ptr(), dark.as_ptr())
    }
}
