use eframe::egui;
use semver::Version;
use serde::Deserialize;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const RELEASES_URL: &str = "https://github.com/dwov/dispute-pace/releases";
const API_URL: &str = "https://api.github.com/repos/dwov/dispute-pace/releases/latest";
const NOTICE_DURATION: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

fn newer_version(tag: &str, installed: &str) -> Option<Version> {
    let latest = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    let installed = Version::parse(installed).ok()?;
    (latest.pre.is_empty() && latest.cmp_precedence(&installed).is_gt()).then_some(latest)
}

fn fetch_update() -> Option<Version> {
    let release = reqwest::blocking::Client::builder()
        .user_agent(concat!("Dispute-Pace/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(8))
        .build()
        .ok()?
        .get(API_URL)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json::<Release>()
        .ok()?;
    newer_version(&release.tag_name, env!("CARGO_PKG_VERSION"))
}

#[derive(Default)]
pub struct UpdateCheck {
    pending: Option<Receiver<Option<Version>>>,
    notice: Option<(Version, Instant)>,
}

impl UpdateCheck {
    pub fn start(ctx: &egui::Context) -> Self {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(fetch_update());
            ctx.request_repaint();
        });
        Self {
            pending: Some(receiver),
            notice: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = &self.pending {
            match receiver.try_recv() {
                Ok(version) => {
                    self.pending = None;
                    self.notice = version.map(|version| (version, Instant::now()));
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let Some((version, shown_at)) = &self.notice else {
            return;
        };
        let remaining = NOTICE_DURATION.saturating_sub(shown_at.elapsed());
        if remaining.is_zero() {
            self.notice = None;
            return;
        }
        let mut open = true;
        let mut download = false;
        egui::Window::new("Update available")
            .id(egui::Id::new("release-update"))
            .anchor(egui::Align2::RIGHT_TOP, [-8.0, 8.0])
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(format!("Dispute Pace v{version} is available."));
                if ui.button("Download update").clicked() {
                    ctx.open_url(egui::OpenUrl::new_tab(RELEASES_URL));
                    download = true;
                }
            });
        if !open || download {
            self.notice = None;
        } else {
            ctx.request_repaint_after(remaining);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_stable_versions_trigger_an_update() {
        assert!(newer_version("v0.1.10", "0.1.9").is_some());
        assert!(newer_version("v0.1.9", "0.1.10").is_none());
        assert!(newer_version("v0.1.1", "0.1.1").is_none());
        assert!(newer_version("v1.0.0-beta.1", "0.1.1").is_none());
        assert!(newer_version("invalid", "0.1.1").is_none());
    }

    #[test]
    fn notice_expires_without_another_release_check() {
        let ctx = egui::Context::default();
        let (sender, receiver) = mpsc::channel();
        sender.send(Some(Version::new(1, 0, 0))).unwrap();
        let mut update = UpdateCheck {
            pending: Some(receiver),
            notice: None,
        };
        let _ = ctx.run(egui::RawInput::default(), |ctx| update.show(ctx));
        assert!(update.pending.is_none());
        let (_, shown_at) = update.notice.as_mut().unwrap();
        *shown_at -= NOTICE_DURATION;
        let _ = ctx.run(egui::RawInput::default(), |ctx| update.show(ctx));
        assert!(update.notice.is_none());
    }
}
