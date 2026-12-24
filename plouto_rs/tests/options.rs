//! Controls, settings and pause: key bindings, frame limit, view zoom and the menu actions.

use std::time::{Duration, Instant};

use plouto_rs::input::bindings::{self, Action, Bindings, ACTIONS};
use plouto_rs::render::pacing::{FrameLimit, FramePacer, Pace, FRAME_LIMITS, SPIN};
use plouto_rs::save::settings::{load_settings, save_settings, UserSettings};
use plouto_rs::sim::math::{iso_to_world_cam, to_iso_pointer_cam, Vec2};
use plouto_rs::ui::save_ui::{Dialog, DialogAction};
use plouto_rs::ui::screens::{PauseAction, PauseScreen, SettingsAction, SettingsScreen, SettingsTab};
use plouto_rs::ui::theme::{set_ui_view_zoom, sim_world_scale, ui_world_scale, VIEW_ZOOM_STEPS};
use winit::keyboard::KeyCode;

#[test]
fn rebinding_swaps_and_reserved_keys_are_refused() {
    let mut b = Bindings::default();
    assert!(b.assign(Action::Dash, KeyCode::KeyQ));
    assert_eq!(b.key(Action::Dash), KeyCode::KeyQ);
    assert_eq!(b.key(Action::Ultra), KeyCode::Space, "the other action takes the old key");
    for reserved in [KeyCode::Escape, KeyCode::ArrowUp, KeyCode::F11, KeyCode::F3] {
        assert!(!b.assign(Action::Dash, reserved));
    }
    assert_eq!(b.label(Action::Ultra), "SPACE");
    assert!(b.matches(Action::Boost, KeyCode::ShiftRight), "either Shift boosts");
}

#[test]
fn saved_bindings_round_trip_and_bad_values_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut s = UserSettings::default();
    s.bindings.assign(Action::MoveUp, KeyCode::KeyI);
    s.frame_limit = FrameLimit::Fps144;
    s.view_zoom = Some(125);
    assert!(save_settings(&path, &s));
    let loaded = load_settings(&path);
    assert_eq!(loaded.bindings, s.bindings);
    assert_eq!(loaded.frame_limit, FrameLimit::Fps144);
    assert_eq!(loaded.view_zoom, Some(125));

    std::fs::write(
        &path,
        r#"{"version":1,"key_bindings":{"move_up":"KeyS","dash":7,"ultra":"Nope"},
            "frame_limit":"fast","view_zoom":"big"}"#,
    )
    .unwrap();
    let bad = load_settings(&path);
    assert_eq!(bad.frame_limit, FrameLimit::VSync);
    assert_eq!(bad.view_zoom, None);
    assert_eq!(bad.bindings.key(Action::MoveUp), KeyCode::KeyS);
    // Every action still has its own key.
    let keys: Vec<_> = ACTIONS.iter().map(|&a| bad.bindings.key(a)).collect();
    for (i, k) in keys.iter().enumerate() {
        assert!(!keys[i + 1..].contains(k), "{k:?} is used twice");
    }
}

#[test]
fn captions_follow_the_active_bindings() {
    assert_eq!(bindings::move_label(), "WASD");
    let mut b = Bindings::default();
    b.assign(Action::Dash, KeyCode::KeyJ);
    bindings::set_active(b);
    assert_eq!(bindings::label(Action::Dash), "J");
    bindings::set_active(Bindings::DEFAULT);
    assert_eq!(bindings::label(Action::Dash), "SPACE");
}

#[test]
fn frame_limits_choose_a_present_mode_and_pace() {
    use wgpu::PresentMode::{Fifo, Immediate, Mailbox};
    for (limit, name, _) in FRAME_LIMITS {
        assert_eq!(FrameLimit::from_setting(name), limit);
        assert_eq!(limit.as_str(), name);
    }
    assert_eq!(FrameLimit::VSync.present_mode(&[Mailbox, Fifo]), Fifo);
    assert_eq!(FrameLimit::Fps60.present_mode(&[Immediate, Fifo]), Immediate);
    assert_eq!(FrameLimit::Unlimited.present_mode(&[Fifo]), Fifo);
    assert!(FrameLimit::VSync.period().is_none() && FrameLimit::Unlimited.period().is_none());

    let period = FrameLimit::Fps60.period().unwrap();
    let mut pacer = FramePacer::default();
    let t0 = Instant::now();
    assert_eq!(pacer.poll(t0, period), Pace::Draw(t0));
    // Early wake-ups (input events) sleep until just before the next frame.
    let early = t0 + Duration::from_millis(3);
    assert_eq!(pacer.poll(early, period), Pace::Wait(t0 + period - SPIN));
    let near = t0 + period - SPIN / 2;
    assert_eq!(pacer.poll(near, period), Pace::Draw(t0 + period));
    // After a stall the beat restarts instead of bursting.
    let late = t0 + Duration::from_secs(1);
    assert!(matches!(pacer.poll(late, period), Pace::Draw(_)));
    assert!(matches!(pacer.poll(late, period), Pace::Wait(_)));
}

#[test]
fn aim_stays_exact_at_every_zoom_and_the_simulation_never_sees_it() {
    let cam = Vec2::new(37.0, -81.0);
    let world = Vec2::new(214.0, 96.0);
    for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1440.0), (3840.0, 2160.0)] {
        for zoom in std::iter::once(None).chain(VIEW_ZOOM_STEPS.map(Some)) {
            set_ui_view_zoom(zoom);
            let (x, y) = to_iso_pointer_cam(world, cam, w, h);
            let back = iso_to_world_cam(x, y, cam, w, h);
            assert!((back - world).length() < 0.01, "{w}x{h} {zoom:?}: {back:?}");
            assert_eq!(sim_world_scale(w, h), 1.0);
        }
    }
    set_ui_view_zoom(None);
    assert_eq!(ui_world_scale(1920.0, 1080.0), 1.0);
    assert!((ui_world_scale(2560.0, 1440.0) - 1.333).abs() < 0.01);
    assert_eq!(ui_world_scale(3840.0, 2160.0), 1.5);
}

fn down(s: &mut SettingsScreen) -> SettingsAction {
    s.on_key_nav(0, -1, false, false)
}

#[test]
fn settings_keys_rebind_and_arena_size_waits_during_a_run() {
    let mut s = SettingsScreen::default();
    s.open(true);
    let before = s.settings.arena_margin;
    down(&mut s);
    down(&mut s);
    // Arena Size is skipped, so two rows down is Auto-Fire.
    s.on_key_nav(1, 0, false, false);
    assert!(!s.settings.auto_shoot);
    assert_eq!(s.settings.arena_margin, before);

    s.next_tab();
    assert_eq!(s.tab, SettingsTab::Controls);
    s.on_key_nav(0, 0, true, false);
    assert_eq!(s.capturing(), Some(Action::MoveUp));
    s.capture_key(KeyCode::Escape);
    assert_eq!(s.capturing(), None);
    s.on_key_nav(0, 0, true, false);
    assert!(matches!(s.capture_key(KeyCode::KeyI), SettingsAction::Changed { .. }));
    assert_eq!(s.settings.bindings.key(Action::MoveUp), KeyCode::KeyI);
    assert_eq!(s.on_key_nav(0, 0, false, true), SettingsAction::Back);
}

#[test]
fn pause_lists_its_five_choices_in_order_and_questions_default_to_no() {
    let mut pause = PauseScreen::new();
    pause.open();
    let expected = [
        PauseAction::Resume,
        PauseAction::Settings,
        PauseAction::Restart,
        PauseAction::SaveAndQuit,
        PauseAction::EndRun,
    ];
    for want in expected {
        assert_eq!(pause.on_key(0, true, false), want);
        pause.on_key(1, false, false);
    }
    assert_eq!(pause.on_key(0, false, true), PauseAction::Resume);
    for mut dialog in [Dialog::restart(), Dialog::quit()] {
        assert_eq!(dialog.on_key(0, true, false), DialogAction::Cancel);
        assert_eq!(dialog.on_key(-1, true, false), DialogAction::Confirm);
    }
}
