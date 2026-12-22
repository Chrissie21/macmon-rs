use crate::ffi::{cf_dict_get_string, parse_property_list};
use ratatui::style::Color;
use std::ffi::{CStr, OsStr};
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::{ffi::OsStrExt, fs::OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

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

static LIGHT_MODE: AtomicBool = AtomicBool::new(false);

pub(crate) fn palette() -> &'static Palette {
    if LIGHT_MODE.load(Ordering::Relaxed) {
        &LIGHT
    } else {
        &DARK
    }
}

pub(crate) struct Theme {
    preferences: Option<PathBuf>,
    terminal_light: Option<bool>,
    next_check: Instant,
}

impl Theme {
    pub(crate) fn new() -> Self {
        let effective_uid = unsafe { libc::geteuid() };
        let sudo_uid = std::env::var("SUDO_UID").ok();
        let uid = preferences_uid(effective_uid, sudo_uid.as_deref());
        Self {
            preferences: user_preferences(uid),
            terminal_light: std::env::var("COLORFGBG")
                .ok()
                .as_deref()
                .and_then(terminal_uses_light_background),
            next_check: Instant::now(),
        }
    }

    pub(crate) fn refresh(&mut self) -> bool {
        let now = Instant::now();
        if now < self.next_check {
            return false;
        }
        self.next_check = now + Duration::from_secs(1);
        let light = self
            .preferences
            .as_deref()
            .and_then(preferences_use_light)
            .or(self.terminal_light)
            .unwrap_or(true);
        LIGHT_MODE.swap(light, Ordering::Relaxed) != light
    }
}

fn preferences_uid(effective_uid: libc::uid_t, sudo_uid: Option<&str>) -> libc::uid_t {
    // sudo's own HOME and current-user preferences describe root.
    if effective_uid == 0 {
        sudo_uid
            .and_then(|uid| uid.parse().ok())
            .unwrap_or(effective_uid)
    } else {
        effective_uid
    }
}

fn terminal_uses_light_background(colors: &str) -> Option<bool> {
    match colors.rsplit(';').next()?.parse::<u8>().ok()? {
        0..=6 | 8 => Some(false),
        7 | 9..=15 => Some(true),
        _ => None,
    }
}

fn user_preferences(uid: libc::uid_t) -> Option<PathBuf> {
    let mut passwd = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut result = std::ptr::null_mut();
    let mut buffer = [0; 16 * 1024];
    let status = unsafe {
        libc::getpwuid_r(
            uid,
            passwd.as_mut_ptr(),
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut result,
        )
    };
    if status != 0 || result.is_null() {
        return None;
    }
    let home = unsafe { (*result).pw_dir };
    if home.is_null() {
        return None;
    }
    let home = unsafe { CStr::from_ptr(home) };
    let home = Path::new(OsStr::from_bytes(home.to_bytes()));
    home.is_absolute()
        .then(|| home.join("Library/Preferences/.GlobalPreferences.plist"))
}

fn preferences_use_light(path: &Path) -> Option<bool> {
    // Only read a regular preferences file, including when running under sudo.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    const MAX_PREFS_BYTES: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    if file
        .take(MAX_PREFS_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()? as u64
        > MAX_PREFS_BYTES
    {
        return None;
    }
    plist_uses_light(&bytes)
}

fn plist_uses_light(bytes: &[u8]) -> Option<bool> {
    let preferences = parse_property_list(bytes)?;
    let style = unsafe { cf_dict_get_string(*preferences, "AppleInterfaceStyle") };
    Some(style.as_deref() != Some("Dark"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sudo_uses_the_invoking_users_preferences() {
        assert_eq!(preferences_uid(0, Some("501")), 501);
        assert_eq!(preferences_uid(502, Some("501")), 502);
        assert_eq!(preferences_uid(0, Some("invalid")), 0);
    }

    #[test]
    fn macos_appearance_handles_dark_and_the_light_default() {
        assert_eq!(
            plist_uses_light(
                b"<plist><dict><key>AppleInterfaceStyle</key><string>Dark</string></dict></plist>"
            ),
            Some(false)
        );
        assert_eq!(plist_uses_light(b"<plist><dict/></plist>"), Some(true));
        assert_eq!(plist_uses_light(b""), None);
    }
}
