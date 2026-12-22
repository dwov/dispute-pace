#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

mod theme;
mod updates;

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Session {
    rate: u32,
    hours: u32,
    minutes: u32,
    elapsed_ms: u64,
    completed: u32,
    started: bool,
    always_on_top: bool,
    finish_sound: bool,
    theme: theme::ThemeChoice,
    compact: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            rate: 30,
            hours: 7,
            minutes: 0,
            elapsed_ms: 0,
            completed: 0,
            started: false,
            always_on_top: false,
            finish_sound: true,
            theme: theme::ThemeChoice::System,
            compact: false,
        }
    }
}

impl Session {
    fn duration_ms(&self) -> u64 {
        (self.hours as u64 * 60 + self.minutes as u64) * 60_000
    }
    fn expected(&self) -> u64 {
        self.elapsed_ms * self.rate as u64 / 3_600_000
    }
    fn target(&self) -> u64 {
        self.duration_ms() * self.rate as u64 / 3_600_000
    }
    fn balance(&self) -> i64 {
        self.expected() as i64 - self.completed as i64
    }
    fn finished(&self) -> bool {
        self.started && self.elapsed_ms >= self.duration_ms()
    }
    /// Returns true only on the transition into a completed shift.
    fn advance(&mut self, ms: u64) -> bool {
        let was_finished = self.finished();
        self.elapsed_ms = self.elapsed_ms.saturating_add(ms).min(self.duration_ms());
        !was_finished && self.finished()
    }
    fn next_ms(&self) -> u64 {
        let boundary = ((self.expected() + 1) * 3_600_000).div_ceil(self.rate as u64);
        boundary.saturating_sub(self.elapsed_ms)
    }
    fn sanitize(&mut self) {
        self.rate = self.rate.clamp(1, 600);
        self.hours = self.hours.min(24);
        self.minutes = self.minutes.min(59);
        self.elapsed_ms = self.elapsed_ms.min(self.duration_ms());
        self.compact &= self.started;
    }
}

struct Palette {
    panel: Color32,
    card: Color32,
    muted: Color32,
    accent: Color32,
    behind: Color32,
    action_fill: Color32,
    action_text: Color32,
}

impl Palette {
    fn for_theme(theme: egui::Theme) -> Self {
        match theme {
            egui::Theme::Dark => Self {
                panel: Color32::BLACK,
                card: Color32::from_gray(12),
                muted: Color32::from_gray(170),
                accent: Color32::from_rgb(255, 179, 199),
                behind: Color32::from_rgb(242, 183, 132),
                action_fill: Color32::from_rgb(255, 179, 199),
                action_text: Color32::from_rgb(42, 23, 31),
            },
            egui::Theme::Light => Self {
                panel: Color32::from_rgb(255, 250, 252),
                card: Color32::from_rgb(249, 235, 241),
                muted: Color32::from_rgb(95, 73, 85),
                accent: Color32::from_rgb(150, 39, 82),
                behind: Color32::from_rgb(150, 73, 21),
                action_fill: Color32::from_rgb(255, 179, 199),
                action_text: Color32::from_rgb(42, 23, 31),
            },
        }
    }
}

fn configure_themes(ctx: &egui::Context) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let palette = Palette::for_theme(theme);
        let mut style = theme.default_style();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.visuals.panel_fill = palette.panel;
        style.visuals.window_fill = palette.card;
        style.visuals.selection.bg_fill = palette.action_fill;
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, palette.action_text);
        for widget in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
        ] {
            widget.corner_radius = egui::CornerRadius::same(8);
            widget.bg_stroke = egui::Stroke::NONE;
        }
        if theme == egui::Theme::Dark {
            style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(235);
            style.visuals.extreme_bg_color = Color32::from_gray(24);
            style.visuals.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_gray(32));
            for (widget, gray) in [
                (&mut style.visuals.widgets.inactive, 20),
                (&mut style.visuals.widgets.hovered, 33),
                (&mut style.visuals.widgets.active, 45),
            ] {
                widget.weak_bg_fill = Color32::from_gray(gray);
                widget.bg_fill = Color32::from_gray(gray);
            }
        }
        ctx.set_style_of(theme, style);
    }
    ctx.set_theme(egui::ThemePreference::System);
}

struct PaceApp {
    session: Session,
    running: bool,
    last_tick: Instant,
    confirm_reset: bool,
    celebration: Option<Celebration>,
    updates: updates::UpdateCheck,
    theme_monitor: theme::ThemeMonitor,
    compact_settings_open: bool,
}

impl PaceApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_themes(&cc.egui_ctx);
        // Apply the compact dimensions even when an older version saved a larger window.
        let mut session: Session = cc
            .storage
            .and_then(|s| eframe::get_value(s, "session"))
            .unwrap_or_default();
        session.sanitize();
        fit_viewport(&cc.egui_ctx, session.started, session.compact);
        cc.egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                if session.always_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                },
            ));
        let mut theme_monitor = theme::ThemeMonitor::default();
        theme_monitor.refresh(&cc.egui_ctx, session.theme, true);
        Self {
            session,
            running: false,
            last_tick: Instant::now(),
            confirm_reset: false,
            celebration: None,
            updates: updates::UpdateCheck::start(&cc.egui_ctx),
            theme_monitor,
            compact_settings_open: false,
        }
    }

    fn tick(&mut self) -> bool {
        let now = Instant::now();
        let mut just_finished = false;
        if self.running {
            let delta = now.duration_since(self.last_tick);
            just_finished = self.session.advance(delta.as_millis() as u64);
            // Keep sub-millisecond remainder instead of losing it at every frame.
            self.last_tick += Duration::from_millis(delta.as_millis() as u64);
            if self.session.finished() {
                self.running = false;
            }
        } else {
            self.last_tick = now;
        }
        just_finished
    }

    fn celebrate(&mut self, ctx: &egui::Context, preview: bool) {
        self.celebration = Some(Celebration {
            started: Instant::now(),
            preview,
        });
        if !preview {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
        if self.session.finish_sound {
            play_finish_sound();
        }
    }
}

#[cfg(windows)]
fn play_finish_sound() {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBeep(sound_type: u32) -> i32;
    }
    // Windows queues the user's information sound asynchronously. No pointers or
    // ownership cross the FFI boundary. A muted system remains muted.
    unsafe {
        MessageBeep(0x40);
    }
}

#[cfg(target_os = "macos")]
fn play_finish_sound() {
    std::thread::spawn(|| {
        let _ = std::process::Command::new("/usr/bin/afplay")
            .arg("/System/Library/Sounds/Glass.aiff")
            .status();
    });
}

#[cfg(not(any(windows, target_os = "macos")))]
fn play_finish_sound() {}

struct Celebration {
    started: Instant,
    preview: bool,
}

impl Celebration {
    /// Returns true when dismissed. This UI never changes the shift's counts.
    fn show(&mut self, ctx: &egui::Context, completed: u32, worked_ms: u64) -> bool {
        let mut dismissed = false;
        egui::Window::new(if self.preview {
            "Celebration preview"
        } else {
            "Shift complete"
        })
        .id(egui::Id::new("shift-celebration"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(245.0)
        .frame(
            egui::Frame::window(&ctx.style())
                .inner_margin(20)
                .corner_radius(14),
        )
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new("Time to sign off.")
                        .size(23.0)
                        .color(Palette::for_theme(ctx.theme()).accent),
                );
                ui.add_space(8.0);
                if self.preview {
                    ui.label("A little celebration for the end of your day.");
                    ui.small("Preview only — your shift keeps its progress.");
                } else {
                    ui.label(format!(
                        "{} disputes · {} worked",
                        completed,
                        clock(worked_ms)
                    ));
                    ui.label("Your working time is complete. Enjoy your break!");
                }
                ui.add_space(16.0);
                if ui.button("Lovely, thanks!").clicked() {
                    dismissed = true;
                }
            });
        });
        let age = self.started.elapsed().as_secs_f32();
        if age < 6.0 {
            paint_fireworks(ctx, age);
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        dismissed
    }
}

fn paint_fireworks(ctx: &egui::Context, age: f32) {
    let bounds = ctx.screen_rect();
    let painter = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("fireworks"),
        ))
        .with_clip_rect(bounds);
    let palette = Palette::for_theme(ctx.theme());
    let colors = [
        palette.accent,
        palette.behind,
        if ctx.theme() == egui::Theme::Dark {
            Color32::from_rgb(170, 177, 255)
        } else {
            Color32::from_rgb(88, 82, 181)
        },
        if ctx.theme() == egui::Theme::Dark {
            Color32::from_rgb(255, 155, 183)
        } else {
            Color32::from_rgb(174, 45, 93)
        },
    ];
    // Deterministic bursts: no random dependency, no flashing background, and a
    // bounded number of particles drawn entirely inside our own window.
    for burst in 0..8 {
        let t = age - burst as f32 * 0.52;
        if !(0.0..1.8).contains(&t) {
            continue;
        }
        let center = egui::pos2(
            bounds.left() + bounds.width() * (0.18 + (burst * 37 % 65) as f32 / 100.0),
            bounds.top() + bounds.height() * if burst % 2 == 0 { 0.20 } else { 0.78 },
        );
        let color = colors[burst % colors.len()].gamma_multiply((1.0 - t / 1.8).powi(2));
        for spark in 0..28 {
            let angle = spark as f32 * std::f32::consts::TAU / 28.0 + burst as f32;
            let velocity =
                egui::vec2(angle.cos(), angle.sin()) * (45.0 + (spark % 4) as f32 * 12.0);
            let position =
                |time: f32| center + velocity * time + egui::vec2(0.0, 32.0 * time * time);
            painter.line_segment(
                [position((t - 0.07).max(0.0)), position(t)],
                egui::Stroke::new(1.6_f32, color),
            );
            painter.circle_filled(position(t), 1.8, color);
        }
    }
}

const COMPACT_SIZE: egui::Vec2 = egui::vec2(264.0, 110.0);

fn fit_viewport(ctx: &egui::Context, started: bool, compact: bool) {
    let size = if compact {
        COMPACT_SIZE
    } else {
        egui::vec2(320.0, if started { 340.0 } else { 420.0 })
    };
    for command in [
        egui::ViewportCommand::Decorations(!compact),
        egui::ViewportCommand::Resizable(!compact),
        egui::ViewportCommand::MinInnerSize(size),
        egui::ViewportCommand::InnerSize(size),
    ] {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, command);
    }
}

fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

fn stat(ui: &mut egui::Ui, label: &str, value: &str, muted: Color32) {
    ui.spacing_mut().item_spacing.y = 3.0;
    ui.label(RichText::new(label).size(10.0).color(muted));
    ui.label(RichText::new(value).size(18.0).strong());
}

impl PaceApp {
    fn set_compact(&mut self, ctx: &egui::Context, compact: bool) {
        self.session.compact = compact && self.session.started;
        if self.session.compact {
            self.session.always_on_top = true;
            self.apply_window_level(ctx);
        }
        self.compact_settings_open = false;
        fit_viewport(ctx, self.session.started, self.session.compact);
    }

    fn apply_window_level(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::WindowLevel(if self.session.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }),
        );
    }

    fn settings(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.label(RichText::new("Settings").strong());
        ui.separator();
        if ui
            .add_enabled(
                self.session.started,
                egui::Button::new(if self.session.compact {
                    "Exit compact mode"
                } else {
                    "Enter compact mode"
                }),
            )
            .clicked()
        {
            ui.close_menu();
            self.set_compact(ctx, !self.session.compact);
        }
        if ui
            .checkbox(&mut self.session.always_on_top, "Keep on top")
            .changed()
        {
            self.apply_window_level(ctx);
        }
        ui.checkbox(&mut self.session.finish_sound, "Finish sound");
        ui.separator();
        ui.label("Theme");
        let previous = self.session.theme;
        ui.horizontal(|ui| {
            for (choice, label) in [
                (theme::ThemeChoice::System, "System"),
                (theme::ThemeChoice::Light, "Light"),
                (theme::ThemeChoice::Dark, "Dark"),
            ] {
                ui.selectable_value(&mut self.session.theme, choice, label);
            }
        });
        if self.session.theme != previous {
            self.theme_monitor.refresh(ctx, self.session.theme, true);
        }
        ui.separator();
        if ui.button("Preview celebration").clicked() {
            ui.close_menu();
            self.compact_settings_open = false;
            self.celebrate(ctx, true);
        }
        if ui
            .add_enabled(
                !self.updates.checking(),
                egui::Button::new(if self.updates.checking() {
                    "Checking for updates…"
                } else {
                    "Check for updates"
                }),
            )
            .clicked()
        {
            self.updates.check(ctx);
            self.compact_settings_open = false;
            ui.close_menu();
        }
        ui.small(concat!("Dispute Pace v", env!("CARGO_PKG_VERSION")));
    }

    fn show_compact_settings(&mut self, ctx: &egui::Context) {
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("compact-settings"),
            egui::ViewportBuilder::default()
                .with_title("Dispute Pace Settings")
                .with_inner_size([300.0, 300.0])
                .with_resizable(false)
                .with_window_level(egui::WindowLevel::AlwaysOnTop),
            |ctx, class| {
                if class == egui::ViewportClass::Embedded {
                    self.set_compact(ctx, false);
                    return;
                }
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.compact_settings_open = false;
                }
                egui::CentralPanel::default().show(ctx, |ui| {
                    self.settings(ctx, ui);
                });
            },
        );
    }

    fn show_compact(&mut self, ctx: &egui::Context, hovered: bool) -> egui::Rect {
        let palette = Palette::for_theme(ctx.theme());
        let balance = self.session.balance();
        let color = if balance > 0 {
            palette.behind
        } else {
            palette.accent
        };
        let status = if self.session.finished() {
            "Finished"
        } else if self.running {
            "Working"
        } else {
            "Paused"
        };
        let status_color = if self.running {
            palette.accent
        } else {
            palette.muted
        };
        let direction = if balance > 0 {
            "behind"
        } else if balance < 0 {
            "ahead"
        } else {
            "on pace"
        };
        let remaining = self
            .session
            .duration_ms()
            .saturating_sub(self.session.elapsed_ms);
        let next = if self.session.finished() {
            "Complete".to_owned()
        } else if self.session.next_ms() <= remaining {
            clock(self.session.next_ms().div_ceil(1000) * 1000)[3..].to_owned()
        } else {
            "Last interval".to_owned()
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.panel).inner_margin(7))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.spacing_mut().button_padding = egui::vec2(7.0, 3.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let drag = ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{} {status}",
                                    if self.running { "●" } else { "○" }
                                ))
                                .size(11.0)
                                .color(status_color),
                            )
                            .sense(egui::Sense::drag()),
                        );
                        if drag.drag_started() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if hovered {
                                if ui
                                    .button(RichText::new("⚙").size(14.0))
                                    .on_hover_text("Settings")
                                    .clicked()
                                {
                                    self.compact_settings_open = true;
                                }
                                let score = if balance == 0 {
                                    "On pace".to_owned()
                                } else {
                                    format!("{} {direction}", balance.abs())
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{score} · {next}"))
                                            .size(10.0)
                                            .color(color),
                                    )
                                    .truncate(),
                                );
                            } else {
                                ui.label(RichText::new("⌄").size(11.0).color(palette.muted));
                            }
                        });
                    });
                    if hovered {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Dispute completed")
                                        .size(13.0)
                                        .strong()
                                        .color(palette.action_text),
                                )
                                .fill(palette.action_fill)
                                .min_size(egui::vec2(ui.available_width(), 31.0)),
                            )
                            .clicked()
                        {
                            self.session.completed = self.session.completed.saturating_add(1);
                        }
                        ui.columns(2, |cols| {
                            let width = cols[0].available_width();
                            if cols[0]
                                .add_enabled(
                                    !self.session.finished(),
                                    egui::Button::new(if self.running {
                                        "Pause"
                                    } else {
                                        "Resume"
                                    })
                                    .min_size(egui::vec2(width, 24.0)),
                                )
                                .clicked()
                            {
                                self.running = !self.running;
                                self.last_tick = Instant::now();
                            }
                            let width = cols[1].available_width();
                            if cols[1]
                                .add_enabled(
                                    self.session.completed > 0,
                                    egui::Button::new("Undo").min_size(egui::vec2(width, 24.0)),
                                )
                                .clicked()
                            {
                                self.session.completed -= 1;
                            }
                        });
                    } else {
                        ui.columns(2, |cols| {
                            cols[0].spacing_mut().item_spacing.y = 0.0;
                            let count = balance.abs().to_string();
                            cols[0].label(
                                RichText::new(&count)
                                    .size(if count.len() > 5 { 18.0 } else { 30.0 })
                                    .strong()
                                    .color(color),
                            );
                            cols[0].label(
                                RichText::new(if balance == 0 {
                                    direction.to_owned()
                                } else {
                                    format!("disputes {direction}")
                                })
                                .size(11.0)
                                .color(color),
                            );
                            cols[1].with_layout(egui::Layout::top_down(egui::Align::RIGHT), |ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(if self.session.finished() {
                                        "Shift"
                                    } else {
                                        "Next in"
                                    })
                                    .size(10.0)
                                    .color(palette.muted),
                                );
                                ui.label(RichText::new(&next).size(18.0).strong());
                            });
                        });
                        ui.add(
                            egui::ProgressBar::new(
                                self.session.elapsed_ms as f32
                                    / self.session.duration_ms().max(1) as f32,
                            )
                            .desired_height(3.0)
                            .fill(palette.action_fill),
                        );
                    }
                })
                .response
                .rect
            })
            .inner
    }

    fn show_main(&mut self, ctx: &egui::Context) -> egui::Rect {
        let palette = Palette::for_theme(ctx.theme());
        let accent = palette.accent;
        let muted = palette.muted;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.panel).inner_margin(14))
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let status = if self.session.finished() { "Finished" } else if self.running { "Working" } else if self.session.started { "Paused" } else { "New shift" };
                    ui.label(RichText::new(if self.running { "●" } else { "○" }).size(12.0).color(if self.running { accent } else { muted }));
                    ui.label(RichText::new(status).size(12.0).color(if self.running { accent } else { muted }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button(RichText::new("⚙").size(18.0).color(muted), |ui| {
                            ui.set_min_width(220.0);
                            self.settings(ctx, ui);
                        }).response.on_hover_text("Settings");
                    });
                });
                ui.add_space(4.0);
                ui.vertical(|ui| {
                if !self.session.started {
                    ui.label(RichText::new("Set up your shift").size(20.0));
                    ui.add_space(12.0);
                    ui.label(RichText::new("HOURLY TARGET").size(10.0).color(muted));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.session.rate).range(1..=600).speed(1));
                        ui.label(RichText::new("disputes / hour").color(muted));
                    });
                    ui.add_space(8.0);
                    ui.label(RichText::new("WORKING TIME").size(10.0).color(muted));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.session.hours).range(0..=24).suffix(" h"));
                        ui.add(egui::DragValue::new(&mut self.session.minutes).range(0..=59).suffix(" min"));
                    });
                    ui.add_space(12.0);
                    egui::Frame::new().fill(palette.card).corner_radius(10).inner_margin(12).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(format!("{} disputes today", self.session.target())).strong());
                        ui.label(RichText::new(format!("One every {:.0} seconds", 3600.0 / self.session.rate as f64)).size(12.0).color(muted));
                    });
                    ui.add_space(8.0);
                    if ui.add_enabled(self.session.duration_ms() > 0,
                        egui::Button::new(RichText::new("Start shift").strong().color(palette.action_text))
                            .fill(palette.action_fill).min_size(egui::vec2(ui.available_width(), 42.0))).clicked() {
                        self.session.started = true;
                        self.running = true;
                        self.last_tick = Instant::now();
                        fit_viewport(ctx, true, false);
                    }
                    ui.label(RichText::new("Exclude breaks. Pause when you step away.").size(11.0).color(muted));
                } else {
                    let balance = self.session.balance();
                    let color = if balance > 0 { palette.behind } else { accent };
                    let remaining = self.session.duration_ms().saturating_sub(self.session.elapsed_ms);
                    let next = self.session.next_ms();
                    let next_label = if self.session.finished() { "Complete".to_owned() }
                        else if next <= remaining { clock(next.div_ceil(1000) * 1000)[3..].to_owned() }
                        else { "Last interval".to_owned() };
                    egui::Frame::new().fill(palette.card).corner_radius(10).inner_margin(12).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.columns(2, |cols| {
                            cols[0].spacing_mut().item_spacing.y = 1.0;
                            let count = balance.abs().to_string();
                            let size = if count.len() > 5 { 22.0 } else { 42.0 };
                            cols[0].label(RichText::new(count).size(size).strong().color(color));
                            cols[0].label(RichText::new(if balance > 0 { "disputes behind" } else if balance < 0 { "disputes ahead" } else { "on pace" }).size(12.0).color(color));
                            cols[1].with_layout(egui::Layout::top_down(egui::Align::RIGHT), |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(RichText::new(if self.session.finished() { "Shift" } else { "Next in" }).size(11.0).color(muted));
                                ui.label(RichText::new(next_label).size(20.0).strong());
                                ui.label(RichText::new(format!("{} / hr", self.session.rate)).size(11.0).color(muted));
                            });
                        });
                    });
                    ui.add_space(4.0);
                    if ui.add(egui::Button::new(RichText::new("+  Dispute completed").size(15.0).strong().color(palette.action_text))
                        .fill(palette.action_fill).min_size(egui::vec2(ui.available_width(), 44.0))).on_hover_text("Record a completed dispute, reducing your pace counter by one.").clicked() {
                        self.session.completed = self.session.completed.saturating_add(1);
                    }
                    ui.add_space(4.0);
                    ui.columns(2, |cols| {
                        stat(&mut cols[0], "Completed", &self.session.completed.to_string(), muted);
                        cols[1].with_layout(egui::Layout::top_down(egui::Align::RIGHT), |ui| {
                            stat(ui, "Expected", &self.session.expected().to_string(), muted);
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} worked", clock(self.session.elapsed_ms))).size(11.0).color(muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{} left", clock(remaining))).size(11.0).color(muted));
                        });
                    });
                    ui.add(egui::ProgressBar::new(self.session.elapsed_ms as f32 / self.session.duration_ms().max(1) as f32).desired_height(5.0).fill(palette.action_fill));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!self.session.finished(), egui::Button::new(if self.running { "Pause" } else { "Resume" })).clicked() {
                            self.running = !self.running;
                            self.last_tick = Instant::now();
                        }
                        if ui.add_enabled(self.session.completed > 0, egui::Button::new("Undo")).on_hover_text("Remove the last recorded completion").clicked() {
                            self.session.completed -= 1;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("New shift").clicked() { self.confirm_reset = true; }
                        });
                    });
                }
                });
                }).response.rect
            }).inner
    }
}

impl eframe::App for PaceApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.tick() {
            self.celebrate(ctx, false);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        self.theme_monitor.refresh(ctx, self.session.theme, false);
        if self.session.compact {
            let hovered = ctx.input(|i| {
                i.pointer
                    .hover_pos()
                    .is_some_and(|pos| i.screen_rect().contains(pos))
            });
            self.show_compact(ctx, hovered || self.compact_settings_open);
            if self.compact_settings_open {
                self.show_compact_settings(ctx);
            }
        } else {
            self.show_main(ctx);
        }
        if self.confirm_reset {
            egui::Window::new("Start a new shift?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("This clears the current timer and completed count.");
                    ui.horizontal(|ui| {
                        if ui.button("Clear and set up").clicked() {
                            self.session.elapsed_ms = 0;
                            self.session.completed = 0;
                            self.session.started = false;
                            self.running = false;
                            self.confirm_reset = false;
                            self.celebration = None;
                            fit_viewport(ctx, false, false);
                        }
                        if ui.button("Keep current shift").clicked() {
                            self.confirm_reset = false;
                        }
                    });
                });
        }
        if let Some(celebration) = &mut self.celebration {
            let completed = self.session.completed;
            let elapsed = self.session.elapsed_ms;
            let dismissed = if self.session.compact {
                ctx.show_viewport_immediate(
                    egui::ViewportId::from_hash_of("compact-celebration"),
                    egui::ViewportBuilder::default()
                        .with_title("Dispute Pace")
                        .with_inner_size([320.0, 340.0])
                        .with_resizable(false)
                        .with_window_level(egui::WindowLevel::AlwaysOnTop),
                    |ctx, _| {
                        ctx.input(|i| i.viewport().close_requested())
                            || celebration.show(ctx, completed, elapsed)
                    },
                )
            } else {
                celebration.show(ctx, completed, elapsed)
            };
            if dismissed {
                self.celebration = None;
            }
        }
        self.updates.show(ctx);
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "session", &self.session);
    }
    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(1)
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(egui::IconData {
                rgba: include_bytes!("../assets/app-icon.rgba").to_vec(),
                width: 64,
                height: 64,
            })
            .with_inner_size([320.0, 420.0])
            .with_min_inner_size([320.0, 420.0]),
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Dispute Pace",
        options,
        Box::new(|cc| Ok(Box::new(PaceApp::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oled_dark_theme_uses_true_black() {
        let palette = Palette::for_theme(egui::Theme::Dark);
        assert_eq!(palette.panel, Color32::BLACK);
        assert_eq!(palette.card, Color32::from_gray(12));
        assert_eq!(palette.action_fill, Color32::from_rgb(255, 179, 199));
    }

    #[test]
    fn compact_controls_fit_the_same_fixed_window_in_both_states() {
        let ctx = egui::Context::default();
        configure_themes(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, COMPACT_SIZE);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            for (elapsed_ms, completed) in [(0, 0), (11_358_000, 91), (25_200_000, 210)] {
                for hovered in [false, true] {
                    let mut app = PaceApp {
                        session: Session {
                            started: true,
                            compact: true,
                            elapsed_ms,
                            completed,
                            ..Session::default()
                        },
                        running: elapsed_ms != 25_200_000,
                        last_tick: Instant::now(),
                        confirm_reset: false,
                        celebration: None,
                        updates: updates::UpdateCheck::default(),
                        theme_monitor: theme::ThemeMonitor::default(),
                        compact_settings_open: false,
                    };
                    let input = egui::RawInput {
                        screen_rect: Some(screen),
                        system_theme: Some(theme),
                        ..Default::default()
                    };
                    let _ = ctx.run(input, |ctx| {
                        let bounds = app.show_compact(ctx, hovered);
                        assert!(
                            screen.contains_rect(bounds),
                            "{bounds:?} exceeds {screen:?} (hovered: {hovered})"
                        );
                    });
                }
            }
        }
    }

    #[test]
    fn main_controls_fit_without_scrolling() {
        let ctx = egui::Context::default();
        configure_themes(&ctx);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            for (started, running, elapsed_ms, completed) in [
                (false, false, 0, 0),
                (true, true, 0, 0),
                (true, false, 11_358_000, 91),
                (true, false, 25_200_000, 210),
            ] {
                let mut app = PaceApp {
                    session: Session {
                        started,
                        elapsed_ms,
                        completed,
                        ..Session::default()
                    },
                    running,
                    last_tick: Instant::now(),
                    confirm_reset: false,
                    celebration: None,
                    updates: updates::UpdateCheck::default(),
                    theme_monitor: theme::ThemeMonitor::default(),
                    compact_settings_open: false,
                };
                let height = if started { 340.0 } else { 420.0 };
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, height));
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    system_theme: Some(theme),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    let controls = app.show_main(ctx);
                    assert!(
                        screen.contains_rect(controls),
                        "{:?} controls exceed {:?}",
                        controls,
                        screen
                    );
                });
            }
        }
    }

    #[test]
    fn system_theme_changes_keep_the_palette_and_text_in_sync() {
        let ctx = egui::Context::default();
        configure_themes(&ctx);
        for theme in [egui::Theme::Light, egui::Theme::Dark, egui::Theme::Light] {
            let input = egui::RawInput {
                system_theme: Some(theme),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                let palette = Palette::for_theme(theme);
                assert_eq!(ctx.theme(), theme);
                assert_eq!(ctx.style().visuals.panel_fill, palette.panel);
                assert_eq!(ctx.style().visuals.window_fill, palette.card);
                assert_eq!(ctx.style().visuals.dark_mode, theme == egui::Theme::Dark);
                let text = ctx.style().visuals.text_color();
                for background in [palette.panel, palette.card] {
                    for foreground in [text, palette.muted, palette.accent, palette.behind] {
                        assert!(contrast(foreground, background) >= 4.5);
                    }
                }
                assert!(contrast(palette.action_text, palette.action_fill) >= 4.5);
            });
        }
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        fn luminance(color: Color32) -> f32 {
            let [r, g, b, _] = color.to_array().map(|channel| {
                let s = f32::from(channel) / 255.0;
                if s <= 0.04045 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        let a = luminance(a);
        let b = luminance(b);
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn completion_event_fires_once_at_the_shift_boundary() {
        let mut s = Session {
            hours: 0,
            minutes: 1,
            started: true,
            ..Session::default()
        };
        assert!(!s.advance(59_999));
        assert!(s.advance(1));
        assert!(!s.advance(1));
        assert!(!s.advance(u64::MAX));
    }

    #[test]
    fn pause_and_restored_finished_shift_do_not_trigger_alerts() {
        let mut app = PaceApp {
            session: Session {
                hours: 0,
                minutes: 1,
                started: true,
                elapsed_ms: 59_999,
                ..Session::default()
            },
            running: false,
            last_tick: Instant::now() - Duration::from_secs(5),
            confirm_reset: false,
            celebration: None,
            updates: updates::UpdateCheck::default(),
            theme_monitor: theme::ThemeMonitor::default(),
            compact_settings_open: false,
        };
        assert!(!app.tick());
        assert_eq!(app.session.elapsed_ms, 59_999);
        app.running = true;
        app.last_tick = Instant::now() - Duration::from_millis(5);
        assert!(app.tick());
        assert!(!app.running);
        assert!(!app.tick());
        // The same finished state loaded on a later launch starts paused.
        app.last_tick = Instant::now() - Duration::from_secs(5);
        assert!(!app.tick());
    }

    #[test]
    fn default_target_increments_at_two_minutes() {
        let mut s = Session::default();
        s.advance(119_999);
        assert_eq!(s.expected(), 0);
        s.advance(1);
        assert_eq!(s.expected(), 1);
        s.advance(10_980_000);
        assert_eq!(s.expected(), 92);
        s.completed = 95;
        assert_eq!(s.balance(), -3);
    }
    #[test]
    fn custom_rate_uses_exact_boundaries_without_drift() {
        let mut s = Session {
            rate: 37,
            ..Session::default()
        };
        s.advance(97_297);
        assert_eq!(s.expected(), 0);
        assert_eq!(s.next_ms(), 1);
        s.advance(1);
        assert_eq!(s.expected(), 1);
        s.advance(3_600_000 - 97_298);
        assert_eq!(s.expected(), 37);
    }
    #[test]
    fn shift_cap_stops_target_and_time() {
        let mut s = Session {
            hours: 0,
            minutes: 5,
            started: true,
            ..Session::default()
        };
        s.advance(u64::MAX);
        assert!(s.finished());
        assert_eq!(s.elapsed_ms, 300_000);
        assert_eq!(s.expected(), 2);
        s.advance(120_000);
        assert_eq!(s.expected(), 2);
        assert_eq!(s.target(), 2);
    }
}
