//! What the screens say is what happens: draft arming, halved repairs, sector pay, shop
//! confirmation and the pause build list.
use plouto_rs::sim::intermission::Stop;
use plouto_rs::sim::items::{self, item_index, ITEMS};
use plouto_rs::sim::mutations::{mutation_def, MutationOffer, Rarity};
use plouto_rs::sim::sectors::{self, def, Reward, Rule, SectorRules, SECTORS};
use plouto_rs::sim::shop::{self, Offer, REPAIR_FRAC};
use plouto_rs::sim::state::{RunSetup, SimState};
use plouto_rs::ui::boss_reward::{BossRewardAction, BossRewardScreen};
use plouto_rs::ui::build_list::{self, ListView};
use plouto_rs::ui::shop::{Focus, ShopAction, ShopScreen};

fn fresh() -> SimState {
    SimState::new(RunSetup {
        seed: 7,
        view_w: 1280,
        view_h: 720,
        ..RunSetup::default()
    })
}

fn in_sector(kind: usize) -> SimState {
    let mut state = fresh();
    state.sector.kind = kind as u8;
    state.sector.rules = SectorRules::of(SECTORS[kind].rule);
    state
}

#[test]
fn a_draft_ignores_picks_until_the_cards_have_been_up_a_moment() {
    let offer = MutationOffer {
        options: ["cryo_rounds", "scavenger", "core_precision"]
            .iter()
            .map(|k| mutation_def(k).unwrap())
            .collect(),
        rarities: vec![Rarity::Common; 3],
        triggered_level: 2,
    };
    let mut screen = BossRewardScreen::new();
    screen.open_mutation_draft(&offer, &fresh().mutations);
    screen.update(0.2, 1280, 720, true);
    assert_eq!(screen.on_key(Some(0), 0, false), BossRewardAction::None);
    assert_eq!(screen.on_key(None, 0, true), BossRewardAction::None);
    screen.update(0.2, 1280, 720, true);
    assert!(matches!(
        screen.on_key(None, 0, true),
        BossRewardAction::MutationPicked { .. }
    ));
}

#[test]
fn dry_dock_halves_shop_and_medic_repairs() {
    let dry = SECTORS.iter().position(|d| d.rule == Rule::DryDock).unwrap();
    let mut state = in_sector(dry);
    let max = state.player.max_hp;
    state.player.hp = 10;
    state.pending_stop = Some(Stop::Shop);
    state.items.scrap = 500;
    shop::open(&mut state);
    state.shop.slots[0].offer = Offer::Repair;
    shop::buy(&mut state, 0).unwrap();
    let half = (max as f32 * REPAIR_FRAC * 0.5).round() as i32;
    assert_eq!(state.player.hp, 10 + half);

    state.player.hp = 10;
    state.pending_stop = Some(Stop::Event);
    state.sector.event = Some(4);
    assert_eq!(sectors::event_view(&state, 4).choices[0].detail, "Repair 15% of max hull.");
    sectors::choose_event(&mut state, 0);
    assert_eq!(state.player.hp, 10 + (max as f32 * 0.15).round() as i32);
}

#[test]
fn a_power_up_sector_reports_no_payout() {
    let kind = SECTORS.iter().position(|d| d.reward == Reward::Drops).unwrap();
    let mut state = in_sector(kind);
    sectors::on_wave_clear(&mut state, true);
    assert_eq!(state.sector.paid, "", "{}", def(kind as u8).name);
}

#[test]
fn selling_takes_a_second_deliberate_press() {
    let mut sim = fresh();
    items::change_stacks(&mut sim, item_index("hot_rounds").unwrap(), true);
    sim.pending_stop = Some(Stop::Shop);
    shop::open(&mut sim);
    let mut screen = ShopScreen::new();
    screen.open(&sim);
    screen.update(&sim, 0.5, true);
    screen.focus = Focus::SellButton;
    let press = |screen: &mut ShopScreen, sim: &SimState| {
        screen.on_key(sim, 0, 0, true, None, false, false, false)
    };
    assert_eq!(press(&mut screen, &sim), ShopAction::None);
    // A double press is one accident, not two decisions.
    assert_eq!(press(&mut screen, &sim), ShopAction::None);
    screen.update(&sim, 0.5, true);
    assert!(matches!(press(&mut screen, &sim), ShopAction::Sell(_)));
}

#[test]
fn owned_tags_can_be_reached_with_keys() {
    let mut sim = fresh();
    items::change_stacks(&mut sim, item_index("hot_rounds").unwrap(), true);
    sim.pending_stop = Some(Stop::Shop);
    shop::open(&mut sim);
    let mut screen = ShopScreen::new();
    screen.open(&sim);
    screen.on_key(&sim, 0, -1, false, None, false, false, false);
    assert_eq!(screen.focus, Focus::Tag(0));
    // The Vanguard has a point in all six families: two rows of chips, then the cards.
    screen.on_key(&sim, 0, 1, false, None, false, false, false);
    assert_eq!(screen.focus, Focus::Tag(3));
    screen.on_key(&sim, 0, 1, false, None, false, false, false);
    assert!(matches!(screen.focus, Focus::Card(_)));
}

#[test]
fn the_build_list_holds_every_item_with_its_effect_and_scrolls_to_the_end() {
    let mut sim = fresh();
    for i in 0..ITEMS.len() as u8 {
        items::change_stacks(&mut sim, i, true);
    }
    let rows = build_list::rows(&sim);
    for item in ITEMS {
        let row = rows.iter().find(|r| r.name == item.name).expect(item.name);
        assert!(!row.effect.is_empty(), "{}", item.name);
    }
    for view in [ListView::of(false, 700.0, 540.0), ListView::of(true, 520.0, 320.0)] {
        let max = build_list::max_scroll(&rows, &view);
        assert!(max > 0 && max < rows.len());
    }
}
