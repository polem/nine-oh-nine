//! Rhythm memory as the Owner's Manual describes it (p.12, 17, 39): two banks, each holding three pattern
//! groups of 16 patterns and four tracks sharing 896 measures. Stored in atomics so the UI edits it while
//! the audio thread plays it.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering::Relaxed};

pub const BANKS: usize = 2;
pub const GROUPS: usize = 3;
pub const PATTERNS_PER_GROUP: usize = 16;
pub const PATTERNS: usize = GROUPS * PATTERNS_PER_GROUP;
pub const TRACKS: usize = 4;
pub const MEASURES: usize = 896;
pub const INSTRUMENTS: usize = 11;
/// Lane of a pattern holding the total accent (Accent A, p.25).
pub const TOTAL_ACCENT: usize = INSTRUMENTS;
/// Instruments with a weak and a strong state (Accent B, p.25): BD, SD, LT, MT, HT and closed hi-hat.
pub const ACCENTABLE: [usize; 6] = [0, 1, 2, 3, 4, 7];
/// Instruments with a flam state (p.26): BD, SD, LT, MT, HT.
pub const FLAMMABLE: usize = 5;

/// Steps per beat (p.24); the SCALE button cycles in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Sixteenth,
    ThirtySecond,
    EighthTriplet,
    SixteenthTriplet,
}

impl Scale {
    const ALL: [Scale; 4] = [Scale::Sixteenth, Scale::ThirtySecond, Scale::EighthTriplet, Scale::SixteenthTriplet];

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % 4]
    }

    /// p.24: changing scale sets the last step to 16, or 12 for the triplet scales.
    pub fn default_last_step(self) -> usize {
        match self {
            Scale::Sixteenth | Scale::ThirtySecond => 16,
            Scale::EighthTriplet | Scale::SixteenthTriplet => 12,
        }
    }
}

/// Per-pattern settings; CLEAR leaves them in place (p.37).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub last_step: usize,
    pub scale: Scale,
    /// Main key 1..=7 (p.26).
    pub shuffle: usize,
    /// Flam level 0..=7, set with main keys 9..=16, or 7 with key 8 (p.26).
    pub flam: usize,
    /// Chained to the next pattern of its group (p.28).
    pub chained: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { last_step: 16, scale: Scale::Sixteenth, shuffle: 1, flam: 0, chained: false }
    }
}

impl Settings {
    fn pack(self) -> u32 {
        (self.last_step as u32 - 1)
            | (self.scale as u32) << 4
            | (self.shuffle as u32 - 1) << 6
            | (self.flam as u32) << 9
            | (self.chained as u32) << 12
    }

    fn unpack(bits: u32) -> Self {
        Self {
            last_step: (bits & 15) as usize + 1,
            scale: Scale::ALL[(bits >> 4 & 3) as usize],
            shuffle: ((bits >> 6 & 7) as usize + 1).min(7),
            flam: (bits >> 9 & 7) as usize,
            chained: bits >> 12 & 1 != 0,
        }
    }
}

/// One step of one instrument lane. A note is weak, strong with `accent`, or a flam with `flam`; for
/// BD..HT these are the firmware's 2-bit states 10, 01 and 11.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub on: bool,
    pub accent: bool,
    pub flam: bool,
}

/// A lane packs three 16-bit step masks: notes, instrument accents and flams.
const ACCENT_SHIFT: u32 = 16;
const FLAM_SHIFT: u32 = 32;

fn lane_note(lane: u64, step: usize) -> Note {
    Note {
        on: lane >> step & 1 != 0,
        accent: lane >> (ACCENT_SHIFT as usize + step) & 1 != 0,
        flam: lane >> (FLAM_SHIFT as usize + step) & 1 != 0,
    }
}

fn lane_with(lane: u64, step: usize, note: Note) -> u64 {
    let mask = (1u64 | 1 << ACCENT_SHIFT | 1 << FLAM_SHIFT) << step;
    let bits = (note.on as u64 | (note.accent as u64) << ACCENT_SHIFT | (note.flam as u64) << FLAM_SHIFT) << step;
    lane & !mask | bits
}

struct Pattern {
    lanes: [AtomicU64; INSTRUMENTS + 1],
    settings: AtomicU32,
}

impl Default for Pattern {
    fn default() -> Self {
        Self { lanes: Default::default(), settings: AtomicU32::new(Settings::default().pack()) }
    }
}

struct Track {
    measures: Box<[AtomicU8]>,
    len: AtomicU16,
    /// Tempo memory (p.32), f32 bits; 0 when none is stored.
    tempo: AtomicU32,
}

impl Default for Track {
    fn default() -> Self {
        Self { measures: (0..MEASURES).map(|_| AtomicU8::new(0)).collect(), len: AtomicU16::new(0), tempo: AtomicU32::new(0) }
    }
}

/// A pattern address within a bank: group * 16 + number.
pub type PatternId = usize;

pub struct Memory {
    patterns: Box<[Pattern]>,
    tracks: Box<[Track]>,
    dirty: AtomicBool,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            patterns: (0..BANKS * PATTERNS).map(|_| Pattern::default()).collect(),
            tracks: (0..BANKS * TRACKS).map(|_| Track::default()).collect(),
            dirty: AtomicBool::new(false),
        }
    }
}

const MAGIC: &[u8; 8] = b"TR909M01";

impl Memory {
    fn pattern(&self, bank: usize, id: PatternId) -> &Pattern {
        &self.patterns[bank * PATTERNS + id]
    }

    fn track(&self, bank: usize, track: usize) -> &Track {
        &self.tracks[bank * TRACKS + track]
    }

    fn touch(&self) {
        self.dirty.store(true, Relaxed);
    }

    /// True once after any change; the UI saves on it.
    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Relaxed)
    }

    pub fn note(&self, bank: usize, id: PatternId, lane: usize, step: usize) -> Note {
        lane_note(self.pattern(bank, id).lanes[lane].load(Relaxed), step)
    }

    pub fn set_note(&self, bank: usize, id: PatternId, lane: usize, step: usize, note: Note) {
        let cell = &self.pattern(bank, id).lanes[lane];
        let _ = cell.try_update(Relaxed, Relaxed, |l| Some(lane_with(l, step, note)));
        self.touch();
    }

    pub fn clear_lane(&self, bank: usize, id: PatternId, lane: usize) {
        self.pattern(bank, id).lanes[lane].store(0, Relaxed);
        self.touch();
    }

    pub fn settings(&self, bank: usize, id: PatternId) -> Settings {
        Settings::unpack(self.pattern(bank, id).settings.load(Relaxed))
    }

    pub fn set_settings(&self, bank: usize, id: PatternId, settings: Settings) {
        self.pattern(bank, id).settings.store(settings.pack(), Relaxed);
        self.touch();
    }

    /// CLEAR + main key (p.9): erases the notes and releases the pattern from its chain (p.28).
    pub fn clear_pattern(&self, bank: usize, id: PatternId) {
        for lane in 0..=INSTRUMENTS {
            self.clear_lane(bank, id, lane);
        }
        self.unchain(bank, id);
    }

    /// Copies notes and settings, leaving the destination's chain link (p.27).
    pub fn copy_pattern(&self, from: (usize, PatternId), to: (usize, PatternId)) {
        let (source, target) = (self.pattern(from.0, from.1), self.pattern(to.0, to.1));
        for (s, t) in source.lanes.iter().zip(&target.lanes) {
            t.store(s.load(Relaxed), Relaxed);
        }
        let chained = self.settings(to.0, to.1).chained;
        self.set_settings(to.0, to.1, Settings { chained, ..self.settings(from.0, from.1) });
    }

    /// Chains `first..=last` of one group (p.28).
    pub fn chain(&self, bank: usize, first: PatternId, last: PatternId) {
        if first / PATTERNS_PER_GROUP != last / PATTERNS_PER_GROUP {
            return;
        }
        for id in first..last {
            self.set_settings(bank, id, Settings { chained: true, ..self.settings(bank, id) });
        }
    }

    pub fn unchain(&self, bank: usize, id: PatternId) {
        self.set_settings(bank, id, Settings { chained: false, ..self.settings(bank, id) });
        if id % PATTERNS_PER_GROUP != 0 {
            self.set_settings(bank, id - 1, Settings { chained: false, ..self.settings(bank, id - 1) });
        }
    }

    /// The chain holding `id`, as its first and last pattern.
    pub fn chain_of(&self, bank: usize, id: PatternId) -> (PatternId, PatternId) {
        let mut first = id;
        while first % PATTERNS_PER_GROUP != 0 && self.settings(bank, first - 1).chained {
            first -= 1;
        }
        let mut last = id;
        while self.settings(bank, last).chained && (last + 1) % PATTERNS_PER_GROUP != 0 {
            last += 1;
        }
        (first, last)
    }

    pub fn track_len(&self, bank: usize, track: usize) -> usize {
        self.track(bank, track).len.load(Relaxed) as usize
    }

    pub fn measure(&self, bank: usize, track: usize, measure: usize) -> PatternId {
        self.track(bank, track).measures[measure].load(Relaxed) as PatternId
    }

    /// Measures left in the bank (AVAILABLE MEAS, p.17).
    pub fn available(&self, bank: usize) -> usize {
        MEASURES - (0..TRACKS).map(|t| self.track_len(bank, t)).sum::<usize>()
    }

    fn set_measures(&self, bank: usize, track: usize, measures: &[PatternId]) {
        let cells = self.track(bank, track);
        for (cell, &id) in cells.measures.iter().zip(measures) {
            cell.store(id as u8, Relaxed);
        }
        cells.len.store(measures.len() as u16, Relaxed);
        self.touch();
    }

    fn measures(&self, bank: usize, track: usize) -> Vec<PatternId> {
        (0..self.track_len(bank, track)).map(|m| self.measure(bank, track, m)).collect()
    }

    /// ENTER in track write (p.15–16): replaces `measure`, or appends when it is one past the end.
    /// False when the bank is full.
    pub fn enter_measure(&self, bank: usize, track: usize, measure: usize, id: PatternId) -> bool {
        let mut measures = self.measures(bank, track);
        if measure < measures.len() {
            measures[measure] = id;
        } else if measure == measures.len() && self.available(bank) > 0 {
            measures.push(id);
        } else {
            return false;
        }
        self.set_measures(bank, track, &measures);
        true
    }

    /// INS (p.30): inserts `id` before `measure`.
    pub fn insert_measure(&self, bank: usize, track: usize, measure: usize, id: PatternId) -> bool {
        let mut measures = self.measures(bank, track);
        if measure > measures.len() || self.available(bank) == 0 {
            return false;
        }
        measures.insert(measure, id);
        self.set_measures(bank, track, &measures);
        true
    }

    /// DEL (p.28): deletes `first..=last`, clamped to the track.
    pub fn delete_measures(&self, bank: usize, track: usize, first: usize, last: usize) {
        let mut measures = self.measures(bank, track);
        if first < measures.len() {
            measures.drain(first..=last.min(measures.len() - 1));
            self.set_measures(bank, track, &measures);
        }
    }

    /// COPY (p.31): inserts a copy of `first..=last` before `at`; refused into the middle of the series
    /// or past the bank's capacity.
    pub fn copy_measures(&self, bank: usize, track: usize, first: usize, last: usize, at: usize) -> bool {
        let mut measures = self.measures(bank, track);
        if last < first || last >= measures.len() || at > measures.len() || (at > first && at <= last) {
            return false;
        }
        let series: Vec<_> = measures[first..=last].to_vec();
        if series.len() > self.available(bank) {
            return false;
        }
        measures.splice(at..at, series);
        self.set_measures(bank, track, &measures);
        true
    }

    pub fn track_tempo(&self, bank: usize, track: usize) -> Option<f32> {
        Some(f32::from_bits(self.track(bank, track).tempo.load(Relaxed))).filter(|&t| t > 0.0)
    }

    pub fn set_track_tempo(&self, bank: usize, track: usize, bpm: f32) {
        self.track(bank, track).tempo.store(bpm.to_bits(), Relaxed);
        self.touch();
    }

    /// The battery-backed contents as bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        for pattern in &self.patterns {
            for lane in &pattern.lanes {
                bytes.extend(lane.load(Relaxed).to_le_bytes());
            }
            bytes.extend(pattern.settings.load(Relaxed).to_le_bytes());
        }
        for track in &self.tracks {
            let len = track.len.load(Relaxed);
            bytes.extend(len.to_le_bytes());
            bytes.extend(track.tempo.load(Relaxed).to_le_bytes());
            bytes.extend(track.measures[..len as usize].iter().map(|m| m.load(Relaxed)));
        }
        bytes
    }

    /// Loads what [`Memory::to_bytes`] wrote; `None` on a foreign or truncated file.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(MAGIC.as_slice())?;
        let mut take = |n: usize| -> Option<&[u8]> {
            let (head, tail) = rest.split_at_checked(n)?;
            rest = tail;
            Some(head)
        };
        let memory = Self::default();
        for pattern in &memory.patterns {
            for lane in &pattern.lanes {
                lane.store(u64::from_le_bytes(take(8)?.try_into().ok()?), Relaxed);
            }
            pattern.settings.store(u32::from_le_bytes(take(4)?.try_into().ok()?), Relaxed);
        }
        for track in &memory.tracks {
            let len = u16::from_le_bytes(take(2)?.try_into().ok()?);
            track.tempo.store(u32::from_le_bytes(take(4)?.try_into().ok()?), Relaxed);
            for (cell, &m) in track.measures.iter().zip(take(len.min(MEASURES as u16) as usize)?) {
                cell.store(m.min(PATTERNS as u8 - 1), Relaxed);
            }
            track.len.store(len.min(MEASURES as u16), Relaxed);
        }
        Some(memory)
    }

    /// Takes over the contents of `other`, in place.
    pub fn restore(&self, other: &Self) {
        for (to, from) in self.patterns.iter().zip(&other.patterns) {
            for (to, from) in to.lanes.iter().zip(&from.lanes) {
                to.store(from.load(Relaxed), Relaxed);
            }
            to.settings.store(from.settings.load(Relaxed), Relaxed);
        }
        for (to, from) in self.tracks.iter().zip(&other.tracks) {
            for (to, from) in to.measures.iter().zip(&from.measures) {
                to.store(from.load(Relaxed), Relaxed);
            }
            to.len.store(from.len.load(Relaxed), Relaxed);
            to.tempo.store(from.tempo.load(Relaxed), Relaxed);
        }
        self.touch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Note = Note { on: true, accent: false, flam: false };

    #[test]
    fn memory_round_trips_through_bytes() {
        let memory = Memory::default();
        memory.set_note(1, 20, 3, 7, Note { on: true, accent: false, flam: true });
        memory.set_settings(1, 20, Settings { last_step: 12, scale: Scale::EighthTriplet, shuffle: 5, flam: 7, chained: true });
        memory.enter_measure(1, 2, 0, 20);
        memory.set_track_tempo(1, 2, 133.0);

        let loaded = Memory::from_bytes(&memory.to_bytes()).unwrap();

        assert_eq!(loaded.to_bytes(), memory.to_bytes());
        assert_eq!(loaded.note(1, 20, 3, 7), Note { on: true, accent: false, flam: true });
    }

    #[test]
    fn clearing_a_pattern_keeps_its_settings_and_releases_its_chain() {
        let memory = Memory::default();
        memory.set_settings(0, 3, Settings { last_step: 9, ..Settings::default() });
        memory.chain(0, 2, 4);
        memory.set_note(0, 3, 0, 0, ON);

        memory.clear_pattern(0, 3);

        assert_eq!(memory.note(0, 3, 0, 0), Note { on: false, accent: false, flam: false });
        assert_eq!(memory.settings(0, 3).last_step, 9);
        assert_eq!(memory.chain_of(0, 2), (2, 2));
        assert_eq!(memory.chain_of(0, 4), (4, 4));
    }

    #[test]
    fn releasing_a_pattern_splits_its_chain() {
        let memory = Memory::default();
        memory.chain(0, 6, 9);

        memory.unchain(0, 7);

        assert_eq!(memory.chain_of(0, 6), (6, 6));
        assert_eq!(memory.chain_of(0, 8), (8, 9));
    }

    #[test]
    fn the_four_tracks_of_a_bank_share_896_measures() {
        let memory = Memory::default();
        for m in 0..MEASURES - 1 {
            memory.enter_measure(0, m % 4, m / 4, 0);
        }

        assert!(memory.enter_measure(0, 3, memory.track_len(0, 3), 0));
        assert!(!memory.enter_measure(0, 0, memory.track_len(0, 0), 0));
        assert_eq!(memory.available(1), MEASURES);
    }

    #[test]
    fn track_edits_insert_delete_and_copy_measures() {
        let memory = Memory::default();
        for (m, id) in [0, 1, 2, 3].into_iter().enumerate() {
            memory.enter_measure(0, 0, m, id);
        }

        memory.insert_measure(0, 0, 1, 9);
        memory.delete_measures(0, 0, 3, 3);
        memory.copy_measures(0, 0, 0, 1, 4);

        assert_eq!(memory.measures(0, 0), vec![0, 9, 1, 3, 0, 9]);
        assert!(!memory.copy_measures(0, 0, 1, 3, 2), "copy into the middle of the series");
    }
}
