//! Akzentfarbe und Fenstermaterial des Betriebssystems.

use tauri::{Theme, WebviewWindow};

/// Akzentfarbe aus den Systemeinstellungen als "#rrggbb".
pub fn accent_color() -> Option<String> {
    #[cfg(windows)]
    {
        let out = crate::tex::command(std::path::Path::new("reg"))
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\DWM",
                "/v",
                "AccentColor",
            ])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let hex = text.split_whitespace().last()?.strip_prefix("0x")?;
        // Gespeichert als AABBGGRR.
        let value = u32::from_str_radix(hex, 16).ok()?;
        Some(format!(
            "#{:02x}{:02x}{:02x}",
            value & 0xff,
            (value >> 8) & 0xff,
            (value >> 16) & 0xff
        ))
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleAccentColor"])
            .output()
            .ok()?;
        // Ohne Eintrag ist Blau (bzw. "Mehrfarbig") gewählt.
        let color = match String::from_utf8_lossy(&out.stdout).trim() {
            "-1" => "#8e8e93",
            "0" => "#e0383e",
            "1" => "#f7821b",
            "2" => "#e8b000",
            "3" => "#62ba46",
            "5" => "#953d96",
            "6" => "#f74f9e",
            _ => "#007aff",
        };
        Some(color.to_string())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

/// Mica bzw. Vibrancy. Liefert false, wenn das System das nicht kann (z. B. Windows 10).
#[allow(unused_variables)]
pub fn apply_material(window: &WebviewWindow, theme: Option<Theme>) -> bool {
    #[cfg(windows)]
    {
        let dark = theme.map(|t| t == Theme::Dark);
        window_vibrancy::apply_mica(window, dark).is_ok()
    }
    #[cfg(target_os = "macos")]
    {
        use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial};
        apply_vibrancy(window, NSVisualEffectMaterial::Sidebar, None, None).is_ok()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}
