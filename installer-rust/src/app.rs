//! egui wizard ported from Installer.ps1 (WinForms).
//!
//! v2.0.1: flat dark UI overhaul — vertical step sidebar, clean input fields,
//! strong accent colors, no glass effects, high contrast.

use crate::core;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2, Widget};
use std::path::PathBuf;

// ── Palette (flat dark, high contrast) ────────────────────────────────────────

const BG: Color32 = Color32::from_rgb(18, 18, 22);        // #121216
const PANEL: Color32 = Color32::from_rgb(26, 26, 32);     // #1a1a20
const CARD: Color32 = Color32::from_rgb(32, 32, 40);      // #202028
const BORDER: Color32 = Color32::from_rgb(56, 56, 72);    // #383848

const VIOLET: Color32 = Color32::from_rgb(139, 92, 246);      // #8b5cf6
const CYAN: Color32 = Color32::from_rgb(6, 182, 212);         // #06b6d4
const GREEN: Color32 = Color32::from_rgb(52, 211, 153);       // #34d399
const AMBER: Color32 = Color32::from_rgb(251, 191, 36);       // #fbbf24
const DANGER: Color32 = Color32::from_rgb(248, 113, 113);     // #f87171

const INK: Color32 = Color32::from_rgb(248, 250, 252);        // near-white
const MUTED: Color32 = Color32::from_rgb(148, 148, 160);      // #9494a0
const FAINT: Color32 = Color32::from_rgb(100, 100, 112);      // #646470

const RADIUS: f32 = 10.0;
const CARD_RADIUS: f32 = 8.0;

const STEPS: [(&str, &str); 3] = [
    (
        "Choose your game folder",
        "Select the game folder or its bin folder with larp.exe, the MiniXS folder, or the Victory Bogdy build folder.",
    ),
    (
        "Controller (optional)",
        "Install controller support or choose unlock only.",
    ),
    (
        "Confirm and play",
        "Install and launch the game normally.",
    ),
];

const PICKER_TITLE: &str =
    "Select your game folder or its bin folder (containing larp.exe), the folder containing MiniXS.exe, or the Victory Bogdy build folder (containing victory-amd.exe).";

const LARPCITY_NOTE: &str = "This folder uses the LarpCity runner. Setup also patches larp.exe (with a backup) so content unlocks on this build. Use Recovery → Restore original larp.exe to undo.";

const VICTORY_NOTE: &str = "This folder uses the Victory Bogdy runner. Setup also patches the runner executable (with a backup) so packages and durables unlock on this build. Use Recovery → Restore original Victory exe to undo.";

#[allow(dead_code)]
enum ConfirmAction {
    Install,
    RestoreBackup { bin: PathBuf, backup: PathBuf },
    RestoreOriginal { bin: PathBuf },
    Disable { bin: PathBuf },
    RemoveController { bin: PathBuf },
    RestoreLarpExe { bin: PathBuf },
    RestoreMinixsExe { bin: PathBuf },
    RestoreVictoryExe { bin: PathBuf },
}

impl ConfirmAction {
    fn label(&self) -> &'static str {
        match self {
            ConfirmAction::Install => "Install",
            ConfirmAction::Disable { .. } => "Disable",
            ConfirmAction::RemoveController { .. } => "Remove",
            _ => "Restore",
        }
    }
}

enum Modal {
    Message { title: String, body: String, error: bool },
    Confirm { title: String, body: String, action: ConfirmAction },
}

impl Modal {
    fn message(title: String, body: String, error: bool) -> Self {
        Self::Message { title, body, error }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ModalIntent {
    None,
    Close,
    Confirm,
}

pub struct InstallerApp {
    step: usize,
    bin: Option<PathBuf>,
    bin_text: String,
    bin_found_auto: bool,
    auto_checked: bool,
    slot: u32,
    install_controller: bool,
    modal: Option<Modal>,
    exe_name: Option<String>,
    runner: core::RunnerKind,
    larp_state: core::LarpExeState,
    minixs_state: core::MiniXsExeState,
    victory_state: core::VictoryBogdyExeState,
    xinput_state: core::XinputState,
}

impl InstallerApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = PANEL;
        visuals.window_fill = CARD;
        visuals.extreme_bg_color = BG;
        visuals.override_text_color = Some(INK);
        visuals.window_rounding = RADIUS.into();
        visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.window_shadow = egui::Shadow::NONE;
        cc.egui_ctx.set_visuals(visuals);

        let mut app = InstallerApp {
            step: 0,
            bin: None,
            bin_text: String::new(),
            bin_found_auto: false,
            auto_checked: false,
            slot: 0,
            install_controller: true,
            modal: None,
            exe_name: None,
            runner: core::RunnerKind::Unknown,
            larp_state: core::LarpExeState::NoExe,
            minixs_state: core::MiniXsExeState::Unpatched,
            victory_state: core::VictoryBogdyExeState::Unpatched,
            xinput_state: core::XinputState::Missing,
        };

        if app.bin.is_none() {
            if let Some(found) = core::find_game_bin_auto() {
                app.bin = Some(found);
                app.bin_found_auto = true;
                app.refresh_bin_text();
            }
        }

        app
    }

    fn refresh_bin_text(&mut self) {
        self.bin_text = match &self.bin {
            Some(path) => {
                self.exe_name = core::detected_exe_name(path);
                self.runner = core::classify_runner(path);
                self.larp_state = core::larp_exe_state(path);
                self.minixs_state = core::minixs_exe_state(path);
                self.victory_state = core::victory_bogdy_exe_state(path);
                self.xinput_state = core::xinput_state(path);
                let text = path.display().to_string();
                if self.bin_found_auto {
                    format!("{text}  (found automatically)")
                } else {
                    text
                }
            }
            None => {
                self.exe_name = None;
                self.runner = core::RunnerKind::Unknown;
                self.larp_state = core::LarpExeState::NoExe;
                self.minixs_state = core::MiniXsExeState::Unpatched;
                self.victory_state = core::VictoryBogdyExeState::Unpatched;
                self.xinput_state = core::XinputState::Missing;
                "No folder selected".to_string()
            }
        };
    }

    /// True when the unlock lives in the game executable (so "unlock only"
    /// needs no bundled DLL and can leave an existing `xinput1_4.dll` alone).
    fn unlock_lives_in_exe(&self) -> bool {
        matches!(
            self.runner,
            core::RunnerKind::LarpCity
                | core::RunnerKind::Vodka
                | core::RunnerKind::MiniXs
                | core::RunnerKind::VictoryBogdy
        ) || (self.runner == core::RunnerKind::Unknown
            && matches!(
                self.larp_state,
                core::LarpExeState::Unpatched
                    | core::LarpExeState::Patched
                    | core::LarpExeState::Other
            ))
    }

    fn status_text(&self) -> &'static str {
        match self.runner {
            core::RunnerKind::Gimzzy => "Gimzzy runner (supported)",
            core::RunnerKind::LarpCity => {
                if self.larp_state == core::LarpExeState::Patched {
                    "LarpCity runner — larp.exe already patched"
                } else if self.larp_state == core::LarpExeState::Unpatched {
                    "LarpCity runner — will patch larp.exe"
                } else if self.larp_state == core::LarpExeState::Other {
                    "LarpCity runner — will patch larp.exe (unrecognised build)"
                } else {
                    "LarpCity runner (exe patch unavailable)"
                }
            }
            core::RunnerKind::Vodka => "Vodka runner — will patch vodka.exe",
            core::RunnerKind::MiniXs => {
                if self.minixs_state == core::MiniXsExeState::Patched {
                    "MiniXS/MiniVI runner — exe already patched"
                } else if self.minixs_state == core::MiniXsExeState::Unpatched {
                    "MiniXS/MiniVI runner — will patch exe"
                } else {
                    "MiniXS/MiniVI runner (exe patch unavailable)"
                }
            }
            core::RunnerKind::VictoryBogdy => {
                if self.victory_state == core::VictoryBogdyExeState::Patched {
                    "Victory Bogdy runner — exe already patched"
                } else if self.victory_state == core::VictoryBogdyExeState::Unpatched {
                    "Victory Bogdy runner — will patch the runner exe"
                } else {
                    "Victory Bogdy runner (exe patch unavailable)"
                }
            }
            core::RunnerKind::Unknown => "Unrecognised build",
        }
    }

    fn draw_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("sidebar")
            .exact_width(300.0)
            .frame(
                egui::Frame::default()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(24.0, 28.0)),
            )
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(252.0);
                    // Brand
                    ui.label(
                        RichText::new("ULTIMATE + VINTAGE")
                            .size(10.0)
                            .strong()
                            .color(VIOLET),
                    );
                    ui.label(
                        RichText::new("Unlocker")
                            .size(26.0)
                            .strong()
                            .color(INK),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Ultimate Edition + Vintage Vice City Pack with controller support.")
                            .size(11.5)
                            .color(MUTED),
                    );
                    ui.add_space(20.0);
                    ui.separator();
                    ui.add_space(20.0);

                    // Steps — vertical with clickable rows
                    ui.label(
                        RichText::new("Setup")
                            .size(10.0)
                            .strong()
                            .color(MUTED),
                    );
                    ui.add_space(8.0);
                    for (i, (title, desc)) in STEPS.iter().enumerate() {
                        let current = i == self.step;
                        let done = i < self.step;

                        let fill = if current { CARD } else { Color32::TRANSPARENT };
                        let stroke = if current {
                            Stroke::new(1.0_f32, BORDER)
                        } else {
                            Stroke::NONE
                        };

                        let resp = egui::Frame::default()
                            .fill(fill)
                            .stroke(stroke)
                            .rounding(CARD_RADIUS)
                            .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                            .show(ui, |ui| {
                                ui.horizontal_top(|ui| {
                                    let (rect, _) =
                                        ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::hover());
                                    let painter = ui.painter();
                                    let center = rect.center();
                                    if current {
                                        painter.circle_filled(center, 13.0, VIOLET);
                                    } else if done {
                                        painter.circle_filled(center, 13.0, GREEN);
                                    } else {
                                        painter.circle_stroke(center, 13.0, Stroke::new(2.0_f32, BORDER));
                                    }
                                    painter.text(
                                        center,
                                        Align2::CENTER_CENTER,
                                        (i + 1).to_string(),
                                        FontId::proportional(13.0),
                                        if current || done { Color32::WHITE } else { FAINT },
                                    );

                                    ui.add_space(10.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(*title)
                                                .size(13.0)
                                                .strong()
                                                .color(if current { VIOLET } else if done { GREEN } else { MUTED }),
                                        );
                                        ui.label(
                                            RichText::new(*desc).size(10.5).color(FAINT),
                                        );
                                    });
                                });
                            })
                            .response;

                        if resp.clicked() && i <= self.step {
                            self.step = i;
                        }
                        if i + 1 < STEPS.len() {
                            ui.add_space(10.0);
                        }
                    }

                    ui.add_space(20.0);

                    // Safe by design
                    egui::Frame::default()
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .rounding(CARD_RADIUS)
                        .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Safe by design")
                                    .size(11.0)
                                    .strong()
                                    .color(VIOLET),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Every replaced file is backed up first. Your play.cmd is never touched.")
                                    .size(10.5)
                                    .color(MUTED),
                            );
                        });

                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(format!("Installer v{}", env!("CARGO_PKG_VERSION")))
                            .size(10.0)
                            .color(FAINT),
                    );
                });
            });
    }

    fn draw_content(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(32.0, 24.0)),
            )
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(680.0);

                    // Header
                    ui.label(
                        RichText::new(self.status_text())
                            .size(12.0)
                            .strong()
                            .color(VIOLET),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Unlock everything in one click.")
                            .size(28.0)
                            .strong()
                            .color(INK),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Installs Ultimate Edition, the Vintage Vice City Pack and optional controller support. Launch the game the way you always do.",
                        )
                        .size(13.0)
                        .color(MUTED),
                    );
                    ui.add_space(24.0);

                    // Step progress bar
                    let step_w = ui.available_width() / STEPS.len() as f32;
                    ui.horizontal(|ui| {
                        for i in 0..STEPS.len() {
                            let current = i == self.step;
                            let done = i < self.step;
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(step_w, 4.0), Sense::hover());
                            let painter = ui.painter();
                            let color = if done { GREEN } else if current { VIOLET } else { BORDER };
                            painter.rect_filled(rect, 2.0, color);
                        }
                    });
                    ui.add_space(20.0);

                    // Content card
                    egui::Frame::default()
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .rounding(CARD_RADIUS)
                        .inner_margin(egui::Margin::symmetric(24.0, 20.0))
                        .show(ui, |ui| {
                            self.draw_step_body(ui);
                        });

                    ui.add_space(20.0);

                    // Navigation
                    let enabled = self.step != 0 || self.bin.is_some();
                    let main_label = if self.step >= 2 {
                        if self.install_controller {
                            "Install + controller"
                        } else {
                            "Install unlock only"
                        }
                    } else {
                        "Continue"
                    };

                    let mut back_clicked = false;
                    let mut main_clicked = false;

                    ui.horizontal(|ui| {
                        if self.step > 0 {
                            if ui
                                .add(secondary_button("Back", Vec2::new(100.0, 40.0)))
                                .clicked()
                            {
                                back_clicked = true;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(enabled, primary_button(main_label, Vec2::new(220.0, 40.0)))
                                .clicked()
                            {
                                main_clicked = true;
                            }
                        });
                    });

                    if back_clicked && self.step > 0 {
                        self.step -= 1;
                    }
                    if main_clicked {
                        match self.step {
                            0 => self.step = 1,
                            1 => self.step = 2,
                            _ => {
                                if let Some(bin) = &self.bin {
                                    let mut body = if self.install_controller {
                                        format!(
                                            "Install unlocker + controller support in:\n{}\n\nJoystick number: {}\nExisting files are backed up before replacement.",
                                            bin.display(),
                                            self.slot
                                        )
                                    } else {
                                        format!(
                                            "Install unlock only (no controller support) in:\n{}\n\nThe game is unlocked without installing the controller proxy. On LarpCity, Vodka, MiniXS/MiniVI and Victory Bogdy an existing xinput1_4.dll (for example Kerosene's) is left untouched; a previously installed controller proxy is removed and your previous DLL backup restored when available. Existing files are backed up before replacement.",
                                            bin.display()
                                        )
                                    };
                                    if self.runner == core::RunnerKind::LarpCity
                                        || self.runner == core::RunnerKind::Vodka
                                        || matches!(
                                            self.larp_state,
                                            core::LarpExeState::Unpatched | core::LarpExeState::Patched
                                        )
                                    {
                                        body.push_str(&format!("\n\n{LARPCITY_NOTE}"));
                                    }
                                    if self.runner == core::RunnerKind::VictoryBogdy {
                                        body.push_str(&format!("\n\n{VICTORY_NOTE}"));
                                    }
                                    self.modal = Some(Modal::Confirm {
                                        title: "Confirm installation".to_string(),
                                        body,
                                        action: ConfirmAction::Install,
                                    });
                                }
                            }
                        }
                    }

                    ui.add_space(20.0);

                    // Recovery card
                    egui::Frame::default()
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .rounding(CARD_RADIUS)
                        .inner_margin(egui::Margin::symmetric(20.0, 16.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new("Recovery").size(13.0).strong().color(INK));
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Undo or manage a previous installation at any time.")
                                    .size(11.5)
                                    .color(MUTED),
                            );
                            ui.add_space(12.0);
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(secondary_button("Restore a backup", Vec2::new(140.0, 36.0)))
                                    .clicked()
                                {
                                    if let Some(modal) = self.start_restore_backup() {
                                        self.modal = Some(modal);
                                    }
                                }
                                ui.add_space(8.0);
                                if ui
                                    .add(secondary_button("Restore original unlocker", Vec2::new(180.0, 36.0)))
                                    .clicked()
                                {
                                    if let Some(modal) = self.start_restore_original() {
                                        self.modal = Some(modal);
                                    }
                                }
                                ui.add_space(8.0);
                                if ui
                                    .add(secondary_button("Disable unlocker", Vec2::new(150.0, 36.0)))
                                    .clicked()
                                {
                                    if let Some(modal) = self.start_disable() {
                                        self.modal = Some(modal);
                                    }
                                }
                                ui.add_space(8.0);
                                if ui
                                    .add(secondary_button("Restore original larp.exe", Vec2::new(190.0, 36.0)))
                                    .clicked()
                                {
                                    if let Some(modal) = self.start_restore_larp_exe() {
                                        self.modal = Some(modal);
                                    }
                                }
                                if self.runner == core::RunnerKind::MiniXs {
                                    ui.add_space(8.0);
                                    if ui
                                        .add(secondary_button("Restore original MiniXS.exe", Vec2::new(200.0, 36.0)))
                                        .clicked()
                                    {
                                        if let Some(modal) = self.start_restore_minixs_exe() {
                                            self.modal = Some(modal);
                                        }
                                    }
                                }
                                if self.runner == core::RunnerKind::VictoryBogdy {
                                    ui.add_space(8.0);
                                    if ui
                                        .add(secondary_button("Restore original Victory exe", Vec2::new(200.0, 36.0)))
                                        .clicked()
                                    {
                                        if let Some(modal) = self.start_restore_victory_exe() {
                                            self.modal = Some(modal);
                                        }
                                    }
                                }
                                ui.add_space(8.0);
                                if ui
                                    .add(secondary_button("Remove controller support", Vec2::new(200.0, 36.0)))
                                    .clicked()
                                {
                                    if let Some(modal) = self.start_remove_controller() {
                                        self.modal = Some(modal);
                                    }
                                }
                                ui.add_space(8.0);
                                if ui
                                    .add(secondary_button("Patch exe icon (GTA VI)", Vec2::new(200.0, 36.0)))
                                    .clicked()
                                {
                                    if let Some(modal) = self.start_patch_icon() {
                                        self.modal = Some(modal);
                                    }
                                }
                            });

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("No drivers are installed. The supplied DLL is unsigned — review the safety note before installing.")
                                    .size(10.5)
                                    .color(FAINT),
                            );
                        });
                });
            });
    }

    fn draw_step_body(&mut self, ui: &mut egui::Ui) {
        match self.step {
            0 => self.draw_step_game(ui),
            1 => self.draw_step_controller(ui),
            _ => self.draw_step_confirm(ui),
        }
    }

    fn draw_step_game(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Game folder")
                .size(15.0)
                .strong()
                .color(INK),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Pick your game folder or its bin folder — e.g. …\\Larp or …\\Larp\\bin. MiniXS: pick the folder containing MiniXS.exe. Victory Bogdy: pick the version folder containing victory-amd.exe.")
                .size(12.0)
                .color(MUTED),
        );
        ui.add_space(16.0);

        // Path field — as a framed label
        let shown = self.bin_text.clone();
        egui::Frame::default()
            .fill(PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(6.0)
            .inner_margin(egui::Margin::symmetric(14.0, 12.0))
            .show(ui, |ui| {
                ui.label(RichText::new(&shown).size(12.0).monospace().color(INK));
            });
        ui.add_space(16.0);

        // Browse row
        if self.secondary_button(ui, "Browse…", Vec2::new(120.0, 40.0)).clicked() {
            match self.pick_bin() {
                Ok(Some(path)) => {
                    self.bin = Some(path);
                    self.bin_found_auto = false;
                    self.refresh_bin_text();
                }
                Ok(None) => {}
                Err(e) => {
                    self.modal = Some(Modal::message("Invalid folder".to_string(), e, true));
                }
            }
        }

        if let Some((text, color)) = self.compat_line() {
            ui.add_space(12.0);
            ui.label(RichText::new(text).size(12.0).color(color));
        }
    }

    fn draw_step_controller(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Controller")
                .size(15.0)
                .strong()
                .color(INK),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Choose whether to install controller support or only the unlock.")
                .size(12.0)
                .color(MUTED),
        );
        ui.add_space(16.0);

        ui.checkbox(
            &mut self.install_controller,
            RichText::new("Install controller support (gamepad users)").size(13.0).color(INK),
        );
        ui.add_space(6.0);
        if self.install_controller {
            ui.label(
                RichText::new("Installs the controller proxy DLL (xinput1_4.dll), the companion unlocker DLL and the controller slot file. An existing xinput1_4.dll is backed up first.")
                    .size(11.5)
                    .color(MUTED),
            );
        } else {
            ui.label(
                RichText::new("Unlock only: no controller proxy, companion DLL or slot file is installed. On LarpCity, Vodka, MiniXS/MiniVI and Victory Bogdy the unlock is applied by patching the runner exe, so an existing xinput1_4.dll (for example Kerosene's) is left untouched. If this installer's controller proxy is currently installed, it is removed and your previous xinput1_4.dll backup is restored when available. Gimzzy-Larp/CNF Larp get the plain unlocker DLL without the proxy.")
                    .size(11.5)
                    .color(MUTED),
            );
        }
        ui.add_space(16.0);

        let controller_enabled = self.install_controller;
        ui.add_enabled_ui(controller_enabled, |ui| {
            ui.label(
                RichText::new("Joystick number of your controller — usually 0. Use Check controller to identify it: run it, then move the sticks and press buttons.")
                    .size(12.0)
                    .color(MUTED),
            );
            ui.add_space(16.0);

            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.slot)
                        .speed(1)
                        .range(0..=255)
                        .fixed_decimals(0),
                );
                ui.add_space(12.0);
                for n in 0..=3u32 {
                    let active = self.slot == n;
                    let btn = if active {
                        primary_button(&n.to_string(), Vec2::new(40.0, 40.0))
                    } else {
                        secondary_button(&n.to_string(), Vec2::new(40.0, 40.0))
                    };
                    if ui.add(btn).clicked() {
                        self.slot = n;
                    }
                    ui.add_space(8.0);
                }
            });

            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                if self.secondary_button(ui, "Check controller", Vec2::new(150.0, 38.0)).clicked() {
                    self.spawn_check_controller();
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Opens a console with live readings. Nothing is saved.")
                        .size(11.0)
                        .color(FAINT),
                );
            });
        });
    }

    fn draw_step_confirm(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Confirm and play")
                .size(15.0)
                .strong()
                .color(INK),
        );
        ui.add_space(16.0);

        let bin_display = self
            .bin
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        self.summary_row(ui, "Game folder", &bin_display, INK);
        self.summary_row(
            ui,
            "Game executable",
            self.exe_name.as_deref().unwrap_or("—"),
            INK,
        );
        let (runner_text, runner_color) = match self.runner {
            core::RunnerKind::Gimzzy => ("Gimzzy runner (supported)", GREEN),
            core::RunnerKind::LarpCity => match self.larp_state {
                core::LarpExeState::Patched => ("LarpCity runner — larp.exe patched", GREEN),
                core::LarpExeState::Unpatched => ("LarpCity runner — will patch larp.exe", VIOLET),
                core::LarpExeState::Other => ("LarpCity runner — will patch larp.exe (unrecognised build)", VIOLET),
                _ => ("LarpCity runner (exe patch unavailable)", AMBER),
            },
            core::RunnerKind::Vodka => ("Vodka runner — will patch vodka.exe", VIOLET),
            core::RunnerKind::MiniXs => match self.minixs_state {
                core::MiniXsExeState::Patched => ("MiniXS/MiniVI runner — exe patched", GREEN),
                core::MiniXsExeState::Unpatched => ("MiniXS/MiniVI runner — will patch exe", CYAN),
                _ => ("MiniXS/MiniVI runner (exe patch unavailable)", AMBER),
            },
            core::RunnerKind::VictoryBogdy => match self.victory_state {
                core::VictoryBogdyExeState::Patched => {
                    ("Victory Bogdy runner — exe patched", GREEN)
                }
                core::VictoryBogdyExeState::Unpatched => {
                    ("Victory Bogdy runner — will patch the runner exe", CYAN)
                }
                _ => ("Victory Bogdy runner (exe patch unavailable)", AMBER),
            },
            core::RunnerKind::Unknown => match self.larp_state {
                core::LarpExeState::Patched => ("LarpCity-style build — larp.exe patched", GREEN),
                core::LarpExeState::Unpatched => {
                    ("LarpCity-style build — will patch larp.exe", VIOLET)
                }
                _ => ("Unrecognised build", FAINT),
            },
        };
        self.summary_row(ui, "Runner", runner_text, runner_color);
        self.summary_row(
            ui,
            "Controller",
            if self.install_controller {
                "Install controller support"
            } else {
                "Unlock only (no controller)"
            },
            if self.install_controller { INK } else { CYAN },
        );
        if self.install_controller {
            self.summary_row(ui, "Controller slot", &self.slot.to_string(), INK);
        }
        if self.bin.is_some() && self.xinput_state == core::XinputState::Foreign {
            ui.add_space(4.0);
            let (text, color) = if !self.install_controller && self.unlock_lives_in_exe() {
                (
                    "The existing xinput1_4.dll (for example Kerosene's) will be left untouched.",
                    GREEN,
                )
            } else if self.install_controller {
                (
                    "Note: an existing xinput1_4.dll not from this installer was found (for example Kerosene's). Install + controller will replace it (a backup is saved). Choose Unlock only to keep it.",
                    AMBER,
                )
            } else {
                (
                    "Note: this runner needs the bundled unlocker DLL for the unlock, so the existing xinput1_4.dll will be backed up and replaced.",
                    AMBER,
                )
            };
            ui.label(RichText::new(text).size(11.5).color(color));
        }
        if self.runner == core::RunnerKind::LarpCity {
            ui.add_space(4.0);
            let (text, color) = if self.larp_state == core::LarpExeState::Other {
                (
                    "Note: this larp.exe build is not recognised but patching will still be attempted (backup created first).",
                    VIOLET,
                )
            } else {
                (LARPCITY_NOTE, MUTED)
            };
            ui.label(RichText::new(text).size(11.5).color(color));
        }
        if self.runner == core::RunnerKind::VictoryBogdy {
            ui.add_space(4.0);
            let (text, color) = if self.victory_state == core::VictoryBogdyExeState::Other {
                (
                    "Note: this Victory Bogdy build is not recognised, so only controller support will be installed for it.",
                    AMBER,
                )
            } else {
                (VICTORY_NOTE, MUTED)
            };
            ui.label(RichText::new(text).size(11.5).color(color));
        }
    }

    fn summary_row(&self, ui: &mut egui::Ui, label: &str, value: &str, value_color: Color32) {
        ui.horizontal(|ui| {
            ui.scope(|ui| {
                ui.set_width(120.0);
                ui.label(RichText::new(label).size(12.0).color(MUTED));
            });
            ui.label(RichText::new(value.to_string()).size(12.0).strong().color(value_color));
        });
        ui.add_space(8.0);
    }

    fn draw_modal(&mut self, ctx: &egui::Context) {
        let intent = match &self.modal {
            None => ModalIntent::None,
            Some(Modal::Message { title, body, error }) => {
                let mut intent = ModalIntent::None;
                egui::Window::new(title.clone())
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .collapsible(false)
                    .resizable(false)
                    .max_width(460.0)
                    .frame(egui::Frame::window(&ctx.style())
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .rounding(RADIUS))
                    .show(ctx, |ui| {
                        ui.scope(|ui| {
                            ui.set_width(420.0);
                            ui.add_space(8.0);
                            ui.label(RichText::new(body.clone()).size(13.0).color(INK));
                        });
                        ui.add_space(16.0);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                let ok = egui::Button::new(
                                    RichText::new("OK").color(Color32::WHITE).size(13.0),
                                )
                                .fill(if *error { DANGER } else { VIOLET })
                                .rounding(6.0)
                                .min_size(Vec2::new(90.0, 34.0));
                                if ui.add(ok).clicked() {
                                    intent = ModalIntent::Close;
                                }
                            },
                        );
                    });
                intent
            }
            Some(Modal::Confirm { title, body, action }) => {
                let mut intent = ModalIntent::None;
                egui::Window::new(title.clone())
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .collapsible(false)
                    .resizable(false)
                    .max_width(460.0)
                    .frame(egui::Frame::window(&ctx.style())
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .rounding(RADIUS))
                    .show(ctx, |ui| {
                        ui.scope(|ui| {
                            ui.set_width(420.0);
                            ui.add_space(8.0);
                            ui.label(RichText::new(body.clone()).size(13.0).color(INK));
                        });
                        ui.add_space(16.0);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .add(primary_button(action.label(), Vec2::new(100.0, 34.0)))
                                    .clicked()
                                {
                                    intent = ModalIntent::Confirm;
                                }
                                ui.add_space(8.0);
                                if ui
                                    .add(secondary_button("Cancel", Vec2::new(80.0, 34.0)))
                                    .clicked()
                                {
                                    intent = ModalIntent::Close;
                                }
                            },
                        );
                    });
                intent
            }
        };

        match intent {
            ModalIntent::Close => {
                self.modal = None;
            }
            ModalIntent::Confirm => {
                if let Some(Modal::Confirm { action, .. }) = self.modal.take() {
                    self.execute_confirm(action);
                }
            }
            ModalIntent::None => {}
        }
    }

    fn execute_confirm(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::Install => {
                if self.step == 0 {
                    if self.bin.is_none() {
                        self.modal = Some(Modal::message(
                            "No folder selected".to_string(),
                            "Please select a game folder first.".to_string(),
                            true,
                        ));
                        return;
                    }
                }
                if self.step < 2 {
                    self.step += 1;
                    return;
                }
                // Step 2: perform install
                let Some(bin) = self.bin.clone() else {
                    self.modal = Some(Modal::message(
                        "Missing folder".to_string(),
                        "Choose your game folder first.".to_string(),
                        true,
                    ));
                    return;
                };
                let mode = if self.install_controller {
                    core::InstallMode::UnlockAndController
                } else {
                    core::InstallMode::UnlockOnly
                };
                let slot = self.slot;
                self.step = 0;
                self.bin = None;
                self.bin_found_auto = false;
                self.refresh_bin_text();
                match core::install(&bin, mode, slot) {
                    Ok(result) => {
                        self.modal = Some(Modal::message(
                            "Installation complete".to_string(),
                            result,
                            false,
                        ));
                    }
                    Err(e) => {
                        self.modal = Some(Modal::message(
                            "Installation failed".to_string(),
                            e,
                            true,
                        ));
                    }
                }
            }
            ConfirmAction::RemoveController { bin } => {
                match core::remove_controller_support(&bin) {
                    Ok(result) => {
                        self.modal = Some(Modal::message(
                            "Remove controller support".to_string(),
                            result,
                            false,
                        ));
                    }
                    Err(e) => {
                        self.modal = Some(Modal::message(
                            "Remove controller support failed".to_string(),
                            e,
                            true,
                        ));
                    }
                }
            }
            ConfirmAction::RestoreBackup { bin, backup } => {
                match core::restore_xinput(&bin, &backup) {
                    Ok(result) => {
                        self.modal = Some(Modal::message(
                            "Restore backup".to_string(),
                            result,
                            false,
                        ));
                    }
                    Err(e) => {
                        self.modal = Some(Modal::message(
                            "Restore failed".to_string(),
                            e,
                            true,
                        ));
                    }
                }
            }
            ConfirmAction::RestoreOriginal { bin: _bin } => {
                if let Some(bin) = self.bin.clone() {
                    match core::install_xinput(&bin) {
                        Ok(result) => {
                            self.modal = Some(Modal::message(
                                "Restore original".to_string(),
                                result,
                                false,
                            ));
                        }
                        Err(e) => {
                            self.modal = Some(Modal::message(
                                "Restore failed".to_string(),
                                e,
                                true,
                            ));
                        }
                    }
                }
            }
            ConfirmAction::Disable { bin: _bin } => {
                if let Some(bin) = self.bin.clone() {
                    match core::disable_xinput(&bin) {
                        Ok(result) => {
                            self.modal = Some(Modal::message(
                                "Disable unlocker".to_string(),
                                result,
                                false,
                            ));
                        }
                        Err(e) => {
                            self.modal = Some(Modal::message(
                                "Disable failed".to_string(),
                                e,
                                true,
                            ));
                        }
                    }
                }
            }
            ConfirmAction::RestoreLarpExe { bin: _ } => {
                if let Some(bin) = self.bin.clone() {
                    match core::restore_larp_exe_backup(&bin) {
                        Ok(report) => {
                            self.modal = Some(Modal::message(
                                "Restore original larp.exe".to_string(),
                                format!(
                                    "Original larp.exe restored: {}\nSHA-256: {}",
                                    report.exe.display(),
                                    report.sha256_after
                                ),
                                false,
                            ));
                        }
                        Err(e) => {
                            self.modal = Some(Modal::message(
                                "Restore failed".to_string(),
                                e.to_string(),
                                true,
                            ));
                        }
                    }
                }
            }
            ConfirmAction::RestoreMinixsExe { bin: _ } => {
                if let Some(bin) = self.bin.clone() {
                    match core::restore_minixs_backup(&bin) {
                        Ok(report) => {
                            self.modal = Some(Modal::message(
                                "Restore original MiniXS.exe".to_string(),
                                format!(
                                    "Original MiniXS.exe restored: {}\nSHA-256: {}",
                                    report.exe.display(),
                                    report.sha256_after
                                ),
                                false,
                            ));
                        }
                        Err(e) => {
                            self.modal = Some(Modal::message(
                                "Restore failed".to_string(),
                                e.to_string(),
                                true,
                            ));
                        }
                    }
                }
            }
            ConfirmAction::RestoreVictoryExe { bin: _ } => {
                if let Some(bin) = self.bin.clone() {
                    match core::restore_victory_bogdy_backup(&bin) {
                        Ok(report) => {
                            self.modal = Some(Modal::message(
                                "Restore original Victory exe".to_string(),
                                format!(
                                    "Original Victory Bogdy exe restored: {}\nSHA-256: {}",
                                    report.exe.display(),
                                    report.sha256_after
                                ),
                                false,
                            ));
                        }
                        Err(e) => {
                            self.modal = Some(Modal::message(
                                "Restore failed".to_string(),
                                e.to_string(),
                                true,
                            ));
                        }
                    }
                }
            }
        }
    }

    fn start_restore_backup(&mut self) -> Option<Modal> {
        let bin = self.bin.clone()?;
        // Look for the newest valid installer-created xinput1_4.dll backup
        let backup = match core::find_latest_xinput_backup(&bin) {
            Some(p) => p,
            None => return Some(Modal::message(
                "Restore backup".to_string(),
                "No xinput1_4.dll backup found in game folder.\nInstall the unlocker first, which creates a backup.".to_string(),
                true,
            )),
        };
        Some(Modal::Confirm {
            title: "Restore backup".to_string(),
            body: format!(
                "Restore the xinput1_4.dll backup?\n\nBackup: {}\nGame folder: {}",
                backup.display(),
                bin.display()
            ),
            action: ConfirmAction::RestoreBackup {
                bin,
                backup,
            },
        })
    }

    fn start_restore_original(&mut self) -> Option<Modal> {
        let bin = self.bin.clone()?;
        Some(Modal::Confirm {
            title: "Restore original unlocker".to_string(),
            body: format!(
                "Restore the original (unlocked) xinput1_4.dll?\n\nGame folder: {}\n\nThis keeps controller support if installed.",
                bin.display()
            ),
            action: ConfirmAction::RestoreOriginal { bin },
        })
    }

    fn start_disable(&mut self) -> Option<Modal> {
        let bin = self.bin.clone()?;
        Some(Modal::Confirm {
            title: "Disable unlocker".to_string(),
            body: format!(
                "Disable the unlocker DLL?\n\nGame folder: {}\n\nThe original file is restored and the unlocker is removed.",
                bin.display()
            ),
            action: ConfirmAction::Disable { bin },
        })
    }

    fn start_restore_larp_exe(&mut self) -> Option<Modal> {
        let bin = self.bin.clone()?;
        if core::find_latest_larp_exe_backup(&bin).is_none() {
            return Some(Modal::message(
                "Restore original larp.exe".to_string(),
                "No larp.exe backup found. Install the unlocker first, which creates a backup."
                    .to_string(),
                true,
            ));
        }
        Some(Modal::Confirm {
            title: "Restore original larp.exe".to_string(),
            body: format!(
                "Restore the original larp.exe from backup?\n\nGame folder: {}\n\nThe patched exe is backed up first.",
                bin.display()
            ),
            action: ConfirmAction::RestoreLarpExe { bin },
        })
    }

    fn start_restore_minixs_exe(&mut self) -> Option<Modal> {
        let bin = self.bin.clone()?;
        if core::find_latest_minixs_backup(&bin).is_none() {
            return Some(Modal::message(
                "Restore original MiniXS.exe".to_string(),
                "No MiniXS.exe backup found. Install the unlocker first, which creates a backup."
                    .to_string(),
                true,
            ));
        }
        Some(Modal::Confirm {
            title: "Restore original MiniXS.exe".to_string(),
            body: format!(
                "Restore the original MiniXS.exe from backup?\n\nGame folder: {}\n\nThe patched exe is backed up first.",
                bin.display()
            ),
            action: ConfirmAction::RestoreMinixsExe { bin },
        })
    }

    fn start_restore_victory_exe(&mut self) -> Option<Modal> {
        let bin = self.bin.clone()?;
        if core::find_latest_victory_backup(&bin).is_none() {
            return Some(Modal::message(
                "Restore original Victory exe".to_string(),
                "No Victory Bogdy exe backup found. Install the unlocker first, which creates a backup."
                    .to_string(),
                true,
            ));
        }
        Some(Modal::Confirm {
            title: "Restore original Victory exe".to_string(),
            body: format!(
                "Restore the original Victory Bogdy exe from backup?\n\nGame folder: {}\n\nThe patched exe is backed up first.",
                bin.display()
            ),
            action: ConfirmAction::RestoreVictoryExe { bin },
        })
    }

    fn start_remove_controller(&mut self) -> Option<Modal> {
        let bin = self.bin.clone()?;
        Some(Modal::Confirm {
            title: "Remove controller support".to_string(),
            body: format!(
                "Remove the controller proxy installed by this installer?\n\nGame folder: {}\n\nOn LarpCity, Vodka, MiniXS/MiniVI and Victory Bogdy the proxy is removed and a previous xinput1_4.dll backup (for example Kerosene's) is restored when available. On Gimzzy-Larp/CNF Larp the proxy is replaced by the plain unlocker DLL. The game unlock and any patched exe are kept.",
                bin.display()
            ),
            action: ConfirmAction::RemoveController { bin },
        })
    }

    fn start_patch_icon(&mut self) -> Option<Modal> {
        let bin = self.bin.clone()?;
        match core::patch_runner_icon(&bin) {
            Ok(report) => Some(Modal::message(
                "Patch exe icon".to_string(),
                format!(
                    "The runner exe now uses the GTA VI icon.\n\nExe: {}\nBackup: {}\nIcon frames: {} ({} old resource(s) removed){}",
                    report.exe.display(),
                    report.backup.display(),
                    report.frames,
                    report.removed,
                    if report.was_signed {
                        "\n\nWarning: the exe was signed; its signature is now invalid."
                    } else {
                        ""
                    }
                ),
                false,
            )),
            Err(e) => Some(Modal::message("Patch exe icon".to_string(), e, true)),
        }
    }

    fn compat_line(&self) -> Option<(String, Color32)> {
        self.bin.as_ref()?;
        let exe = self
            .exe_name
            .clone()
            .unwrap_or_else(|| "no game executable found".to_string());
        Some(match self.runner {
            core::RunnerKind::Gimzzy => (
                format!("Detected {exe} — Gimzzy runner: unlock + controller supported."),
                GREEN,
            ),
            core::RunnerKind::LarpCity => (
                format!(
                    "Detected {exe} — LarpCity runner: unlock (larp.exe patch) + controller supported."
                ),
                GREEN,
            ),
            core::RunnerKind::Vodka => (
                format!(
                    "Detected {exe} — Vodka runner: unlock (vodka.exe patch) + controller supported."
                ),
                GREEN,
            ),
            core::RunnerKind::MiniXs => (
                format!("Detected {exe} — MiniXS/MiniVI runner: unlock (exe patch) + controller supported."),
                CYAN,
            ),
            core::RunnerKind::VictoryBogdy => (
                format!("Detected {exe} — Victory Bogdy runner: unlock (exe patch) + controller supported."),
                CYAN,
            ),
            core::RunnerKind::Unknown => match self.larp_state {
                core::LarpExeState::Unpatched | core::LarpExeState::Patched => (
                    format!(
                        "Detected {exe} — LarpCity-style build: unlock (larp.exe patch) + controller supported."
                    ),
                    GREEN,
                ),
                _ => (format!("Detected: {exe}"), MUTED),
            },
        })
    }

    fn pick_bin(&self) -> Result<Option<PathBuf>, String> {
        let mut dialog = rfd::FileDialog::new().set_title(PICKER_TITLE);
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                dialog = dialog.set_directory(dir);
            }
        }
        let folder = dialog.pick_folder();
        if let Some(folder) = folder {
            let bin = core::resolve_bin(&folder);
            Ok(Some(bin))
        } else {
            Ok(None)
        }
    }

    fn spawn_check_controller(&mut self) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static DIAGNOSTIC_RUNNING: AtomicBool = AtomicBool::new(false);
        if DIAGNOSTIC_RUNNING.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::spawn(move || {
            let _ = crate::diagnostic::run_for_gui();
            DIAGNOSTIC_RUNNING.store(false, Ordering::SeqCst);
        });
    }

    fn secondary_button(
        &self,
        ui: &mut egui::Ui,
        text: &str,
        size: Vec2,
    ) -> egui::Response {
        egui::Button::new(RichText::new(text).color(INK).size(13.0))
            .fill(CARD)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .rounding(6.0)
            .min_size(size)
            .ui(ui)
    }
}

impl eframe::App for InstallerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.step == 0 && !self.auto_checked {
            self.auto_checked = true;
            if self.bin.is_none() {
                if let Some(found) = core::find_game_bin_auto() {
                    self.bin = Some(found);
                    self.bin_found_auto = true;
                    self.refresh_bin_text();
                }
            }
        }

        self.draw_sidebar(ctx);
        self.draw_content(ctx);
        self.draw_modal(ctx);
    }
}

fn primary_button(text: &str, size: Vec2) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(Color32::WHITE).size(13.0))
        .fill(VIOLET)
        .rounding(6.0)
        .min_size(size)
}

fn secondary_button(text: &str, size: Vec2) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(INK).size(13.0))
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(6.0)
        .min_size(size)
}

pub fn run() {
    // Runtime window icon (title bar + taskbar). Without this eframe
    // substitutes its default egui icon, overriding the exe's embedded
    // icon resource. The 256px GTA frame is the same artwork as the
    // embedded app.ico used by the file/taskbar icon resource.
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1040.0, 720.0])
        .with_min_inner_size([900.0, 620.0])
        .with_title("Ultimate + Vintage Unlocker");
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Ultimate + Vintage Unlocker",
        options,
        Box::new(|cc| Ok(Box::new(InstallerApp::new(cc)))),
    );
    if let Err(e) = result {
        eprintln!("Failed to start installer: {e}");
        std::process::exit(1);
    }
}
