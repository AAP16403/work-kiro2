mod continue_run;

use std::collections::HashSet;
#[cfg(not(target_os = "android"))]
use std::fs::File;
#[cfg(not(target_os = "android"))]
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{
    ElementState, KeyEvent, MouseButton, Touch as WinitTouch, TouchPhase as WinitTouchPhase,
    WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
#[cfg(not(target_os = "android"))]
use winit::window::Icon;
use winit::window::{Fullscreen, Window, WindowAttributes, WindowId};

#[cfg(not(target_os = "android"))]
use crate::assets::resolve_asset;
use crate::assets::resolve_data_file;
use crate::audio::AudioManager;
use crate::input::gamepad::{GamepadManager, PadButton, PadEvent, PadSnapshot};
use crate::input::aim_assist::{AimAssist, Buttons};
use crate::input::bindings::{self, Action};
use crate::input::glyphs::InputDevice;
use crate::input::mapping::{
    apply_radial_deadzone, screen_to_world_input, stick_to_aim_dir, stick_to_move, stick_to_nav,
    window_to_screen, NavDir4, NavRepeat, AIM_DISTANCE, AIM_FIRE_THRESHOLD, TRIGGER_THRESHOLD,
};
use crate::input::rumble::{rumble_for_events, RumbleRequest};
use crate::input::touch::{
    TouchConfig, TouchControls, TouchEvent, TouchHandedness, TouchLayout, TouchOwner, TouchPhase,
    TouchStickMode,
};
use crate::render::bloom::PostFxUniform;
use crate::render::pacing::{FramePacer, Pace};
use crate::render::text::{AlignX, AlignY, FontId};
use crate::render::world::WorldRenderer;
use crate::render::{FrameRenderer, GpuContext};
use crate::save::progress::{
    end_run, ensure_progress_file, evaluate_live, load_progress, totals_of, EndRunSummary,
    ProgressData, RunContext,
};
use crate::save::scores::{ensure_high_scores_file, submit_score, top_score, SubmitOutcome};
use crate::save::run_save;
use crate::save::wins::{record_win, WinRecord};
use crate::sim::meta::stardust_for_run;
use crate::sim::victory::enter_endless;
use crate::sim::intermission::close_stop;
use crate::sim::shop::{self, Offer};
use crate::ui::shop::{Say, ShopAction, ShopScreen};
use crate::ui::victory::{VictoryAction, VictoryScreen, VictoryStats};
use crate::save::settings::{load_settings, save_settings, UserSettings};
use crate::sim::achievements::{
    name_of, progress_of, AchCondition, AchTotals, AchievementDef, RunStats, ACHIEVEMENTS,
};
use crate::sim::config::RuntimeConfig;
use crate::sim::daily::{challenge_for_date, today_iso, DailyResult, DAILY_ARENA_MARGIN};
use crate::sim::math::Vec2;
use crate::sim::replay::{Recorder, RunChangeKind};
use crate::sim::state::{BossRewardOffer, RunSetup, SimEvent, SimInput, SimState};
use crate::sim::step::{
    apply_boss_perm_reward, apply_boss_temp_reward, apply_mutation_choice, reroll_mutation_offer,
    step,
};
use crate::ui::hangar::{HangarAction, HangarScreen, NavDir};
use crate::ui::hud::HudState;
use crate::ui::save_ui::{draw_restoring, Dialog};
use crate::ui::screens::{
    AppScreen, BossRewardAction, BossRewardScreen, GameOverAction, GameOverScreen, GuideAction,
    GuideScreen, MenuAction, MenuScreen, PauseAction, PauseScreen, ScreenFade, SettingsAction,
    SettingsScreen,
};
use crate::ui::theme::{draw_panel, pt_px, ui_scale, UiRect, ACCENT, PANEL, TEXT};

const FIXED_DT: f32 = 1.0 / 60.0;
const MAX_SUBSTEPS: usize = 4;
/// Seconds between mid-run achievement checks (a check also runs when the wave changes).
/// Seconds the final boss's death plays before the victory screen.
const VICTORY_DELAY_S: f32 = 2.5;
const LIVE_CHECK_S: f32 = 0.5;
const RUMBLE_STOP: RumbleRequest = RumbleRequest {
    strong: 0.0,
    weak: 0.0,
    duration_ms: 0,
};

#[derive(Debug, Clone, Default)]
pub struct AppConfig {
    pub record_path: Option<PathBuf>,
}

pub fn run_desktop_game(config: AppConfig) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| format!("create event loop failed: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = PloutoApp::new(config);
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("event loop error: {e}"))
}

#[cfg(target_os = "android")]
pub fn run_android_game(
    android_app: winit::platform::android::activity::AndroidApp,
) -> Result<(), String> {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    let private_root = android_app
        .internal_data_path()
        .ok_or_else(|| "Android did not provide app-private storage".to_string())?
        .join("plouto");
    let profile_root = private_root.join("profile");
    std::fs::create_dir_all(&profile_root)
        .map_err(|e| format!("create private profile directory: {e}"))?;
    std::env::set_var("PLOUTO_DATA_DIR", &profile_root);
    crate::assets::extract_android_assets(&android_app.asset_manager(), &private_root)?;
    crate::assets::set_asset_root(private_root);
    crate::android_platform::init(android_app.clone());

    let mut builder = EventLoop::<()>::builder();
    builder.with_android_app(android_app);
    let event_loop = builder
        .build()
        .map_err(|e| format!("create Android event loop failed: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = PloutoApp::new(AppConfig::default());
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("Android event loop error: {e}"))
}

#[cfg(not(target_os = "android"))]
fn load_window_icon() -> Option<Icon> {
    let path = resolve_asset("laser-gun_38685.ico")?;
    let file = File::open(path).ok()?;
    let dir = ico::IconDir::read(BufReader::new(file)).ok()?;
    let entry = dir
        .entries()
        .iter()
        .max_by_key(|e| (e.width() as u32) * (e.height() as u32))?;
    let image = entry.decode().ok()?;
    let w = image.width();
    let h = image.height();
    let rgba = image.rgba_data().to_vec();
    Icon::from_rgba(rgba, w, h).ok()
}

struct PloutoApp {
    config: AppConfig,
    window: Option<Arc<Window>>,
    gpu: Option<GpuContext>,
    renderer: Option<FrameRenderer>,

    settings_path: PathBuf,
    progress_path: PathBuf,
    scores_path: PathBuf,
    menu_best_score: i32,

    settings: UserSettings,
    runtime_cfg: RuntimeConfig,
    progress: ProgressData,
    audio: AudioManager,

    screen: AppScreen,
    fade: ScreenFade,
    /// Where the settings screen returns to: the menu or the pause screen.
    settings_return: AppScreen,
    pacer: FramePacer,
    /// Set by the quit dialog; the event loop exits on its next pass.
    quit_requested: bool,
    /// An autosave has failed and the player has been told.
    save_warned: bool,
    world: WorldRenderer,
    hud: HudState,
    menu: MenuScreen,
    settings_ui: SettingsScreen,
    guide: GuideScreen,
    hangar: HangarScreen,
    pause_ui: PauseScreen,
    boss_reward_ui: BossRewardScreen,
    game_over_ui: GameOverScreen,
    victory_ui: VictoryScreen,
    sector_ui: crate::ui::sector_choice::SectorScreen,
    shop_ui: ShopScreen,
    /// Seconds left for the final boss's death effects before the victory screen.
    victory_delay: Option<f32>,
    /// The win saved when the boss fell: (names unlocked, Stardust added).
    banked_win: Option<(Vec<String>, i32)>,

    sim: Option<SimState>,
    recorder: Option<Recorder>,
    /// The saved-run file; `None` in command-line runs, which never touch it.
    save_path: Option<PathBuf>,
    restoring: Option<continue_run::Restoring>,
    dialog: Option<Dialog>,
    game_over_settled: bool,
    /// Achievement ids already toasted during the current run (mid-run unlocks).
    live_toasted: Vec<&'static str>,
    /// Seconds since the last mid-run achievement check.
    live_check_acc: f32,
    /// Wave number seen at the last mid-run achievement check.
    live_check_wave: i32,

    keys: HashSet<KeyCode>,
    mouse_screen: [f32; 2],
    mouse_left_down: bool,
    fire_queued: bool,
    mouse_right_down: bool,
    dash_queued: bool,
    ultra_queued: bool,
    touch: TouchControls,
    touch_density: f32,
    safe_insets: crate::android_platform::SafeInsets,
    insets_refresh_frames: u8,
    accumulator: f32,

    last_frame: Instant,
    #[cfg(target_os = "android")]
    next_android_frame: Instant,
    elapsed_t: f32,
    show_perf_overlay: bool,
    fps_smooth: f32,
    sim_ms_smooth: f32,

    daily_date: String,
    daily_mut_id: String,

    gamepad: GamepadManager,
    nav_repeat: NavRepeat,
    input_device: InputDevice,
    last_aim_dir: Vec2,
    /// Takes over the aim on touch while Boost, Dash or Ultra is in use.
    aim_assist: AimAssist,
    last_os_cursor: Option<[f32; 2]>,
    pad_last_t: Instant,
    /// When the currently playing rumble ends, used to rate-limit requests.
    rumble_until: Option<Instant>,
    /// Strength of the currently playing rumble (max of strong and weak).
    rumble_strength: f32,
}

impl PloutoApp {
    fn new(config: AppConfig) -> Self {
        let settings_path = resolve_data_file("user_settings.json");
        let progress_path = resolve_data_file("progress.json");
        let scores_path = resolve_data_file("high_scores.json");

        if config.record_path.is_none() {
            ensure_progress_file(&progress_path);
            ensure_high_scores_file(&scores_path);
        }

        let settings = load_settings(&settings_path);
        apply_display_globals(&settings);
        let progress = load_progress(&progress_path);

        let mut runtime_cfg = RuntimeConfig::from_defaults();
        settings.apply_to_runtime(&mut runtime_cfg);

        let mut audio = AudioManager::new(settings.sfx_volume, settings.music_volume);
        audio.play_music(Some("menu"), 0.6);

        let mut menu = MenuScreen::new();
        menu.set_loadout(&progress, &settings);
        let settings_ui = SettingsScreen::new(
            settings.clone(),
            runtime_cfg.enable_advanced_fx,
            runtime_cfg.use_player_art,
        );
        let daily_date = today_iso();
        let daily_mut_id = challenge_for_date(&daily_date)
            .expect("UTC today is a valid daily challenge date")
            .mutator_id
            .to_string();

        let save_path = config
            .record_path
            .is_none()
            .then(|| resolve_data_file(run_save::FILE_NAME));

        let mut app = Self {
            config,
            window: None,
            gpu: None,
            renderer: None,
            settings_path,
            progress_path,
            menu_best_score: top_score(&scores_path, &settings.difficulty),
            scores_path,
            settings,
            runtime_cfg,
            progress,
            audio,
            screen: AppScreen::Menu,
            fade: ScreenFade::new(),
            settings_return: AppScreen::Menu,
            pacer: FramePacer::default(),
            quit_requested: false,
            save_warned: false,
            world: WorldRenderer::new(),
            hud: HudState::new(),
            menu,
            settings_ui,
            guide: GuideScreen::new(),
            hangar: HangarScreen::new(),
            pause_ui: PauseScreen::new(),
            boss_reward_ui: BossRewardScreen::new(),
            game_over_ui: GameOverScreen::new(),
            victory_ui: VictoryScreen::new(),
            sector_ui: crate::ui::sector_choice::SectorScreen::new(),
            shop_ui: ShopScreen::new(),
            victory_delay: None,
            banked_win: None,
            sim: None,
            recorder: None,
            save_path,
            restoring: None,
            dialog: None,
            game_over_settled: false,
            live_toasted: Vec::new(),
            live_check_acc: 0.0,
            live_check_wave: 0,
            keys: HashSet::new(),
            mouse_screen: [490.0, 310.0],
            mouse_left_down: false,
            fire_queued: false,
            mouse_right_down: false,
            dash_queued: false,
            ultra_queued: false,
            touch: TouchControls::default(),
            touch_density: 1.0,
            safe_insets: crate::android_platform::SafeInsets::ZERO,
            insets_refresh_frames: 0,
            accumulator: 0.0,
            last_frame: Instant::now(),
            #[cfg(target_os = "android")]
            next_android_frame: Instant::now(),
            elapsed_t: 0.0,
            show_perf_overlay: false,
            fps_smooth: 60.0,
            sim_ms_smooth: 0.0,
            daily_date,
            daily_mut_id,
            gamepad: GamepadManager::new(),
            nav_repeat: NavRepeat::new(),
            input_device: if cfg!(target_os = "android") {
                InputDevice::Touch
            } else {
                InputDevice::default()
            },
            last_aim_dir: screen_to_world_input(Vec2::new(1.0, 0.0)),
            aim_assist: AimAssist::default(),
            last_os_cursor: None,
            pad_last_t: Instant::now(),
            rumble_until: None,
            rumble_strength: 0.0,
        };
        app.refresh_saved_run();
        app
    }

    fn view_size(&self) -> (u32, u32) {
        self.gpu.as_ref().map(|g| g.size).unwrap_or((1280, 720))
    }

    fn simulation_view_size(width: u32, height: u32) -> (u32, u32) {
        let scale = crate::ui::theme::sim_world_scale(width.max(1) as f32, height.max(1) as f32);
        (
            ((width.max(1) as f32 / scale).round() as u32).max(1),
            ((height.max(1) as f32 / scale).round() as u32).max(1),
        )
    }

    fn sync_cursor_visibility(&self) {
        if let Some(win) = &self.window {
            win.set_cursor_visible(self.screen != AppScreen::Playing);
        }
    }

    fn enter_screen(&mut self, next: AppScreen) {
        self.clear_transient_input();
        let from_settings = self.screen == AppScreen::Settings;
        self.screen = next;
        match next {
            AppScreen::Menu => {
                self.menu.replay_intro(self.settings.reduced_motion);
                self.menu_best_score = top_score(&self.scores_path, &self.settings.difficulty);
                self.flush_recorder();
                self.sim = None;
                self.audio.duck(1.0, 0.2);
                self.audio.play_music(Some("menu"), 0.5);
                self.daily_date = today_iso();
                self.daily_mut_id = challenge_for_date(&self.daily_date)
                    .expect("UTC today is a valid daily challenge date")
                    .mutator_id
                    .to_string();
                self.progress = load_progress(&self.progress_path);
                self.menu
                    .set_loadout(&self.progress, &self.settings);
                self.refresh_saved_run();
            }
            AppScreen::Hangar => {
                self.hangar.open(&self.progress_path);
            }
            AppScreen::Guide => {
                self.guide.open();
            }
            AppScreen::Settings => {
                self.settings_ui.settings = self.settings.clone();
                self.settings_ui.enable_advanced_fx = self.runtime_cfg.enable_advanced_fx;
                self.settings_ui.use_player_art = self.runtime_cfg.use_player_art;
                self.settings_ui.open(self.sim.is_some());
            }
            AppScreen::Paused => {
                self.pause_ui.open();
                if from_settings {
                    self.pause_ui.focus_settings();
                }
                self.pause_ui.set_sim(self.sim.as_ref());
                self.audio.duck(0.38, 0.25);
            }
            AppScreen::Playing => {
                self.audio.duck(1.0, 0.25);
            }
            AppScreen::BossReward => {
                self.audio.duck(0.45, 0.25);
            }
            AppScreen::SectorChoice => {
                self.audio.duck(0.55, 0.3);
            }
            AppScreen::Shop => {
                self.audio.duck(0.6, 0.3);
            }
            AppScreen::Victory => {
                self.audio.duck(0.6, 0.4);
                self.audio.play_music(Some("menu"), 1.5);
                self.audio.cue("victory_fanfare", 1.0);
            }
            AppScreen::GameOver => {
                self.audio.duck(1.0, 0.2);
                self.audio.play_music(Some("game_over"), 0.35);
            }
        }
        self.sync_cursor_visibility();
    }

    fn clear_transient_input(&mut self) {
        self.keys.clear();
        self.settings_ui.on_mouse_release();
        self.mouse_left_down = false;
        self.mouse_right_down = false;
        self.fire_queued = false;
        self.dash_queued = false;
        self.ultra_queued = false;
        self.touch.cancel_all();
        self.nav_repeat = NavRepeat::new();
        self.rumble_until = None;
        self.rumble_strength = 0.0;
        self.gamepad.rumble(RUMBLE_STOP);
    }

    fn touch_config(&self) -> TouchConfig {
        TouchConfig {
            deadzone: self.settings.touch_deadzone,
            stick_mode: TouchStickMode::from_setting(&self.settings.touch_stick_mode),
            handedness: TouchHandedness::from_setting(&self.settings.touch_handedness),
            scale: self.settings.touch_scale,
            opacity: self.settings.touch_opacity,
        }
    }

    fn touch_layout(&self) -> TouchLayout {
        let (w, h) = self.view_size();
        TouchLayout::new_with_config_and_insets(
            w,
            h,
            self.touch_density,
            self.touch_config(),
            self.safe_insets,
        )
    }

    fn refresh_safe_insets(&mut self) {
        let (w, h) = self.view_size();
        let insets = crate::android_platform::query_safe_insets(w, h);
        self.safe_insets = insets;
        crate::ui::theme::set_ui_safe_insets(insets);
    }

    fn request_haptic(&mut self, duration_ms: u32, strength: f32) {
        if !cfg!(target_os = "android") || !self.settings.touch_haptics {
            return;
        }
        let now = Instant::now();
        let busy = matches!(self.rumble_until, Some(t) if now < t);
        if busy && strength <= self.rumble_strength {
            return;
        }
        self.rumble_until = Some(now + Duration::from_millis(u64::from(duration_ms)));
        self.rumble_strength = strength;
        crate::android_platform::vibrate(duration_ms, strength);
    }

    fn toggle_auto_fire(&mut self) {
        self.settings.auto_shoot = !self.settings.auto_shoot;
        self.settings_ui.settings.auto_shoot = self.settings.auto_shoot;
        save_settings(&self.settings_path, &self.settings);
        if let Some(sim) = &mut self.sim {
            sim.auto_shoot = self.settings.auto_shoot;
            if let Some(rec) = &mut self.recorder {
                rec.push_change(RunChangeKind::AutoShoot(sim.auto_shoot), sim);
            }
            self.hud.toasts.push(
                if sim.auto_shoot {
                    "Auto-fire on"
                } else {
                    "Auto-fire off"
                },
                if sim.auto_shoot {
                    "Aim to fire continuously"
                } else {
                    "Use manual fire"
                },
            );
        }
    }

    fn update_ui_pointer(&mut self, x: f32, y: f32) {
        let (w, h) = self.view_size();
        self.mouse_screen = [x, y];
        match self.screen {
            AppScreen::Menu => self.menu.on_mouse_move(x, y),
            AppScreen::Settings => {
                if let SettingsAction::Changed {
                    resize_window,
                    toggle_fullscreen,
                    arena_resized,
                } = self.settings_ui.on_mouse_move(x, y, w, h)
                {
                    self.apply_settings_change(resize_window, toggle_fullscreen, arena_resized);
                }
            }
            AppScreen::Guide => self.guide.on_mouse_move(x, y),
            AppScreen::Hangar => self.hangar.on_mouse_move(x, y),
            AppScreen::Paused => self.pause_ui.on_mouse_move(x, y),
            AppScreen::BossReward => self.boss_reward_ui.on_mouse_move(x, y),
            AppScreen::GameOver => self.game_over_ui.on_mouse_move(x, y),
            AppScreen::Victory => self.victory_ui.on_mouse_move(x, y),
            AppScreen::SectorChoice => self.sector_ui.on_mouse_move(x, y),
            AppScreen::Shop => self.shop_mouse_move(x, y),
            AppScreen::Playing => {}
        }
    }

    fn handle_touch(&mut self, touch: WinitTouch, event_loop: &ActiveEventLoop) {
        let phase = match touch.phase {
            WinitTouchPhase::Started => TouchPhase::Down,
            WinitTouchPhase::Moved => TouchPhase::Move,
            WinitTouchPhase::Ended => TouchPhase::Up,
            WinitTouchPhase::Cancelled => TouchPhase::Cancel,
        };
        let layout = self.touch_layout();
        let event = TouchEvent::from_window(
            touch.id,
            phase,
            [touch.location.x as f32, touch.location.y as f32],
            layout,
        );
        let pos = event.pos;
        let transition = self
            .touch
            .on_event(event, layout, self.screen == AppScreen::Playing);

        if phase == TouchPhase::Down
            || (phase == TouchPhase::Move
                && matches!(
                    transition.owner,
                    Some(TouchOwner::MoveStick | TouchOwner::AimStick)
                ))
        {
            self.input_device = InputDevice::Touch;
        }
        if transition.dash_pressed {
            self.dash_queued = true;
            self.request_haptic(18, 0.42);
        }
        if transition.ultra_pressed {
            self.ultra_queued = true;
            self.request_haptic(40, 0.75);
        }
        if transition.pause_pressed && self.screen == AppScreen::Playing {
            self.enter_screen(AppScreen::Paused);
            return;
        }
        if transition.auto_fire_toggled && self.screen == AppScreen::Playing {
            self.toggle_auto_fire();
            return;
        }

        // The existing settings screen owns a drag after touch-down (sliders
        // are the only controls that require a live pointer before release).
        if self.screen == AppScreen::Settings
            && transition.owner == Some(TouchOwner::Ui)
            && phase == TouchPhase::Down
        {
            self.mouse_screen = pos;
            self.handle_mouse_press(MouseButton::Left, event_loop);
            return;
        }
        if transition.owner == Some(TouchOwner::Ui) {
            if phase == TouchPhase::Move {
                self.update_ui_pointer(pos[0], pos[1]);
            } else if phase == TouchPhase::Up {
                self.update_ui_pointer(pos[0], pos[1]);
                if self.screen == AppScreen::Settings {
                    self.mouse_left_down = false;
                    self.settings_ui.on_mouse_release();
                } else if let Some(tap_pos) = transition.ui_tap {
                    self.mouse_screen = tap_pos;
                    self.handle_mouse_press(MouseButton::Left, event_loop);
                    self.mouse_left_down = false;
                    self.settings_ui.on_mouse_release();
                }
            } else if phase == TouchPhase::Cancel && self.screen == AppScreen::Settings {
                self.mouse_left_down = false;
                self.settings_ui.on_mouse_release();
            }
        }
    }

    /// Plays a rumble request unless a stronger one is still running. Equal or
    /// weaker requests are dropped while the current one plays, so per-frame
    /// events (repeated hits, several sim substeps) do not restart the motors.
    fn request_rumble(&mut self, req: RumbleRequest) {
        let now = Instant::now();
        let strength = req.strong.max(req.weak);
        let busy = matches!(self.rumble_until, Some(t) if now < t);
        if busy && strength <= self.rumble_strength {
            return;
        }
        self.rumble_until = Some(now + Duration::from_millis(u64::from(req.duration_ms)));
        self.rumble_strength = strength;
        self.gamepad.rumble(req);
    }

    fn transition_menu_screen(&mut self, next: AppScreen) {
        self.audio.cue("ui_click", 0.85);
        if let Some((target, _)) = self.fade.trigger(next, false, self.settings.reduced_motion) {
            self.enter_screen(target);
        }
    }

    fn start_run(&mut self, daily: bool) {
        self.aim_assist = AimAssist::default();
        self.flush_recorder();
        self.end_saved_run();
        self.progress = load_progress(&self.progress_path);
        let (view_w, view_h) = self.view_size();
        let (sim_view_w, sim_view_h) = Self::simulation_view_size(view_w, view_h);

        let (seed, mutator_ids, daily_date, difficulty, map_type, arena_margin) = if daily {
            let today = today_iso();
            let challenge =
                challenge_for_date(&today).expect("UTC today is a valid daily challenge date");
            (
                challenge.seed,
                vec![challenge.mutator_id.to_string()],
                Some(challenge.date_iso),
                challenge.difficulty.to_string(),
                challenge.map_type.to_string(),
                DAILY_ARENA_MARGIN,
            )
        } else {
            let s = rand::random::<u64>() | 1;
            (
                s,
                self.settings.mutators.clone(),
                None,
                self.settings.difficulty.clone(),
                self.settings.map_type.clone(),
                self.settings.arena_margin,
            )
        };

        let mut rt = RuntimeConfig::from_defaults();
        self.settings.apply_to_runtime(&mut rt);
        rt.arena_margin = arena_margin;
        self.runtime_cfg = rt.clone();

        let (ship, variant) = crate::save::progress::loadout(&self.progress);
        let setup = RunSetup {
            seed,
            difficulty,
            map_type,
            ship_id: ship.id.to_string(),
            variant_id: ship.variants[variant].id.to_string(),
            mastery: crate::save::progress::mastery_level(&self.progress, ship.id),
            mutator_ids,
            daily_date,
            view_w: sim_view_w,
            view_h: sim_view_h,
            arena_margin,
            auto_shoot: self.settings.auto_shoot,
            runtime: rt,
            meta: self.progress.meta,
        };

        let state = SimState::new(setup);
        self.world.reset(&state);
        self.hud.reset();

        self.recorder = Some(Recorder::from_state(&state, sim_view_w, sim_view_h));
        self.sim = Some(state);
        self.game_over_settled = false;
        self.save_warned = false;
        self.victory_delay = None;
        self.banked_win = None;
        self.live_toasted.clear();
        self.live_check_acc = 0.0;
        self.live_check_wave = 0;
        self.clear_transient_input();
        self.accumulator = 0.0;
        self.audio.duck(1.0, 0.25);
        self.audio.play_music(Some("game"), 0.45);
        self.screen = AppScreen::Playing;
        self.sync_cursor_visibility();
    }

    fn flush_recorder(&mut self) {
        if let (Some(rec), Some(path), Some(sim)) = (
            self.recorder.take(),
            self.config.record_path.as_ref(),
            self.sim.as_ref(),
        ) {
            if let Err(err) = rec.save_to_file(sim, path) {
                eprintln!("[replay] failed to write {}: {err}", path.display());
            }
        }
    }

    /// Death: settles the run and shows the game-over screen.
    fn settle_game_over(&mut self, events: &[crate::sim::state::SimEvent]) {
        let Some(res) = self.settle_run() else {
            return;
        };
        let confirm_held = self.is_confirm_held();
        self.game_over_ui.open(
            res.score,
            res.wave,
            res.survived_s,
            res.kills,
            res.best_combo,
            &res.outcome,
            &res.mutator_ids,
            res.daily.as_ref(),
            &res.unlocked,
            &res.near,
            confirm_held,
        );
        self.game_over_ui.set_final_hit(events);
        self.game_over_ui.stardust_gain = res.stardust_gain;
            self.game_over_ui.mastery = res.mastery;
        self.game_over_ui.stardust_total = self.progress.stardust;
        if let Some(sim) = &self.sim {
            self.game_over_ui.build = sim
                .mutations
                .stacks
                .iter()
                .map(|(key, lv)| (key.clone(), *lv))
                .collect();
            self.game_over_ui.items = sim
                .items
                .owned
                .iter()
                .map(|&(idx, n)| {
                    let name = crate::sim::items::ITEMS[idx as usize].name;
                    if n > 1 {
                        format!("{name} x{n}")
                    } else {
                        name.to_string()
                    }
                })
                .collect();
            self.game_over_ui.families = crate::ui::families::report_line(sim);
            self.game_over_ui.perfect_dodges = sim.focus.perfect_dodges;
            self.game_over_ui.bosses_defeated = sim.run_stats.boss_kills;
        }
        self.game_over_ui.save_notice = res.save_notice;
        self.game_over_ui.won = self.sim.as_ref().is_some_and(|s| s.won);
        self.game_over_ui.depth = self.sim.as_ref().map_or(0, |s| s.run_stats.depth);
        self.enter_screen(AppScreen::GameOver);
    }

    /// The final boss fell: save the win at once, then let the death effects play.
    fn bank_win(&mut self) {
        self.victory_delay = Some(VICTORY_DELAY_S);
        // Recording runs never save progress.
        if self.config.record_path.is_some() {
            return;
        }
        let Some(sim) = &self.sim else {
            return;
        };
        let before = self.progress.stardust;
        let Some(win) = record_win(&sim.run_stats, sim.seed, &sim.difficulty, &self.progress_path) else {
            return;
        };
        let mut names = Vec::new();
        for id in win.new_achievements {
            self.live_toasted.push(id);
            names.push(name_of(id).to_string());
        }
        self.progress = win.progress;
        self.banked_win = Some((names, (self.progress.stardust - before).max(0)));
    }

    fn open_victory(&mut self) {
        let Some(sim) = &self.sim else {
            return;
        };
        let stardust = stardust_for_run(sim.wave, sim.run_stats.kills, sim.run_stats.boss_kills)
            + sim.run_stats.bonus_stardust
            + self.banked_win.as_ref().map_or(0, |(_, dust)| *dust);
        let stats = VictoryStats {
            families: crate::ui::families::report_line(sim),
            boss: sim
                .enemy_combo_text
                .strip_prefix("BOSS ")
                .unwrap_or("THE FINAL BOSS")
                .to_ascii_uppercase(),
            time_s: sim.win_time,
            score: sim.score.score,
            level: sim.level,
            kills: sim.score.kills,
            perfect_dodges: sim.focus.perfect_dodges,
            build: sim
                .mutations
                .stacks
                .iter()
                .map(|(key, lv)| (key.clone(), *lv))
                .collect(),
            stardust,
        };
        let held = self.is_confirm_held();
        self.enter_screen(AppScreen::Victory);
        self.victory_ui.open(stats, held);
    }

    /// Shows the screen of a stop between waves. Also used when a saved run waits on one.
    fn open_stop(&mut self, stop: crate::sim::intermission::Stop) {
        use crate::sim::intermission::Stop;
        match stop {
            Stop::Shop => {
                if let Some(sim) = &self.sim {
                    self.shop_ui.open(sim);
                    self.enter_screen(AppScreen::Shop);
                }
            }
            // sector hooks: enter AppScreen::SectorChoice.
            Stop::Event | Stop::Sector => {
                if let Some(sim) = &self.sim {
                    self.sector_ui.open(sim);
                    self.enter_screen(AppScreen::SectorChoice);
                }
            }
        }
    }

    /// Takes a card on the sector screen and flies on.
    fn pick_sector(&mut self, pick: Option<usize>) {
        let (view_w, view_h) = self.view_size();
        let event = self.sector_ui.is_event();
        let (Some(index), Some(sim)) = (pick, &mut self.sim) else {
            return;
        };
        let (change, events) = if event {
            (
                RunChangeKind::EventPicked(index as u8),
                crate::sim::sectors::choose_event(sim, index),
            )
        } else {
            (
                RunChangeKind::SectorPicked(index as u8),
                crate::sim::sectors::choose_sector(sim, index),
            )
        };
        if let Some(rec) = &mut self.recorder {
            rec.push_change(change, sim);
        }
        self.audio.handle_sim_events(&events);
        self.world.capture_prev(sim);
        self.world
            .on_step_post(sim, &events, view_w as f32, view_h as f32);
        self.enter_screen(AppScreen::Playing);
        self.save_run();
    }

    fn shop_mouse_move(&mut self, x: f32, y: f32) {
        let (view_w, view_h) = self.view_size();
        if let Some(sim) = &self.sim {
            self.shop_ui.on_mouse_move(sim, x, y, view_w, view_h);
        }
    }

    /// Applies a shop choice to the sim and records it, so a saved run plays it back.
    fn apply_shop_action(&mut self, action: ShopAction) {
        let (view_w, view_h) = self.view_size();
        let Some(sim) = &mut self.sim else {
            return;
        };
        let (change, say, cue) = match action {
            ShopAction::None => return,
            ShopAction::Buy(i) => {
                let cursed = matches!(
                    sim.shop.slots.get(i as usize).map(|s| &s.offer),
                    Some(Offer::Item(n)) if crate::sim::items::ITEMS[*n as usize].cursed
                );
                let Some(events) = shop::buy(sim, i as usize) else {
                    return;
                };
                self.audio.handle_sim_events(&events);
                self.world
                    .on_step_post(sim, &events, view_w as f32, view_h as f32);
                let say = if cursed { Say::Cursed } else { Say::Bought };
                (RunChangeKind::ShopBuy(i), Some(say), "pickup_rare")
            }
            ShopAction::Lock(i) => {
                if !shop::toggle_lock(sim, i as usize) {
                    return;
                }
                let say = sim.shop.slots[i as usize].locked.then_some(Say::Locked);
                (RunChangeKind::ShopLock(i), say, "ui_click")
            }
            ShopAction::Reroll => {
                if !shop::reroll(sim) {
                    return;
                }
                (RunChangeKind::ShopReroll, Some(Say::Reroll), "reroll")
            }
            ShopAction::Sell(item) => {
                if !shop::sell(sim, item) {
                    return;
                }
                (RunChangeKind::ShopSell(item), Some(Say::Sold), "pickup")
            }
            ShopAction::Leave => {
                close_stop(sim);
                (RunChangeKind::StopClosed, None, "ui_click")
            }
        };
        if let Some(rec) = &mut self.recorder {
            rec.push_change(change, sim);
        }
        if let Some(say) = say {
            self.shop_ui.speak(say);
        }
        self.audio.cue(cue, 1.0);
        if action == ShopAction::Leave {
            self.save_run();
            self.enter_screen(AppScreen::Playing);
        }
    }

    fn handle_victory_action(&mut self, action: VictoryAction) {
        match action {
            VictoryAction::Finish => self.settle_game_over(&[]),
            VictoryAction::EnterEndless => {
                let (view_w, view_h) = self.view_size();
                let Some(sim) = &mut self.sim else {
                    return;
                };
                let events = enter_endless(sim);
                if let Some(rec) = &mut self.recorder {
                    rec.push_change(RunChangeKind::EnterEndless, sim);
                }
                self.audio.handle_sim_events(&events);
                self.world
                    .on_step_post(sim, &events, view_w as f32, view_h as f32);
                if let Some(offer) = sim.pending_boss_reward.clone() {
                    self.open_boss_reward(&offer);
                    self.audio.play_music(Some("game"), 0.45);
                }
            }
            VictoryAction::None => {}
        }
    }

    /// The player left a run without dying (pause-menu quit or window close). The run counts
    /// like a death, but no game-over screen follows. Does nothing when there is no unsettled run.
    fn abandon_run(&mut self) {
        let _ = self.settle_run();
    }

    /// Pause-menu quit: settles the run, then goes to the main menu.
    fn quit_run_to_menu(&mut self) {
        self.abandon_run();
        self.enter_screen(AppScreen::Menu);
    }

    /// Settles the current run exactly once: finishes its stats, submits the high score, saves
    /// progress and collects unlocks. Returns `None` when there is no run or it already settled.
    fn settle_run(&mut self) -> Option<RunSettlement> {
        if self.game_over_settled || self.sim.is_none() {
            return None;
        }
        self.game_over_settled = true;

        // The recording is written before `finish`, so its hash matches a replay that never
        // calls `finish` itself. On death the sim has already finished, and `finish` is idempotent.
        self.flush_recorder();

        // A win that could not be saved when the boss fell is tried once more.
        if self.banked_win.is_none() && self.sim.as_ref().is_some_and(|s| s.won) {
            self.bank_win();
            self.victory_delay = None;
        }
        let (banked_names, banked_dust) = self.banked_win.take().unwrap_or_default();

        // Progress as it was before this run, for near-miss totals.
        let progress_before = self.progress.clone();
        let skip_progress = self.config.record_path.is_some();

        let sim = self.sim.as_mut()?;
        sim.run_stats.finish(
            sim.score.score,
            sim.wave,
            sim.time,
            Some(sim.score.best_combo),
        );
        let outcome = if skip_progress {
            SubmitOutcome {
                is_new_best: false,
                rank: 0,
                points_to_next: None,
                saved: false,
            }
        } else {
            submit_score(&self.scores_path, &mut sim.score, sim.wave, None)
        };

        // Mutator count and daily flag come from the run, not from the replay-hashed RunStats.
        let ctx = RunContext {
            daily_date: sim.daily_date.clone(),
            mutators: sim.mutators.clone(),
        };
        let mut view = sim.run_stats.clone();
        let mutator_count = if ctx.mutators.is_empty() {
            view.mutator_count
        } else {
            ctx.mutators.len().min(i32::MAX as usize) as i32
        };
        view.set_run_context(mutator_count, ctx.daily_date.is_some());

        let score = sim.score.score;
        let wave = sim.wave;
        let survived_s = sim.time;
        let kills = sim.score.kills;
        let best_combo = sim.score.best_combo;
        let mutator_ids = sim.mutators.clone();

        // Recording runs are developer captures, so they do not write the player's progress.
        let summary = if skip_progress {
            None
        } else {
            Some(end_run(&sim.run_stats, &ctx, &self.progress_path))
        };

        self.drop_saved_run();

        let save_notice = match (summary.as_ref().map(|s| s.saved), outcome.saved) {
            (None, _) => Some("Recording mode - scores and progress disabled"),
            (Some(false), false) => Some("Could not save score or progress"),
            (Some(false), true) => Some("Could not save progress"),
            (Some(true), false) => Some("Could not save high score"),
            (Some(true), true) => None,
        };
        let mut unlocked: Vec<String> = banked_names;
        let mut daily: Option<DailyResult> = None;
        let mut mastery = None;
        if let Some(summary) = summary {
            let EndRunSummary {
                saved,
                progress,
                new_achievements,
                mastery: gain,
                daily: daily_outcome,
            } = summary;
            if saved {
                self.progress = progress;
                for id in new_achievements {
                    unlocked.push(name_of(id).to_string());
                }
                mastery = gain;
                daily = daily_outcome;
            }
        }

        let totals = totals_of(&progress_before).projected(&view);
        let near = if save_notice.is_some() {
            Vec::new()
        } else {
            near_misses(&view, &totals, &self.progress.achievements)
        };

        Some(RunSettlement {
            score,
            wave,
            survived_s,
            kills,
            best_combo,
            outcome,
            mutator_ids,
            daily,
            unlocked,
            near,
            save_notice,
            stardust_gain: (self.progress.stardust - progress_before.stardust).max(0) + banked_dust,
            mastery,
        })
    }

    /// Mid-run unlocks: checks the live run every `LIVE_CHECK_S` seconds and when the wave
    /// changes, and toasts each newly earned achievement once. Only runs while playing.
    fn check_live_unlocks(&mut self, dt: f32) {
        // Recording runs never save progress, so they announce no unlocks.
        if self.config.record_path.is_some() {
            return;
        }
        self.live_check_acc += dt;
        let Some(sim) = self.sim.as_ref() else {
            return;
        };
        let wave = sim.wave;
        if self.live_check_acc < LIVE_CHECK_S && wave == self.live_check_wave {
            return;
        }
        self.live_check_acc = 0.0;
        self.live_check_wave = wave;

        let mut run = sim.run_stats.clone();
        run.wave = wave;
        run.score = sim.score.score;
        run.survived_s = sim.time;
        run.best_combo = run.best_combo.max(sim.score.best_combo);
        let ctx = RunContext {
            daily_date: sim.daily_date.clone(),
            mutators: sim.mutators.clone(),
        };

        for id in evaluate_live(&run, &ctx, &self.progress) {
            if self.live_toasted.contains(&id) {
                continue;
            }
            self.live_toasted.push(id);
            self.hud.toasts.push("Achievement Unlocked", name_of(id));
        }
    }

    fn is_confirm_held(&self) -> bool {
        self.keys.contains(&KeyCode::Enter)
            || self.keys.contains(&KeyCode::NumpadEnter)
            || self.keys.contains(&KeyCode::Space)
            || self.keys.contains(&KeyCode::Escape)
            || self.pad_held(PadButton::South)
            || self.pad_held(PadButton::East)
            || self.pad_held(PadButton::Start)
    }

    /// Gamepad support is on in the settings.
    fn gamepad_on(&self) -> bool {
        self.settings.gamepad_enabled
    }

    /// Gamepad support is on and the pad is the active input device.
    fn gamepad_mode(&self) -> bool {
        self.gamepad_on() && self.input_device == InputDevice::Gamepad
    }

    /// Snapshot of the pad, or neutral values when gamepad support is off.
    fn pad_snapshot(&self) -> PadSnapshot {
        if self.gamepad_on() {
            self.gamepad.snapshot()
        } else {
            PadSnapshot::default()
        }
    }

    fn pad_held(&self, b: PadButton) -> bool {
        self.gamepad_on() && self.gamepad.is_held(b)
    }

    /// Reads gamepad events, then feeds the menu navigation repeat and the
    /// button-to-key translation. Runs from `about_to_wait`, which has the
    /// event loop that `handle_key_press` needs.
    fn pump_gamepad(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = (now - self.pad_last_t).as_secs_f32().clamp(0.0, 0.1);
        self.pad_last_t = now;

        // Always drain gilrs, even while disabled, so stale presses do not
        // queue up and fire the moment support is switched back on.
        let events = self.gamepad.poll();
        if !self.gamepad_on() || !self.window.as_ref().is_some_and(|win| win.has_focus()) {
            return;
        }

        for ev in events {
            match ev {
                PadEvent::Pressed(btn) => {
                    self.input_device = InputDevice::Gamepad;
                    let playing = self.screen == AppScreen::Playing;
                    let on_menu = self.screen == AppScreen::Menu && self.dialog.is_none();
                    let capturing = self.screen == AppScreen::Settings
                        && self.settings_ui.capturing().is_some();
                    if capturing {
                        // Pad buttons are never bound; B or Start gives up waiting.
                        if matches!(btn, PadButton::East | PadButton::Start) {
                            self.handle_key_press(KeyCode::Escape, false, event_loop);
                        }
                    } else if playing && !self.fade.active && self.dialog.is_none() {
                        match btn {
                            PadButton::South => self.dash_queued = true,
                            PadButton::North => self.ultra_queued = true,
                            PadButton::Select => self.toggle_auto_fire(),
                            PadButton::Start => self.enter_screen(AppScreen::Paused),
                            _ => {}
                        }
                    } else if let Some(code) = pad_button_key(btn, playing, on_menu) {
                        self.handle_key_press(code, false, event_loop);
                    }
                }
                // Connected does not switch device: an idle pad that is merely
                // plugged in (or reported at startup) must not take over aiming.
                PadEvent::Released(_) => {
                    self.input_device = InputDevice::Gamepad;
                }
                PadEvent::Connected(_) => {}
                PadEvent::Disconnected => {
                    self.input_device = InputDevice::KeyboardMouse;
                }
            }
        }

        let pad = self.gamepad.snapshot();
        if stick_mag(pad.left) > AIM_FIRE_THRESHOLD
            || stick_mag(pad.right) > AIM_FIRE_THRESHOLD
            || pad.left_trigger > TRIGGER_THRESHOLD
            || pad.right_trigger > TRIGGER_THRESHOLD
        {
            self.input_device = InputDevice::Gamepad;
        }

        if self.screen == AppScreen::Playing || self.fade.active {
            self.nav_repeat.update(None, dt);
            return;
        }

        // D-pad and left stick both drive menu navigation through one repeat path,
        // so a D-pad press is never handled twice.
        let dir = dpad_dir(&pad).or_else(|| stick_to_nav(pad.left));
        if dir.is_some() {
            self.input_device = InputDevice::Gamepad;
        }
        if let Some(d) = self.nav_repeat.update(dir, dt) {
            let code = match d {
                NavDir4::Up => KeyCode::ArrowUp,
                NavDir4::Down => KeyCode::ArrowDown,
                NavDir4::Left => KeyCode::ArrowLeft,
                NavDir4::Right => KeyCode::ArrowRight,
            };
            self.handle_key_press(code, false, event_loop);
        }
    }

    fn apply_settings_change(
        &mut self,
        resize_window: Option<(u32, u32)>,
        toggle_fullscreen: Option<bool>,
        arena_resized: bool,
    ) {
        self.settings_ui.settings.enable_advanced_fx = self.settings_ui.enable_advanced_fx;
        self.settings_ui.settings.use_player_art = self.settings_ui.use_player_art;
        self.settings = self.settings_ui.settings.clone();
        self.settings.apply_to_runtime(&mut self.runtime_cfg);

        self.audio.set_volumes(
            Some(self.settings.music_volume),
            Some(self.settings.sfx_volume),
        );
        save_settings(&self.settings_path, &self.settings);
        apply_display_globals(&self.settings);
        if let Some(gpu) = &mut self.gpu {
            gpu.set_frame_limit(self.settings.frame_limit);
        }

        if let Some(win) = &self.window {
            if let Some(fs) = toggle_fullscreen {
                win.set_fullscreen(if fs {
                    Some(Fullscreen::Borderless(None))
                } else {
                    None
                });
            }
            if let Some((w, h)) = resize_window {
                let _ = win.request_inner_size(LogicalSize::new(w, h));
            }
        }

        // A running arena keeps its size: a recording cannot express a margin change, so
        // `arena_resized` only matters to the next run.
        let _ = arena_resized;
        self.sync_live_sim();
    }

    /// Applies settings changed from the pause menu to the waiting run, and records each
    /// change so a replay or a continued save plays it back.
    fn sync_live_sim(&mut self) {
        let Some(sim) = &mut self.sim else {
            return;
        };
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
        if let Some(rec) = &mut self.recorder {
            for change in changes {
                rec.push_change(change, sim);
            }
        }
    }

    fn leave_settings(&mut self) {
        self.transition_menu_screen(self.settings_return);
    }

    fn open_settings(&mut self, from: AppScreen) {
        self.settings_return = from;
        self.transition_menu_screen(AppScreen::Settings);
    }

    /// Ends the run as End Run does, then starts another like it.
    fn restart_run(&mut self) {
        let daily = self.sim.as_ref().is_some_and(|s| s.daily_date.is_some());
        self.abandon_run();
        if let Some((_, d)) =
            self.fade
                .trigger(AppScreen::Playing, daily, self.settings.reduced_motion)
        {
            self.start_run(d);
        }
    }

    fn apply_pause_action(&mut self, action: PauseAction) {
        match action {
            PauseAction::Resume => self.enter_screen(AppScreen::Playing),
            PauseAction::Settings => self.open_settings(AppScreen::Paused),
            PauseAction::Restart => self.dialog = Some(Dialog::restart()),
            PauseAction::SaveAndQuit => self.save_and_quit(),
            PauseAction::EndRun => self.dialog = Some(Dialog::end_run()),
            PauseAction::None => {}
        }
    }

    fn build_sim_input(&mut self, state: &SimState, view_w: u32, view_h: u32) -> SimInput {
        let mut mx = 0.0_f32;
        let mut my = 0.0_f32;
        let bound = self.settings.bindings;
        let held = |action| self.keys.iter().any(|&k| bound.matches(action, k));
        if held(Action::MoveLeft) || self.keys.contains(&KeyCode::ArrowLeft) {
            mx -= 1.0;
        }
        if held(Action::MoveRight) || self.keys.contains(&KeyCode::ArrowRight) {
            mx += 1.0;
        }
        if held(Action::MoveUp) || self.keys.contains(&KeyCode::ArrowUp) {
            my += 1.0;
        }
        if held(Action::MoveDown) || self.keys.contains(&KeyCode::ArrowDown) {
            my -= 1.0;
        }
        let boost_key = held(Action::Boost);
        let ultra_key = held(Action::Ultra);
        let mut move_dir = if mx != 0.0 || my != 0.0 {
            screen_to_world_input(Vec2::new(mx, my))
        } else {
            Vec2::ZERO
        };

        let mut aim_world = crate::sim::math::iso_to_world_cam(
            self.mouse_screen[0],
            self.mouse_screen[1],
            self.world.cam_world,
            view_w as f32,
            view_h as f32,
        );
        let mut boost_held = boost_key;
        // A click can begin and end between two fixed updates.
        let mut fire_held = self.mouse_left_down || state.auto_shoot || self.fire_queued;
        if state.hitstop <= 0.0 {
            self.fire_queued = false;
        }
        let mut ultra_held = ultra_key || self.mouse_right_down;

        if self.gamepad_mode() {
            let pad = self.pad_snapshot();
            let dz = self.settings.gamepad_deadzone;
            // Keyboard movement wins when a key is held, otherwise the left stick.
            if mx == 0.0 && my == 0.0 {
                move_dir = stick_to_move(pad.left, dz);
            }
            // The aim direction holds its last value while the right stick is centred.
            if let Some(dir) = stick_to_aim_dir(pad.right, dz) {
                self.last_aim_dir = dir;
            }
            let aim_point = state.player.pos + self.last_aim_dir * AIM_DISTANCE;
            let (sx, sy) = crate::sim::math::to_iso_pointer_cam(
                aim_point,
                self.world.cam_world,
                view_w as f32,
                view_h as f32,
            );
            // Keep the reticle and camera code following the virtual aim point.
            self.mouse_screen = [sx, sy];
            aim_world = aim_point;

            let r = apply_radial_deadzone(pad.right, dz);
            if stick_mag(r) > AIM_FIRE_THRESHOLD
                || pad.right_trigger > TRIGGER_THRESHOLD
                || self.pad_held(PadButton::RightBumper)
            {
                fire_held = true;
            }
            if pad.left_trigger > TRIGGER_THRESHOLD || self.pad_held(PadButton::LeftBumper) {
                boost_held = true;
            }
            if self.pad_held(PadButton::North) {
                ultra_held = true;
            }
        } else if self.input_device == InputDevice::Touch && self.screen == AppScreen::Playing {
            let layout = self.touch_layout();
            let touch = self.touch.sample(layout);
            if mx == 0.0 && my == 0.0 {
                move_dir = touch.move_dir;
            }
            if let Some(dir) = touch.aim_dir {
                self.last_aim_dir = dir;
            }
            let buttons = Buttons {
                boost: touch.boost_held,
                dash: self.dash_queued,
                ultra: self.ultra_queued || touch.ultra_held,
            };
            let assisted =
                self.aim_assist
                    .update(state, &touch, buttons, self.last_aim_dir, FIXED_DT);
            let aim_point = match assisted {
                Some(aim) => {
                    // The thumb that fires is on a button, so the guns fire by themselves.
                    fire_held = true;
                    self.last_aim_dir = aim.dir;
                    aim.point
                }
                None => state.player.pos + self.last_aim_dir * AIM_DISTANCE,
            };
            let (sx, sy) = crate::sim::math::to_iso_pointer_cam(
                aim_point,
                self.world.cam_world,
                view_w as f32,
                view_h as f32,
            );
            self.mouse_screen = [sx, sy];
            aim_world = aim_point;
            fire_held |= touch.fire_held;
            boost_held |= touch.boost_held;
            ultra_held |= touch.ultra_held;
        }

        let dash_pressed = std::mem::take(&mut self.dash_queued);
        let ultra_pressed = std::mem::take(&mut self.ultra_queued);

        SimInput {
            move_dir,
            aim_world,
            fire_held,
            boost_held,
            dash_pressed,
            ultra_pressed,
            ultra_held,
        }
    }

    fn step_frame(&mut self) {
        if self.insets_refresh_frames > 0 {
            self.insets_refresh_frames -= 1;
            self.refresh_safe_insets();
        }
        let now = Instant::now();
        let raw_dt = (now - self.last_frame).as_secs_f32();
        self.last_frame = now;
        let dt = raw_dt.clamp(0.0, 0.1);
        self.elapsed_t += dt;

        if raw_dt > 0.0001 {
            let inst_fps = (1.0 / raw_dt).clamp(5.0, 1000.0);
            self.fps_smooth += (inst_fps - self.fps_smooth) * 0.12;
        }

        if self.screen == AppScreen::Playing {
            if let Some(sim) = &self.sim {
                let boss = sim.enemies.iter().any(|e| e.is_boss() && !e.is_dead);
                let hp_frac = sim.player.hp as f32 / sim.player.max_hp.max(1) as f32;
                self.audio
                    .set_combat_state(boss, hp_frac, sim.focus.is_active(sim.time));
            }
        }
        self.audio.update(dt);

        if self.screen == AppScreen::Menu {
            let utc_today = today_iso();
            if self.daily_date != utc_today {
                let challenge = challenge_for_date(&utc_today)
                    .expect("UTC today is a valid daily challenge date");
                self.daily_date = challenge.date_iso;
                self.daily_mut_id = challenge.mutator_id.to_string();
                self.refresh_saved_run();
            }
        }
        self.tick_restore();

        if let Some((target, daily)) = self.fade.update(dt) {
            match target {
                AppScreen::Playing => self.start_run(daily),
                other => self.enter_screen(other),
            }
        }

        let (view_w, view_h) = self.view_size();
        let rm = self.settings.reduced_motion;
        let device = if self.input_device == InputDevice::Gamepad && !self.gamepad_on() {
            InputDevice::KeyboardMouse
        } else {
            self.input_device
        };
        self.menu.input_device = device;
        self.settings_ui.input_device = device;
        self.pause_ui.input_device = device;
        self.guide.input_device = device;
        self.hangar.input_device = device;
        self.shop_ui.input_device = device;
        self.sector_ui.input_device = device;
        self.victory_ui.input_device = device;

        match self.screen {
            AppScreen::Menu => {
                self.menu.update(dt, view_w, view_h, rm);
            }
            AppScreen::Settings => {
                self.settings_ui.update(dt, view_w, view_h);
            }
            AppScreen::Guide => {
                self.guide.update(dt, view_w, view_h, rm);
            }
            AppScreen::Hangar => {
                self.hangar.update(dt, view_w, view_h, rm);
            }
            AppScreen::Paused => {
                self.pause_ui.update(dt, view_w, view_h, rm);
            }
            AppScreen::BossReward => {
                self.boss_reward_ui.update(dt, view_w, view_h, rm);
            }
            AppScreen::GameOver => {
                self.world.tick_visual_dt(dt);
                if let (Some(sim), Some(gpu)) = (&self.sim, &self.gpu) {
                    let (vw, vh) = gpu.size;
                    self.world
                        .update_camera(sim, vw as f32, vh as f32, None, dt);
                }
                if let Some(sim) = &self.sim {
                    self.hud.update(sim, dt);
                }
                let held = self.is_confirm_held();
                self.game_over_ui.update(dt, view_w, view_h, held, rm);
            }
            AppScreen::SectorChoice => {
                self.sector_ui.update(dt, view_w, view_h, rm);
            }
            AppScreen::Shop => {
                if let Some(sim) = &self.sim {
                    self.shop_ui.update(sim, dt, rm);
                }
            }
            AppScreen::Victory => {
                self.world.tick_visual_dt(dt);
                if let Some(sim) = &self.sim {
                    self.hud.update(sim, dt);
                }
                let held = self.is_confirm_held();
                self.victory_ui.update(dt, view_w, view_h, held, rm);
            }
            AppScreen::Playing => {
                self.accumulator = (self.accumulator + dt).min(FIXED_DT * (MAX_SUBSTEPS as f32));
                let mut steps = 0usize;
                let sim_t0 = Instant::now();
                let mut wave_cleared = false;

                while self.accumulator >= FIXED_DT && steps < MAX_SUBSTEPS {
                    let Some(mut sim) = self.sim.take() else {
                        break;
                    };
                    // Won: the sim waits while the boss's death plays out.
                    if sim.victory_pending {
                        self.world.capture_prev(&sim);
                        self.sim = Some(sim);
                        self.accumulator = 0.0;
                        break;
                    }
                    let input = self.build_sim_input(&sim, view_w, view_h);
                    self.world.capture_prev(&sim);
                    let wave_was_active = sim.wave_active;
                    let events = step(&mut sim, &input, FIXED_DT);
                    if let Some(rec) = &mut self.recorder {
                        // Replay checkpoints cost a full state hash: command-line runs only.
                        if self.config.record_path.is_some() {
                            rec.push_frame_with_state(&input, &sim);
                        } else {
                            rec.push_frame(&input);
                        }
                    }
                    wave_cleared |= wave_was_active && !sim.wave_active;
                    self.audio.handle_sim_events(&events);
                    if let Some(req) = rumble_for_events(&events) {
                        if self.gamepad_mode() && self.settings.gamepad_vibration {
                            self.request_rumble(req);
                        } else if cfg!(target_os = "android") && self.settings.touch_haptics {
                            self.request_haptic(req.duration_ms.min(260), req.strong.max(req.weak));
                        }
                    }
                    self.world
                        .on_step_post(&sim, &events, view_w as f32, view_h as f32);

                    let boss_offer = sim.pending_boss_reward.clone();
                    let mutation_offer = sim.pending_mutation_offer.clone();
                    let is_over = sim.game_over;
                    let won_now = events.iter().any(|e| matches!(e, SimEvent::Victory));
                    self.sim = Some(sim);
                    self.accumulator -= FIXED_DT;
                    steps += 1;

                    if won_now {
                        self.bank_win();
                    }
                    // A run that ended on this step never offers a boss reward or mutation draft.
                    if is_over {
                        self.settle_game_over(&events);
                        break;
                    }
                    if let Some(offer) = boss_offer {
                        self.open_boss_reward(&offer);
                        break;
                    }
                    if let Some(stop) = self.sim.as_ref().and_then(|s| s.pending_stop) {
                        self.open_stop(stop);
                        break;
                    }
                    if let Some(offer) = mutation_offer {
                        if let Some(state) = self.sim.as_ref() {
                            self.boss_reward_ui.rerolls_left = state.rerolls_left;
                            self.boss_reward_ui.families = state.families.clone();
                            self.boss_reward_ui
                                .open_mutation_draft(&offer, &state.mutations);
                        }
                        self.enter_screen(AppScreen::BossReward);
                        break;
                    }
                }

                if wave_cleared {
                    self.save_run();
                }
                if self.screen == AppScreen::Playing {
                    self.check_live_unlocks(dt);
                    if let Some(left) = self.victory_delay {
                        if left > dt {
                            self.victory_delay = Some(left - dt);
                        } else {
                            self.victory_delay = None;
                            self.open_victory();
                        }
                    }
                }

                let sim_ms = sim_t0.elapsed().as_secs_f32() * 1000.0;
                self.sim_ms_smooth += (sim_ms - self.sim_ms_smooth) * 0.15;

                self.world.tick_visual_dt(dt);
                if let (Some(sim), Some(gpu)) = (&self.sim, &self.gpu) {
                    let (vw, vh) = gpu.size;
                    self.world.update_camera(
                        sim,
                        vw as f32,
                        vh as f32,
                        Some(self.mouse_screen),
                        dt,
                    );
                }
                if let Some(sim) = &self.sim {
                    self.hud.update(sim, dt);
                }
            }
        }

        self.render_frame();
    }

    fn open_boss_reward(&mut self, offer: &BossRewardOffer) {
        let (active_temp, run_perms) = self
            .sim
            .as_ref()
            .map(|state| {
                (
                    state.active_temp_rewards.clone(),
                    state.run_permanent_rewards.clone(),
                )
            })
            .unwrap_or_default();
        self.boss_reward_ui.open_with_context(
            &offer.temp_options,
            &offer.perm_options,
            &active_temp,
            &run_perms,
        );
        if let Some(state) = self.sim.as_ref() {
            let boss = state.enemy_combo_text.strip_prefix("BOSS ").unwrap_or("");
            self.boss_reward_ui.set_victory(
                state.wave - 1,
                boss,
                self.settings.colorblind_palette,
            );
        }
        self.enter_screen(AppScreen::BossReward);
    }

    fn render_frame(&mut self) {
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };

        let (view_w, view_h) = gpu.size;
        let wf = view_w as f32;
        let hf = view_h as f32;
        let rm = self.settings.reduced_motion;

        renderer.begin_frame();

        let mut post_state = crate::render::world::WorldPostState::default();

        let is_world_screen = matches!(
            self.screen,
            AppScreen::Playing
                | AppScreen::Paused
                | AppScreen::BossReward
                | AppScreen::GameOver
                | AppScreen::Victory
                | AppScreen::SectorChoice
                | AppScreen::Shop
        );

        if is_world_screen {
            if let Some(sim) = &self.sim {
                let alpha = if self.screen == AppScreen::Playing {
                    (self.accumulator / FIXED_DT).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let virtual_aim =
                    matches!(self.input_device, InputDevice::Gamepad | InputDevice::Touch);
                let assisted = (self.input_device == InputDevice::Touch)
                    .then_some(&self.aim_assist);
                self.world.aim_lock = assisted.and_then(AimAssist::target);
                let aim_world = if let Some(aim) = assisted.and_then(AimAssist::aim) {
                    aim.point
                } else if virtual_aim {
                    sim.player.pos + self.last_aim_dir * AIM_DISTANCE
                } else {
                    crate::sim::math::iso_to_world_cam(
                        self.mouse_screen[0],
                        self.mouse_screen[1],
                        self.world.cam_world,
                        wf,
                        hf,
                    )
                };
                let aim_delta = aim_world - sim.player.pos;
                let aim_dir = if aim_delta.length_squared() > 1e-6 {
                    aim_delta.normalized()
                } else {
                    Vec2::new(1.0, 0.0)
                };
                let cursor_screen = if virtual_aim {
                    let (sx, sy) = crate::sim::math::to_iso_pointer_cam(
                        aim_world,
                        self.world.cam_world,
                        wf,
                        hf,
                    );
                    Some([sx, sy])
                } else {
                    Some(self.mouse_screen)
                };

                let show_reticle = self.screen == AppScreen::Playing;
                let s = ui_scale(view_w, view_h);
                post_state = self.world.draw_world(
                    sim,
                    alpha,
                    wf,
                    hf,
                    aim_dir,
                    cursor_screen,
                    show_reticle,
                    &mut renderer.world_alpha,
                    &mut renderer.world_add,
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_text,
                    s,
                );
                // Text is submitted after the overlay panels. Keep combat notices
                // and floating damage numbers out of modal screens.
                if self.screen == AppScreen::Playing {
                    #[cfg(target_os = "android")]
                    self.hud.draw_touch(
                        sim,
                        self.world.particles.banners.front(),
                        TouchLayout::new_with_config_and_insets(
                            view_w,
                            view_h,
                            self.touch_density,
                            TouchConfig {
                                deadzone: self.settings.touch_deadzone,
                                stick_mode: TouchStickMode::from_setting(
                                    &self.settings.touch_stick_mode,
                                ),
                                handedness: TouchHandedness::from_setting(
                                    &self.settings.touch_handedness,
                                ),
                                scale: self.settings.touch_scale,
                                opacity: self.settings.touch_opacity,
                            },
                            self.safe_insets,
                        ),
                        &self.touch,
                        self.screen == AppScreen::Playing,
                        &mut renderer.ui_alpha,
                        &mut renderer.ui_add,
                        &mut renderer.ui_text,
                        &renderer.text.fonts,
                    );
                    #[cfg(not(target_os = "android"))]
                    self.hud.draw_with_badges(
                        sim,
                        self.world.particles.banners.front(),
                        view_w,
                        view_h,
                        &mut renderer.ui_alpha,
                        Some(&mut renderer.ui_add),
                        &mut renderer.ui_text,
                        &renderer.text.fonts,
                    );
                } else {
                    renderer.ui_text.clear();
                }
            }
        } else {
            self.world.draw_menu_backdrop(
                &mut renderer.world_alpha,
                &mut renderer.world_add,
                wf,
                hf,
                1.0 / 60.0,
                rm,
            );
        }

        // Foreground UI Screens
        match self.screen {
            AppScreen::Menu => {
                let daily_entry = self.progress.daily.get(&self.daily_date);
                self.menu.set_stardust(self.progress.stardust);
                self.menu.set_record(WinRecord::of(&self.progress).line());
                self.menu.draw(
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_add,
                    &mut renderer.ui_text,
                    &renderer.text.fonts,
                    view_w,
                    view_h,
                    self.menu_best_score,
                    &self.settings.difficulty,
                    &self.daily_date,
                    &self.daily_mut_id,
                    daily_entry,
                    &self.settings.mutators,
                    rm,
                );
            }
            AppScreen::Settings => {
                self.settings_ui.draw(
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_add,
                    &mut renderer.ui_text,
                    view_w,
                    view_h,
                );
            }
            AppScreen::Guide => {
                self.guide.draw(
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_add,
                    &mut renderer.ui_text,
                    &renderer.text.fonts,
                    view_w,
                    view_h,
                    self.settings.colorblind_palette,
                );
            }
            AppScreen::Hangar => {
                self.hangar.draw(
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_add,
                    &mut renderer.ui_text,
                    &renderer.text.fonts,
                    view_w,
                    view_h,
                );
            }
            AppScreen::Paused => {
                self.pause_ui.draw(
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_add,
                    &mut renderer.ui_text,
                    &renderer.text.fonts,
                    view_w,
                    view_h,
                    rm,
                );
            }
            AppScreen::BossReward => {
                self.boss_reward_ui.input_device = self.input_device;
                self.boss_reward_ui.draw(
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_add,
                    &mut renderer.ui_text,
                    &renderer.text.fonts,
                    view_w,
                    view_h,
                    rm,
                );
            }
            AppScreen::GameOver => {
                self.game_over_ui.draw(
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_add,
                    &mut renderer.ui_text,
                    view_w,
                    view_h,
                    rm,
                );
            }
            AppScreen::Shop => {
                if let Some(sim) = &self.sim {
                    self.shop_ui.draw(
                        sim,
                        &mut renderer.ui_alpha,
                        &mut renderer.ui_add,
                        &mut renderer.ui_text,
                        &renderer.text.fonts,
                        view_w,
                        view_h,
                    );
                }
            }
            AppScreen::Victory => {
                self.victory_ui.draw(
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_add,
                    &mut renderer.ui_text,
                    &renderer.text.fonts,
                    view_w,
                    view_h,
                );
            }
            AppScreen::SectorChoice => {
                self.sector_ui.draw(
                    &mut renderer.ui_alpha,
                    &mut renderer.ui_add,
                    &mut renderer.ui_text,
                    &renderer.text.fonts,
                    view_w,
                    view_h,
                );
            }
            AppScreen::Playing => {}
        }
        if let Some(job) = &self.restoring {
            draw_restoring(
                &mut renderer.ui_alpha,
                &mut renderer.ui_add,
                &mut renderer.ui_text,
                view_w,
                view_h,
                job.restore.progress(),
            );
        } else if let Some(dialog) = &self.dialog {
            let pointer = (self.input_device == InputDevice::KeyboardMouse)
                .then_some(self.mouse_screen);
            dialog.draw(
                &mut renderer.ui_alpha,
                &mut renderer.ui_add,
                &mut renderer.ui_text,
                &renderer.text.fonts,
                view_w,
                view_h,
                pointer,
            );
        }

        // Optional F3 performance corner overlay
        if self.show_perf_overlay {
            let s = ui_scale(view_w, view_h);
            let box_w = 178.0 * s;
            let box_h = 26.0 * s;
            let r = UiRect::new(wf - box_w - 14.0 * s, 14.0 * s, box_w, box_h);
            draw_panel(
                &mut renderer.ui_alpha,
                r,
                5.0 * s,
                1.2,
                PANEL,
                220,
                ACCENT,
                130,
                0.0,
            );
            let entities = self
                .sim
                .as_ref()
                .map(|st| st.enemies.len() + st.projectiles.len())
                .unwrap_or(0);
            renderer.ui_text.draw(
                format!(
                    "{:.0} FPS · sim {:.2}ms · {entities} ent",
                    self.fps_smooth, self.sim_ms_smooth
                ),
                FontId::Regular,
                pt_px(9.5, s, 8.0),
                r.x + r.w * 0.5,
                r.y + r.h * 0.5,
                AlignX::Center,
                AlignY::Center,
                TEXT,
                245,
                false,
            );
        }

        // Build PostFx uniform & submit GPU pass
        let fl = &self.world.particles.flashes;
        let postfx = PostFxUniform {
            resolution: [wf, hf],
            texel_size: [1.0 / wf.max(1.0), 1.0 / hf.max(1.0)],
            time: self.elapsed_t,
            fx_strength: if self.runtime_cfg.enable_advanced_fx {
                self.runtime_cfg.advanced_fx_strength
            } else {
                0.0
            },
            combat_intensity: post_state.combat_intensity,
            low_hp_danger: post_state.low_hp_danger,
            boss_active: post_state.boss_active,
            reduce_motion: if rm { 1.0 } else { 0.0 },
            hit_flash: fl.hit_flash,
            ultra_flash: fl.ultra_flash,
            dash_pulse: fl.dash_pulse,
            boost_pulse: fl.boost_pulse,
            boss_flash: fl.boss_flash,
            fade_alpha: self.fade.alpha,
            threshold: 0.72,
            bloom_intensity: if self.runtime_cfg.enable_glow {
                0.62
            } else {
                0.14
            },
            is_srgb_output: if gpu.config.format.is_srgb() {
                1.0
            } else {
                0.0
            },
            focus: post_state.focus,
            shocks: post_state.shocks,
        };

        if let Err(err) = renderer.submit_frame(gpu, postfx) {
            eprintln!("[render] frame submit warning: {err}");
        }
    }

    fn toggle_fullscreen(&mut self) {
        self.settings.fullscreen = !self.settings.fullscreen;
        self.settings_ui.settings.fullscreen = self.settings.fullscreen;
        if let Some(win) = &self.window {
            win.set_fullscreen(if self.settings.fullscreen {
                Some(Fullscreen::Borderless(None))
            } else {
                None
            });
        }
        save_settings(&self.settings_path, &self.settings);
    }

    fn handle_mouse_press(&mut self, button: MouseButton, event_loop: &ActiveEventLoop) {
        if self.fade.active || self.restoring.is_some() {
            return;
        }
        if self.dialog.is_some() {
            if button == MouseButton::Left {
                self.dialog_press();
            }
            return;
        }
        let (view_w, view_h) = self.view_size();
        let [mx, my] = self.mouse_screen;

        match button {
            MouseButton::Left => {
                self.mouse_left_down = true;
                match self.screen {
                    AppScreen::Playing => self.fire_queued = true,
                    AppScreen::Menu => {
                        match self.menu.on_mouse_press(
                            mx,
                            my,
                            view_w,
                            view_h,
                            &self.settings.mutators,
                        ) {
                            MenuAction::Continue => self.begin_continue(),
                            MenuAction::Play if self.ask_before_new_run(false) => {}
                            MenuAction::PlayDaily if self.ask_before_new_run(true) => {}
                            MenuAction::Play => {
                                if let Some((t, d)) = self.fade.trigger(
                                    AppScreen::Playing,
                                    false,
                                    self.settings.reduced_motion,
                                ) {
                                    let _ = t;
                                    self.start_run(d);
                                }
                            }
                            MenuAction::PlayDaily => {
                                if let Some((t, d)) = self.fade.trigger(
                                    AppScreen::Playing,
                                    true,
                                    self.settings.reduced_motion,
                                ) {
                                    let _ = t;
                                    self.start_run(d);
                                }
                            }
                            MenuAction::OpenHangar => {
                                self.transition_menu_screen(AppScreen::Hangar);
                            }
                            MenuAction::OpenSettings => {
                                self.open_settings(AppScreen::Menu);
                            }
                            MenuAction::OpenGuide => {
                                self.transition_menu_screen(AppScreen::Guide);
                            }
                            MenuAction::Quit => {
                                event_loop.exit();
                            }
                            MenuAction::MutatorsChanged(next) => {
                                self.settings.mutators = next;
                                save_settings(&self.settings_path, &self.settings);
                                self.audio.cue("ui_click", 1.0);
                            }
                            MenuAction::None => {}
                        }
                    }
                    AppScreen::Settings => {
                        match self.settings_ui.on_mouse_press(mx, my, view_w, view_h) {
                            SettingsAction::Back => self.leave_settings(),
                            SettingsAction::Changed {
                                resize_window,
                                toggle_fullscreen,
                                arena_resized,
                            } => {
                                self.apply_settings_change(
                                    resize_window,
                                    toggle_fullscreen,
                                    arena_resized,
                                );
                            }
                            SettingsAction::None => {}
                        }
                    }
                    AppScreen::Guide => {
                        if self.guide.on_mouse_press(
                            mx,
                            my,
                            view_w,
                            view_h,
                            self.settings.colorblind_palette,
                        ) == GuideAction::Back
                        {
                            self.transition_menu_screen(AppScreen::Menu);
                        }
                    }
                    AppScreen::Hangar => {
                        match self.hangar.on_mouse_press(
                            mx,
                            my,
                            view_w,
                            view_h,
                            Some(&self.progress_path),
                        ) {
                            HangarAction::Back => self.transition_menu_screen(AppScreen::Menu),
                            HangarAction::Bought(_) => self.audio.cue("skin_select", 1.0),
                            HangarAction::Equipped(ship, variant) => {
                                self.progress.selected_ship = ship;
                                self.progress.selected_variant = variant;
                                self.audio.cue("skin_select", 1.0);
                            }
                            HangarAction::Moved => self.audio.cue("hangar_move", 1.0),
                            HangarAction::LockedRefused => self.audio.cue("hangar_move", 1.0),
                            HangarAction::None => {}
                        }
                    }
                    AppScreen::Paused => {
                        let action = self.pause_ui.on_mouse_press(mx, my, view_w, view_h);
                        self.apply_pause_action(action);
                    }
                    AppScreen::BossReward => {
                        let act = self.boss_reward_ui.on_mouse_press(mx, my, view_w, view_h);
                        self.apply_boss_reward_action(act);
                    }
                    AppScreen::GameOver => {
                        let action = self.game_over_ui.on_mouse_press(mx, my, view_w, view_h);
                        self.handle_game_over_action(action);
                    }
                    AppScreen::Shop => {
                        if let Some(sim) = &self.sim {
                            let act = self.shop_ui.on_mouse_press(sim, mx, my, view_w, view_h);
                            self.apply_shop_action(act);
                        }
                    }
                    AppScreen::Victory => {
                        let action = self.victory_ui.on_mouse_press(mx, my, view_w, view_h);
                        self.handle_victory_action(action);
                    }
                    AppScreen::SectorChoice => {
                        let pick = self.sector_ui.on_mouse_press(mx, my, view_w, view_h);
                        self.pick_sector(pick);
                    }
                }
            }
            MouseButton::Right => {
                if self.screen == AppScreen::Playing {
                    self.mouse_right_down = true;
                    self.ultra_queued = true;
                }
            }
            _ => {}
        }
    }

    fn handle_game_over_action(&mut self, action: GameOverAction) {
        match action {
            GameOverAction::Retry => {
                let daily = self.sim.as_ref().is_some_and(|s| s.daily_date.is_some());
                if let Some((_, d)) =
                    self.fade
                        .trigger(AppScreen::Playing, daily, self.settings.reduced_motion)
                {
                    self.start_run(d);
                }
            }
            GameOverAction::QuitToMenu => self.transition_menu_screen(AppScreen::Menu),
            GameOverAction::None => {}
        }
    }

    fn apply_boss_reward_action(&mut self, act: BossRewardAction) {
        let (view_w, view_h) = self.view_size();
        match act {
            BossRewardAction::TempPicked { key, duration } => {
                if let Some(sim) = &mut self.sim {
                    let evs = apply_boss_temp_reward(sim, key, duration);
                    if let Some(rec) = &mut self.recorder {
                        rec.push_reward_with_state(key, duration, "", sim);
                    }
                    self.audio.handle_sim_events(&evs);
                    self.world
                        .on_step_post(sim, &evs, view_w as f32, view_h as f32);
                }
            }
            BossRewardAction::PermPicked { key } => {
                let mut applied = false;
                if let Some(sim) = &mut self.sim {
                    let evs = apply_boss_perm_reward(sim, key);
                    applied = sim.pending_boss_reward.is_none();
                    if applied {
                        if let Some(rec) = &mut self.recorder {
                            rec.push_reward_with_state("", 0, key, sim);
                        }
                        self.audio.handle_sim_events(&evs);
                        self.world
                            .on_step_post(sim, &evs, view_w as f32, view_h as f32);
                    }
                }
                if applied {
                    self.enter_screen(AppScreen::Playing);
                }
            }
            BossRewardAction::MutationPicked { key } => {
                let mut applied = false;
                if let Some(sim) = &mut self.sim {
                    let evs = apply_mutation_choice(sim, key);
                    applied = sim.pending_mutation_offer.is_none();
                    if applied {
                        if let Some(rec) = &mut self.recorder {
                            rec.push_change(RunChangeKind::MutationPicked(key.to_string()), sim);
                        }
                        self.audio.handle_sim_events(&evs);
                        self.world
                            .on_step_post(sim, &evs, view_w as f32, view_h as f32);
                    }
                }
                if applied {
                    self.enter_screen(AppScreen::Playing);
                }
            }
            BossRewardAction::MutationReroll => {
                if let Some(sim) = &mut self.sim {
                    if reroll_mutation_offer(sim) {
                        if let Some(rec) = &mut self.recorder {
                            rec.push_change(RunChangeKind::MutationRerolled, sim);
                        }
                        if let Some(offer) = sim.pending_mutation_offer.clone() {
                            self.boss_reward_ui.rerolls_left = sim.rerolls_left;
                            self.boss_reward_ui.families = sim.families.clone();
                            self.boss_reward_ui
                                .open_mutation_draft(&offer, &sim.mutations);
                        }
                        self.audio.cue("reroll", 1.0);
                    }
                }
            }
            BossRewardAction::None => {}
        }
    }

    fn handle_key_press(&mut self, code: KeyCode, is_repeat: bool, event_loop: &ActiveEventLoop) {
        if self.fade.active || is_repeat {
            return;
        }
        if self.screen == AppScreen::Settings && self.settings_ui.capturing().is_some() {
            if let SettingsAction::Changed {
                resize_window,
                toggle_fullscreen,
                arena_resized,
            } = self.settings_ui.capture_key(code)
            {
                self.apply_settings_change(resize_window, toggle_fullscreen, arena_resized);
            }
            return;
        }
        if code == KeyCode::F11 {
            self.toggle_fullscreen();
            return;
        }
        if code == KeyCode::F3 {
            self.show_perf_overlay = !self.show_perf_overlay;
            return;
        }
        if self.restoring.is_some() {
            return;
        }
        if self.dialog.is_some() {
            self.dialog_key(code);
            return;
        }
        let (view_w, view_h) = self.view_size();
        let confirm = matches!(code, KeyCode::Enter | KeyCode::NumpadEnter);
        let esc = code == KeyCode::Escape;

        match self.screen {
            AppScreen::Playing => {
                let bound = self.settings.bindings;
                if esc || bound.matches(Action::Pause, code) {
                    self.enter_screen(AppScreen::Paused);
                } else if bound.matches(Action::Dash, code) {
                    self.dash_queued = true;
                } else if bound.matches(Action::Ultra, code) {
                    self.ultra_queued = true;
                } else if bound.matches(Action::AutoFire, code) {
                    self.toggle_auto_fire();
                }
            }
            AppScreen::Paused => {
                let mv = if matches!(code, KeyCode::ArrowUp | KeyCode::KeyW) {
                    -1
                } else if matches!(code, KeyCode::ArrowDown | KeyCode::KeyS) {
                    1
                } else {
                    0
                };
                // Left and Right scroll the build list while it shows; else they step the buttons.
                let page = match code {
                    KeyCode::ArrowLeft | KeyCode::KeyA | KeyCode::PageUp => -1,
                    KeyCode::ArrowRight | KeyCode::KeyD | KeyCode::PageDown => 1,
                    _ => 0,
                };
                let mv = if page != 0 && self.pause_ui.build_visible() {
                    self.pause_ui.scroll_build(page * 3);
                    0
                } else {
                    mv + page
                };
                // The pause key also resumes, unless menus already use it.
                let resume = esc
                    || (mv == 0
                        && page == 0
                        && !confirm
                        && self.settings.bindings.matches(Action::Pause, code));
                let action = self.pause_ui.on_key(mv, confirm, resume);
                self.apply_pause_action(action);
            }
            AppScreen::Menu => {
                let delta = if matches!(code, KeyCode::ArrowUp | KeyCode::KeyW) {
                    -1
                } else if matches!(code, KeyCode::ArrowDown | KeyCode::KeyS) {
                    1
                } else {
                    0
                };
                let horizontal = if matches!(code, KeyCode::ArrowLeft | KeyCode::KeyA) {
                    -1
                } else if matches!(code, KeyCode::ArrowRight | KeyCode::KeyD) {
                    1
                } else {
                    0
                };
                match self
                    .menu
                    .on_key_nav(delta, horizontal, confirm, &self.settings.mutators)
                {
                    MenuAction::Continue => self.begin_continue(),
                    MenuAction::Play if self.ask_before_new_run(false) => {}
                    MenuAction::PlayDaily if self.ask_before_new_run(true) => {}
                    MenuAction::Play => {
                        if let Some((_, d)) = self.fade.trigger(
                            AppScreen::Playing,
                            false,
                            self.settings.reduced_motion,
                        ) {
                            self.start_run(d);
                        }
                    }
                    MenuAction::PlayDaily => {
                        if let Some((_, d)) = self.fade.trigger(
                            AppScreen::Playing,
                            true,
                            self.settings.reduced_motion,
                        ) {
                            self.start_run(d);
                        }
                    }
                    MenuAction::OpenHangar => self.transition_menu_screen(AppScreen::Hangar),
                    MenuAction::OpenSettings => self.open_settings(AppScreen::Menu),
                    MenuAction::OpenGuide => self.transition_menu_screen(AppScreen::Guide),
                    MenuAction::Quit => event_loop.exit(),
                    MenuAction::MutatorsChanged(next) => {
                        self.settings.mutators = next;
                        save_settings(&self.settings_path, &self.settings);
                        self.audio.cue("ui_click", 1.0);
                    }
                    _ => {
                        if esc {
                            self.dialog = Some(Dialog::quit());
                        }
                    }
                }
            }
            AppScreen::Settings => {
                let dx = if matches!(code, KeyCode::ArrowLeft | KeyCode::KeyA) {
                    -1
                } else if matches!(code, KeyCode::ArrowRight | KeyCode::KeyD) {
                    1
                } else {
                    0
                };
                let dy = if matches!(code, KeyCode::ArrowUp | KeyCode::KeyW) {
                    1
                } else if matches!(code, KeyCode::ArrowDown | KeyCode::KeyS) {
                    -1
                } else {
                    0
                };
                if code == KeyCode::Tab {
                    self.settings_ui.next_tab();
                    return;
                }
                match self.settings_ui.on_key_nav(dx, dy, confirm, esc) {
                    SettingsAction::Back => self.leave_settings(),
                    SettingsAction::Changed {
                        resize_window,
                        toggle_fullscreen,
                        arena_resized,
                    } => {
                        self.apply_settings_change(resize_window, toggle_fullscreen, arena_resized)
                    }
                    SettingsAction::None => {}
                }
            }
            AppScreen::Guide => {
                let pd = if matches!(code, KeyCode::ArrowLeft | KeyCode::KeyA) {
                    -1
                } else if matches!(code, KeyCode::ArrowRight | KeyCode::KeyD) {
                    1
                } else {
                    0
                };
                if self.guide.on_key(
                    pd,
                    code == KeyCode::Tab,
                    esc,
                    view_w,
                    view_h,
                    self.settings.colorblind_palette,
                ) == GuideAction::Back
                {
                    self.transition_menu_screen(AppScreen::Menu);
                }
            }
            AppScreen::Hangar => {
                let dir = match code {
                    KeyCode::ArrowLeft | KeyCode::KeyA => Some(NavDir::Left),
                    KeyCode::ArrowRight | KeyCode::KeyD => Some(NavDir::Right),
                    KeyCode::ArrowUp | KeyCode::KeyW => Some(NavDir::Up),
                    KeyCode::ArrowDown | KeyCode::KeyS => Some(NavDir::Down),
                    _ => None,
                };
                match self.hangar.on_nav(
                    dir,
                    confirm,
                    code == KeyCode::Tab,
                    esc,
                    view_w,
                    view_h,
                    Some(&self.progress_path),
                ) {
                    HangarAction::Back => self.transition_menu_screen(AppScreen::Menu),
                    HangarAction::Bought(_) => self.audio.cue("skin_select", 1.0),
                    HangarAction::Equipped(ship, variant) => {
                        self.progress.selected_ship = ship;
                        self.progress.selected_variant = variant;
                        self.audio.cue("skin_select", 1.0);
                    }
                    HangarAction::Moved => self.audio.cue("hangar_move", 1.0),
                    HangarAction::LockedRefused => self.audio.cue("hangar_move", 1.0),
                    HangarAction::None => {}
                }
            }
            AppScreen::BossReward => {
                let num = match code {
                    KeyCode::Digit1 | KeyCode::Numpad1 => Some(0),
                    KeyCode::Digit2 | KeyCode::Numpad2 => Some(1),
                    KeyCode::Digit3 | KeyCode::Numpad3 => Some(2),
                    _ => None,
                };
                let dd = if matches!(
                    code,
                    KeyCode::ArrowLeft | KeyCode::KeyA | KeyCode::ArrowUp | KeyCode::KeyW
                ) {
                    -1
                } else if matches!(
                    code,
                    KeyCode::ArrowRight | KeyCode::KeyD | KeyCode::ArrowDown | KeyCode::KeyS
                ) {
                    1
                } else {
                    0
                };
                let act = if code == KeyCode::KeyR {
                    BossRewardAction::MutationReroll
                } else {
                    self.boss_reward_ui.on_key(num, dd, confirm)
                };
                self.apply_boss_reward_action(act);
            }
            AppScreen::GameOver => {
                if confirm || code == KeyCode::Space {
                    self.handle_game_over_action(self.game_over_ui.on_confirm_key());
                } else if esc {
                    // Leaving is guarded like confirming, so a held or early press does nothing.
                    if self.game_over_ui.on_confirm_key() != GameOverAction::None {
                        self.handle_game_over_action(GameOverAction::QuitToMenu);
                    }
                } else if matches!(code, KeyCode::ArrowLeft | KeyCode::KeyA) {
                    self.game_over_ui.select_menu(false);
                } else if matches!(code, KeyCode::ArrowRight | KeyCode::KeyD) {
                    self.game_over_ui.select_menu(true);
                }
            }
            AppScreen::SectorChoice => {
                let num = match code {
                    KeyCode::Digit1 | KeyCode::Numpad1 => Some(0),
                    KeyCode::Digit2 | KeyCode::Numpad2 => Some(1),
                    KeyCode::Digit3 | KeyCode::Numpad3 => Some(2),
                    _ => None,
                };
                let step = match code {
                    KeyCode::ArrowLeft | KeyCode::KeyA | KeyCode::ArrowUp | KeyCode::KeyW => -1,
                    KeyCode::ArrowRight | KeyCode::KeyD | KeyCode::ArrowDown | KeyCode::KeyS => 1,
                    _ => 0,
                };
                let pick = self
                    .sector_ui
                    .on_key(num, step, confirm || code == KeyCode::Space);
                self.pick_sector(pick);
            }
            AppScreen::Shop => {
                let dx = match code {
                    KeyCode::ArrowLeft | KeyCode::KeyA => -1,
                    KeyCode::ArrowRight | KeyCode::KeyD => 1,
                    _ => 0,
                };
                let dy = match code {
                    KeyCode::ArrowUp | KeyCode::KeyW => -1,
                    KeyCode::ArrowDown | KeyCode::KeyS => 1,
                    _ => 0,
                };
                let slot = [
                    KeyCode::Digit1,
                    KeyCode::Digit2,
                    KeyCode::Digit3,
                    KeyCode::Digit4,
                    KeyCode::Digit5,
                    KeyCode::Digit6,
                ]
                .iter()
                .position(|k| *k == code);
                if let Some(sim) = &self.sim {
                    let act = self.shop_ui.on_key(
                        sim,
                        dx,
                        dy,
                        confirm || code == KeyCode::Space,
                        slot,
                        code == KeyCode::KeyL,
                        code == KeyCode::KeyR,
                        esc,
                    );
                    self.apply_shop_action(act);
                }
            }
            AppScreen::Victory => {
                if confirm || code == KeyCode::Space {
                    let action = self.victory_ui.on_confirm_key();
                    self.handle_victory_action(action);
                } else if matches!(code, KeyCode::ArrowLeft | KeyCode::KeyA) {
                    self.victory_ui.select_finish(false);
                } else if matches!(code, KeyCode::ArrowRight | KeyCode::KeyD) {
                    self.victory_ui.select_finish(true);
                }
            }
        }
    }
}

impl ApplicationHandler for PloutoApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        #[cfg(not(target_os = "android"))]
        let attrs = {
            let mut attrs = WindowAttributes::default().with_title("PLOUTO — Stellar Survival");
            let (dw, dh) = self.settings.display_size.unwrap_or((1280, 720));
            attrs = attrs
                .with_inner_size(LogicalSize::new(dw, dh))
                .with_min_inner_size(LogicalSize::new(800, 520));
            if self.settings.fullscreen {
                attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
            }
            if let Some(icon) = load_window_icon() {
                attrs = attrs.with_window_icon(Some(icon));
            }
            attrs
        };
        #[cfg(target_os = "android")]
        let attrs = WindowAttributes::default().with_title("PLOUTO — Stellar Survival");

        let win = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create application window"),
        );
        let gpu = GpuContext::new(win.clone()).expect("failed to initialize wgpu context");
        let renderer = FrameRenderer::new(&gpu).expect("failed to initialize GPU renderer");

        self.touch_density = win.scale_factor() as f32;
        crate::ui::theme::set_ui_density(self.touch_density);
        self.mouse_screen = [gpu.size.0 as f32 * 0.5, gpu.size.1 as f32 * 0.5];
        self.window = Some(win);
        let mut gpu = gpu;
        gpu.set_frame_limit(self.settings.frame_limit);
        self.gpu = Some(gpu);
        self.renderer = Some(renderer);
        self.refresh_safe_insets();
        self.insets_refresh_frames = if cfg!(target_os = "android") { 8 } else { 0 };
        self.audio.resume_all();
        self.last_frame = Instant::now();
        #[cfg(target_os = "android")]
        {
            self.next_android_frame = self.last_frame;
        }
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        if self.screen == AppScreen::Playing {
            self.enter_screen(AppScreen::Paused);
        }
        self.save_run();
        self.clear_transient_input();
        self.audio.pause_all();
        self.accumulator = 0.0;
        self.last_frame = Instant::now();
        self.renderer = None;
        self.gpu = None;
        self.window = None;
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                // A closed window keeps the run for later; command-line runs end it.
                if self.save_path.is_none() {
                    self.abandon_run();
                } else {
                    self.save_run();
                }
                self.flush_recorder();
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    if self.view_size() != (new_size.width, new_size.height) {
                        self.touch.cancel_all();
                    }
                    #[cfg(target_os = "android")]
                    self.touch.cancel_all();
                    let (sim_view_w, sim_view_h) =
                        Self::simulation_view_size(new_size.width, new_size.height);
                    if let (Some(gpu), Some(renderer)) = (self.gpu.as_mut(), self.renderer.as_mut())
                    {
                        gpu.resize(new_size.width, new_size.height);
                        renderer.resize(gpu);
                        if let Some(sim) = &mut self.sim {
                            sim.on_view_resized(sim_view_w, sim_view_h, sim.arena_margin);
                            if let Some(rec) = &mut self.recorder {
                                rec.push_change(
                                    RunChangeKind::Resize {
                                        width: sim_view_w,
                                        height: sim_view_h,
                                    },
                                    sim,
                                );
                            }
                        }
                    }
                    self.refresh_safe_insets();
                    self.insets_refresh_frames = if cfg!(target_os = "android") { 6 } else { 0 };
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.touch_density = scale_factor as f32;
                crate::ui::theme::set_ui_density(self.touch_density);
                self.refresh_safe_insets();
                self.touch.cancel_all();
            }
            WindowEvent::Focused(false) => {
                self.clear_transient_input();
                self.audio.pause_all();
                if self.screen == AppScreen::Playing {
                    self.enter_screen(AppScreen::Paused);
                }
            }
            WindowEvent::Focused(true) => {
                self.refresh_safe_insets();
                self.insets_refresh_frames = if cfg!(target_os = "android") { 8 } else { 0 };
                self.audio.resume_all();
                self.last_frame = Instant::now();
                #[cfg(target_os = "android")]
                {
                    self.next_android_frame = self.last_frame;
                }
            }
            WindowEvent::Touch(touch) => self.handle_touch(touch, event_loop),
            WindowEvent::MouseWheel { delta, .. } => {
                if self.screen == AppScreen::Paused && self.dialog.is_none() {
                    let up = match delta {
                        winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                        winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32,
                    };
                    if up != 0.0 {
                        self.pause_ui.scroll_build(if up > 0.0 { -2 } else { 2 });
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let raw = [position.x as f32, position.y as f32];
                if let Some(prev) = self.last_os_cursor {
                    let dx = raw[0] - prev[0];
                    let dy = raw[1] - prev[1];
                    if dx * dx + dy * dy > 16.0 {
                        self.input_device = InputDevice::KeyboardMouse;
                    }
                }
                self.last_os_cursor = Some(raw);
                let (w, h) = self.view_size();
                let [x, y] = window_to_screen(raw, h as f32);
                let sx = x.clamp(0.0, w as f32);
                let sy = y.clamp(0.0, h as f32);
                self.mouse_screen = [sx, sy];
                match self.screen {
                    AppScreen::Menu => self.menu.on_mouse_move(sx, sy),
                    AppScreen::Settings => {
                        if let SettingsAction::Changed {
                            resize_window,
                            toggle_fullscreen,
                            arena_resized,
                        } = self.settings_ui.on_mouse_move(sx, sy, w, h)
                        {
                            self.apply_settings_change(
                                resize_window,
                                toggle_fullscreen,
                                arena_resized,
                            );
                        }
                    }
                    AppScreen::Guide => self.guide.on_mouse_move(sx, sy),
                    AppScreen::Hangar => self.hangar.on_mouse_move(sx, sy),
                    AppScreen::Paused => self.pause_ui.on_mouse_move(sx, sy),
                    AppScreen::BossReward => self.boss_reward_ui.on_mouse_move(sx, sy),
                    AppScreen::GameOver => self.game_over_ui.on_mouse_move(sx, sy),
                    AppScreen::Victory => self.victory_ui.on_mouse_move(sx, sy),
                    AppScreen::SectorChoice => self.sector_ui.on_mouse_move(sx, sy),
                    AppScreen::Shop => self.shop_mouse_move(sx, sy),
                    AppScreen::Playing => {}
                }
            }
            WindowEvent::MouseInput { state, button, .. } => match state {
                ElementState::Pressed => {
                    self.input_device = InputDevice::KeyboardMouse;
                    self.handle_mouse_press(button, event_loop);
                }
                ElementState::Released => {
                    if button == MouseButton::Left {
                        self.mouse_left_down = false;
                        self.settings_ui.on_mouse_release();
                    } else if button == MouseButton::Right {
                        self.mouse_right_down = false;
                    }
                }
            },
            WindowEvent::KeyboardInput { event, .. } => {
                let KeyEvent {
                    physical_key,
                    logical_key,
                    state,
                    repeat,
                    ..
                } = event;
                let back_key = matches!(
                    &logical_key,
                    Key::Named(NamedKey::BrowserBack | NamedKey::Escape)
                );
                let code = match physical_key {
                    PhysicalKey::Code(code) => code,
                    PhysicalKey::Unidentified(_) if back_key => KeyCode::Escape,
                    PhysicalKey::Unidentified(_) => return,
                };
                match state {
                    ElementState::Pressed => {
                        self.input_device = InputDevice::KeyboardMouse;
                        let already_down = !self.keys.insert(code);
                        self.handle_key_press(code, repeat || already_down, event_loop);
                    }
                    ElementState::Released => {
                        self.keys.remove(&code);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                #[cfg(target_os = "android")]
                if !self
                    .window
                    .as_ref()
                    .is_some_and(|window| window.has_focus())
                {
                    return;
                }
                self.step_frame();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.pump_gamepad(event_loop);
        if self.quit_requested {
            event_loop.exit();
            return;
        }
        #[cfg(target_os = "android")]
        {
            let Some(window) = self.window.as_ref().filter(|window| window.has_focus()) else {
                event_loop.set_control_flow(ControlFlow::Wait);
                return;
            };
            let now = Instant::now();
            if now >= self.next_android_frame {
                // Advance even if Android defers the redraw during a lifecycle change.
                self.next_android_frame = now + Duration::from_nanos(16_666_667);
                window.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_android_frame));
        }
        #[cfg(not(target_os = "android"))]
        if let Some(win) = &self.window {
            if win.has_focus() {
                match self.settings.frame_limit.period() {
                    // VSync paces itself in present; Unlimited is not paced.
                    None => {
                        event_loop.set_control_flow(ControlFlow::Poll);
                        win.request_redraw();
                    }
                    Some(period) => match self.pacer.poll(Instant::now(), period) {
                        Pace::Wait(wake) => {
                            event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
                        }
                        Pace::Draw(due) => {
                            while Instant::now() < due {
                                std::hint::spin_loop();
                            }
                            win.request_redraw();
                            event_loop.set_control_flow(
                                self.pacer
                                    .wake()
                                    .map_or(ControlFlow::Poll, ControlFlow::WaitUntil),
                            );
                        }
                    },
                }
            } else {
                // Keep draining controller events without rendering a full-rate background window.
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    Instant::now() + Duration::from_millis(100),
                ));
            }
        }
    }
}

/// Settings that live outside the app: key captions and the world's view zoom.
fn apply_display_globals(settings: &UserSettings) {
    bindings::set_active(settings.bindings);
    crate::ui::theme::set_ui_view_zoom(settings.view_zoom);
}

/// What the game-over screen needs from a settled run.
struct RunSettlement {
    score: i32,
    wave: i32,
    survived_s: f32,
    kills: i32,
    best_combo: f32,
    outcome: SubmitOutcome,
    mutator_ids: Vec<String>,
    daily: Option<DailyResult>,
    save_notice: Option<&'static str>,
    mastery: Option<crate::save::progress::MasteryGain>,
    /// Display names of the achievements this run unlocked.
    unlocked: Vec<String>,
    /// Display lines for the closest locked achievements.
    near: Vec<String>,
    stardust_gain: i32,
}

/// Up to two locked, non-secret achievements closest to unlocking, as display lines.
/// `totals` must already include `run`.
fn near_misses(run: &RunStats, totals: &AchTotals, earned: &[String]) -> Vec<String> {
    let mut close: Vec<(f64, &AchievementDef, i64, i64)> = ACHIEVEMENTS
        .iter()
        .filter(|d| !d.secret && !earned.iter().any(|e| e == d.id))
        .filter_map(|d| {
            let (cur, target) = progress_of(d, run, totals);
            if target > 0 && cur > 0 && cur < target {
                Some((cur as f64 / target as f64, d, cur, target))
            } else {
                None
            }
        })
        .collect();
    close.sort_by(|a, b| b.0.total_cmp(&a.0));
    close
        .into_iter()
        .take(2)
        .map(|(_, d, cur, target)| format!("{}: {}", d.name, progress_text(d.cond, cur, target)))
        .collect()
}

/// "current / target" for an achievement condition. Float conditions are stored in
/// thousandths of a second, so they are shown in seconds.
fn progress_text(cond: AchCondition, cur: i64, target: i64) -> String {
    let cur = cur.min(target);
    match cond {
        AchCondition::RunFloatAtLeast("survived_s", _) => {
            format!("{} / {}", clock_text(cur), clock_text(target))
        }
        AchCondition::RunFloatAtLeast(_, _) => {
            format!(
                "{:.1}x / {:.1}x",
                cur as f32 / 1000.0,
                target as f32 / 1000.0
            )
        }
        _ => format!("{cur} / {target}"),
    }
}

/// m:ss for a thousandths-of-a-second value.
fn clock_text(thousandths: i64) -> String {
    let secs = (thousandths / 1000).max(0);
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// Button-to-key translation for the non-stick bindings. D-pad and the left
/// stick are handled by the navigation repeat, so they map to nothing here.
fn pad_button_key(btn: PadButton, playing: bool, on_menu: bool) -> Option<KeyCode> {
    match btn {
        PadButton::South if !playing => Some(KeyCode::Enter),
        // The right bumper switches tabs on screens that have them.
        PadButton::RightBumper if !playing && !on_menu => Some(KeyCode::Tab),
        // Y rerolls an open mutation draft; other menus ignore R.
        PadButton::North if !on_menu => Some(KeyCode::KeyR),
        // X locks a shop card.
        PadButton::West if !playing && !on_menu => Some(KeyCode::KeyL),
        // B backs out of sub-screens. On the main menu it would quit the app,
        // so it is ignored there (Escape on the keyboard still quits).
        PadButton::East if !playing && !on_menu => Some(KeyCode::Escape),
        // Start pauses a run and backs out of sub-screens; on the main menu it
        // would quit the app, so it is ignored there.
        PadButton::Start if !on_menu => Some(KeyCode::Escape),
        _ => None,
    }
}

fn dpad_dir(pad: &PadSnapshot) -> Option<NavDir4> {
    let held = |b: PadButton| pad.held.get(b as usize).copied().unwrap_or(false);
    if held(PadButton::DPadUp) {
        Some(NavDir4::Up)
    } else if held(PadButton::DPadDown) {
        Some(NavDir4::Down)
    } else if held(PadButton::DPadLeft) {
        Some(NavDir4::Left)
    } else if held(PadButton::DPadRight) {
        Some(NavDir4::Right)
    } else {
        None
    }
}

fn stick_mag(v: [f32; 2]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}
