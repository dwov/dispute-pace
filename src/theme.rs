use eframe::egui;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub fn preference(self, system: Option<egui::Theme>) -> egui::ThemePreference {
        match (self, system) {
            (Self::Light, _) | (Self::System, Some(egui::Theme::Light)) => {
                egui::ThemePreference::Light
            }
            (Self::Dark, _) | (Self::System, Some(egui::Theme::Dark)) => {
                egui::ThemePreference::Dark
            }
            (Self::System, None) => egui::ThemePreference::System,
        }
    }
}

#[derive(Default)]
pub struct ThemeMonitor {
    last_check: Option<Instant>,
    last_preference: Option<egui::ThemePreference>,
}

impl ThemeMonitor {
    pub fn refresh(&mut self, ctx: &egui::Context, choice: ThemeChoice, force: bool) {
        if !force
            && self
                .last_check
                .is_some_and(|last| last.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.last_check = Some(Instant::now());
        let system = if choice == ThemeChoice::System {
            windows_theme()
        } else {
            None
        };
        let preference = choice.preference(system);
        if force || self.last_preference != Some(preference) {
            self.last_preference = Some(preference);
            ctx.set_theme(preference);
            let native_theme = match preference {
                egui::ThemePreference::System => egui::SystemTheme::SystemDefault,
                egui::ThemePreference::Light => egui::SystemTheme::Light,
                egui::ThemePreference::Dark => egui::SystemTheme::Dark,
            };
            ctx.send_viewport_cmd_to(
                egui::ViewportId::ROOT,
                egui::ViewportCommand::SetTheme(native_theme),
            );
            if ctx.viewport_id() != egui::ViewportId::ROOT {
                ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(native_theme));
            }
        }
    }
}

#[cfg(windows)]
fn windows_theme() -> Option<egui::Theme> {
    use std::ffi::c_void;
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            key: isize,
            subkey: *const u16,
            value: *const u16,
            flags: u32,
            value_type: *mut u32,
            data: *mut c_void,
            size: *mut u32,
        ) -> i32;
    }
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut light = 0_u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // HKEY_CURRENT_USER and RRF_RT_REG_DWORD. The DWORD buffer and UTF-16 strings remain valid during this synchronous read.
    let status = unsafe {
        RegGetValueW(
            0x80000001_u32 as i32 as isize,
            subkey.as_ptr(),
            value.as_ptr(),
            0x10,
            std::ptr::null_mut(),
            (&mut light as *mut u32).cast(),
            &mut size,
        )
    };
    (status == 0 && size == 4).then_some(if light == 0 {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    })
}

#[cfg(not(windows))]
fn windows_theme() -> Option<egui::Theme> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_theme_choice_overrides_system_and_system_follows_changes() {
        assert_eq!(
            ThemeChoice::Light.preference(Some(egui::Theme::Dark)),
            egui::ThemePreference::Light
        );
        assert_eq!(
            ThemeChoice::Dark.preference(Some(egui::Theme::Light)),
            egui::ThemePreference::Dark
        );
        assert_eq!(
            ThemeChoice::System.preference(Some(egui::Theme::Light)),
            egui::ThemePreference::Light
        );
        assert_eq!(
            ThemeChoice::System.preference(Some(egui::Theme::Dark)),
            egui::ThemePreference::Dark
        );
        assert_eq!(
            ThemeChoice::System.preference(None),
            egui::ThemePreference::System
        );
    }
}
