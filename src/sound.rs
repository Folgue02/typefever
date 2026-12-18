//! Sound effects, synthesized at startup (no audio files to ship or license).
//!
//! The style aims for modern console menus: low, rounded, short sounds with a
//! soft attack, a warm low-pass and a little room ambience.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::Instant;

use kira::sound::static_sound::{StaticSoundData, StaticSoundSettings};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, PlaybackRate};

use crate::settings::ErrorSound;

const RATE: u32 = 48_000;
/// Don't stack identical sounds closer than this; mashing keys shouldn't buzz.
const MIN_GAP_SECS: f32 = 0.04;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiSound {
    /// Moving the selection.
    Move,
    /// Confirming / opening something.
    Select,
    /// Going back / closing.
    Back,
    /// Changing a value (toggle, slider step).
    Adjust,
    /// The mouse moving onto something: very short and quiet.
    Hover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Ui(UiSound),
    Error(ErrorSound),
}

pub struct Sfx {
    manager: Option<AudioManager>,
    sounds: HashMap<Key, StaticSoundData>,
    last_played: HashMap<Key, Instant>,
}

impl Sfx {
    pub fn new() -> Self {
        let manager = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
            .map_err(|e| eprintln!("typefever: audio disabled: {e}"))
            .ok();
        let mut sounds = HashMap::new();
        for s in [UiSound::Move, UiSound::Select, UiSound::Back, UiSound::Adjust, UiSound::Hover] {
            sounds.insert(Key::Ui(s), synth(&ui_voice(s)));
        }
        for s in ErrorSound::ALL {
            sounds.insert(Key::Error(s), synth(&error_voice(s)));
        }
        Self {
            manager,
            sounds,
            last_played: HashMap::new(),
        }
    }

    /// `pitch` is a playback-rate multiplier (1.0 = as designed).
    pub fn ui(&mut self, sound: UiSound, volume: f32, pitch: f64) {
        self.play(Key::Ui(sound), volume, pitch);
    }

    pub fn error(&mut self, sound: ErrorSound, volume: f32) {
        self.play(Key::Error(sound), volume, 1.0);
    }

    fn play(&mut self, key: Key, volume: f32, pitch: f64) {
        if volume <= 0.001 {
            return;
        }
        if let Some(last) = self.last_played.get(&key)
            && last.elapsed().as_secs_f32() < MIN_GAP_SECS {
                return;
            }
        let (Some(manager), Some(data)) = (self.manager.as_mut(), self.sounds.get(&key)) else {
            return;
        };
        let db = Decibels(20.0 * volume.log10());
        let data = data.volume(db).playback_rate(PlaybackRate(pitch));
        if manager.play(data).is_ok() {
            self.last_played.insert(key, Instant::now());
        }
    }
}

/// One sine partial: frequency (Hz), amplitude, decay time constant (s).
struct Partial(f32, f32, f32);

struct Voice {
    partials: &'static [Partial],
    /// Pitch starts at `pitch_from` × and glides to 1× with this time constant.
    pitch_from: f32,
    pitch_glide: f32,
    /// A tiny burst of low-passed noise at the start (the "contact" of a tap).
    noise: f32,
    attack: f32,
    length: f32,
    /// One-pole low-pass cutoff (Hz) for warmth.
    lowpass: f32,
    /// Room ambience amount.
    room: f32,
    gain: f32,
}

fn ui_voice(s: UiSound) -> Voice {
    // Menu sounds are kept soft: low gain, gentle attack, little click noise.
    match s {
        // A faint felt tap, barely there.
        UiSound::Hover => Voice {
            partials: &[Partial(233.1, 1.0, 0.014), Partial(466.2, 0.12, 0.006)],
            pitch_from: 1.15,
            pitch_glide: 0.006,
            noise: 0.01,
            attack: 0.003,
            length: 0.07,
            lowpass: 1200.0,
            room: 0.1,
            gain: 0.08,
        },
        // A soft, low "tok", like a felt-covered key.
        UiSound::Move => Voice {
            partials: &[Partial(196.0, 1.0, 0.045), Partial(392.0, 0.22, 0.020), Partial(588.0, 0.06, 0.010)],
            pitch_from: 1.25,
            pitch_glide: 0.012,
            noise: 0.025,
            attack: 0.004,
            length: 0.18,
            lowpass: 1400.0,
            room: 0.25,
            gain: 0.21,
        },
        // Warm two-note bloom (D3 + A3), slightly rising: "yes, open that".
        UiSound::Select => Voice {
            partials: &[
                Partial(146.8, 1.0, 0.16),
                Partial(220.0, 0.55, 0.13),
                Partial(293.7, 0.18, 0.07),
                Partial(440.0, 0.06, 0.04),
            ],
            pitch_from: 0.92,
            pitch_glide: 0.03,
            noise: 0.015,
            attack: 0.006,
            length: 0.45,
            lowpass: 1700.0,
            room: 0.35,
            gain: 0.25,
        },
        // Falling, darker counterpart of Select.
        UiSound::Back => Voice {
            partials: &[Partial(174.6, 1.0, 0.09), Partial(130.8, 0.6, 0.11), Partial(349.2, 0.1, 0.03)],
            pitch_from: 1.12,
            pitch_glide: 0.05,
            noise: 0.015,
            attack: 0.005,
            length: 0.32,
            lowpass: 1300.0,
            room: 0.3,
            gain: 0.23,
        },
        // Short low pip for value changes.
        UiSound::Adjust => Voice {
            partials: &[Partial(261.6, 1.0, 0.03), Partial(523.2, 0.15, 0.012)],
            pitch_from: 1.1,
            pitch_glide: 0.01,
            noise: 0.01,
            attack: 0.004,
            length: 0.14,
            lowpass: 1500.0,
            room: 0.2,
            gain: 0.18,
        },
    }
}

fn error_voice(s: ErrorSound) -> Voice {
    match s {
        // Deep, damped thock: clearly "no", never harsh.
        ErrorSound::Thock => Voice {
            partials: &[Partial(110.0, 1.0, 0.07), Partial(220.0, 0.3, 0.03), Partial(330.0, 0.08, 0.015)],
            pitch_from: 1.6,
            pitch_glide: 0.012,
            noise: 0.08,
            attack: 0.0015,
            length: 0.3,
            lowpass: 1400.0,
            room: 0.25,
            gain: 0.55,
        },
        // Round, slightly rising bloop.
        ErrorSound::Bloop => Voice {
            partials: &[Partial(155.6, 1.0, 0.09), Partial(311.1, 0.2, 0.04)],
            pitch_from: 0.82,
            pitch_glide: 0.025,
            noise: 0.02,
            attack: 0.004,
            length: 0.3,
            lowpass: 1500.0,
            room: 0.3,
            gain: 0.48,
        },
        // Sub-bass knock you feel more than hear.
        ErrorSound::Knock => Voice {
            partials: &[Partial(70.0, 1.0, 0.06), Partial(140.0, 0.5, 0.035), Partial(280.0, 0.12, 0.012)],
            pitch_from: 2.0,
            pitch_glide: 0.008,
            noise: 0.1,
            attack: 0.001,
            length: 0.28,
            lowpass: 1100.0,
            room: 0.2,
            gain: 0.7,
        },
        // Low muted bell with a soft inharmonic shimmer.
        ErrorSound::Bell => Voice {
            partials: &[
                Partial(98.0, 1.0, 0.22),
                Partial(246.9, 0.3, 0.12),
                Partial(372.0, 0.12, 0.08),
                Partial(98.6, 0.5, 0.2),
            ],
            pitch_from: 1.0,
            pitch_glide: 0.01,
            noise: 0.03,
            attack: 0.003,
            length: 0.6,
            lowpass: 1800.0,
            room: 0.35,
            gain: 0.4,
        },
    }
}

fn synth(v: &Voice) -> StaticSoundData {
    let n = (v.length * RATE as f32) as usize;
    let dt = 1.0 / RATE as f32;
    let mut phases = vec![0.0f32; v.partials.len()];
    let mut noise_state = 0x1234_5678u32;
    let mut noise_lp = 0.0f32;

    let mut dry = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 * dt;
        let pitch = 1.0 + (v.pitch_from - 1.0) * (-t / v.pitch_glide).exp();
        let mut s = 0.0;
        for (p, Partial(f, a, decay)) in phases.iter_mut().zip(v.partials) {
            *p = (*p + f * pitch * dt).fract();
            s += a * (-t / decay).exp() * (TAU * *p).sin();
        }
        // Low-passed white noise burst (~6 ms).
        noise_state ^= noise_state << 13;
        noise_state ^= noise_state >> 17;
        noise_state ^= noise_state << 5;
        let white = (noise_state as f32 / u32::MAX as f32) * 2.0 - 1.0;
        noise_lp += 0.25 * (white - noise_lp);
        s += v.noise * noise_lp * (-t / 0.006).exp();

        let attack = (t / v.attack).min(1.0);
        let tail = ((v.length - t) / 0.02).clamp(0.0, 1.0);
        dry.push(s * attack * tail * v.gain);
    }

    // Warm one-pole low-pass.
    let alpha = 1.0 - (-TAU * v.lowpass * dt).exp();
    let mut y = 0.0;
    for s in &mut dry {
        y += alpha * (*s - y);
        *s = y;
    }

    // Small "room": a handful of decaying taps, different per channel.
    const TAPS_L: [(f32, f32); 6] = [(0.019, 0.42), (0.037, 0.30), (0.061, 0.22), (0.089, 0.15), (0.127, 0.09), (0.171, 0.05)];
    const TAPS_R: [(f32, f32); 6] = [(0.023, 0.40), (0.043, 0.29), (0.067, 0.21), (0.097, 0.14), (0.139, 0.08), (0.181, 0.05)];
    let tail_len = (0.22 * RATE as f32) as usize;
    let at = |i: isize| if i >= 0 { dry.get(i as usize).copied().unwrap_or(0.0) } else { 0.0 };
    let room = |i: usize, taps: &[(f32, f32)]| -> f32 {
        taps.iter()
            .map(|(d, g)| at(i as isize - (d * RATE as f32) as isize) * g)
            .sum::<f32>()
            * v.room
    };
    let frames: Arc<[Frame]> = (0..n + tail_len)
        .map(|i| {
            let d = at(i as isize);
            Frame {
                left: d + room(i, &TAPS_L),
                right: d + room(i, &TAPS_R),
            }
        })
        .collect();

    StaticSoundData {
        sample_rate: RATE,
        frames,
        settings: StaticSoundSettings::default(),
        slice: None,
    }
}
