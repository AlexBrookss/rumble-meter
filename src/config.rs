use std::fs;
use std::path::Path;

const DEFAULT_INI: &str = "\
; rumble-meter - shows the game's rumble on screen (mod for MiniXS / larp and Vodka)
; Changes apply the next time the game starts.

; enabled = off turns the mod off without removing the DLL.
enabled = on

; Key that shows/hides the meter.
; F1..F24, A..Z, 0..9, Numpad0..Numpad9, Insert, Delete, Home, End,
; PageUp, PageDown, Tab, Space, Enter, Backspace, CapsLock, ScrollLock, Pause
key = F9

; toggle: the key shows the meter and hides it again.
; auto:   the meter shows itself while the pad rumbles; the key turns the
;         whole meter on and off.
mode = toggle

; Window opacity, 80..255.
alpha = 235

; Distance from the screen corner, in pixels at 1080p (scaled on bigger screens).
margin = 36

; toggle mode only: show the meter at start.
start_visible = on

; off: the meter hides while another program is in front (the game's own
;      window counts as the game, so it stays up while playing).
; on:  the meter stays up even then (e.g. on a second monitor).
any_window = off

; Extra lines in rumble-meter.log.
debug = off
";

pub struct Config {
    pub enabled: bool,
    pub key: i32,
    pub key_name: String,
    pub auto: bool,
    pub alpha: u8,
    pub margin: i32,
    pub start_visible: bool,
    #[allow(dead_code)]
    pub debug: bool,
    pub any_window: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            key: 0x78, // F9
            key_name: "F9".to_string(),
            auto: false,
            alpha: 235,
            margin: 36,
            start_visible: true,
            debug: false,
            any_window: false,
        }
    }
}

pub fn load(dir: &Path) -> Config {
    let path = dir.join("rumble-meter.ini");
    if !path.is_file() {
        let _ = fs::write(&path, DEFAULT_INI);
    }

    let mut cfg = Config::default();
    let Ok(text) = fs::read_to_string(&path) else {
        return cfg;
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        // Allow "key = F9 ; comment" as well as comments on their own line.
        let value = value.split(';').next().unwrap_or("").trim();
        let on = matches!(
            value.to_ascii_lowercase().as_str(),
            "1" | "on" | "yes" | "true"
        );

        match key.as_str() {
            "enabled" => cfg.enabled = on,
            "key" => {
                if let Some(vk) = parse_key(value) {
                    cfg.key = vk;
                    cfg.key_name = value.to_string();
                }
            }
            "mode" => cfg.auto = value.eq_ignore_ascii_case("auto"),
            "alpha" => {
                if let Ok(alpha) = value.parse::<u8>() {
                    cfg.alpha = alpha.max(80);
                }
            }
            "margin" => {
                if let Ok(margin) = value.parse::<i32>() {
                    cfg.margin = margin.clamp(0, 400);
                }
            }
            "start_visible" => cfg.start_visible = on,
            "any_window" => cfg.any_window = on,
            "debug" => cfg.debug = on,
            _ => {}
        }
    }

    cfg
}

fn parse_key(text: &str) -> Option<i32> {
    let up = text.trim().to_ascii_uppercase();
    if up.is_empty() {
        return None;
    }

    if let Some(rest) = up.strip_prefix('F') {
        if let Ok(n) = rest.parse::<i32>() {
            if (1..=24).contains(&n) {
                return Some(0x70 + n - 1);
            }
        }
    }
    if let Some(rest) = up.strip_prefix("NUMPAD") {
        if let Ok(n) = rest.parse::<i32>() {
            if (0..=9).contains(&n) {
                return Some(0x60 + n);
            }
        }
    }

    let named = match up.as_str() {
        "INSERT" => 0x2D,
        "DELETE" => 0x2E,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PAGE UP" => 0x21,
        "PAGEDOWN" | "PAGE DOWN" => 0x22,
        "TAB" => 0x09,
        "SPACE" => 0x20,
        "ENTER" | "RETURN" => 0x0D,
        "BACKSPACE" => 0x08,
        "CAPSLOCK" | "CAPS LOCK" => 0x14,
        "SCROLLLOCK" | "SCROLL LOCK" => 0x91,
        "PAUSE" => 0x13,
        _ => 0,
    };
    if named != 0 {
        return Some(named);
    }

    let bytes = up.as_bytes();
    if bytes.len() == 1 && (bytes[0].is_ascii_uppercase() || bytes[0].is_ascii_digit()) {
        return Some(bytes[0] as i32);
    }
    None
}
