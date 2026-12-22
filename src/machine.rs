//! The whole instrument: voices, shared noise, sequencer and mixer, driven from the audio thread.
//! The UI talks to it only through [`Shared`] atomics.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, Ordering};

use crate::midi::Event;
use crate::memory::{
    ACCENTABLE, FLAMMABLE, INSTRUMENTS, Memory, Note, PATTERNS_PER_GROUP, PatternId, Scale, Settings, TOTAL_ACCENT,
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

/// The individual output jacks; closed and open hi-hat share HH.
pub const OUTPUTS: [&str; 10] = ["BD", "SD", "LT", "MT", "HT", "RS", "CP", "HH", "CR", "RD"];
/// First of each voice's [`OUTPUTS`].
const FIRST_OUTPUT: [usize; VOICE_COUNT] = [0, 1, 2, 5, 6, 7, 8, 9];

/// Index of `section`'s first knob among all the panel's.
pub fn knob_offset(section: usize) -> usize {
    SECTIONS[..section].iter().map(|s| s.knobs.len()).sum()
}

fn knob_count() -> usize {
    knob_offset(SECTIONS.len())
}

pub const TICKS_PER_QUARTER: u32 = 48;
/// Displayed tempo at either end of the TEMPO knob.
pub const TEMPO_RANGE: (f32, f32) = (37.0, 290.0);
/// Scan interrupt period P: triggers go out on it, BD..MT and HT..RD on alternate interrupts.
const SCAN_MICROS: f64 = 1920.0;
/// First track of the HT..RD scan group.
const SECOND_GROUP: usize = 4;
const RIM_SHOT: usize = 5;
const HAND_CLAP: usize = 6;
const CLOSED_HI_HAT: usize = 7;
const OPEN_HI_HAT: usize = 8;
/// Accent latch of each track: RS/CP and CR/RD share one.
const LATCH: [usize; INSTRUMENTS] = [0, 1, 2, 3, 4, 5, 5, 6, 6, 7, 7];
/// Accent latch bytes read from the TR-909 v4.0 firmware at 0x1F80. 0x1FAB dips to 0x28 in the original.
const ACCENT_CURVE: [u8; 64] = [
    0x04, 0x04, 0x04, 0x04, 0x06, 0x06, 0x06, 0x06, 0x08, 0x08, 0x08, 0x08, 0x0A, 0x0A, 0x0A, 0x0A,
    0x0C, 0x0C, 0x0E, 0x0E, 0x10, 0x10, 0x12, 0x12, 0x14, 0x14, 0x16, 0x16, 0x18, 0x18, 0x1A, 0x1A,
    0x1C, 0x1C, 0x1E, 0x20, 0x22, 0x24, 0x26, 0x28, 0x2A, 0x2C, 0x30, 0x28, 0x36, 0x38, 0x3C, 0x3E,
    0x42, 0x46, 0x4A, 0x4E, 0x52, 0x56, 0x5A, 0x5E, 0x62, 0x66, 0x6A, 0x6E, 0x72, 0x76, 0x7A, 0x7E,
];
const STRONG_BASE: u8 = 0x50;
const WEAK_BASE: u8 = 0x32;
const CYMBAL_BASE: u8 = 0x40;
/// RS/CP latch bytes the guide writes (firmware 0x08D9, 0x0902): on the bar's first beat, and on the others.
const GUIDE_BAR_CODE: u8 = 0x2D >> 1;
const GUIDE_BEAT_CODE: u8 = 0x0F >> 1;

/// Accent DAC code of a hit, `t` being TOTAL ACCENT on an accented step and 0 otherwise.
pub fn accent_code(track: usize, strong: bool, t: u8) -> u8 {
    let base = match track {
        OPEN_HI_HAT.. => CYMBAL_BASE,
        RIM_SHOT | HAND_CLAP => STRONG_BASE,
        _ if strong => STRONG_BASE,
        _ => WEAK_BASE,
    };
    latch_code(track, base + t)
}

/// Accent DAC code that `level` (a step's base + t, or a MIDI velocity) reads from the track's table:
/// 0x1F80, or for hi-hat and cymbals the linear 0x1FC0, whose code is its index but 1 at index 0.
pub fn latch_code(track: usize, level: u8) -> u8 {
    let index = level >> 1;
    if track >= CLOSED_HI_HAT { index.max(1) } else { ACCENT_CURVE[index as usize] >> 1 }
}

/// TOTAL ACCENT knob to t, its A/D reading >> 3. The pot taper and A/D reference are unknown, so the
/// knob maps linearly onto the A/D range.
pub fn total_accent_t(position: f32) -> u8 {
    ((position * 255.0).round() as u8) >> 3
}

/// Tick period (the firmware's ETM1) for a displayed tempo of 37..=290, whose T is display - 36.
pub fn tick_micros(display: f32) -> u32 {
    let t = display.round() as u32 - 36;
    1_099_138 / ((t * 225 >> 8) + 32)
}

pub fn step_ticks(scale: Scale) -> u32 {
    match scale {
        Scale::Sixteenth => 12,
        Scale::ThirtySecond => 6,
        Scale::EighthTriplet => 16,
        Scale::SixteenthTriplet => 8,
    }
}

fn bar_ticks(settings: Settings) -> u32 {
    settings.last_step as u32 * step_ticks(settings.scale)
}

/// Delay of a step's notes past its grid position. The firmware lengthens each even step by shuffle
/// s = 0..=6 and shortens the odd one after it by as much; the 32nd scale halves the 16th's 12 + s.
pub fn shuffle_ticks(settings: Settings, step: usize) -> u32 {
    let s = settings.shuffle as u32 - 1;
    match settings.scale {
        _ if step % 2 == 0 => 0,
        Scale::Sixteenth => s,
        Scale::ThirtySecond => s >> 1,
        Scale::EighthTriplet | Scale::SixteenthTriplet => 0,
    }
}

/// Clock source picked by SHIFT + TEMPO MODE, INT → MIDI → DIN (Owner's Manual, synchronization).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TempoMode {
    Internal,
    Midi,
    Din,
}

impl TempoMode {
    const ALL: [TempoMode; 3] = [TempoMode::Internal, TempoMode::Midi, TempoMode::Din];

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % 3]
    }
}

/// Where the next STOP/CONT starts a track: none, or measure + 1 with step and tick, or past its end.
const NO_JUMP: u32 = 0;
const PAST_END: u32 = u32::MAX;

fn pack_jump(measure: usize, step: usize, tick: u32) -> u32 {
    measure as u32 + 1 | (step as u32) << 16 | tick << 24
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

/// A plugin host's transport at the start of a buffer, in quarter notes.
#[derive(Clone, Copy, Debug)]
pub struct HostTransport {
    pub playing: bool,
    pub tempo: f64,
    pub beats: f64,
    pub loop_beats: Option<(f64, f64)>,
}

/// The playing host's song position, in ticks, moving on with each sample.
struct HostClock {
    position: f64,
    ticks_per_sample: f64,
    next_tick: i64,
    looped: Option<(f64, f64)>,
}

/// The first tick to play from `position`. Hosts round it, so a tick just passed still sounds.
fn due_tick(position: f64) -> i64 {
    (position - 0.1).ceil() as i64
}

/// State shared between the UI and the audio thread.
pub struct Shared {
    /// In a plugin, whose host stands in for the MIDI clock.
    hosted: bool,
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
    /// Where the next STOP/CONT starts the track (p.18), set by a measure number or a Song Position Pointer.
    jump: AtomicU32,
    playhead: AtomicU8,
    playing: AtomicU8,
    measure: AtomicU16,
    /// Main keys played by hand: instrument bits, and accent bits shifted by 16.
    pad_hits: AtomicU32,
    tempo_mode: AtomicU8,
    /// MIDI receive channel 0..=15, OMNI, and the channel count M of MONO mode (service notes p.15).
    midi_channel: AtomicU8,
    midi_omni: AtomicBool,
    midi_voices: AtomicU8,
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
            hosted: false,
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
            jump: AtomicU32::new(NO_JUMP),
            playhead: AtomicU8::new(0),
            playing: AtomicU8::new(0),
            measure: AtomicU16::new(0),
            pad_hits: AtomicU32::new(0),
            tempo_mode: AtomicU8::new(TempoMode::Internal as u8),
            midi_channel: AtomicU8::new(9),
            midi_omni: AtomicBool::new(true),
            midi_voices: AtomicU8::new(1),
        }
    }

    /// For a plugin: follows the host from the start.
    pub fn hosted() -> Self {
        Self { hosted: true, tempo_mode: AtomicU8::new(TempoMode::Midi as u8), ..Self::default() }
    }

    pub fn is_hosted(&self) -> bool {
        self.hosted
    }
    /// Whether the host drives the sequencer; START, STOP/CONT and measure jumps then do nothing.
    pub fn follows_host(&self) -> bool {
        self.hosted && self.tempo_mode() == TempoMode::Midi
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
    /// The displayed tempo; the machine plays [`tick_micros`] of it, up to 0.84 BPM off.
    pub fn set_tempo(&self, bpm: f32) {
        store(&self.tempo, bpm.round().clamp(TEMPO_RANGE.0, TEMPO_RANGE.1));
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
        if self.follows_host() {
            return;
        }
        self.jump.store(NO_JUMP, Ordering::Relaxed);
        self.restart.store(true, Ordering::Relaxed);
        self.set_running(true);
    }
    /// STOP/CONT: stops, or continues from where it stopped (p.14).
    pub fn stop_continue(&self) {
        if !self.follows_host() {
            self.set_running(!self.running());
        }
    }
    /// The next STOP/CONT plays the track from `measure` (p.18).
    pub fn jump_to(&self, measure: usize) {
        if !self.follows_host() {
            self.jump.store(pack_jump(measure, 0, 0), Ordering::Relaxed);
        }
    }
    /// MIDI Song Position Pointer, in sixteenths: only stopped in track play (p.15). It finds the measure,
    /// step and tick the next STOP/CONT plays from, adding each measure's steps × MIDI clocks per step
    /// (firmware 0x1A6E–0x1B79). Past the track's end the MIDI Continue is refused.
    pub fn song_position(&self, sixteenths: u16) {
        let s = self.selection();
        if self.running() || s.mode != Mode::TrackPlay {
            return;
        }
        let mut clocks = u32::from(sixteenths) * 6;
        for measure in 0..self.memory.track_len(s.bank, s.track) {
            let settings = self.memory.settings(s.bank, self.memory.measure(s.bank, s.track, measure));
            let per_step = step_ticks(settings.scale) / 2;
            let length = bar_ticks(settings) / 2;
            if clocks < length {
                let jump = pack_jump(measure, (clocks / per_step) as usize, clocks % per_step * 2);
                self.jump.store(jump, Ordering::Relaxed);
                return;
            }
            clocks -= length;
        }
        self.jump.store(PAST_END, Ordering::Relaxed);
    }
    /// MIDI Song Select: songs 0..=7 are tracks 1–4 of banks I and II, taken only when stopped (p.15).
    pub fn song_select(&self, song: u8) {
        if !self.running() && song < 8 {
            let (bank, track) = (song as usize >> 2, song as usize & 3);
            self.select(Selection { mode: Mode::TrackPlay, bank, track, ..self.selection() });
        }
    }
    pub fn tempo_mode(&self) -> TempoMode {
        TempoMode::ALL[self.tempo_mode.load(Ordering::Relaxed) as usize]
    }
    pub fn set_tempo_mode(&self, mode: TempoMode) {
        self.tempo_mode.store(mode as u8, Ordering::Relaxed);
    }
    /// SHIFT + TEMPO MODE. A plugin has no DIN sync input to wait for.
    pub fn next_tempo_mode(&self) {
        let mode = if self.follows_host() { TempoMode::Internal } else { self.tempo_mode().next() };
        self.set_tempo_mode(mode);
    }
    pub fn midi_channel(&self) -> u8 {
        self.midi_channel.load(Ordering::Relaxed)
    }
    pub fn midi_omni(&self) -> bool {
        self.midi_omni.load(Ordering::Relaxed)
    }
    /// The panel's channel setting, which also turns OMNI off and POLY on (firmware 0x047B–0x0488).
    pub fn set_midi_channel(&self, channel: u8) {
        self.midi_channel.store(channel & 15, Ordering::Relaxed);
        self.set_midi_omni(false);
        self.set_midi_voices(1);
    }
    pub fn set_midi_omni(&self, on: bool) {
        self.midi_omni.store(on, Ordering::Relaxed);
    }
    pub fn set_midi_voices(&self, count: u8) {
        self.midi_voices.store(count, Ordering::Relaxed);
    }
    /// Whether Note On on `channel` triggers: all with OMNI on, else channels set..set + M - 1 (0x16AC).
    pub fn midi_receives(&self, channel: u8) -> bool {
        self.midi_omni() || channel.wrapping_sub(self.midi_channel()) < self.midi_voices.load(Ordering::Relaxed)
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
    samples_to_next_scan: f64,
    second_group_next: bool,
    /// Accent codes of hits awaiting their group's scan interrupt, of the strong hits of flams, and the
    /// flam countdown, which steps on HT..RD interrupts.
    due: [Option<u8>; INSTRUMENTS],
    flams: [Option<u8>; FLAMMABLE],
    flam_count: Option<u8>,
    /// MIDI clock (firmware 0x17F8, 0x010B): ticks owed between clocks, half the last clock interval, the
    /// samples since that clock (none after START/CONTINUE) and until the next owed tick.
    owed_ticks: u8,
    half_clock: f64,
    since_clock: Option<f64>,
    to_owed_tick: f64,
    /// Set while a host plays and [`Shared::follows_host`].
    host: Option<HostClock>,
    /// The next host tick looks its bar and step up from the song position.
    seek: bool,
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
            samples_to_next_scan: 0.0,
            second_group_next: false,
            due: [None; INSTRUMENTS],
            flams: [None; FLAMMABLE],
            flam_count: None,
            owed_ticks: 0,
            half_clock: 0.0,
            since_clock: None,
            to_owed_tick: 0.0,
            host: None,
            seek: false,
        };
        machine.rewind();
        machine
    }

    /// Fills `out` with mono samples at digital full scale.
    pub fn render(&mut self, out: &mut [f32]) {
        self.render_outputs(out, |_, _| {});
    }

    /// [`Machine::render`] that also hands `outputs` each sample's index and its [`OUTPUTS`] at digital
    /// full scale, before VOLUME, as the jacks are.
    pub fn render_outputs(&mut self, out: &mut [f32], mut outputs: impl FnMut(usize, [f32; OUTPUTS.len()])) {
        self.apply_knobs();
        self.follow_transport();
        self.trigger_pads();

        let volume = self.shared.volume() as f64;
        let tempo_mode = self.shared.tempo_mode();
        for (index, sample) in out.iter_mut().enumerate() {
            if self.running && tempo_mode == TempoMode::Internal {
                while self.running && self.samples_to_next_tick <= 0.0 {
                    self.clock_tick();
                    self.samples_to_next_tick += tick_micros(self.shared.tempo()) as f64 * self.sample_rate / 1e6;
                }
                self.samples_to_next_tick -= 1.0;
            }
            if tempo_mode == TempoMode::Midi {
                self.advance_host();
                if let Some(since) = &mut self.since_clock {
                    *since += 1.0;
                }
                if self.owed_ticks > 0 {
                    self.to_owed_tick -= 1.0;
                    if self.to_owed_tick <= 0.0 {
                        self.owed_ticks -= 1;
                        self.to_owed_tick = self.half_clock;
                        self.midi_tick();
                    }
                }
            }
            if self.samples_to_next_scan <= 0.0 {
                self.scan();
                self.samples_to_next_scan += SCAN_MICROS * self.sample_rate / 1e6;
            }
            self.samples_to_next_scan -= 1.0;
            let noise = self.noise.next();
            let mut volts = [0.0; OUTPUTS.len()];
            for (voice, &first) in self.voices.iter_mut().zip(&FIRST_OUTPUT) {
                voice.process_outputs(noise, &mut volts[first..]);
            }
            outputs(index, volts.map(|v| (v / VOLTS_AT_FULL_SCALE) as f32));
            *sample = (volume * volts.iter().sum::<f64>() / VOLTS_AT_FULL_SCALE) as f32;
        }
    }

    /// Call before rendering each host buffer: the sequencer plays the step its song position falls on.
    pub fn follow_host(&mut self, transport: Option<HostTransport>) {
        if !self.shared.follows_host() {
            // Back on the internal clock with the bar over: move on, or stop at a track's end.
            if self.host.take().is_some() && self.seek {
                self.next_measure(self.shared.selection());
            }
            return;
        }
        if let Some(t) = transport {
            self.shared.set_tempo(t.tempo as f32);
        }
        let playing = transport.filter(|t| t.playing);
        self.shared.set_running(playing.is_some());
        let Some(transport) = playing else {
            self.host = None;
            return;
        };
        let ticks = f64::from(TICKS_PER_QUARTER);
        let position = transport.beats * ticks;
        let expected = self.host.as_ref().map(|host| host.next_tick);
        let continued = expected.filter(|&tick| (-0.5..=2.0).contains(&(tick as f64 - position)));
        self.seek |= continued.is_none();
        self.host = Some(HostClock {
            position,
            ticks_per_sample: transport.tempo * ticks / 60.0 / self.sample_rate,
            next_tick: continued.unwrap_or(due_tick(position)),
            looped: transport
                .loop_beats
                .map(|(start, end)| (start * ticks, end * ticks))
                .filter(|&(start, end)| start < end && position < end),
        });
    }

    fn advance_host(&mut self) {
        let Some(host) = &mut self.host else { return };
        // Hosts may loop inside a buffer without splitting it.
        if let Some((start, end)) = host.looped
            && host.position >= end
        {
            host.position -= end - start;
            host.next_tick = due_tick(host.position);
            self.seek = true;
        }
        let tick = host.next_tick;
        let due = host.position >= tick as f64;
        host.position += host.ticks_per_sample;
        if due {
            host.next_tick += 1;
            self.host_tick(tick);
        }
    }

    fn host_tick(&mut self, tick: i64) {
        if self.seek && !self.seek_to(tick) {
            return;
        }
        self.seek = false;
        self.clock_tick();
    }

    /// Finds the bar, step and tick at song tick `tick`: patterns repeat from the song's start, a track
    /// plays once unless it cycles. False outside the track.
    fn seek_to(&mut self, tick: i64) -> bool {
        let shared = self.shared.clone();
        let memory = &shared.memory;
        let Selection { mode, bank, first, last, track } = shared.selection();
        let in_track = mode == Mode::TrackPlay;
        let measures = if in_track { memory.track_len(bank, track) } else { 1 };
        let bars = || {
            (0..measures).flat_map(|measure| {
                let (first, last) = if in_track {
                    let pattern = memory.measure(bank, track, measure);
                    (pattern, pattern)
                } else {
                    (first, last)
                };
                let last = if mode == Mode::PatternWrite { last } else { memory.chain_of(bank, last).1 };
                (first..=last).map(move |pattern| (measure, pattern, memory.settings(bank, pattern)))
            })
        };
        let total: i64 = bars().map(|(.., settings)| i64::from(bar_ticks(settings))).sum();
        if total == 0 || in_track && !shared.cycle() && !(0..total).contains(&tick) {
            return false;
        }
        let mut within = tick.rem_euclid(total);
        for (measure, pattern, settings) in bars() {
            let length = i64::from(bar_ticks(settings));
            if within < length {
                let step_length = i64::from(step_ticks(settings.scale));
                (self.mode, self.bank, self.pattern, self.measure) = (mode, bank, pattern, measure);
                self.step = (within / step_length) as usize;
                self.tick = (within % step_length) as u32;
                self.beat_tick = tick.rem_euclid(i64::from(TICKS_PER_QUARTER)) as u32;
                self.enter_step();
                return true;
            }
            within -= length;
        }
        false
    }

    /// Applies START, STOP/CONT and a pending jump; runs between renders.
    fn follow_transport(&mut self) {
        let running = self.shared.running();
        if self.host.is_some() {
            self.running = running;
            return;
        }
        if self.shared.restart.swap(false, Ordering::Relaxed) {
            self.rewind();
        } else if running && !self.running {
            let jump = self.shared.jump.swap(NO_JUMP, Ordering::Relaxed);
            if jump != NO_JUMP && jump != PAST_END {
                self.rewind();
                self.go_to_measure((jump & 0xFFFF) as usize - 1);
                self.step = (jump >> 16 & 0xFF) as usize;
                self.tick = jump >> 24;
                self.settings = self.shared.memory.settings(self.bank, self.pattern);
            }
        }
        self.running = self.shared.running();
    }

    /// A received MIDI event, applied at its place in the stream: render up to it, then call this.
    pub fn midi(&mut self, event: Event) {
        match event {
            Event::Note { track, velocity } => {
                self.due[track] = Some(latch_code(track, velocity));
                // The hi-hat's open/closed select is one latch bit: the last note received sets it (0x176C).
                match track {
                    CLOSED_HI_HAT => self.due[OPEN_HI_HAT] = None,
                    OPEN_HI_HAT => self.due[CLOSED_HI_HAT] = None,
                    _ => {}
                }
            }
            // The first clock after START/CONTINUE reuses the last interval (0x0C88 sets the count to 0xFF).
            Event::Clock if self.shared.tempo_mode() == TempoMode::Midi => {
                if let Some(since) = self.since_clock {
                    self.half_clock = since / 2.0;
                }
                self.since_clock = Some(0.0);
                self.owed_ticks = self.owed_ticks.saturating_add(1);
                self.to_owed_tick = if self.owed_ticks == 1 { self.half_clock } else { self.half_clock / 2.0 };
                self.midi_tick();
            }
            Event::Clock => {}
            Event::Start => {
                self.shared.start();
                self.wait_for_clock();
            }
            Event::Continue if self.shared.jump.load(Ordering::Relaxed) == PAST_END => {}
            Event::Continue => {
                self.shared.set_running(true);
                self.wait_for_clock();
            }
            Event::Stop => self.shared.set_running(false),
            Event::SongPosition(sixteenths) => self.shared.song_position(sixteenths),
            Event::SongSelect(song) => self.shared.song_select(song),
        }
        self.follow_transport();
    }

    fn wait_for_clock(&mut self) {
        self.owed_ticks = 0;
        self.since_clock = None;
    }

    fn midi_tick(&mut self) {
        if self.running {
            self.clock_tick();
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

    fn enter_step(&mut self) {
        self.settings = self.shared.memory.settings(self.bank, self.pattern);
        self.note_tick = shuffle_ticks(self.settings, self.step);
        self.shared.playhead.store(self.step as u8, Ordering::Relaxed);
        self.shared.playing.store(self.pattern as u8, Ordering::Relaxed);
        self.shared.measure.store(self.measure as u16, Ordering::Relaxed);
    }

    fn clock_tick(&mut self) {
        let selection = self.shared.selection();
        if self.tick == 0 {
            self.enter_step();
        }
        if self.tick == self.note_tick {
            self.play_step();
        }
        if self.beat_tick == 0 && self.shared.guide() && selection.mode == Mode::PatternWrite {
            let bar = self.step == 0 && self.tick == 0;
            self.due[RIM_SHOT] = Some(if bar { GUIDE_BAR_CODE } else { GUIDE_BEAT_CODE });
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
    /// pattern of the selected block, so a new selection starts on the next bar (p.14). Under a host, the
    /// song position picks it.
    fn next_measure(&mut self, selection: Selection) {
        if self.host.is_some() {
            self.seek = true;
            return;
        }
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

    /// Queues the step's hits, TOTAL ACCENT sampled once. Open hi-hat takes the step from closed: the
    /// hi-hat is one state per step.
    fn play_step(&mut self) {
        let (memory, bank, pattern, step) = (&self.shared.memory, self.bank, self.pattern, self.step);
        let note = |lane| memory.note(bank, pattern, lane, step);
        let t = if note(TOTAL_ACCENT).on { total_accent_t(self.shared.total_accent()) } else { 0 };
        let open = note(OPEN_HI_HAT).on;
        for index in 0..INSTRUMENTS {
            let note = note(index);
            if !note.on || index == CLOSED_HI_HAT && open {
                continue;
            }
            let flam = note.flam && index < FLAMMABLE;
            self.due[index] = Some(accent_code(index, note.accent && !flam, t));
            if flam {
                self.flams[index] = Some(accent_code(index, true, t));
            }
        }
        self.flam_count = Some(self.settings.flam as u8 + 5);
    }

    /// One scan interrupt sends its group's due hits, each rewriting its accent latch. Flams' strong hits
    /// go out once the countdown reaches 0: on the next BD..MT interrupt, or as it runs out on HT..RD.
    fn scan(&mut self) {
        let second = self.second_group_next;
        self.second_group_next = !second;
        let flams_due = self.flam_count == Some(0);
        if second {
            self.flam_count = self.flam_count.and_then(|n| n.checked_sub(1));
        }
        let tracks = if second { SECOND_GROUP..INSTRUMENTS } else { 0..SECOND_GROUP };
        for index in tracks {
            let flam = if flams_due && index < FLAMMABLE { self.flams[index].take() } else { None };
            let Some(code) = flam.or(self.due[index].take()) else { continue };
            let volts = accent_dac_volts(code);
            let track = &TRACKS[index];
            self.voices[track.voice].trigger(track.variant, volts);
            for (other, sharing) in TRACKS.iter().enumerate() {
                if LATCH[other] == LATCH[index] && sharing.voice != track.voice {
                    self.voices[sharing.voice].hold_accent(volts);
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
        for index in 0..INSTRUMENTS {
            if hits & (1 << index) == 0 {
                continue;
            }
            let accent = hits & (1 << (16 + index)) != 0;
            self.due[index] = Some(accent_code(index, accent, 0));
            if writing {
                let note = Note { on: true, accent: accent && ACCENTABLE.contains(&index), flam: false };
                self.shared.memory.set_note(self.bank, self.pattern, index, step, note);
            }
        }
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
    const HT: usize = 4;
    const RS: usize = 5;
    const CP: usize = 6;
    const CH: usize = 7;
    const OH: usize = 8;
    const CR: usize = 9;
    const ON: Note = Note { on: true, accent: false, flam: false };
    const STRONG: Note = Note { on: true, accent: true, flam: false };
    const FLAM: Note = Note { on: true, accent: false, flam: true };
    /// At 50 kHz a scan interrupt is 96 samples, and a tick at displayed tempo 179 is 350.
    const RATE: f64 = 50_000.0;

    type Log = Arc<Mutex<Vec<(usize, f64)>>>;

    /// Records the sample index and accent level of every hit and every held accent change.
    struct Probe {
        clock: usize,
        hits: Log,
        holds: Log,
    }

    impl Voice for Probe {
        fn trigger(&mut self, _variant: usize, accent_volts: f64) {
            self.hits.lock().unwrap().push((self.clock, accent_volts));
        }
        fn hold_accent(&mut self, accent_volts: f64) {
            self.holds.lock().unwrap().push((self.clock, accent_volts));
        }
        fn set_knob(&mut self, _knob: usize, _position: f64) {}
        fn process(&mut self, _noise: f64) -> f64 {
            self.clock += 1;
            0.0
        }
    }

    /// A running machine on probes, with the hit and hold logs of each voice circuit.
    fn machine(shared: &Arc<Shared>) -> (Machine, Vec<Log>, Vec<Log>) {
        let hits: Vec<Log> = (0..VOICE_COUNT).map(|_| Log::default()).collect();
        let holds: Vec<Log> = (0..VOICE_COUNT).map(|_| Log::default()).collect();
        let voices = hits
            .iter()
            .zip(&holds)
            .map(|(h, k)| Box::new(Probe { clock: 0, hits: h.clone(), holds: k.clone() }) as Box<dyn Voice>)
            .collect();
        shared.set_running(true);
        (Machine::new(RATE, shared.clone(), voices), hits, holds)
    }

    /// Hits of every voice circuit after `samples` of playback.
    fn play(shared: &Arc<Shared>, samples: usize) -> Vec<Vec<(usize, f64)>> {
        let (mut machine, hits, _) = machine(shared);
        machine.render(&mut vec![0.0; samples]);
        hits.iter().map(|log| log.lock().unwrap().clone()).collect()
    }

    fn times(hits: &[(usize, f64)]) -> Vec<usize> {
        hits.iter().map(|h| h.0).collect()
    }

    fn codes(hits: &[(usize, f64)]) -> Vec<f64> {
        hits.iter().map(|h| h.1).collect()
    }

    fn at_179() -> Arc<Shared> {
        let shared = Arc::new(Shared::default());
        shared.set_tempo(179.0);
        shared
    }

    fn set(shared: &Shared, id: PatternId, change: impl FnOnce(&mut Settings)) {
        let mut settings = shared.memory().settings(0, id);
        change(&mut settings);
        shared.memory().set_settings(0, id, settings);
    }

    #[test]
    fn the_displayed_tempo_sets_the_firmware_tick_period() {
        assert_eq!([37.0, 120.0, 290.0].map(tick_micros), [34_348, 10_467, 4310]);
    }

    #[test]
    fn hits_wait_for_the_scan_interrupt_of_their_group() {
        let shared = at_179();
        for step in 0..2 {
            shared.toggle_step(BD, step);
            shared.toggle_step(HT, step);
        }

        let hits = play(&shared, 5000);

        assert_eq!((times(&hits[0]), times(&hits[2])), (vec![0, 4224], vec![96, 4320]));
    }

    #[test]
    fn drum_codes_follow_the_firmware_curve_with_total_accent_added() {
        let weak = [0, 31].map(|t| accent_code(BD, false, t));
        let strong = [0, 31].map(|t| accent_code(BD, true, t));

        assert_eq!((weak, strong), ([10, 21], [21, 47]));
    }

    #[test]
    fn the_strong_curve_dips_where_the_firmware_table_does() {
        assert_eq!([4, 6, 8].map(|t| accent_code(SD, true, t)), [24, 20, 27]);
    }

    #[test]
    fn rim_shot_and_clap_always_take_the_strong_base() {
        assert_eq!([accent_code(RS, false, 0), accent_code(CP, false, 31)], [21, 47]);
    }

    #[test]
    fn hi_hat_and_cymbals_read_the_linear_table() {
        let codes = [accent_code(CH, false, 0), accent_code(CH, true, 31), accent_code(OH, false, 0), accent_code(CR, false, 31)];

        assert_eq!(codes, [25, 55, 32, 47]);
    }

    #[test]
    fn total_accent_knob_maps_linearly_to_the_top_five_bits_of_the_a_d() {
        assert_eq!([0.0, 0.5, 1.0].map(total_accent_t), [0, 16, 31]);
    }

    #[test]
    fn an_accented_step_adds_total_accent_to_weak_and_strong_notes() {
        let shared = at_179();
        shared.set_total_accent(1.0);
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().set_note(0, 0, BD, 1, ON);
        shared.memory().set_note(0, 0, BD, 2, STRONG);
        shared.toggle_accent(1);
        shared.toggle_accent(2);

        let hits = play(&shared, 9000);

        assert_eq!(codes(&hits[0]), vec![accent_dac_volts(10), accent_dac_volts(21), accent_dac_volts(47)]);
    }

    #[test]
    fn rim_shot_and_clap_share_an_accent_latch() {
        let shared = at_179();
        shared.set_total_accent(1.0);
        shared.toggle_step(RS, 0);
        shared.toggle_accent(0);
        shared.toggle_step(CP, 1);
        let (mut machine, hits, holds) = machine(&shared);

        machine.render(&mut vec![0.0; 5000]);

        assert_eq!(*hits[3].lock().unwrap(), vec![(96, accent_dac_volts(47))]);
        assert_eq!(*holds[3].lock().unwrap(), vec![(4320, accent_dac_volts(21))]);
    }

    #[test]
    fn open_hi_hat_takes_the_step_from_closed() {
        let shared = at_179();
        shared.toggle_step(CH, 0);
        shared.toggle_step(OH, 0);

        let hits = play(&shared, 1000);

        assert_eq!(hits[5], vec![(96, accent_dac_volts(32))]);
    }

    #[test]
    fn shuffle_delays_every_odd_sixteenth_by_its_level_in_ticks() {
        let settings = Settings { shuffle: 4, ..Settings::default() };

        assert_eq!((0..4).map(|step| shuffle_ticks(settings, step)).collect::<Vec<_>>(), vec![0, 3, 0, 3]);
    }

    #[test]
    fn the_thirty_second_scale_halves_the_shuffle_and_triplets_ignore_it() {
        let delay = |scale, shuffle| shuffle_ticks(Settings { scale, shuffle, ..Settings::default() }, 1);

        assert_eq!([3, 4, 7].map(|level| delay(Scale::ThirtySecond, level)), [1, 1, 3]);
        assert_eq!([delay(Scale::EighthTriplet, 7), delay(Scale::SixteenthTriplet, 7)], [0, 0]);
    }

    #[test]
    fn each_scale_sets_the_step_length_in_ticks() {
        let scales = [Scale::Sixteenth, Scale::ThirtySecond, Scale::EighthTriplet, Scale::SixteenthTriplet];

        assert_eq!(scales.map(step_ticks), [12, 6, 16, 8]);
    }

    #[test]
    fn the_pattern_restarts_after_sixteen_steps() {
        let shared = at_179();
        shared.toggle_step(BD, 0);

        let hits = play(&shared, 75_000);

        assert_eq!(times(&hits[0]), vec![0, 67_200]);
    }

    #[test]
    fn the_last_step_ends_the_bar() {
        let shared = at_179();
        shared.toggle_step(BD, 0);
        set(&shared, 0, |s| s.last_step = 5);

        let hits = play(&shared, 45_000);

        assert_eq!(times(&hits[0]), vec![0, 21_120, 42_048]);
    }

    #[test]
    fn a_flam_sounds_weak_at_once_and_strong_after_n_plus_5_pairs_of_scan_interrupts() {
        let shared = at_179();
        shared.memory().set_note(0, 0, BD, 0, FLAM);
        shared.memory().set_note(0, 0, HT, 0, FLAM);
        set(&shared, 0, |s| s.flam = 7);

        let hits = play(&shared, 3000);

        assert_eq!(hits[0], vec![(0, accent_dac_volts(10)), (2304, accent_dac_volts(21))]);
        assert_eq!(hits[2], vec![(96, accent_dac_volts(10)), (2400, accent_dac_volts(21))]);
    }

    #[test]
    fn a_bass_drum_flam_after_an_ht_interrupt_is_one_pair_shorter() {
        let shared = at_179();
        shared.memory().set_note(0, 0, BD, 4, FLAM);

        let hits = play(&shared, 18_000);

        assert_eq!(times(&hits[0]), vec![16_896, 17_664]);
    }

    #[test]
    fn a_block_plays_its_patterns_in_order_then_repeats() {
        let shared = at_179();
        for (id, lane) in [(0, BD), (1, SD), (2, CP)] {
            shared.memory().set_note(0, id, lane, 0, ON);
        }
        shared.select(Selection { first: 0, last: 2, ..Selection::default() });

        let hits = play(&shared, 205_000);

        assert_eq!((times(&hits[0]), times(&hits[1]), times(&hits[4])), (vec![0, 201_600], vec![67_200], vec![134_496]));
    }

    #[test]
    fn selecting_a_chained_pattern_plays_its_whole_chain() {
        let shared = at_179();
        shared.memory().set_note(0, 3, BD, 0, ON);
        shared.memory().set_note(0, 4, SD, 0, ON);
        shared.memory().chain(0, 3, 4);
        shared.select(Selection { first: 3, last: 3, ..Selection::default() });

        let hits = play(&shared, 140_000);

        assert_eq!((times(&hits[0]), times(&hits[1])), (vec![0, 134_400], vec![67_200]));
    }

    #[test]
    fn a_new_pattern_starts_at_the_next_bar() {
        let shared = at_179();
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().set_note(0, 1, SD, 0, ON);
        let (mut machine, hits, _) = machine(&shared);

        machine.render(&mut vec![0.0; 20_000]);
        shared.select(Selection { first: 1, last: 1, ..Selection::default() });
        machine.render(&mut vec![0.0; 60_000]);

        assert_eq!(times(&hits[1].lock().unwrap()), vec![67_200]);
    }

    #[test]
    fn a_track_plays_its_measures_then_stops() {
        let shared = at_179();
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().set_note(0, 1, SD, 0, ON);
        for (measure, id) in [1, 0, 1].into_iter().enumerate() {
            shared.memory().enter_measure(0, 2, measure, id);
        }
        shared.select(Selection { mode: Mode::TrackPlay, track: 2, ..Selection::default() });
        shared.start();

        let hits = play(&shared, 280_000);

        assert_eq!((times(&hits[0]), times(&hits[1])), (vec![67_200], vec![0, 134_400]));
        assert!(!shared.running());
    }

    #[test]
    fn a_track_selected_during_pattern_play_starts_at_its_first_measure_on_the_next_bar() {
        let shared = at_179();
        shared.memory().set_note(0, 1, SD, 0, ON);
        shared.memory().set_note(0, 2, CP, 0, ON);
        for (measure, id) in [1, 2].into_iter().enumerate() {
            shared.memory().enter_measure(0, 0, measure, id);
        }
        let (mut machine, hits, _) = machine(&shared);

        machine.render(&mut vec![0.0; 20_000]);
        shared.select(Selection { mode: Mode::TrackPlay, ..Selection::default() });
        machine.render(&mut vec![0.0; 140_000]);

        assert_eq!((times(&hits[1].lock().unwrap()), times(&hits[4].lock().unwrap())), (vec![67_200], vec![134_496]));
    }

    #[test]
    fn a_cycling_track_starts_over_after_its_last_measure() {
        let shared = at_179();
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().enter_measure(0, 0, 0, 0);
        shared.select(Selection { mode: Mode::TrackPlay, ..Selection::default() });
        shared.set_cycle(true);

        let hits = play(&shared, 140_000);

        assert_eq!(times(&hits[0]), vec![0, 67_200, 134_400]);
    }

    #[test]
    fn a_midi_velocity_reads_the_accent_table_at_half_its_value() {
        let codes = [latch_code(BD, 1), latch_code(BD, 80), latch_code(BD, 127), latch_code(CH, 1), latch_code(CH, 127)];

        assert_eq!(codes, [2, 21, 63, 1, 63]);
    }

    #[test]
    fn a_midi_note_fires_on_its_group_scan_interrupt() {
        let shared = at_179();
        let (mut machine, hits, _) = machine(&shared);

        machine.render(&mut vec![0.0; 1000]);
        machine.midi(Event::Note { track: HT, velocity: 127 });
        machine.render(&mut vec![0.0; 1000]);

        assert_eq!(*hits[2].lock().unwrap(), vec![(1056, accent_dac_volts(63))]);
    }

    #[test]
    fn in_midi_tempo_mode_the_sequencer_waits_for_midi_clocks() {
        let shared = at_179();
        shared.set_tempo_mode(TempoMode::Midi);
        shared.toggle_step(BD, 0);

        let hits = play(&shared, 5000);

        assert!(hits[0].is_empty());
    }

    #[test]
    fn each_midi_clock_ticks_twice_the_second_tick_half_way_to_the_next_clock() {
        let shared = at_179();
        shared.set_tempo_mode(TempoMode::Midi);
        shared.toggle_step(BD, 0);
        shared.toggle_step(BD, 1);
        set(&shared, 0, |s| s.shuffle = 2);
        let (mut machine, hits, _) = machine(&shared);

        machine.midi(Event::Start);
        for _ in 0..8 {
            machine.midi(Event::Clock);
            machine.render(&mut vec![0.0; 1000]);
        }

        assert_eq!(times(&hits[0].lock().unwrap()), vec![0, 6528]);
    }

    #[test]
    fn midi_continue_plays_the_track_from_the_song_position() {
        let shared = at_179();
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().set_note(0, 1, SD, 2, ON);
        shared.memory().enter_measure(0, 0, 0, 0);
        shared.memory().enter_measure(0, 0, 1, 1);
        shared.select(Selection { mode: Mode::TrackPlay, ..Selection::default() });
        let (mut machine, hits, _) = machine(&shared);
        shared.set_running(false);

        machine.midi(Event::SongPosition(17));
        machine.midi(Event::Continue);
        machine.render(&mut vec![0.0; 5000]);

        assert_eq!((times(&hits[0].lock().unwrap()), times(&hits[1].lock().unwrap())), (vec![], vec![4224]));
    }

    #[test]
    fn midi_continue_is_refused_after_a_song_position_past_the_track_end() {
        let shared = at_179();
        shared.memory().enter_measure(0, 0, 0, 0);
        shared.select(Selection { mode: Mode::TrackPlay, ..Selection::default() });
        let (mut machine, _, _) = machine(&shared);
        shared.set_running(false);

        machine.midi(Event::SongPosition(16));
        machine.midi(Event::Continue);

        assert!(!shared.running());
    }

    #[test]
    fn song_select_picks_a_track_of_either_bank_when_stopped() {
        let shared = at_179();

        shared.song_select(5);

        let s = shared.selection();
        assert_eq!((s.mode, s.bank, s.track), (Mode::TrackPlay, 1, 1));
    }

    #[test]
    fn a_mid_tom_hit_sounds_on_its_own_output_and_the_mix_is_the_outputs_at_volume() {
        let shared = Arc::new(Shared::default());
        shared.set_volume(0.8);
        let mut machine = Machine::new(RATE, shared, voices(RATE, Roms { hihat: None, crash: None, ride: None }));
        // The hand clap settles from power-up for a while.
        let mut mix = vec![0f32; 5_000];
        machine.render(&mut mix);
        let mut peaks = [0f32; OUTPUTS.len()];
        let mut sums = vec![0f32; 5_000];

        machine.midi(Event::Note { track: 3, velocity: 100 });
        machine.render_outputs(&mut mix, |index, outputs| {
            sums[index] = outputs.iter().sum();
            for (peak, sample) in peaks.iter_mut().zip(outputs) {
                *peak = peak.max(sample.abs());
            }
        });

        let loudest = peaks.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert_eq!(OUTPUTS[loudest], "MT");
        assert!(peaks.iter().enumerate().all(|(jack, &peak)| jack == loudest || peak < 1e-3 * peaks[loudest]), "{peaks:?}");
        assert!(mix.iter().zip(&sums).all(|(m, s)| (m - 0.8 * s).abs() < 1e-5));
    }

    /// Renders `buffers` of 1000 samples each, the host at 125 BPM: a tick is 500 samples, a 16-step bar 96,000.
    fn play_hosted(machine: &mut Machine, from_beats: f64, buffers: usize) {
        for buffer in 0..buffers {
            let beats = from_beats + buffer as f64 * 1000.0 / 24_000.0;
            machine.follow_host(Some(HostTransport { playing: true, tempo: 125.0, beats, loop_beats: None }));
            machine.render(&mut [0.0; 1000]);
        }
    }

    #[test]
    fn a_host_starting_mid_song_plays_the_step_at_its_position() {
        let shared = Arc::new(Shared::hosted());
        shared.toggle_step(BD, 0);
        shared.toggle_step(BD, 6);
        let (mut machine, hits, _) = machine(&shared);

        // A quarter note into the second bar, two steps before step 7.
        play_hosted(&mut machine, 5.0, 96);

        assert_eq!(times(&hits[0].lock().unwrap()), vec![12_096, 72_000]);
    }

    #[test]
    fn a_host_loop_ending_inside_a_buffer_keeps_its_first_step() {
        let shared = Arc::new(Shared::hosted());
        shared.toggle_step(BD, 0);
        let (mut machine, hits, _) = machine(&shared);

        machine.follow_host(Some(HostTransport { playing: true, tempo: 125.0, beats: 0.0, loop_beats: Some((0.0, 1.0)) }));
        machine.render(&mut vec![0.0; 30_000]);

        assert_eq!(times(&hits[0].lock().unwrap()), vec![0, 24_000]);
    }

    #[test]
    fn a_track_is_silent_past_its_end_and_plays_again_when_the_host_goes_back() {
        let shared = Arc::new(Shared::hosted());
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().enter_measure(0, 0, 0, 0);
        shared.select(Selection { mode: Mode::TrackPlay, ..Selection::default() });
        let (mut machine, hits, _) = machine(&shared);

        play_hosted(&mut machine, 0.0, 192);
        play_hosted(&mut machine, 0.0, 1);

        assert_eq!(times(&hits[0].lock().unwrap()), vec![0, 192_000]);
    }

    #[test]
    fn going_back_to_the_internal_clock_past_a_track_end_stops() {
        let shared = Arc::new(Shared::hosted());
        shared.memory().set_note(0, 0, BD, 0, ON);
        shared.memory().enter_measure(0, 0, 0, 0);
        shared.select(Selection { mode: Mode::TrackPlay, ..Selection::default() });
        let (mut machine, hits, _) = machine(&shared);

        play_hosted(&mut machine, 0.0, 100);
        shared.next_tempo_mode();
        play_hosted(&mut machine, 4.2, 100);

        assert_eq!(times(&hits[0].lock().unwrap()), vec![0]);
        assert!(!shared.running());
    }

    #[test]
    fn a_track_measure_holding_a_chain_lasts_the_whole_chain_under_a_host() {
        let shared = Arc::new(Shared::hosted());
        shared.memory().chain(0, 0, 1);
        shared.memory().set_note(0, 2, BD, 0, ON);
        shared.memory().enter_measure(0, 0, 0, 0);
        shared.memory().enter_measure(0, 0, 1, 2);
        shared.select(Selection { mode: Mode::TrackPlay, ..Selection::default() });
        let (mut machine, hits, _) = machine(&shared);

        play_hosted(&mut machine, 8.0, 1);

        assert_eq!(times(&hits[0].lock().unwrap()), vec![0]);
    }

    #[test]
    fn start_and_stop_do_nothing_while_following_the_host() {
        let shared = Shared::hosted();

        shared.start();
        assert!(!shared.running());
        shared.set_running(true);
        shared.stop_continue();
        assert!(shared.running());
    }
}
