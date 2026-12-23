use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use rodio::{Decoder, Source};

use plouto_rs::assets::resolve_asset;
use plouto_rs::audio::{AudioManager, CUE_SPECS, MUSIC_TRACKS};

struct Clip {
    channels: u16,
    sample_rate: u32,
    samples: Vec<f32>,
}

fn audio_dir() -> PathBuf {
    resolve_asset("assets/audio").expect("assets/audio should resolve")
}

fn decode(path: &PathBuf) -> Clip {
    let file = File::open(path).unwrap_or_else(|e| panic!("cannot open {}: {e}", path.display()));
    let decoder = Decoder::new(BufReader::new(file))
        .unwrap_or_else(|e| panic!("cannot decode {}: {e}", path.display()));
    let channels = decoder.channels();
    let sample_rate = decoder.sample_rate();
    let samples: Vec<f32> = decoder.convert_samples::<f32>().collect();
    Clip {
        channels,
        sample_rate,
        samples,
    }
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()))
}

#[test]
fn every_cue_has_a_readable_non_silent_wav() {
    let dir = audio_dir();
    for &(name, _, _, _) in CUE_SPECS {
        let clip = decode(&dir.join(format!("sfx_{name}.wav")));
        assert_eq!(clip.channels, 1, "{name} should be mono");
        assert!(!clip.samples.is_empty(), "{name} has no samples");
        let p = peak(&clip.samples);
        assert!(p < 1.0, "{name} clips (peak {p})");
        assert!(p > 0.01, "{name} is silent (peak {p})");
    }
}

#[test]
fn cue_names_are_unique() {
    for (i, &(name, _, _, _)) in CUE_SPECS.iter().enumerate() {
        assert!(
            CUE_SPECS[i + 1..].iter().all(|&(other, _, _, _)| other != name),
            "cue {name} is listed twice"
        );
    }
}

#[test]
fn short_effects_keep_their_length_budget() {
    let dir = audio_dir();
    // (name, maximum seconds). Shots stay under a quarter second, hits under 0.12 s.
    const LIMITS: &[(&str, f32)] = &[
        ("hit", 0.12),
        ("hit_crit", 0.12),
        ("shot_basic", 0.25),
        ("shot_heavy", 0.25),
        ("shot_railgun", 0.25),
        ("shot_flak", 0.25),
    ];
    for &(name, limit) in LIMITS {
        let clip = decode(&dir.join(format!("sfx_{name}.wav")));
        let seconds = clip.samples.len() as f32 / clip.sample_rate as f32;
        assert!(seconds < limit, "{name} lasts {seconds} s, limit {limit} s");
    }
}

#[test]
fn every_music_track_is_a_long_stereo_loop_with_a_clean_seam() {
    let dir = audio_dir();
    for name in MUSIC_TRACKS {
        let clip = decode(&dir.join(format!("music_{name}.wav")));
        assert_eq!(clip.channels, 2, "{name} should be stereo");
        assert_eq!(clip.sample_rate, 44100, "{name} should be 44.1 kHz");

        let frames = clip.samples.len() / clip.channels as usize;
        let seconds = frames as f32 / clip.sample_rate as f32;
        assert!(seconds > 20.0, "{name} is only {seconds} s, loops need more than 20 s");

        let p = peak(&clip.samples);
        assert!(p < 1.0, "{name} clips (peak {p})");

        // The loop wraps from the last frame back to the first. That step must be
        // no bigger than the ordinary sample-to-sample movement of the track.
        let left: Vec<f32> = clip.samples.iter().step_by(2).copied().collect();
        let mut steps: Vec<f32> = left.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
        steps.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p99 = steps[steps.len() * 99 / 100];
        let seam = (left[0] - left[left.len() - 1]).abs();
        assert!(
            seam <= 2.0 * p99 + 1e-4,
            "{name} loop seam step {seam} exceeds 2x the p99 step {p99}"
        );
    }
}

#[test]
fn silent_manager_accepts_every_call() {
    let mut mgr = AudioManager::new_silent(0.8, 0.5);
    for &(name, _, _, _) in CUE_SPECS {
        mgr.cue(name, 1.0);
    }
    for &name in MUSIC_TRACKS {
        mgr.play_music(Some(name), 0.5);
    }
    mgr.play_music(None, 0.5);
    mgr.set_combat_state(true, 0.1, true);
    mgr.update(1.0 / 60.0);
    mgr.set_combat_state(false, 1.0, false);
    mgr.update(1.0 / 60.0);
    mgr.duck(0.4, 0.2);
    mgr.set_volumes(Some(2.0), Some(-1.0));
    mgr.update(f32::NAN);
    assert_eq!(mgr.active_voice_count(), 0);
}
