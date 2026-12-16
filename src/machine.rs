//! The whole instrument: voices, shared noise, sequencer and mixer, driven from the audio thread.
//! The UI talks to it only through [`Shared`] atomics.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, Ordering};

use crate::bass_drum::{BassDrum, Knobs};
use crate::hand_clap::HandClap;
use crate::rim_shot::RimShot;
use crate::snare::Snare;
use crate::tom::Toms;
use crate::noise::NoiseGenerator;
use crate::rom_voice::{CRASH_STAND_IN, Cymbal, HiHat, RIDE_STAND_IN, Roms};
use crate::voice::{Voice, accent_dac_volts};

pub const STEPS: usize = 16;
/// Voice output volts that map to digital full scale.
const VOLTS_AT_FULL_SCALE: f64 = 5.0;
/// Accent DAC codes (Lemus model docs): every step gets the normal code; an accented step gets a code
/// from the low to the high accent code, set by TOTAL ACCENT.
const NORMAL_ACCENT_CODE: u8 = 10;
const ACCENTED_CODES: (u8, u8) = (21, 47);

pub struct Track {
    pub name: &'static str,
    pub voice: usize,
    pub variant: usize,
}

pub struct Section {
    pub name: &'static str,
    /// Index into [`voices`], and the first of this section's knobs on that voice.
    pub voice: usize,
    pub first_knob: usize,
    pub knobs: &'static [(&'static str, f32)],
}

/// Front-panel knob sections, one per voice circuit, with default positions.
pub const SECTIONS: [Section; 10] = [
    Section { name: "BASS DRUM", voice: 0, first_knob: 0, knobs: &[("TUNE", 0.5), ("LEVEL", 0.5), ("ATTACK", 1.0), ("DECAY", 0.75)] },
    Section { name: "SNARE DRUM", voice: 1, first_knob: 0, knobs: &[("TUNE", 0.5), ("LEVEL", 0.5), ("TONE", 0.5), ("SNAPPY", 0.5)] },
    Section { name: "LOW TOM", voice: 2, first_knob: 0, knobs: &[("TUNE", 0.5), ("LEVEL", 0.5), ("DECAY", 0.5)] },
    Section { name: "MID TOM", voice: 2, first_knob: 3, knobs: &[("TUNE", 0.5), ("LEVEL", 0.5), ("DECAY", 0.5)] },
    Section { name: "HI TOM", voice: 2, first_knob: 6, knobs: &[("TUNE", 0.5), ("LEVEL", 0.5), ("DECAY", 0.5)] },
    Section { name: "RIM SHOT", voice: 3, first_knob: 0, knobs: &[("LEVEL", 0.5)] },
    Section { name: "HAND CLAP", voice: 4, first_knob: 0, knobs: &[("LEVEL", 0.5)] },
    Section { name: "HI-HAT", voice: 5, first_knob: 0, knobs: &[("LEVEL", 0.5), ("CH DECAY", 0.5), ("OH DECAY", 0.5)] },
    Section { name: "CRASH", voice: 6, first_knob: 0, knobs: &[("LEVEL", 0.5), ("TUNE", 0.5)] },
    Section { name: "RIDE", voice: 7, first_knob: 0, knobs: &[("LEVEL", 0.5), ("TUNE", 0.5)] },
];

/// Sequencer tracks; closed and open hi-hat share the HI-HAT circuit.
pub const TRACKS: [Track; 11] = [
    Track { name: "BD", voice: 0, variant: 0 },
    Track { name: "SD", voice: 1, variant: 0 },
    Track { name: "LT", voice: 2, variant: 0 },
    Track { name: "MT", voice: 2, variant: 1 },
    Track { name: "HT", voice: 2, variant: 2 },
    Track { name: "RS", voice: 3, variant: 0 },
    Track { name: "CP", voice: 4, variant: 0 },
    Track { name: "CH", voice: 5, variant: 0 },
    Track { name: "OH", voice: 5, variant: 1 },
    Track { name: "CR", voice: 6, variant: 0 },
    Track { name: "RD", voice: 7, variant: 0 },
];

fn knob_offset(section: usize) -> usize {
    SECTIONS[..section].iter().map(|s| s.knobs.len()).sum()
}

fn knob_count() -> usize {
    knob_offset(SECTIONS.len())
}

/// State shared between the UI and the audio thread.
pub struct Shared {
    pattern: [AtomicU16; TRACKS.len()],
    accents: AtomicU16,
    knobs: Vec<AtomicU32>,
    tempo: AtomicU32,
    total_accent: AtomicU32,
    volume: AtomicU32,
    running: AtomicBool,
    playhead: AtomicU8,
    pad_hits: AtomicU16,
}

impl Default for Shared {
    fn default() -> Self {
        let knobs = SECTIONS
            .iter()
            .flat_map(|s| s.knobs.iter().map(|&(_, default)| AtomicU32::new(default.to_bits())))
            .collect();
        Self {
            pattern: Default::default(),
            accents: AtomicU16::new(0),
            knobs,
            tempo: AtomicU32::new(125f32.to_bits()),
            total_accent: AtomicU32::new(0.67f32.to_bits()),
            volume: AtomicU32::new(0.5f32.to_bits()),
            running: AtomicBool::new(false),
            playhead: AtomicU8::new(0),
            pad_hits: AtomicU16::new(0),
        }
    }
}

fn load(value: &AtomicU32) -> f32 {
    f32::from_bits(value.load(Ordering::Relaxed))
}

fn store(value: &AtomicU32, x: f32) {
    value.store(x.to_bits(), Ordering::Relaxed);
}

impl Shared {
    pub fn step(&self, track: usize, step: usize) -> bool {
        self.pattern[track].load(Ordering::Relaxed) & (1 << step) != 0
    }
    pub fn toggle_step(&self, track: usize, step: usize) {
        self.pattern[track].fetch_xor(1 << step, Ordering::Relaxed);
    }
    pub fn clear_track(&self, track: usize) {
        self.pattern[track].store(0, Ordering::Relaxed);
    }
    pub fn clear_accents(&self) {
        self.accents.store(0, Ordering::Relaxed);
    }
    pub fn accent(&self, step: usize) -> bool {
        self.accents.load(Ordering::Relaxed) & (1 << step) != 0
    }
    pub fn toggle_accent(&self, step: usize) {
        self.accents.fetch_xor(1 << step, Ordering::Relaxed);
    }
    pub fn knob(&self, section: usize, knob: usize) -> f32 {
        load(&self.knobs[knob_offset(section) + knob])
    }
    pub fn set_knob(&self, section: usize, knob: usize, position: f32) {
        store(&self.knobs[knob_offset(section) + knob], position.clamp(0.0, 1.0));
    }
    pub fn tempo(&self) -> f32 {
        load(&self.tempo)
    }
    pub fn set_tempo(&self, bpm: f32) {
        store(&self.tempo, bpm.clamp(37.0, 290.0));
    }
    pub fn total_accent(&self) -> f32 {
        load(&self.total_accent)
    }
    pub fn set_total_accent(&self, position: f32) {
        store(&self.total_accent, position.clamp(0.0, 1.0));
    }
    pub fn volume(&self) -> f32 {
        load(&self.volume)
    }
    pub fn set_volume(&self, position: f32) {
        store(&self.volume, position.clamp(0.0, 1.0));
    }
    pub fn running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }
    pub fn set_running(&self, running: bool) {
        self.running.store(running, Ordering::Relaxed);
    }
    /// Step currently sounding, for the step LEDs.
    pub fn playhead(&self) -> usize {
        self.playhead.load(Ordering::Relaxed) as usize
    }
    pub fn hit(&self, track: usize) {
        self.pad_hits.fetch_or(1 << track, Ordering::Relaxed);
    }
}

/// The voice circuits in [`SECTIONS`] order.
const VOICE_COUNT: usize = 8;

pub fn voices(sample_rate: f64, roms: Roms) -> Vec<Box<dyn Voice>> {
    vec![
        Box::new(BassDrum::new(sample_rate, Knobs::default())),
        Box::new(Snare::new(sample_rate)),
        Box::new(Toms::new(sample_rate)),
        Box::new(RimShot::new(sample_rate)),
        Box::new(HandClap::new(sample_rate)),
        Box::new(HiHat::new(sample_rate, roms.hihat)),
        Box::new(Cymbal::new(sample_rate, roms.crash, CRASH_STAND_IN)),
        Box::new(Cymbal::new(sample_rate, roms.ride, RIDE_STAND_IN)),
    ]
}

pub struct Machine {
    shared: Arc<Shared>,
    voices: Vec<Box<dyn Voice>>,
    noise: NoiseGenerator,
    sample_rate: f64,
    applied_knobs: Vec<f32>,
    was_running: bool,
    step: usize,
    samples_to_next_step: f64,
}

impl Machine {
    /// `voices` is laid out as [`voices`] returns it: [`Section::voice`] and [`Track::voice`] index into it.
    pub fn new(sample_rate: f64, shared: Arc<Shared>, voices: Vec<Box<dyn Voice>>) -> Self {
        assert_eq!(voices.len(), VOICE_COUNT);
        Self {
            shared,
            voices,
            noise: NoiseGenerator::new(sample_rate),
            sample_rate,
            applied_knobs: vec![f32::NAN; knob_count()],
            was_running: false,
            step: 0,
            samples_to_next_step: 0.0,
        }
    }

    /// Fills `out` with mono samples at digital full scale.
    pub fn render(&mut self, out: &mut [f32]) {
        self.apply_knobs();
        self.trigger_pads();
        let running = self.shared.running();
        if running && !self.was_running {
            self.step = 0;
            self.samples_to_next_step = 0.0;
        }
        self.was_running = running;

        let volume = self.shared.volume() as f64;
        for sample in out {
            if running {
                if self.samples_to_next_step <= 0.0 {
                    self.play_step();
                    self.samples_to_next_step += self.sample_rate * 60.0 / (self.shared.tempo() as f64 * 4.0);
                }
                self.samples_to_next_step -= 1.0;
            }
            let noise = self.noise.next();
            let mix: f64 = self.voices.iter_mut().map(|v| v.process(noise)).sum();
            *sample = (volume * mix / VOLTS_AT_FULL_SCALE) as f32;
        }
    }

    fn play_step(&mut self) {
        let accent = self.accent_volts(self.shared.accent(self.step));
        for (index, track) in TRACKS.iter().enumerate() {
            if self.shared.step(index, self.step) {
                trigger(&mut self.voices, track, accent);
            }
        }
        self.shared.playhead.store(self.step as u8, Ordering::Relaxed);
        self.step = (self.step + 1) % STEPS;
    }

    fn trigger_pads(&mut self) {
        let hits = self.shared.pad_hits.swap(0, Ordering::Relaxed);
        let accent = self.accent_volts(false);
        for (index, track) in TRACKS.iter().enumerate() {
            if hits & (1 << index) != 0 {
                trigger(&mut self.voices, track, accent);
            }
        }
    }

    fn accent_volts(&self, accented: bool) -> f64 {
        let code = if accented {
            let (low, high) = ACCENTED_CODES;
            low + ((high - low) as f32 * self.shared.total_accent()).round() as u8
        } else {
            NORMAL_ACCENT_CODE
        };
        accent_dac_volts(code)
    }

    fn apply_knobs(&mut self) {
        for (section, spec) in SECTIONS.iter().enumerate() {
            for knob in 0..spec.knobs.len() {
                let index = knob_offset(section) + knob;
                let position = load(&self.shared.knobs[index]);
                if position != self.applied_knobs[index] {
                    self.voices[spec.voice].set_knob(spec.first_knob + knob, position as f64);
                    self.applied_knobs[index] = position;
                }
            }
        }
    }
}

/// Voices still modelled with the old accent input (accent buffer volts, 6 V normal, 6–12 V accented)
/// rather than DAC volts; their circuit rework is in progress. Remove each one as it is ported.
const LEGACY_ACCENT_VOICES: [usize; 6] = [1, 3, 4, 5, 6, 7];

fn trigger(voices: &mut [Box<dyn Voice>], track: &Track, dac_volts: f64) {
    let accent = if LEGACY_ACCENT_VOICES.contains(&track.voice) {
        let code = dac_volts * 63.0 / 5.0;
        let (low, high) = ACCENTED_CODES;
        6.0 + 6.0 * ((code - low as f64) / (high - low) as f64).clamp(0.0, 1.0)
    } else {
        dac_volts
    };
    voices[track.voice].trigger(track.variant, accent);
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Records the sample index and accent level of every hit.
    struct Probe {
        clock: usize,
        hits: Arc<Mutex<Vec<(usize, f64)>>>,
    }

    impl Voice for Probe {
        fn trigger(&mut self, _variant: usize, accent_volts: f64) {
            self.hits.lock().unwrap().push((self.clock, accent_volts));
        }
        fn set_knob(&mut self, _knob: usize, _position: f64) {}
        fn process(&mut self, _noise: f64) -> f64 {
            self.clock += 1;
            0.0
        }
    }

    /// A machine whose bass drum slot records hits; returns them after `seconds` of playback.
    fn play_bass_drum(shared: Arc<Shared>, seconds: f64) -> Vec<(usize, f64)> {
        let hits = Arc::new(Mutex::new(Vec::new()));
        let voices = (0..VOICE_COUNT)
            .map(|section| {
                let log = if section == 0 { hits.clone() } else { Arc::new(Mutex::new(Vec::new())) };
                Box::new(Probe { clock: 0, hits: log }) as Box<dyn Voice>
            })
            .collect();
        let mut machine = Machine::new(48_000.0, shared.clone(), voices);
        shared.set_running(true);
        machine.render(&mut vec![0.0; (48_000.0 * seconds) as usize]);
        hits.lock().unwrap().clone()
    }

    #[test]
    fn steps_are_sixteenth_notes_at_the_tempo() {
        let shared = Arc::new(Shared::default());
        shared.set_tempo(120.0);
        shared.toggle_step(0, 0);
        shared.toggle_step(0, 1);

        let hits = play_bass_drum(shared, 0.2);

        // 120 BPM: a sixteenth note is 125 ms, 6000 samples at 48 kHz.
        assert_eq!(hits.iter().map(|h| h.0).collect::<Vec<_>>(), vec![0, 6000]);
    }

    #[test]
    fn accented_steps_raise_the_accent_level_by_total_accent() {
        let shared = Arc::new(Shared::default());
        shared.set_tempo(120.0);
        shared.set_total_accent(0.5);
        shared.toggle_step(0, 0);
        shared.toggle_step(0, 1);
        shared.toggle_accent(1);

        let hits = play_bass_drum(shared, 0.2);

        assert_eq!(hits.iter().map(|h| h.1).collect::<Vec<_>>(), vec![accent_dac_volts(10), accent_dac_volts(34)]);
    }

    #[test]
    fn the_pattern_restarts_after_sixteen_steps() {
        let shared = Arc::new(Shared::default());
        shared.set_tempo(120.0);
        shared.toggle_step(0, 0);

        let hits = play_bass_drum(shared, 2.1);

        assert_eq!(hits.iter().map(|h| h.0).collect::<Vec<_>>(), vec![0, 96_000]);
    }
}
