//! The six ship hulls: meshes, moving parts, variant add-ons and the per-hull anchor table.
//! Model space is x forward, y to the side, z up. `player.rs` draws them.
//! `player_look` is the one place that decides which ship, variant and trim a run shows.
use std::f32::consts::TAU;
use std::sync::OnceLock;

use crate::sim::state::SimState;

use super::geom::*;
use super::player::{build_pod_mesh, PodMesh};

pub const GOLD_TRIM: [u8; 3] = [255, 196, 48];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hull {
    #[default]
    Vanguard,
    Interceptor,
    Lancer,
    Bulwark,
    Tactician,
    Prospector,
}

impl Hull {
    pub const ALL: [Hull; 6] = [
        Hull::Vanguard,
        Hull::Interceptor,
        Hull::Lancer,
        Hull::Bulwark,
        Hull::Tactician,
        Hull::Prospector,
    ];

    /// Ship id to hull; unknown ids draw the vanguard.
    pub fn from_id(id: &str) -> Self {
        match id {
            "interceptor" => Hull::Interceptor,
            "lancer" => Hull::Lancer,
            "bulwark" => Hull::Bulwark,
            "tactician" => Hull::Tactician,
            "prospector" => Hull::Prospector,
            _ => Hull::Vanguard,
        }
    }
}

/// What the ship looks like. `variant` is 0-3; 0 is the plain hull.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub hull: Hull,
    pub variant: u8,
    pub gold: bool,
}

pub fn player_look(state: &SimState) -> Look {
    Look {
        hull: Hull::from_id(&state.ship_id),
        variant: crate::sim::ships::ship_of(state).variant_index(&state.variant_id) as u8,
        gold: state.mastery >= crate::sim::ships::MASTERY_MAX_LEVEL,
    }
}

/// Where effects attach on each hull, in model units.
pub struct Anchors {
    pub nozzles: &'static [[f32; 3]],
    /// Exhaust width and length against the vanguard's.
    pub flame: (f32, f32),
    /// Eye front x, half spacing and height.
    pub eye: [f32; 3],
    /// Eye size against the vanguard's.
    pub eye_size: f32,
    pub beacon: [f32; 3],
    /// Reach of the gun from the centre.
    pub muzzle: f32,
    /// Shield bubble radius.
    pub shield: f32,
    /// Phase Ward plate ring against its normal size.
    pub ward: f32,
    /// Where a damaged hull burns.
    pub damage: [f32; 3],
    /// Drop shadow half length against the vanguard's.
    pub shadow: f32,
    /// Lean, hover height and shot kickback against the vanguard's.
    pub bank: f32,
    pub bob: f32,
    pub recoil: f32,
    /// Shrinks long or wide hulls to fit preview cards.
    pub preview: f32,
}

const ANCHORS: [Anchors; 6] = [
    // Vanguard
    Anchors {
        nozzles: &[[-21.0, -7.2, -2.6], [-21.0, 7.2, -2.6]],
        flame: (1.0, 1.0),
        eye: [18.2, 4.2, 4.0],
        eye_size: 1.0,
        beacon: [-21.0, 0.0, 23.0],
        muzzle: 29.0,
        shield: 27.0,
        ward: 1.0,
        damage: [-9.0, 6.0, 10.0],
        shadow: 1.0,
        bank: 1.0,
        bob: 1.0,
        recoil: 1.0,
        preview: 1.0,
    },
    // Interceptor
    Anchors {
        nozzles: &[[-24.0, -4.6, 0.0], [-24.0, 4.6, 0.0]],
        flame: (0.85, 1.25),
        eye: [18.0, 2.9, 7.0],
        eye_size: 0.68,
        beacon: [-27.0, 9.0, 21.0],
        muzzle: 34.0,
        shield: 29.0,
        ward: 1.04,
        damage: [-8.0, 5.0, 7.0],
        shadow: 1.0,
        bank: 1.45,
        bob: 0.8,
        recoil: 1.2,
        preview: 0.9,
    },
    // Lancer
    Anchors {
        nozzles: &[[-25.0, 0.0, 1.0]],
        flame: (1.7, 1.2),
        eye: [10.0, 3.0, 11.0],
        eye_size: 0.7,
        beacon: [-23.0, 0.0, 22.0],
        muzzle: 41.0,
        shield: 31.0,
        ward: 1.12,
        damage: [-12.0, 4.0, 9.0],
        shadow: 1.1,
        bank: 0.8,
        bob: 0.7,
        recoil: 1.9,
        preview: 0.82,
    },
    // Bulwark
    Anchors {
        nozzles: &[[-22.0, -12.0, -2.0], [-22.0, 0.0, -2.0], [-22.0, 12.0, -2.0]],
        flame: (1.15, 0.75),
        eye: [18.6, 4.6, 8.0],
        eye_size: 1.05,
        beacon: [-2.0, 0.0, 14.5],
        muzzle: 27.0,
        shield: 31.0,
        ward: 1.14,
        damage: [-8.0, 13.0, 13.0],
        shadow: 1.12,
        bank: 0.45,
        bob: 0.5,
        recoil: 0.45,
        preview: 0.9,
    },
    // Tactician
    Anchors {
        nozzles: &[[-19.0, -6.0, -2.0], [-19.0, 6.0, -2.0]],
        flame: (0.95, 0.9),
        eye: [17.5, 3.8, 4.0],
        eye_size: 0.9,
        beacon: [-17.0, -8.0, 31.0],
        muzzle: 24.0,
        shield: 31.0,
        ward: 1.1,
        damage: [-8.0, 7.0, 8.0],
        shadow: 0.95,
        bank: 0.85,
        bob: 1.35,
        recoil: 0.8,
        preview: 0.9,
    },
    // Prospector
    Anchors {
        nozzles: &[[-22.0, -6.5, -1.0], [-22.0, 6.5, -1.0]],
        flame: (1.1, 0.85),
        eye: [20.0, 4.0, 4.0],
        eye_size: 0.95,
        beacon: [12.0, 0.0, 18.0],
        muzzle: 30.0,
        shield: 31.0,
        ward: 1.12,
        damage: [-7.0, 5.0, 11.0],
        shadow: 1.1,
        bank: 0.65,
        bob: 0.85,
        recoil: 0.75,
        preview: 0.8,
    },
];

pub fn anchors(hull: Hull) -> &'static Anchors {
    &ANCHORS[hull as usize]
}

/// The cached mesh for one look.
pub(crate) fn ship_mesh(look: Look) -> &'static PodMesh {
    static CACHE: [OnceLock<PodMesh>; 48] = [const { OnceLock::new() }; 48];
    let variant = look.variant.min(3);
    let slot = (look.hull as usize * 4 + variant as usize) * 2 + look.gold as usize;
    CACHE[slot].get_or_init(|| build(Look { variant, ..look }))
}

fn build(look: Look) -> PodMesh {
    let mut pod = match look.hull {
        Hull::Vanguard => build_pod_mesh(),
        Hull::Interceptor => interceptor(),
        Hull::Lancer => lancer(),
        Hull::Bulwark => bulwark(),
        Hull::Tactician => tactician(),
        Hull::Prospector => prospector(),
    };
    add_variant(&mut pod.mesh, look.hull, look.variant);
    if look.gold {
        add_gold(&mut pod.mesh, look.hull);
    }
    pod
}

/// Outline mirrored to the other side of the ship.
fn mirrored(outline: &[(f32, f32)], side: f32) -> Vec<(f32, f32)> {
    outline.iter().map(|&(x, y)| (x, side * y)).collect()
}

/// A flat plate on both sides of the ship.
fn pair(mesh: &mut Mesh, outline: &[(f32, f32)], z0: f32, z1: f32, top: Material, sides: Material) {
    for side in [-1.0_f32, 1.0] {
        extruded_plate(mesh, &mirrored(outline, side), z0, z1, top, sides);
    }
}

/// An upright blade at side offset `y`.
fn blade(mesh: &mut Mesh, outline: &[(f32, f32)], y: f32, half: f32, material: Material) {
    extruded_xz_plate(mesh, outline, y - half, y + half, material, material, material);
}

fn nozzle(mesh: &mut Mesh, at: [f32; 3], radius: f32, length: f32) {
    let back = V3::new(at[0], at[1], at[2]);
    let mouth = back + V3::new(1.0, 0.0, 0.0);
    tapered_rod(
        mesh,
        back + V3::new(length, 0.0, 0.0),
        mouth,
        radius * 0.78,
        radius,
        10,
        Material::Dark,
    );
    mesh.torus_x(mouth, radius * 0.96, radius * 0.2, Material::Accent);
    mesh.ellipsoid(
        back,
        V3::new(1.4, radius * 0.66, radius * 0.66),
        8,
        5,
        Material::Glow,
    );
}

/// The visor and two eyes every ship shares, drawn over the hull.
fn face(mesh: &mut Mesh, center: V3, radii: V3, eye_y: f32, eye_z: f32, eye_size: f32) {
    let start = mesh.faces.len();
    append_ellipsoid_cap_x(mesh, center, radii, 18, 6, Material::Dark);
    append_elliptical_torus_x(
        mesh,
        center + V3::new(0.7, 0.0, 0.0),
        radii.y,
        radii.z,
        0.8,
        18,
        6,
        Material::Accent,
    );
    mesh.with_bias(start, -4.0);
    let start = mesh.faces.len();
    for side in [-1.0_f32, 1.0] {
        let y = side * eye_y;
        let x = center.x
            + radii.x
                * (1.0 - (y / radii.y).powi(2) - ((eye_z - center.z) / radii.z).powi(2))
                    .max(0.05)
                    .sqrt();
        mesh.ellipsoid(
            V3::new(x + 0.5, y, eye_z),
            V3::new(1.3, 1.85 * eye_size, 3.0 * eye_size),
            10,
            7,
            Material::Eye,
        );
    }
    mesh.with_bias(start, -7.0);
}

/// Needle fuselage, long swept wings, canards and twin tails.
fn interceptor() -> PodMesh {
    let mut m = Mesh::default();
    m.ellipsoid(V3::ZERO, V3::new(21.0, 7.6, 7.4), 18, 10, Material::Shell);
    tapered_rod(&mut m, V3::new(15.0, 0.0, 0.0), V3::new(35.0, 0.0, -1.0), 5.2, 0.5, 10, Material::ShellLight);
    pair(&mut m, &[(9.0, 5.0), (-20.0, 28.0), (-27.0, 28.0), (-17.0, 5.0)], -3.4, -1.2, Material::ShellLight, Material::Dark);
    pair(&mut m, &[(9.0, 5.0), (-20.0, 28.0), (-23.0, 27.0), (0.0, 6.0)], -1.2, -0.2, Material::Accent, Material::Accent);
    pair(&mut m, &[(21.0, 4.0), (13.0, 13.0), (10.0, 13.0), (12.0, 4.0)], -2.0, -0.4, Material::Accent, Material::Dark);
    for side in [-1.0_f32, 1.0] {
        blade(&mut m, &[(-8.0, 3.0), (-22.0, 21.0), (-29.0, 21.0), (-23.0, 2.0)], side * 8.6, 1.2, Material::Accent);
        // Wingtip guns.
        tapered_rod(&mut m, V3::new(-27.0, side * 28.0, -2.2), V3::new(-12.0, side * 28.0, -2.2), 1.8, 1.0, 8, Material::Dark);
    }
    for at in anchors(Hull::Interceptor).nozzles {
        nozzle(&mut m, *at, 4.2, 9.0);
    }
    face(&mut m, V3::new(10.0, 0.0, 5.0), V3::new(7.6, 6.6, 6.2), 2.9, 7.0, 0.68);
    finish(m)
}

/// Long spear nose over a slung rail barrel with coil rings.
fn lancer() -> PodMesh {
    let mut m = Mesh::default();
    m.ellipsoid(V3::new(-7.0, 0.0, 2.0), V3::new(16.0, 10.0, 9.6), 18, 10, Material::Shell);
    tapered_rod(&mut m, V3::new(2.0, 0.0, 3.0), V3::new(34.0, 0.0, 1.0), 7.0, 1.6, 10, Material::ShellLight);
    tapered_rod(&mut m, V3::new(33.0, 0.0, 1.0), V3::new(43.0, 0.0, 0.5), 2.2, 0.2, 8, Material::Accent);
    // Rail: two bars, three coil rings and a charged tip.
    for side in [-1.0_f32, 1.0] {
        tapered_rod(&mut m, V3::new(-10.0, side * 3.4, -10.0), V3::new(37.0, side * 3.4, -10.0), 2.4, 2.0, 8, Material::ShellLight);
    }
    for x in [9.0, 19.0, 29.0] {
        m.torus_x(V3::new(x, 0.0, -10.0), 4.8, 1.5, Material::Accent);
    }
    m.ellipsoid(V3::new(36.0, 0.0, -10.0), V3::new(3.0, 2.4, 2.4), 8, 6, Material::Glow);
    extruded_xz_plate(&mut m, &[(14.0, -2.0), (-8.0, -2.0), (-8.0, -10.0), (6.0, -10.0)], -1.4, 1.4, Material::Shell, Material::Shell, Material::Shell);
    // Rear stabilisers and a single tall fin.
    pair(&mut m, &[(-4.0, 8.0), (-17.0, 20.0), (-27.0, 20.0), (-20.0, 7.0)], 0.0, 2.2, Material::ShellLight, Material::Dark);
    for side in [-1.0_f32, 1.0] {
        blade(&mut m, &[(-13.0, -4.0), (-24.0, -4.0), (-28.0, 9.0), (-20.0, 9.0)], side * 19.6, 1.1, Material::Accent);
    }
    blade(&mut m, &[(-6.0, 10.0), (-19.0, 23.0), (-27.0, 23.0), (-20.0, 7.0)], 0.0, 1.2, Material::Accent);
    for at in anchors(Hull::Lancer).nozzles {
        nozzle(&mut m, *at, 6.8, 10.0);
    }
    face(&mut m, V3::new(2.0, 0.0, 9.0), V3::new(7.6, 7.0, 6.2), 3.0, 11.0, 0.7);
    finish(m)
}

/// Squat armoured block: shoulder slabs, a blunt ram and three short engines.
fn bulwark() -> PodMesh {
    let mut m = Mesh::default();
    let deck = [(18.0, 9.0), (10.0, 19.0), (-14.0, 19.0), (-20.0, 13.0), (-20.0, -13.0), (-14.0, -19.0), (10.0, -19.0), (18.0, -9.0)];
    extruded_plate(&mut m, &deck, -9.0, 5.0, Material::Shell, Material::Shell);
    m.ellipsoid(V3::new(-2.0, 0.0, 5.0), V3::new(14.0, 13.0, 9.0), 18, 10, Material::ShellLight);
    // Shoulder slabs, each with a raised accent cap.
    pair(&mut m, &[(14.0, 19.0), (10.0, 30.0), (-13.0, 30.0), (-18.0, 19.0)], -8.0, 8.0, Material::ShellLight, Material::Shell);
    pair(&mut m, &[(8.0, 22.0), (6.0, 27.5), (-10.0, 27.5), (-12.0, 22.0)], 8.0, 10.5, Material::Accent, Material::Dark);
    // Ram prow with three teeth.
    extruded_plate(&mut m, &[(25.0, 11.0), (25.0, -11.0), (17.0, -16.0), (17.0, 16.0)], -10.0, -2.0, Material::Accent, Material::Dark);
    for y in [-8.0, 0.0, 8.0] {
        extruded_plate(&mut m, &[(30.0, y), (24.0, y + 3.2), (24.0, y - 3.2)], -8.0, -4.0, Material::ShellLight, Material::Dark);
    }
    for at in anchors(Hull::Bulwark).nozzles {
        nozzle(&mut m, *at, 5.0, 4.0);
    }
    face(&mut m, V3::new(11.0, 0.0, 7.0), V3::new(7.8, 11.0, 7.4), 4.6, 8.0, 1.05);
    finish(m)
}

/// Command saucer: antenna mast and two side drone racks. Dish and drones move.
fn tactician() -> PodMesh {
    let mut m = Mesh::default();
    m.ellipsoid(V3::ZERO, V3::new(17.0, 13.0, 9.5), 20, 10, Material::Shell);
    m.torus(V3::new(0.0, 0.0, -1.0), 15.0, 1.6, 22, 6, 2, Material::Accent);
    // Antenna with crossbars.
    let tip = V3::new(-17.0, -8.0, 30.0);
    tapered_rod(&mut m, V3::new(-10.0, -6.0, 5.0), tip, 1.5, 0.8, 6, Material::Dark);
    for (z, w) in [(21.0, 5.0), (26.0, 3.5)] {
        let x = -10.0 - 7.0 * (z - 5.0) / 25.0;
        tapered_rod(&mut m, V3::new(x, -7.0 - w, z), V3::new(x, -7.0 + w, z), 0.8, 0.8, 6, Material::Accent);
    }
    m.ellipsoid(tip, V3::new(2.2, 2.2, 2.2), 8, 5, Material::Core);
    // Dish mast.
    tapered_rod(&mut m, V3::new(-6.0, 3.0, 6.0), V3::new(-7.0, 4.0, 17.0), 2.6, 1.8, 8, Material::Dark);
    // Drone rack booms and trays.
    for side in [-1.0_f32, 1.0] {
        for x in [3.0, -10.0] {
            tapered_rod(&mut m, V3::new(x, side * 9.0, -2.0), V3::new(x, side * 22.0, -2.0), 1.7, 1.7, 6, Material::Dark);
        }
    }
    pair(&mut m, &[(9.0, 20.0), (9.0, 29.0), (-16.0, 29.0), (-16.0, 20.0)], -4.0, -1.5, Material::Dark, Material::Accent);
    for at in anchors(Hull::Tactician).nozzles {
        nozzle(&mut m, *at, 4.4, 8.0);
    }
    face(&mut m, V3::new(9.5, 0.0, 3.0), V3::new(8.0, 9.8, 7.0), 3.8, 4.0, 0.9);
    finish(m)
}

/// Boxy salvage tug: open scrap bins and a headlamp. The claw moves.
fn prospector() -> PodMesh {
    let mut m = Mesh::default();
    let cab = [(18.0, 8.0), (10.0, 13.0), (-16.0, 13.0), (-20.0, 9.0), (-20.0, -9.0), (-16.0, -13.0), (10.0, -13.0), (18.0, -8.0)];
    extruded_plate(&mut m, &cab, -8.0, 8.0, Material::Shell, Material::Shell);
    extruded_plate(&mut m, &[(12.0, 8.0), (-12.0, 9.0), (-12.0, -9.0), (12.0, -8.0)], 8.0, 12.0, Material::ShellLight, Material::ShellLight);
    // Open bins: floor, four walls, and ore heaped inside.
    for side in [-1.0_f32, 1.0] {
        let tray = |x0: f32, x1: f32, y0: f32, y1: f32| mirrored(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], side);
        extruded_plate(&mut m, &tray(-18.0, 3.0, 14.0, 27.0), -7.0, -4.0, Material::Dark, Material::Dark);
        for wall in [
            tray(-18.0, 3.0, 26.0, 28.0),
            tray(-18.0, 3.0, 13.0, 15.0),
            tray(-19.0, -16.5, 14.0, 27.0),
            tray(1.5, 4.0, 14.0, 27.0),
        ] {
            extruded_plate(&mut m, &wall, -7.0, 4.0, Material::Accent, Material::Dark);
        }
        for (x, y, r, mat) in [
            (-12.0, 21.0, 4.6, Material::Bone),
            (-5.0, 19.0, 4.0, Material::ShellLight),
            (-3.0, 23.0, 3.4, Material::Core),
        ] {
            crystal_oriented(
                &mut m,
                V3::new(x, side * y, 1.0),
                V3::new(1.0, 0.4, 0.0),
                V3::new(-0.4, 1.0, 0.3),
                V3::new(0.0, -0.3, 1.0),
                r * 0.9,
                r,
                r,
                mat,
                Material::Dark,
            );
        }
    }
    // Headlamp housing over the cab.
    tapered_rod(&mut m, V3::new(6.0, 0.0, 15.0), V3::new(14.0, 0.0, 16.0), 3.0, 5.4, 10, Material::Dark);
    m.torus_x(V3::new(14.0, 0.0, 16.0), 5.0, 1.2, Material::Accent);
    m.ellipsoid(V3::new(14.0, 0.0, 16.0), V3::new(2.4, 4.2, 4.2), 10, 6, Material::Core);
    for at in anchors(Hull::Prospector).nozzles {
        nozzle(&mut m, *at, 4.8, 6.0);
    }
    face(&mut m, V3::new(12.5, 0.0, 2.0), V3::new(7.4, 9.4, 6.6), 4.0, 4.0, 0.95);
    finish(m)
}

/// Dash afterimages reuse the whole hull.
fn finish(mesh: Mesh) -> PodMesh {
    let ghost = Mesh {
        faces: mesh.faces.clone(),
    };
    PodMesh { mesh, ghost }
}

/// The parts that move on their own. `t` is 0 when motion is reduced.
pub(crate) fn moving_parts(hull: Hull, t: f32) -> Option<Mesh> {
    let mut m = Mesh::default();
    match hull {
        Hull::Tactician => {
            // The dish sweeps left and right.
            let turn = (t * 0.9).sin() * 1.0;
            let normal = V3::new(0.62 * turn.cos(), 0.62 * turn.sin(), 0.78).normalized();
            let hub = V3::new(-7.0, 4.0, 19.0);
            let (u, v) = ring_plane_basis(normal, 0.0);
            let back = hub - normal * 3.0;
            const N: usize = 14;
            for i in 0..N {
                let rim = |k: usize| {
                    let a = TAU * k as f32 / N as f32;
                    hub + (u * a.cos() + v * a.sin()) * 11.0 + normal * 1.0
                };
                m.tri(back, rim(i), rim(i + 1), if i % 2 == 0 { Material::ShellLight } else { Material::Shell });
            }
            m.torus_oriented(hub + normal, 11.0, 1.2, N, 5, normal, 0.0, Material::Accent);
            tapered_rod(&mut m, back, hub + normal * 8.0, 0.9, 0.7, 6, Material::Dark);
            m.ellipsoid(hub + normal * 8.0, V3::new(2.2, 2.2, 2.2), 8, 5, Material::Glow);
            // Two docked drones on each rack, hovering out of step.
            for side in [-1.0_f32, 1.0] {
                for (k, x) in [3.0_f32, -10.0].into_iter().enumerate() {
                    let lift = 4.0 + (t * 3.0 + k as f32 * 2.0 + side).sin() * 1.6;
                    let at = V3::new(x, side * 24.5, lift);
                    m.ellipsoid(at, V3::new(5.0, 4.0, 3.4), 10, 6, Material::ShellLight);
                    m.ellipsoid(at + V3::new(4.4, 0.0, 0.4), V3::new(1.5, 2.0, 1.6), 8, 5, Material::Glow);
                    blade(&mut m, &[(x - 2.0, lift + 2.0), (x - 6.0, lift + 7.0), (x - 4.0, lift + 1.0)], side * 24.5, 0.6, Material::Accent);
                }
            }
        }
        Hull::Prospector => {
            // The cargo claw slowly opens and closes.
            let open = (t * 2.2).sin() * 2.6;
            for side in [-1.0_f32, 1.0] {
                let root = V3::new(14.0, side * 9.0, -6.0);
                let elbow = V3::new(27.0, side * (17.0 + open), -6.0);
                let tip = V3::new(38.0, side * (5.0 + open), -6.0);
                tapered_rod(&mut m, root, elbow, 3.8, 3.2, 8, Material::Shell);
                m.ellipsoid(elbow, V3::new(3.6, 3.6, 3.6), 8, 6, Material::ShellLight);
                tapered_rod(&mut m, elbow, tip, 3.2, 0.6, 8, Material::Accent);
                tapered_rod(&mut m, V3::new(32.0, side * (11.5 + open), -6.0), V3::new(31.0, side * (4.5 + open), -6.0), 1.6, 0.4, 6, Material::ShellLight);
            }
        }
        _ => return None,
    }
    Some(m)
}

/// Where variant parts bolt on: (fin root, plate centre, crystal base, side offsets).
fn mounts(hull: Hull) -> ([f32; 3], [f32; 3], [f32; 3]) {
    match hull {
        Hull::Vanguard => ([-8.0, 10.0, 10.0], [1.0, 19.0, 3.0], [-9.0, 7.0, 13.0]),
        Hull::Interceptor => ([4.0, 6.5, 2.0], [-10.0, 15.0, 0.6], [-13.0, 4.0, 6.0]),
        Hull::Lancer => ([14.0, 4.0, 3.0], [-9.0, 10.5, 4.0], [-12.0, 6.0, 9.0]),
        Hull::Bulwark => ([-9.0, 23.0, 7.0], [-2.0, 30.0, 2.0], [-11.0, 10.0, 10.0]),
        Hull::Tactician => ([8.0, 10.0, 4.0], [-2.0, 13.5, 2.0], [3.0, 6.0, 9.0]),
        Hull::Prospector => ([-13.0, 10.0, 11.0], [8.0, 14.0, 0.0], [-4.0, 6.0, 12.0]),
    }
}

/// Variant 1 adds fins, 2 armour plating, 3 power crystals and engine coils.
fn add_variant(m: &mut Mesh, hull: Hull, variant: u8) {
    let ([fx, fy, fz], [px, py, pz], [cx, cy, cz]) = mounts(hull);
    for side in [-1.0_f32, 1.0] {
        match variant {
            1 => {
                // Tall canted fins with a pale tip.
                let at = |x: f32, up: f32| (fx + x, fz - 2.0 + up);
                for (mat, outline) in [
                    (Material::Accent, [at(8.0, 0.0), at(-7.0, 15.0), at(-14.0, 15.0), at(-9.0, 0.0)]),
                    (Material::Core, [at(-7.0, 15.0), at(-12.0, 20.0), at(-17.0, 20.0), at(-14.0, 15.0)]),
                ] {
                    blade(m, &outline, side * (fy + 1.0), 1.5, mat);
                }
            }
            2 => {
                // A two-step armour slab with an accent edge and rivets.
                let slab = |h: f32, w: f32| {
                    mirrored(&[(px + h, py - 4.0), (px + h - 3.0, py + w), (px - h + 1.0, py + w), (px - h - 2.0, py - 4.0)], side)
                };
                extruded_plate(m, &slab(12.0, 7.0), pz - 3.0, pz + 1.5, Material::Accent, Material::Accent);
                extruded_plate(m, &slab(9.0, 4.5), pz + 1.5, pz + 5.0, Material::Shell, Material::Dark);
                for x in [-5.0, 4.0] {
                    m.ellipsoid(V3::new(px + x, side * (py + 0.5), pz + 5.5), V3::new(2.2, 2.2, 1.8), 8, 5, Material::Core);
                }
            }
            3 => {
                // Power crystals leaning back, and a coil on each rear corner.
                for (dx, dy, size) in [(0.0, 0.0, 1.35), (-7.0, 3.5, 0.9)] {
                    let base = V3::new(cx + dx, side * (cy + dy), cz);
                    let axis = V3::new(-0.35, side * 0.25, 1.0).normalized();
                    let tip = base + axis * (13.0 * size);
                    let mid = base + axis * (6.0 * size);
                    tapered_rod(m, base, mid, 2.0 * size, 3.6 * size, 5, Material::Glow);
                    tapered_rod(m, mid, tip, 3.6 * size, 0.2, 5, Material::Core);
                }
                let coil = anchors(hull).nozzles[if side < 0.0 { 0 } else { anchors(hull).nozzles.len() - 1 }];
                for k in 0..2 {
                    m.torus_x(V3::new(coil[0] + 4.0 + k as f32 * 3.6, coil[1], coil[2]), 6.4, 1.0, Material::Glow);
                }
            }
            _ => {}
        }
    }
}

/// Gold edging: a band round each engine, a prow piece and rails on the variant mounts.
fn add_gold(m: &mut Mesh, hull: Hull) {
    let a = anchors(hull);
    for at in a.nozzles {
        m.torus_x(V3::new(at[0] + 2.0, at[1], at[2]), 5.6, 1.3, Material::Accent);
    }
    let (_, [px, py, pz], _) = mounts(hull);
    for side in [-1.0_f32, 1.0] {
        tapered_rod(m, V3::new(px + 9.0, side * py, pz + 2.0), V3::new(px - 9.0, side * (py + 1.5), pz + 2.0), 1.0, 1.0, 6, Material::Accent);
    }
    // A small crest above the visor.
    let [ex, _, ez] = a.eye;
    let top = ez + 9.0 * a.eye_size;
    let x = ex - 6.0;
    let start = m.faces.len();
    extruded_yz_plate(
        m,
        &[(-7.0, top - 2.0), (-7.5, top + 4.0), (-3.0, top + 1.5), (0.0, top + 6.5), (3.0, top + 1.5), (7.5, top + 4.0), (7.0, top - 2.0)],
        x - 1.0,
        x + 1.0,
        Material::Accent,
        Material::Accent,
    );
    m.with_bias(start, -6.0);
}
