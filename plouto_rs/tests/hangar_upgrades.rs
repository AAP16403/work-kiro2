use std::collections::HashSet;

use tempfile::tempdir;

use plouto_rs::save::progress::{load_progress, save_progress, ProgressData};
use plouto_rs::sim::meta::{MetaUpgrades, META_COUNT};
use plouto_rs::ui::hangar::{HangarAction, HangarScreen, HangarTab, NavDir};
use plouto_rs::ui::screens::run_grade;

const W: u32 = 1280;
const H: u32 = 720;

fn screen_with(progress: ProgressData) -> HangarScreen {
    let mut screen = HangarScreen::new();
    screen.open_with_progress(progress);
    screen.set_tab(HangarTab::Upgrades);
    screen
}

#[test]
fn purchase_persists_and_cannot_go_negative() {
    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("progress.json");
    let progress = ProgressData {
        stardust: 100,
        ..ProgressData::default()
    };
    save_progress(&path, &progress);

    let mut screen = screen_with(progress);
    // Cursor 0 is Hull Plating, costing 50 at level 0.
    let act = screen.on_nav(None, true, false, false, W, H, Some(&path));
    assert_eq!(act, HangarAction::Bought("hull".to_string()));
    assert_eq!(screen.progress.stardust, 50);
    assert_eq!(screen.progress.meta.level(0), 1);

    let saved = load_progress(&path);
    assert_eq!(saved.stardust, 50, "balance must be written to disk");
    assert_eq!(saved.meta.level(0), 1, "level must be written to disk");

    // Thrusters cost 50 and the balance is 50, so the second buy works once and then fails.
    screen.cursor = 2;
    screen.on_nav(None, true, false, false, W, H, Some(&path));
    assert_eq!(screen.progress.stardust, 0);
    let act = screen.on_nav(None, true, false, false, W, H, Some(&path));
    assert_eq!(act, HangarAction::LockedRefused);
    assert_eq!(screen.progress.stardust, 0, "failed buy must not spend");
    assert_eq!(screen.progress.meta.level(2), 1);
    assert_eq!(load_progress(&path).stardust, 0);
}

#[test]
fn failed_purchase_leaves_balance_and_levels_alone() {
    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("progress.json");
    let progress = ProgressData {
        stardust: 49,
        ..ProgressData::default()
    };
    save_progress(&path, &progress);

    let mut screen = screen_with(progress);
    let act = screen.on_nav(None, true, false, false, W, H, Some(&path));
    assert_eq!(act, HangarAction::LockedRefused);
    assert_eq!(screen.progress.stardust, 49);
    assert_eq!(screen.progress.meta, MetaUpgrades::default());
    assert_eq!(load_progress(&path).stardust, 49);
}

#[test]
fn maxed_upgrade_cannot_be_bought() {
    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("progress.json");
    let progress = ProgressData {
        stardust: 10_000,
        meta: MetaUpgrades([5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        ..ProgressData::default()
    };
    save_progress(&path, &progress);

    let mut screen = screen_with(progress);
    let act = screen.on_nav(None, true, false, false, W, H, Some(&path));
    assert_eq!(act, HangarAction::LockedRefused);
    assert_eq!(screen.progress.meta.level(0), 5, "hull is capped at its max level");
    assert_eq!(screen.progress.stardust, 10_000, "maxed buy must not charge");
    let saved = load_progress(&path);
    assert_eq!(saved.meta.level(0), 5);
    assert_eq!(saved.stardust, 10_000);
}

#[test]
fn purchase_reloads_file_so_outside_changes_are_kept() {
    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("progress.json");
    let opened = ProgressData {
        stardust: 50,
        ..ProgressData::default()
    };
    save_progress(&path, &opened);
    let mut screen = screen_with(opened);

    // Stardust arrives on disk after the screen opened (e.g. a run ended elsewhere).
    let on_disk = ProgressData {
        stardust: 500,
        ..ProgressData::default()
    };
    save_progress(&path, &on_disk);

    screen.on_nav(None, true, false, false, W, H, Some(&path));
    assert_eq!(load_progress(&path).stardust, 450);
    assert_eq!(screen.progress.stardust, 450);
}

#[test]
fn grid_navigation_reaches_all_upgrades() {
    for (w, h) in [(1280, 720), (980, 620), (1920, 1080), (390, 844)] {
        let mut screen = screen_with(ProgressData::default());
        let mut seen: HashSet<usize> = HashSet::new();
        let mut frontier = vec![0usize];
        seen.insert(0);
        while let Some(cur) = frontier.pop() {
            for dir in [NavDir::Left, NavDir::Right, NavDir::Up, NavDir::Down] {
                screen.cursor = cur;
                screen.on_nav(Some(dir), false, false, false, w, h, None);
                if seen.insert(screen.cursor) {
                    frontier.push(screen.cursor);
                }
            }
        }
        // Every upgrade and the Respec button.
        assert_eq!(seen.len(), META_COUNT + 1, "all upgrades reachable at {w}x{h}");
    }
}

#[test]
fn tab_cycle_includes_upgrades() {
    let mut screen = HangarScreen::new();
    assert_eq!(screen.tab, HangarTab::Ships);
    screen.on_nav(None, false, true, false, W, H, None);
    assert_eq!(screen.tab, HangarTab::Upgrades);
    screen.on_nav(None, false, true, false, W, H, None);
    assert_eq!(screen.tab, HangarTab::Achievements);
}

#[test]
fn grade_follows_run_strength() {
    // A short, empty run is the bottom grade.
    assert_eq!(run_grade(1, 0, 1.0, 0), 'D');
    // Points: 40 (wave) + 30 (bosses) + 10 (combo 3.0) + 6 (dodges) = 86.
    assert_eq!(run_grade(20, 3, 3.0, 6), 'A');
    // Points: 20*2 + 4*10 + 4*5 + 10 = 110, the top grade.
    assert_eq!(run_grade(20, 4, 5.0, 10), 'S');
    // Points: 10*2 + 1*10 + 1*5 + 2 = 37.
    assert_eq!(run_grade(10, 1, 2.0, 2), 'C');
    // Points: 15*2 + 2*10 + 2*5 + 5 = 65.
    assert_eq!(run_grade(15, 2, 3.0, 5), 'B');
}

#[test]
fn grade_is_monotonic_and_capped() {
    let rank = |g: char| match g {
        'S' => 4,
        'A' => 3,
        'B' => 2,
        'C' => 1,
        _ => 0,
    };
    let mut last = 0;
    for wave in 1..=30 {
        let r = rank(run_grade(wave, 2, 2.0, 3));
        assert!(r >= last, "grade must not drop as the wave rises");
        last = r;
    }
    // Waves and bosses past the caps do not change the grade.
    assert_eq!(run_grade(20, 4, 5.0, 10), run_grade(45, 9, 40.0, 99));
}
