//! The six ship hulls: ids, sizes and that every look can be drawn.
use plouto_rs::render::models3d::{draw_player_ship, player_look, Hull, Look};
use plouto_rs::render::sdf::SdfBatch;
use plouto_rs::sim::math::Vec2;
use plouto_rs::sim::skins::DEFAULT_PALETTE;
use plouto_rs::sim::state::SimState;

/// Triangle count and farthest corner from the centre over eight headings.
fn draw(look: Look) -> (usize, f32) {
    let (mut triangles, mut reach) = (0, 0.0_f32);
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::FRAC_PI_4;
        let (mut alpha, mut add) = (SdfBatch::default(), SdfBatch::default());
        draw_player_ship(
            look, &mut alpha, &mut add, [0.0, 0.0], Vec2::new(a.cos(), a.sin()), Vec2::ZERO, 1.0,
            0.0, 0.0, 1.0, 1.0, false, false, false, 0, false, false, &DEFAULT_PALETTE,
        );
        for i in alpha.instances.iter().filter(|i| i.kind == 4) {
            for p in [i.p0, i.p1, [i.params[0], i.params[1]]] {
                assert!(p[0].is_finite() && p[1].is_finite(), "{look:?} has a bad corner");
                reach = reach.max(p[0].hypot(p[1]));
            }
            triangles += 1;
        }
    }
    (triangles, reach)
}

#[test]
fn ship_ids_pick_their_hull_and_unknown_ids_draw_the_vanguard() {
    for (id, hull) in ["vanguard", "interceptor", "lancer", "bulwark", "tactician", "prospector"]
        .into_iter()
        .zip(Hull::ALL)
    {
        assert_eq!(Hull::from_id(id), hull);
    }
    assert_eq!(Hull::from_id("something new"), Hull::Vanguard);
    let mut state = SimState::new(Default::default());
    state.ship_id = "bulwark".into();
    assert_eq!(player_look(&state), Look { hull: Hull::Bulwark, variant: 0, gold: false });
}

#[test]
fn every_look_draws_at_about_the_same_size() {
    for hull in Hull::ALL {
        let plain = draw(Look { hull, ..Look::default() });
        for variant in 0..4 {
            for gold in [false, true] {
                let look = Look { hull, variant, gold };
                let (triangles, reach) = draw(look);
                assert!((24.0..=46.0).contains(&reach), "{look:?} reaches {reach}");
                if variant > 0 || gold {
                    assert!(triangles > plain.0, "{look:?} adds no parts");
                }
            }
        }
    }
}
