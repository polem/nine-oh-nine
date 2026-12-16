//! The whole instrument: voices, shared noise, sequencer and mixer, driven from the audio thread.
//! The UI talks to it only through [`Shared`] atomics.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, Ordering};

use crate::memory::{
    ACCENTABLE, FLAMMABLE, Memory, Note, PATTERNS_PER_GROUP, PatternId, Scale, Settings, TOTAL_ACCENT,
};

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
/// Accent DAC codes: every step gets the normal code (Lemus model docs); an accented step gets a code
/// from the low to the high accent code, set by TOTAL ACCENT. The CPU firmware picks these codes, so the
/// range is fitted: Roland's p.9 oscillograms (all knobs centre) show accented/plain peak ratios of
/// 2.0-2.6, which code 19 at centre reproduces; Lemus's 21..47 range, scaled about code 10 to that point.
const NORMAL_ACCENT_CODE: u8 = 10;
const ACCENTED_CODES: (u8, u8) = (14, 24);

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

/// Fixed code of a per-instrument accent, whose intensity the panel cannot change (p.25): the TOTAL ACCENT centre code.
const INSTRUMENT_ACCENT_CODE: u8 = 19;
/// Sequencer clock: the 16th of the 16th scale is 24 ticks.
pub const TICKS_PER_QUARTER: u32 = 96;
/// Flam intervals for SHUFFLE/FLAM + keys 9..=16 (p.26), independent of tempo.
pub const FLAM_MS: [f64; 8] = [3.0, 6.0, 9.0, 12.0, 15.0, 18.0, 21.0, 24.0];
const RIM_SHOT: usize = 5;

pub fn step_ticks(scale: Scale) -> u32 {
    match scale {
        Scale::Sixteenth => 24,
        Scale::ThirtySecond => 12,
        Scale::EighthTriplet => 32,
        Scale::SixteenthTriplet => 16,
    }
}

/// Delay of a step's notes past its grid position. Shuffle bounces every second step, in the 16th and
/// 32nd scales only; the 32nd scale pairs levels 1=2, 3=4, 5=6 (p.26).
pub fn shuffle_ticks(settings: Settings, step: usize) -> u32 {
    let level = settings.shuffle as u32 - 1;
    match settings.scale {
        _ if step % 2 == 0 => 0,
        Scale::Sixteenth => 2 * level,
        Scale::ThirtySecond => 2 * (level / 2),
        Scale::EighthTriplet | Scale::SixteenthTriplet => 0,
    }
}

/// The front-panel operating mode, picked by PATTERN and TRACK keys with or without SHIFT (p.9, 14–15, 18).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    PatternPlay,
    PatternWrite,
    TrackPlay,
    TrackWrite,
}

/// What the sequencer plays: patterns `first..=last` of `bank` (a block or chain), or `track`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub mode: Mode,
    pub bank: usize,
    pub first: PatternId,
    pub last: PatternId,
    pub track: usize,
}

impl Default for Selection {
    fn default() -> Self {
        Self { mode: Mode::PatternPlay, bank: 0, first: 0, last: 0, track: 0 }
    }
}

impl Selection {
    const MODES: [Mode; 4] = [Mode::PatternPlay, Mode::PatternWrite, Mode::TrackPlay, Mode::TrackWrite];

    fn pack(self) -> u32 {
        self.mode as u32 | (self.bank as u32) << 2 | (self.first as u32) << 3 | (self.last as u32) << 9 | (self.track as u32) << 15
    }

    fn unpack(bits: u32) -> Self {
        Self {
            mode: Self::MODES[(bits & 3) as usize],
            bank: (bits >> 2 & 1) as usize,
            first: (bits >> 3 & 63) as usize,
            last: (bits >> 9 & 63) as usize,
            track: (bits >> 15 & 3) as usize,
        }
    }
}

/// State shared between the UI and the audio thread.
pub struct Shared {
    memory: Memory,
    selection: AtomicU32,
    knobs: Vec<AtomicU32>,
    tempo: AtomicU32,
    total_accent: AtomicU32,
    volume: AtomicU32,
    running: AtomicBool,
    restart: AtomicBool,
    cycle: AtomicBool,
    guide: AtomicBool,
    tap_write: AtomicBool,
    /// Measure + 1 that the next STOP/CONT starts from (p.18); 0 for none.
    jump: AtomicU16,
    playhead: AtomicU8,
    playing: AtomicU8,
    measure: AtomicU16,
    /// Main keys played by hand: instrument bits, and accent bits shifted by 16.
    pad_hits: AtomicU32,
}

impl Default for Shared {
    fn default() -> Self {
        Self::new(Memory::default())
    }
}

fn load(value: &AtomicU32) -> f32 {
    f32::from_bits(value.load(Ordering::Relaxed))
}

fn store(value: &AtomicU32, x: f32) {
    value.store(x.to_bits(), Ordering::Relaxed);
}

impl Shared {
    pub fn new(memory: Memory) -> Self {
        let knobs = SECTIONS
            .iter()
            .flat_map(|s| s.knobs.iter().map(|&(_, default)| AtomicU32::new(default.to_bits())))
            .collect();
        Self {
            memory,
            selection: AtomicU32::new(Selection::default().pack()),
            knobs,
            tempo: AtomicU32::new(125f32.to_bits()),
            total_accent: AtomicU32::new(0.67f32.to_bits()),
            volume: AtomicU32::new(0.5f32.to_bits()),
            running: AtomicBool::new(false),
            restart: AtomicBool::new(false),
            cycle: AtomicBool::new(false),
            guide: AtomicBool::new(false),
            tap_write: AtomicBool::new(false),
            jump: AtomicU16::new(0),
            playhead: AtomicU8::new(0),
            playing: AtomicU8::new(0),
            measure: AtomicU16::new(0),
            pad_hits: AtomicU32::new(0),
        }
    }

    pub fn memory(&self) -> &Memory {
        &self.memory
    }
    pub fn selection(&self) -> Selection {
        Selection::unpack(self.selection.load(Ordering::Relaxed))
    }
    pub fn select(&self, selection: Selection) {
        self.selection.store(selection.pack(), Ordering::Relaxed);
    }
    /// Whether `track` plays at `step` of the selected pattern.
    pub fn step(&self, track: usize, step: usize) -> bool {
        let s = self.selection();
        self.memory.note(s.bank, s.first, track, step).on
    }
    pub fn toggle_step(&self, track: usize, step: usize) {
        let s = self.selection();
        let on = !self.memory.note(s.bank, s.first, track, step).on;
        self.memory.set_note(s.bank, s.first, track, step, Note { on, accent: false, flam: false });
    }
    pub fn accent(&self, step: usize) -> bool {
        self.step(TOTAL_ACCENT, step)
    }
    pub fn toggle_accent(&self, step: usize) {
        self.toggle_step(TOTAL_ACCENT, step);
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
    /// START: plays the selection from its beginning.
    pub fn start(&self) {
        self.jump.store(0, Ordering::Relaxed);
        self.restart.store(true, Ordering::Relaxed);
        self.set_running(true);
    }
    /// STOP/CONT: stops, or continues from where it stopped (p.14).
    pub fn stop_continue(&self) {
        self.set_running(!self.running());
    }
    /// The next STOP/CONT plays the track from `measure` (p.18).
    pub fn jump_to(&self, measure: usize) {
        self.jump.store(measure as u16 + 1, Ordering::Relaxed);
    }
    pub fn cycle(&self) -> bool {
        self.cycle.load(Ordering::Relaxed)
    }
    pub fn set_cycle(&self, on: bool) {
        self.cycle.store(on, Ordering::Relaxed);
    }
    pub fn guide(&self) -> bool {
        self.guide.load(Ordering::Relaxed)
    }
    pub fn set_guide(&self, on: bool) {
        self.guide.store(on, Ordering::Relaxed);
    }
    pub fn tap_write(&self) -> bool {
        self.tap_write.load(Ordering::Relaxed)
    }
    pub fn set_tap_write(&self, on: bool) {
        self.tap_write.store(on, Ordering::Relaxed);
    }
    /// Step currently sounding, for the step LEDs.
    pub fn playhead(&self) -> usize {
        self.playhead.load(Ordering::Relaxed) as usize
    }
    pub fn playing(&self) -> PatternId {
        self.playing.load(Ordering::Relaxed) as PatternId
    }
    pub fn measure(&self) -> usize {
        self.measure.load(Ordering::Relaxed) as usize
    }
    pub fn hit(&self, track: usize, accent: bool) {
        self.pad_hits.fetch_or(1 << track | (accent as u32) << (16 + track), Ordering::Relaxed);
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
    running: bool,
    /// Mode of the bar now playing.
    mode: Mode,
    bank: usize,
    pattern: PatternId,
    settings: Settings,
    measure: usize,
    step: usize,
    /// Clock tick within the step, and the tick its notes sound on.
    tick: u32,
    note_tick: u32,
    beat_tick: u32,
    samples_to_next_tick: f64,
    /// Second hit of a flam, per flammable instrument: samples left and accent volts.
    flams: [Option<(u32, f64)>; FLAMMABLE],
}

impl Machine {
    /// `voices` is laid out as [`voices`] returns it: [`Section::voice`] and [`Track::voice`] index into it.
    pub fn new(sample_rate: f64, shared: Arc<Shared>, voices: Vec<Box<dyn Voice>>) -> Self {
        assert_eq!(voices.len(), VOICE_COUNT);
        let mut machine = Self {
            shared,
            voices,
            noise: NoiseGenerator::new(sample_rate),
            sample_rate,
            applied_knobs: vec![f32::NAN; knob_count()],
            running: false,
            mode: Mode::PatternPlay,
            bank: 0,
            pattern: 0,
            settings: Settings::default(),
            measure: 0,
            step: 0,
            tick: 0,
            note_tick: 0,
            beat_tick: 0,
            samples_to_next_tick: 0.0,
            flams: [None; FLAMMABLE],
        };
        machine.rewind();
        machine
    }

    /// Fills `out` with mono samples at digital full scale.
    pub fn render(&mut self, out: &mut [f32]) {
        self.apply_knobs();
        let running = self.shared.running();
        if self.shared.restart.swap(false, Ordering::Relaxed) {
            self.rewind();
        } else if running && !self.running {
            if let Some(measure) = self.shared.jump.swap(0, Ordering::Relaxed).checked_sub(1) {
                self.rewind();
                self.go_to_measure(measure as usize);
            }
        }
        self.running = self.shared.running();
        self.trigger_pads();

        let volume = self.shared.volume() as f64;
        for sample in out {
            if self.running {
                while self.running && self.samples_to_next_tick <= 0.0 {
                    self.clock_tick();
                    self.samples_to_next_tick +=
                        self.sample_rate * 60.0 / (self.shared.tempo() as f64 * TICKS_PER_QUARTER as f64);
                }
                self.samples_to_next_tick -= 1.0;
            }
            self.play_flams();
            let noise = self.noise.next();
            let mix: f64 = self.voices.iter_mut().map(|v| v.process(noise)).sum();
            *sample = (volume * mix / VOLTS_AT_FULL_SCALE) as f32;
        }
    }

    /// Back to the first step of the selection, or of the track's first measure.
    fn rewind(&mut self) {
        let selection = self.shared.selection();
        self.mode = selection.mode;
        self.bank = selection.bank;
        self.pattern = selection.first;
        self.step = 0;
        self.tick = 0;
        self.beat_tick = 0;
        self.samples_to_next_tick = 0.0;
        self.go_to_measure(0);
    }

    fn go_to_measure(&mut self, measure: usize) {
        let selection = self.shared.selection();
        if selection.mode != Mode::TrackPlay {
            return;
        }
        self.measure = measure;
        if measure < self.shared.memory.track_len(self.bank, selection.track) {
            self.pattern = self.shared.memory.measure(self.bank, selection.track, measure);
        } else {
            self.stop();
        }
    }

    fn stop(&mut self) {
        self.running = false;
        self.shared.set_running(false);
        let track = self.shared.selection().track;
        if self.shared.memory.track_len(self.bank, track) > 0 {
            self.pattern = self.shared.memory.measure(self.bank, track, 0);
        }
        self.measure = 0;
        self.step = 0;
        self.tick = 0;
    }

    fn clock_tick(&mut self) {
        let selection = self.shared.selection();
        if self.tick == 0 {
            self.settings = self.shared.memory.settings(self.bank, self.pattern);
            self.note_tick = shuffle_ticks(self.settings, self.step);
            self.shared.playhead.store(self.step as u8, Ordering::Relaxed);
            self.shared.playing.store(self.pattern as u8, Ordering::Relaxed);
            self.shared.measure.store(self.measure as u16, Ordering::Relaxed);
        }
        if self.tick == self.note_tick {
            self.play_step();
        }
        if self.beat_tick == 0 && self.shared.guide() && selection.mode == Mode::PatternWrite {
            let volts = self.accent_volts(false, false);
            self.voices[TRACKS[RIM_SHOT].voice].trigger(TRACKS[RIM_SHOT].variant, volts);
        }
        self.beat_tick = (self.beat_tick + 1) % TICKS_PER_QUARTER;
        self.tick += 1;
        if self.tick >= step_ticks(self.settings.scale) {
            self.tick = 0;
            self.step += 1;
            if self.step >= self.shared.memory.settings(self.bank, self.pattern).last_step {
                self.step = 0;
                self.next_measure(selection);
            }
        }
    }

    /// The pattern after a bar: the rest of a chain, then the next measure of a track or the next
    /// pattern of the selected block, so a new selection starts on the next bar (p.14).
    fn next_measure(&mut self, selection: Selection) {
        let in_chain = self.settings.chained && selection.mode != Mode::PatternWrite;
        if in_chain && (self.pattern + 1) % PATTERNS_PER_GROUP != 0 {
            self.pattern += 1;
            return;
        }
        let from = std::mem::replace(&mut self.mode, selection.mode);
        match selection.mode {
            Mode::TrackPlay if from != Mode::TrackPlay => {
                self.bank = selection.bank;
                self.go_to_measure(0);
            }
            Mode::TrackPlay => {
                let next = self.measure + 1;
                let end = self.shared.memory.track_len(self.bank, selection.track);
                self.go_to_measure(if next >= end && self.shared.cycle() { 0 } else { next });
            }
            _ => {
                let within = self.bank == selection.bank && (selection.first..selection.last).contains(&self.pattern);
                self.bank = selection.bank;
                self.pattern = if within { self.pattern + 1 } else { selection.first };
            }
        }
    }

    fn play_step(&mut self) {
        let memory = &self.shared.memory;
        let total = memory.note(self.bank, self.pattern, TOTAL_ACCENT, self.step).on;
        let flam_samples = (FLAM_MS[self.settings.flam - 1] * self.sample_rate / 1000.0).round() as u32;
        let grace = self.accent_volts(false, false);
        for (index, track) in TRACKS.iter().enumerate() {
            let note = memory.note(self.bank, self.pattern, index, self.step);
            if !note.on {
                continue;
            }
            let volts = self.accent_volts(total, note.accent);
            if note.flam && index < FLAMMABLE {
                self.voices[track.voice].trigger(track.variant, grace);
                self.flams[index] = Some((flam_samples, volts));
            } else {
                self.voices[track.voice].trigger(track.variant, volts);
            }
        }
    }

    fn play_flams(&mut self) {
        for (index, flam) in self.flams.iter_mut().enumerate() {
            if let Some((samples, volts)) = flam {
                if *samples == 0 {
                    self.voices[TRACKS[index].voice].trigger(TRACKS[index].variant, *volts);
                    *flam = None;
                } else {
                    *samples -= 1;
                }
            }
        }
    }

    /// Hand-played main keys; in tap write they are also written on the nearest step (p.14).
    fn trigger_pads(&mut self) {
        let hits = self.shared.pad_hits.swap(0, Ordering::Relaxed);
        let selection = self.shared.selection();
        let writing = self.running && self.shared.tap_write() && selection.mode == Mode::PatternWrite;
        let late = 2 * self.tick >= step_ticks(self.settings.scale);
        let step = if late { (self.step + 1) % self.settings.last_step } else { self.step };
        for (index, track) in TRACKS.iter().enumerate() {
            if hits & (1 << index) == 0 {
                continue;
            }
            let accent = hits & (1 << (16 + index)) != 0;
            let volts = self.accent_volts(false, accent);
            self.voices[track.voice].trigger(track.variant, volts);
            if writing {
                let note = Note { on: true, accent: accent && ACCENTABLE.contains(&index), flam: false };
                self.shared.memory.set_note(self.bank, self.pattern, index, step, note);
            }
        }
    }

    /// Accent DAC volts: TOTAL ACCENT on an accented step, the fixed instrument accent, whichever is higher.
    fn accent_volts(&self, total: bool, instrument: bool) -> f64 {
        let mut code = if total {
            let (low, high) = ACCENTED_CODES;
            low + ((high - low) as f32 * self.shared.total_accent()).round() as u8
        } else {
            NORMAL_ACCENT_CODE
        };
        if instrument {
            code = code.max(INSTRUMENT_ACCENT_CODE);
        }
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

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    const BD: usize = 0;
    const SD: usize = 1;
    const CP: usize = 6;
    const ON: Note = Note { on: true, accent: false, flam: false };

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

    /// Hits of every voice circuit after `seconds` of playback at 48 kHz.
    fn play(shared: &Arc<Shared>, seconds: f64) -> Vec<Vec<(usize, f64)>> {
        let logs: Vec<_> = (0..VOICE_COUNT).map(|_| Arc::new(Mutex::new(Vec::new()))).collect();
        let voices = logs.iter().map(|log| Box::new(Probe { clock: 0, hits: log.clone() }) as Box<dyn Voice>).collect();
        let mut machine = Machine::new(48_000.0, shared.clone(), voices);
        shared.set_running(true);
        machine.render(&mut vec![0.0; (48_000.0 * seconds) as usize]);
        logs.iter().map(|log| log.lock().unwrap().clone()).collect()
    }

    fn times(hits: &[(usize, f64)]) -> Vec<usize> {
        hits.iter().map(|h| h.0).collect()
    }

    fn play_bass_drum(shared: Arc<Shared>, seconds: f64) -> Vec<(usize, f64)> {
        play(&shared, seconds)[0].clone()
    }

    /// A shared state at 120 BPM, where a tick is 250 samples and a 16th 6000.
    fn at_120() -> Arc<Shared> {
        let shared = Arc::new(Shared::default());
        shared.set_tempo(120.0);
        shared
    }

    fn set(shared: &Shared, id: PatternId, change: impl FnOnce(&mut Settings)) {
        let mut settings = shared.memory().settings(0, id);
        change(&mut settings);
        shared.memory().set_settings(0, id, settings);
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

        assert_eq!(hits.iter().map(|h| h.1).collect::<Vec<_>>(), vec![accent_dac_volts(10), accent_dac_volts(19)]);
    }

    #[test]
    fn the_pattern_restarts_after_sixteen_steps() {
        let shared = Arc::new(Shared::default());
        shared.set_tempo(120.0);
        shared.toggle_step(0, 0);

        let hits = play_bass_drum(shared, 2.1);

        assert_eq!(hits.iter().map(|h| h.0).collect::<Vec<_>>(), vec![0, 96_000]);
    }

    #[test]
    fn an_instrument_accent_sounds_at_its_fixed_level_unless_total_accent_is_higher() {
        let shared = at_120();
        shared.set_total_accent(1.0);
        let accented = Note { on: true, accent: true, flam: false };
        shared.memory().set_note(0, 0, BD, 0, accented);
        shared.memory().set_note(0, 0, BD, 1, accented);
        shared.toggle_accent(1);

        let hits = play(&shared, 0.2)[0].clone();

        assert_eq!(hits.iter().map(|h| h.1).collect::<Vec<_>>(), vec![accent_dac_volts(19), accent_dac_volts(24)]);
    }

    #[test]
    fn shuffle_delays_every_second_sixteenth_by_two_ticks_per_level() {
        let shared = at_120();
        (0..4).for_each(|step| shared.toggle_step(BD, step));
        set(&shared, 0, |s| s.shuffle = 4);

        let hits = play(&shared, 0.5)[0].clone();

        assert_eq!(times(&hits), vec![0, 6000 + 1500, 12_000, 18_000 + 1500]);
    }

    #[test]
    fn the_thirty_second_scale_pairs_shuffle_levels() {
        let delays: Vec<usize> = [3, 4, 7]
            .into_iter()
            .map(|level| {
                let shared = at_120();
                (0..2).for_each(|step| shared.toggle_step(BD, step));
                set(&shared, 0, |s| (s.scale, s.shuffle) = (Scale::ThirtySecond, level));
                play(&shared, 0.15)[0][1].0 - 3000
            })
            .collect();

        assert_eq!(delays, vec![500, 500, 1500]);
    }

    #[test]
    fn each_scale_sets_the_step_length_and_triplets_ignore_shuffle() {
        let second_step: Vec<usize> = [Scale::Sixteenth, Scale::ThirtySecond, Scale::EighthTriplet, Scale::SixteenthTriplet]
            .into_iter()
            .map(|scale| {
                let shared = at_120();
                (0..2).for_each(|step| shared.toggle_step(BD, step));
                set(&shared, 0, |s| s.scale = scale);
                if scale != Scale::Sixteenth {
                    set(&shared, 0, |s| s.shuffle = 7);
                }
                play(&shared, 0.2)[0][1].0
            })
            .collect();

        assert_eq!(second_step, vec![6000, 3000 + 1500, 8000, 4000]);
    }

    #[test]
    fn the_last_step_ends_the_bar() {
        let shared = at_120();
        shared.toggle_step(BD, 0);
        set(&shared, 0, |s| s.last_step = 5);

        let hits = play(&shared, 1.3)[0].clone();

        assert_eq!(times(&hits), vec![0, 30_000, 60_000]);
    }

    #[test]
    fn a_flam_sounds_a_normal_hit_on_the_step_and_the_accented_hit_after_its_interval() {
        let shared = at_120();
        shared.memory().set_note(0, 0, BD, 0, Note { on: true, accent: true, flam: true });
        set(&shared, 0, |s| s.flam = 4);

        let hits = play(&shared, 0.1)[0].clone();

        // Interval 4 is 12 ms, 576 samples.
        assert_eq!(hits, vec![(0, accent_dac_volts(10)), (576, accent_dac_volts(19))]);
    }

    #[test]
    fn a_block_plays_its_patterns_in_order_then_repeats() {
        let shared = at_120();
        for (id, lane) in [(0, BD), (1, SD), (2, CP)] {
            shared.memory().set_note(0, id, lane, 0, ON);
        }
        shared.select(Selection { first: 0, last: 2, ..Selection::default() });

        let hits = play(&shared, 6.1);

        assert_eq!((times(&hits[0]), times(&hits[1]), times(&hits[4])), (vec![0, 288_000], vec![96_000], vec![192_000]));
    }

    #[test]
    fn selecting_a_chained_pattern_plays_its_whole_chain() {
        let shared = at_120();
        shared.memory().set_note(0, 3, BD, 0, ON);
        shared.memory().set_note(0, 4, SD, 0, ON);
        shared.memory().chain(0, 3, 4);
        shared.select(Selection { first: 3, last: 3, ..Selection::default() });

        let hits = play(&shared, 4.1);

        assert_eq!((times(&hits[0]), times(&hits[1])), (vec![0, 192_000], vec![96_000]));
    }

    #[test]
    fn a_new_pattern_starts_at_the_next_bar() {
        let shared = at_120();
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().set_note(0, 1, SD, 0, ON);
        let logs: Vec<_> = (0..VOICE_COUNT).map(|_| Arc::new(Mutex::new(Vec::new()))).collect();
        let voices = logs.iter().map(|log| Box::new(Probe { clock: 0, hits: log.clone() }) as Box<dyn Voice>).collect();
        let mut machine = Machine::new(48_000.0, shared.clone(), voices);
        shared.set_running(true);

        machine.render(&mut vec![0.0; 20_000]);
        shared.select(Selection { first: 1, last: 1, ..Selection::default() });
        machine.render(&mut vec![0.0; 100_000]);

        assert_eq!(times(&logs[1].lock().unwrap()), vec![96_000]);
    }

    #[test]
    fn a_track_plays_its_measures_then_stops() {
        let shared = at_120();
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().set_note(0, 1, SD, 0, ON);
        for (measure, id) in [1, 0, 1].into_iter().enumerate() {
            shared.memory().enter_measure(0, 2, measure, id);
        }
        shared.select(Selection { mode: Mode::TrackPlay, track: 2, ..Selection::default() });
        shared.start();

        let hits = play(&shared, 8.1);

        assert_eq!((times(&hits[0]), times(&hits[1])), (vec![96_000], vec![0, 192_000]));
        assert!(!shared.running());
    }

    #[test]
    fn a_track_selected_during_pattern_play_starts_at_its_first_measure_on_the_next_bar() {
        let shared = at_120();
        shared.memory().set_note(0, 1, SD, 0, ON);
        shared.memory().set_note(0, 2, CP, 0, ON);
        for (measure, id) in [1, 2].into_iter().enumerate() {
            shared.memory().enter_measure(0, 0, measure, id);
        }
        let logs: Vec<_> = (0..VOICE_COUNT).map(|_| Arc::new(Mutex::new(Vec::new()))).collect();
        let voices = logs.iter().map(|log| Box::new(Probe { clock: 0, hits: log.clone() }) as Box<dyn Voice>).collect();
        let mut machine = Machine::new(48_000.0, shared.clone(), voices);
        shared.set_running(true);

        machine.render(&mut vec![0.0; 20_000]);
        shared.select(Selection { mode: Mode::TrackPlay, ..Selection::default() });
        machine.render(&mut vec![0.0; 200_000]);

        assert_eq!((times(&logs[1].lock().unwrap()), times(&logs[4].lock().unwrap())), (vec![96_000], vec![192_000]));
    }

    #[test]
    fn a_cycling_track_starts_over_after_its_last_measure() {
        let shared = at_120();
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().enter_measure(0, 0, 0, 0);
        shared.select(Selection { mode: Mode::TrackPlay, ..Selection::default() });
        shared.set_cycle(true);

        let hits = play(&shared, 4.1);

        assert_eq!(times(&hits[0]), vec![0, 96_000, 192_000]);
    }
}
