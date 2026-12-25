//! Saving the current run and continuing it. The file format is in `save/run_save.rs`.

use std::time::Duration;

use winit::keyboard::KeyCode;

use super::{PloutoApp, LIVE_CHECK_S};
use crate::save::progress::load_progress;
use crate::save::run_save::{self, Found, Reason, Restore, Summary, Unusable};
use crate::sim::archetypes::get_archetype;
use crate::sim::daily::today_iso;
use crate::sim::replay::RunChangeKind;
use crate::sim::state::SimState;
use crate::ui::save_ui::{Dialog, DialogAction, DialogKind};
use crate::ui::screens::AppScreen;

/// Replay time per frame while restoring; the rest of the frame keeps the window responsive.
const RESTORE_SLICE: Duration = Duration::from_millis(30);

/// A saved run being rebuilt.
pub(super) struct Restoring {
    pub(super) restore: Restore,
    summary: Summary,
    crate_version: String,
    from_backup: bool,
}

/// The line under the Continue button.
fn summary_line(s: &Summary) -> String {
    let mode = match (s.daily.is_some(), s.difficulty.as_str()) {
        (true, _) => "Daily",
        (_, "easy") => "Easy",
        (_, "hard") => "Hard",
        _ => "Normal",
    };
    format!(
        "Wave {} · Level {} · {} · {mode}",
        s.wave,
        s.level,
        get_archetype(&s.ship).name
    )
}

fn dead_message(reason: Reason, paid: i32) -> String {
    let why = match reason {
        Reason::OtherVersion => "This run was saved by an older version and can't be continued.",
        Reason::Damaged => "The saved run is damaged and can't be continued.",
        Reason::DailyOver => "That Daily Challenge has ended, so it can't be continued.",
    };
    if paid > 0 {
        format!("{why} It paid out {paid} Stardust.")
    } else {
        why.to_string()
    }
}

impl PloutoApp {
    /// Reads the saved run for the main menu. One that cannot be continued is paid out here.
    pub(super) fn refresh_saved_run(&mut self) {
        let Some(path) = self.save_path.clone() else {
            return;
        };
        let line = match run_save::find(&path, &today_iso()) {
            Found::Ready { saved, .. } => Some(summary_line(&saved.summary)),
            Found::Dead(Unusable { reason, summary }) => {
                let paid = run_save::pay_out(&path, &self.progress_path, summary.as_ref());
                self.progress = load_progress(&self.progress_path);
                self.dialog = Some(Dialog::notice(dead_message(reason, paid)));
                None
            }
            Found::Nothing => None,
        };
        self.menu.set_continue(line);
    }

    /// Writes the live run to disk. False when there is nothing to save or the write failed.
    pub(super) fn save_run(&mut self) -> bool {
        match (&self.save_path, &self.recorder, &self.sim) {
            (Some(path), Some(rec), Some(sim)) if !self.game_over_settled && !sim.game_over => {
                let saved = run_save::write(path, rec, sim);
                if !saved {
                    eprintln!("[save] could not write {}", path.display());
                    // Said once, until a save works again. Play goes on.
                    if !self.save_warned {
                        self.hud
                            .toasts
                            .push("Run Not Saved", "Check the free space on your device");
                    }
                }
                self.save_warned = !saved;
                saved
            }
            _ => false,
        }
    }

    pub(super) fn save_and_quit(&mut self) {
        if self.save_path.is_none() {
            // Developer capture: nothing is saved, so this is an ordinary quit.
            self.quit_run_to_menu();
        } else if self.save_run() {
            self.game_over_settled = true;
            self.enter_screen(AppScreen::Menu);
        } else {
            self.dialog = Some(Dialog::notice(
                "Could not save the run. Check the free space on your device.",
            ));
        }
    }

    /// Removes the saved run once its run is over.
    pub(super) fn drop_saved_run(&mut self) {
        if let Some(path) = &self.save_path {
            run_save::remove(path);
        }
    }

    /// A new run replaces the saved one: pay it out.
    pub(super) fn end_saved_run(&mut self) {
        let Some(path) = &self.save_path else {
            return;
        };
        let summary = match run_save::find(path, &today_iso()) {
            Found::Ready { saved, .. } => Some(saved.summary),
            Found::Dead(dead) => dead.summary,
            Found::Nothing => return,
        };
        run_save::pay_out(path, &self.progress_path, summary.as_ref());
        self.menu.set_continue(None);
    }

    /// True when a question has to be answered before a new run starts.
    pub(super) fn ask_before_new_run(&mut self, daily: bool) -> bool {
        let ask = self.menu.has_continue();
        if ask {
            self.dialog = Some(Dialog::new_run(daily));
        }
        ask
    }

    pub(super) fn begin_continue(&mut self) {
        let Some(path) = self.save_path.clone() else {
            return;
        };
        match run_save::find(&path, &today_iso()) {
            Found::Ready { saved, from_backup } => {
                self.audio.cue("ui_click", 0.85);
                self.restoring = Some(Restoring {
                    restore: Restore::new(saved.recording),
                    summary: saved.summary,
                    crate_version: saved.crate_version,
                    from_backup,
                });
            }
            // The file changed since the menu read it.
            _ => self.refresh_saved_run(),
        }
    }

    /// Advances a restore by one slice; opens the run when it is done.
    pub(super) fn tick_restore(&mut self) {
        let Some(job) = &mut self.restoring else {
            return;
        };
        if !job.restore.advance(RESTORE_SLICE) {
            return;
        }
        let Some(job) = self.restoring.take() else {
            return;
        };
        let Restoring {
            restore,
            summary,
            crate_version,
            from_backup,
        } = job;
        match restore.finish() {
            Some((sim, recorder)) => {
                self.recorder = Some(recorder);
                self.open_restored_run(sim);
                if from_backup {
                    self.dialog = Some(Dialog::notice(format!(
                        "The latest save was damaged. Continuing from wave {}.",
                        summary.wave
                    )));
                }
            }
            None => self.restore_failed(&summary, &crate_version, from_backup),
        }
    }

    /// The replay did not reproduce the saved state: try the backup, else pay the run out.
    fn restore_failed(&mut self, summary: &Summary, crate_version: &str, from_backup: bool) {
        let Some(path) = self.save_path.clone() else {
            return;
        };
        let used = if from_backup {
            run_save::backup_path(&path)
        } else {
            path.clone()
        };
        let removed = std::fs::remove_file(used).is_ok();
        if removed && matches!(run_save::find(&path, &today_iso()), Found::Ready { .. }) {
            self.begin_continue();
            return;
        }
        let reason = if crate_version == env!("CARGO_PKG_VERSION") {
            Reason::Damaged
        } else {
            Reason::OtherVersion
        };
        let paid = run_save::pay_out(&path, &self.progress_path, Some(summary));
        self.progress = load_progress(&self.progress_path);
        self.menu.set_continue(None);
        self.dialog = Some(Dialog::notice(dead_message(reason, paid)));
    }

    /// Restores what the app keeps beside the simulation, without replaying sounds or popups,
    /// and stops on the pause screen or on the choice that was open.
    fn open_restored_run(&mut self, mut sim: SimState) {
        let (view_w, view_h) = self.view_size();
        let (sim_w, sim_h) = Self::simulation_view_size(view_w, view_h);
        // Display settings, auto-fire and the window may have changed since the run was saved.
        // Each change is recorded, so the next save replays the same way.
        let mut runtime = sim.runtime.clone();
        self.settings.apply_to_runtime(&mut runtime);
        runtime.arena_margin = sim.runtime.arena_margin;
        let mut changes = Vec::new();
        if format!("{runtime:?}") != format!("{:?}", sim.runtime) {
            sim.runtime = runtime.clone();
            changes.push(RunChangeKind::Runtime(Box::new(runtime.clone())));
        }
        self.runtime_cfg = runtime;
        if sim.auto_shoot != self.settings.auto_shoot {
            sim.auto_shoot = self.settings.auto_shoot;
            changes.push(RunChangeKind::AutoShoot(sim.auto_shoot));
        }
        if (sim_w, sim_h) != (sim.perception_mem.view_w, sim.perception_mem.view_h) {
            sim.on_view_resized(sim_w, sim_h, sim.arena_margin);
            changes.push(RunChangeKind::Resize {
                width: sim_w,
                height: sim_h,
            });
        }
        if let Some(rec) = &mut self.recorder {
            for change in changes {
                rec.push_change(change, &sim);
            }
        }

        self.progress = load_progress(&self.progress_path);
        self.world.reset(&sim);
        // The camera only follows during play, so settle it before the paused frame.
        for _ in 0..90 {
            self.world
                .update_camera(&sim, view_w as f32, view_h as f32, None, 1.0 / 30.0);
        }
        self.hud.prime(&sim);
        self.sim = Some(sim);
        self.game_over_settled = false;
        self.accumulator = 0.0;
        // Achievements the run already reached are marked as announced.
        self.live_toasted.clear();
        self.live_check_acc = LIVE_CHECK_S;
        self.check_live_unlocks(0.0);
        self.hud.toasts.clear();
        self.audio.play_music(Some("game"), 0.45);
        self.open_waiting_screen();
    }

    /// The open choice of a restored run, or the pause screen. Never live combat.
    fn open_waiting_screen(&mut self) {
        if self.sim.as_ref().is_some_and(|sim| sim.victory_pending) {
            self.victory_delay = None;
            self.open_victory();
            return;
        }
        let Some(sim) = &self.sim else {
            return;
        };
        if let Some(stop) = sim.pending_stop {
            self.open_stop(stop);
            return;
        }
        if let Some(offer) = &sim.pending_boss_reward {
            self.boss_reward_ui.open_with_context(
                &offer.temp_options,
                &offer.perm_options,
                &sim.active_temp_rewards,
                &sim.run_permanent_rewards,
            );
            let boss = sim.enemy_combo_text.strip_prefix("BOSS ").unwrap_or("");
            self.boss_reward_ui
                .set_victory(sim.wave - 1, boss, self.settings.colorblind_palette);
            // Each boss reward ends with the upgrade, so a trailing boon is this boss's.
            if let Some(last) = self.recorder.as_ref().and_then(|r| r.rewards.last()) {
                if !last.temp_key.is_empty() {
                    self.boss_reward_ui.skip_boon(&last.temp_key);
                }
            }
            self.enter_screen(AppScreen::BossReward);
        } else if let Some(offer) = &sim.pending_mutation_offer {
            self.boss_reward_ui.rerolls_left = sim.rerolls_left;
            self.boss_reward_ui.families = sim.families.clone();
            self.boss_reward_ui
                .open_mutation_draft(offer, &sim.mutations);
            self.enter_screen(AppScreen::BossReward);
        } else {
            self.enter_screen(AppScreen::Paused);
        }
    }

    pub(super) fn dialog_key(&mut self, code: KeyCode) {
        let side = match code {
            KeyCode::ArrowLeft | KeyCode::KeyA | KeyCode::ArrowUp | KeyCode::KeyW => -1,
            KeyCode::ArrowRight | KeyCode::KeyD | KeyCode::ArrowDown | KeyCode::KeyS => 1,
            _ => 0,
        };
        let activate = matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space);
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let action = dialog.on_key(side, activate, code == KeyCode::Escape);
        self.dialog_action(action);
    }

    pub(super) fn dialog_press(&mut self) {
        let (view_w, view_h) = self.view_size();
        let [x, y] = self.mouse_screen;
        let (Some(dialog), Some(renderer)) = (&self.dialog, &self.renderer) else {
            return;
        };
        let action = dialog.on_press(&renderer.text.fonts, x, y, view_w, view_h);
        self.dialog_action(action);
    }

    fn dialog_action(&mut self, action: DialogAction) {
        if action == DialogAction::None {
            return;
        }
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        if action != DialogAction::Confirm {
            return;
        }
        match dialog.kind {
            DialogKind::NewRun { daily } => {
                self.end_saved_run();
                if let Some((_, d)) =
                    self.fade
                        .trigger(AppScreen::Playing, daily, self.settings.reduced_motion)
                {
                    self.start_run(d);
                }
            }
            DialogKind::EndRun => self.quit_run_to_menu(),
            DialogKind::Restart => self.restart_run(),
            DialogKind::Quit => self.quit_requested = true,
            DialogKind::Notice => {}
        }
    }
}
