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

#[derive(Debug)]
enum CheckResult {
    Available(Version),
    Current,
    Unavailable,
}

fn fetch_update() -> Option<CheckResult> {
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
    Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name),
    )
    .ok()?;
    Some(
        match newer_version(&release.tag_name, env!("CARGO_PKG_VERSION")) {
            Some(version) => CheckResult::Available(version),
            None => CheckResult::Current,
        },
    )
}

#[derive(Default)]
pub struct UpdateCheck {
    pending: Option<Receiver<CheckResult>>,
    manual: bool,
    notice: Option<(CheckResult, Instant)>,
}

impl UpdateCheck {
    pub fn start(ctx: &egui::Context) -> Self {
        let mut check = Self::default();
        check.begin(ctx, false);
        check
    }

    pub fn checking(&self) -> bool {
        self.pending.is_some()
    }

    pub fn check(&mut self, ctx: &egui::Context) {
        self.begin(ctx, true);
    }

    fn begin(&mut self, ctx: &egui::Context, manual: bool) {
        self.manual |= manual;
        if self.pending.is_some() {
            return;
        }
        self.notice = None;
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(fetch_update().unwrap_or(CheckResult::Unavailable));
            ctx.request_repaint();
        });
        self.pending = Some(receiver);
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = &self.pending {
            match receiver.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    if self.manual || matches!(result, CheckResult::Available(_)) {
                        self.notice = Some((result, Instant::now()));
                    }
                    self.manual = false;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    if self.manual {
                        self.notice = Some((CheckResult::Unavailable, Instant::now()));
                    }
                    self.manual = false;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let Some((result, shown_at)) = &self.notice else {
            return;
        };
        let remaining = NOTICE_DURATION.saturating_sub(shown_at.elapsed());
        if remaining.is_zero() {
            self.notice = None;
            return;
        }
        let mut open = true;
        let mut download = false;
        egui::Window::new(match result {
            CheckResult::Available(_) => "Update available",
            CheckResult::Current => "Up to date",
            CheckResult::Unavailable => "Update check failed",
        })
        .id(egui::Id::new("release-update"))
        .anchor(egui::Align2::RIGHT_TOP, [-8.0, 8.0])
        .default_width(220.0)
        .max_width(228.0)
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_max_width(228.0);
            match result {
                CheckResult::Available(version) => {
                    ui.label(format!("Dispute Pace v{version} is available."));
                    if ui.button("Download update").clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(RELEASES_URL));
                        download = true;
                    }
                }
                CheckResult::Current => {
                    ui.label("You're running the latest version.");
                }
                CheckResult::Unavailable => {
                    ui.label("Couldn't reach GitHub. Try again later.");
                }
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
        sender
            .send(CheckResult::Available(Version::new(1, 0, 0)))
            .unwrap();
        let mut update = UpdateCheck {
            pending: Some(receiver),
            manual: false,
            notice: None,
        };
        let _ = ctx.run(egui::RawInput::default(), |ctx| update.show(ctx));
        assert!(update.pending.is_none());
        let (_, shown_at) = update.notice.as_mut().unwrap();
        *shown_at -= NOTICE_DURATION;
        let _ = ctx.run(egui::RawInput::default(), |ctx| update.show(ctx));
        assert!(update.notice.is_none());
    }

    #[test]
    fn manual_check_reports_up_to_date_and_startup_stays_quiet() {
        for manual in [true, false] {
            let ctx = egui::Context::default();
            let (sender, receiver) = mpsc::channel();
            sender.send(CheckResult::Current).unwrap();
            let mut update = UpdateCheck {
                pending: Some(receiver),
                manual,
                notice: None,
            };
            let _ = ctx.run(egui::RawInput::default(), |ctx| update.show(ctx));
            assert_eq!(update.notice.is_some(), manual);
            assert!(!update.checking());
        }
    }
}
