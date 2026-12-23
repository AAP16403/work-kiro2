//! Android deliberately ships without audio. This keeps the game loop API shared
//! with desktop while honoring the project's no-sound release decision.

use crate::sim::state::SimEvent;

pub const DEFAULT_MUSIC_VOLUME: f32 = 0.5;
pub const DEFAULT_SFX_VOLUME: f32 = 0.8;

pub struct AudioManager {
    pub sfx_volume: f32,
    pub music_volume: f32,
    pub available: bool,
    pub max_voices: usize,
}

impl AudioManager {
    pub fn new(sfx_volume: f32, music_volume: f32) -> Self {
        Self {
            sfx_volume: sfx_volume.clamp(0.0, 1.0),
            music_volume: music_volume.clamp(0.0, 1.0),
            available: false,
            max_voices: 0,
        }
    }

    pub fn set_volumes(&mut self, music: Option<f32>, sfx: Option<f32>) {
        if let Some(value) = music {
            self.music_volume = value.clamp(0.0, 1.0);
        }
        if let Some(value) = sfx {
            self.sfx_volume = value.clamp(0.0, 1.0);
        }
    }

    pub fn duck(&mut self, _factor: f32, _fade: f32) {}
    pub fn cue(&mut self, _name: &str, _scale: f32) {}
    pub fn play_music(&mut self, _name: Option<&str>, _fade: f32) {}
    pub fn update(&mut self, _dt: f32) {}
    pub fn set_combat_state(&mut self, _boss_active: bool, _hp_frac: f32, _focus: bool) {}
    pub fn handle_sim_events(&mut self, _events: &[SimEvent]) {}
}
