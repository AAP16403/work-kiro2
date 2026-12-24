use crate::sim::player::Player;

pub const DEFAULT_ARCHETYPE_ID: &str = "vanguard";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArchetypeDef {
    pub id: &'static str,
    pub name: &'static str,
    pub role: &'static str,
    pub desc: &'static str,
    pub perk_line: &'static str,
    pub accent: [u8; 3],
    pub max_hp_mult: f32,
    pub max_hp_flat: i32,
    pub starting_shield: i32,
    pub speed_mult: f32,
    pub damage_mult: f32,
    /// Multiplied against weapon fire interval (< 1.0 = faster shooting).
    pub fire_rate_mult: f32,
    pub crit_chance_bonus: f32,
    pub projectile_speed_mult: f32,
    pub base_pierce: i32,
    pub extra_dash_charges: i32,
    pub dash_cd_mult: f32,
    pub ram_damage_mult: f32,
    pub xp_mult: f32,
    pub ultra_charge_mult: f32,
    pub starting_mutation: Option<&'static str>,
}

pub const ARCHETYPES: &[ArchetypeDef] = &[
    ArchetypeDef {
        id: "vanguard",
        name: "Vanguard",
        role: "BALANCED",
        desc: "Classic all-round interceptor built for any mutation path.",
        perk_line: "Standard hull · 1 Dash · Balanced stats",
        accent: [120, 225, 255],
        max_hp_mult: 1.0,
        max_hp_flat: 0,
        starting_shield: 0,
        speed_mult: 1.0,
        damage_mult: 1.0,
        fire_rate_mult: 1.0,
        crit_chance_bonus: 0.0,
        projectile_speed_mult: 1.0,
        base_pierce: 0,
        extra_dash_charges: 0,
        dash_cd_mult: 1.0,
        ram_damage_mult: 1.0,
        xp_mult: 1.0,
        ultra_charge_mult: 1.0,
        starting_mutation: None,
    },
    ArchetypeDef {
        id: "interceptor",
        name: "Interceptor",
        role: "SKIRMISHER",
        desc: "High-tempo flanker built to dash, dodge, and sustain Fever.",
        perk_line: "+18% speed · +1 Dash · +10% fire rate · -15% HP",
        accent: [255, 195, 92],
        max_hp_mult: 0.85,
        max_hp_flat: 0,
        starting_shield: 0,
        speed_mult: 1.18,
        damage_mult: 1.0,
        fire_rate_mult: 0.90,
        crit_chance_bonus: 0.04,
        projectile_speed_mult: 1.06,
        base_pierce: 0,
        extra_dash_charges: 1,
        dash_cd_mult: 0.85,
        ram_damage_mult: 1.0,
        xp_mult: 1.0,
        ultra_charge_mult: 1.05,
        starting_mutation: None,
    },
    ArchetypeDef {
        id: "lancer",
        name: "Rail-Lancer",
        role: "PRECISION",
        desc: "Line-piercing marksman that punishes packed lanes with crits.",
        perk_line: "+1 Pierce · +15% Crit · +25% bolt speed · -10% HP",
        accent: [190, 150, 255],
        max_hp_mult: 0.90,
        max_hp_flat: 0,
        starting_shield: 0,
        speed_mult: 0.98,
        damage_mult: 1.15,
        fire_rate_mult: 1.10,
        crit_chance_bonus: 0.15,
        projectile_speed_mult: 1.25,
        base_pierce: 1,
        extra_dash_charges: 0,
        dash_cd_mult: 1.0,
        ram_damage_mult: 1.0,
        xp_mult: 1.0,
        ultra_charge_mult: 1.0,
        starting_mutation: None,
    },
    ArchetypeDef {
        id: "bulwark",
        name: "Bulwark",
        role: "JUGGERNAUT",
        desc: "Heavy brawler that dives into swarms with shield and blade.",
        perk_line: "+30 HP · +25 Shield · Starts w/ Orbital Blade · -8% spd",
        accent: [115, 240, 175],
        max_hp_mult: 1.0,
        max_hp_flat: 30,
        starting_shield: 25,
        speed_mult: 0.92,
        damage_mult: 1.0,
        fire_rate_mult: 1.0,
        crit_chance_bonus: 0.0,
        projectile_speed_mult: 1.0,
        base_pierce: 0,
        extra_dash_charges: 0,
        dash_cd_mult: 1.05,
        ram_damage_mult: 1.80,
        xp_mult: 1.0,
        ultra_charge_mult: 1.0,
        starting_mutation: Some("orbit_blades"),
    },
    ArchetypeDef {
        id: "tactician",
        name: "Tactician",
        role: "COMMANDER",
        desc: "Build-accelerator that drafts faster and fields a Wingman Pod.",
        perk_line: "+25% XP · +30% Ultra charge · Starts w/ Wingman Pod",
        accent: [255, 130, 195],
        max_hp_mult: 0.90,
        max_hp_flat: 0,
        starting_shield: 10,
        speed_mult: 1.02,
        damage_mult: 0.95,
        fire_rate_mult: 1.0,
        crit_chance_bonus: 0.0,
        projectile_speed_mult: 1.0,
        base_pierce: 0,
        extra_dash_charges: 0,
        dash_cd_mult: 1.0,
        ram_damage_mult: 1.0,
        xp_mult: 1.25,
        ultra_charge_mult: 1.30,
        starting_mutation: Some("mini_drone"),
    },
    ArchetypeDef {
        id: "prospector",
        name: "Prospector",
        role: "SALVAGER",
        desc: "Salvage hull that trades gun power for scrap and luck.",
        perk_line: "+30% scrap · +35% drops · -10% damage",
        accent: [255, 214, 110],
        max_hp_mult: 1.0,
        max_hp_flat: 0,
        starting_shield: 0,
        speed_mult: 1.0,
        damage_mult: 0.90,
        fire_rate_mult: 1.0,
        crit_chance_bonus: 0.0,
        projectile_speed_mult: 1.0,
        base_pierce: 0,
        extra_dash_charges: 0,
        dash_cd_mult: 1.0,
        ram_damage_mult: 1.0,
        xp_mult: 1.0,
        ultra_charge_mult: 1.0,
        starting_mutation: None,
    },
];

pub fn get_archetype(id: &str) -> &'static ArchetypeDef {
    ARCHETYPES
        .iter()
        .find(|a| a.id == id)
        .unwrap_or(&ARCHETYPES[0])
}

pub fn normalize_archetype_id(id: &str) -> String {
    get_archetype(id).id.to_string()
}

pub fn scaled_archetype_max_hp(base_hp: i32, arch: &ArchetypeDef) -> i32 {
    (((base_hp + arch.max_hp_flat) as f32) * arch.max_hp_mult)
        .round()
        .max(1.0) as i32
}

pub fn apply_archetype_to_player(player: &mut Player, arch: &ArchetypeDef) {
    player.speed *= arch.speed_mult;
    player.damage = ((player.damage as f32) * arch.damage_mult).round().max(1.0) as i32;
    player.fire_rate *= arch.fire_rate_mult;
    player.crit_chance_bonus += arch.crit_chance_bonus;
    player.shield = (player.shield + arch.starting_shield).min(crate::sim::config::SHIELD_MAX);
    if arch.extra_dash_charges > 0 {
        player.dash_max_charges += arch.extra_dash_charges;
        player.dash_charges += arch.extra_dash_charges;
    }
}
