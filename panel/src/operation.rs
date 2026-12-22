//! What each front-panel key does in each mode, after the TR-909 Owner's Manual. A mouse holds one key at
//! a time, so the keys the manual holds down (SHIFT, CLEAR, LAST STEP, SHUFFLE/FLAM, INSTRUMENT SELECT,
//! TEMPO) latch until their combination completes. Keys clicked with the keyboard's shift down stay held
//! until it is released.

use std::sync::Arc;

use tr909::machine::{Mode, Selection, Shared};
use tr909::memory::{ACCENTABLE, FLAMMABLE, GROUPS, Note, PATTERNS_PER_GROUP, PatternId, Scale, TOTAL_ACCENT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Main(usize),
    Pattern(usize),
    Track(usize),
    ExtInst,
    TempoStep,
    BackTap,
    FwdBankI,
    AvailableBankII,
    CycleGuide,
    TapeSync,
    LastStep,
    Scale,
    ShuffleFlam,
    Clear,
    InstrumentSelect,
    Shift,
    Start,
    StopCont,
    Enter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Led {
    Off,
    Dim,
    On,
}

/// Instrument lane written by each main key (p.7): 13 and 14 are both the closed hi-hat.
const KEY_INSTRUMENT: [usize; 16] = [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 6, 7, 7, 9, 10];
const CLOSED_HI_HAT: usize = 7;
const OPEN_HI_HAT: usize = 8;
const COPY: usize = 10;
const INS: usize = 11;
const DEL: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    Shift,
    Clear,
    LastStep,
    ShuffleFlam,
    InstrumentSelect,
    Tempo,
}

/// A SHIFT sequence awaiting ENTER (p.16–18, 27–31).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Measure(Option<usize>),
    LastMeasure,
    Delete { last: Option<usize>, to_end: bool },
    Insert,
    CopyMeasures { first: Option<usize>, digits: Option<usize> },
    CopyPattern { bank: Option<usize>, group: Option<usize>, number: Option<usize> },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Show {
    Normal,
    Available,
    Refused,
}

pub struct Operator {
    pub(crate) shared: Arc<Shared>,
    hold: Option<Hold>,
    entry: Option<Entry>,
    held_key: Option<usize>,
    sustaining: bool,
    instrument: usize,
    flam_write: bool,
    group: usize,
    number: usize,
    /// Track write: measure under edit, and whether a pattern was picked since it was recalled (p.16).
    cursor: usize,
    picked: bool,
    /// Pattern-play keys just pressed, for ENTER to chain or release them (p.28).
    last_keys: Option<(PatternId, PatternId)>,
    show: Show,
}

fn digit(key: usize) -> Option<usize> {
    (key < 10).then_some((key + 1) % 10)
}

fn append(number: Option<usize>, key: usize) -> Option<usize> {
    digit(key).map(|d| (number.unwrap_or(0) * 10 + d) % 1000).or(number)
}

impl Operator {
    pub fn new(shared: Arc<Shared>) -> Self {
        let selection = shared.selection();
        Self {
            shared,
            hold: None,
            entry: None,
            held_key: None,
            sustaining: false,
            instrument: 0,
            flam_write: false,
            group: selection.first / PATTERNS_PER_GROUP,
            number: selection.first % PATTERNS_PER_GROUP,
            cursor: 0,
            picked: false,
            last_keys: None,
            show: Show::Normal,
        }
    }

    fn selection(&self) -> Selection {
        self.shared.selection()
    }

    pub fn mode(&self) -> Mode {
        self.selection().mode
    }

    fn writes_steps(&self) -> bool {
        self.mode() == Mode::PatternWrite && self.shared.running() && !self.shared.tap_write()
    }

    fn pattern(&self) -> PatternId {
        self.group * PATTERNS_PER_GROUP + self.number
    }

    fn select(&self, mode: Mode, first: PatternId, last: PatternId) {
        self.shared.select(Selection { mode, first, last, ..self.selection() });
    }

    /// Selecting a pattern of a chain plays the whole chain, except while writing it (p.28).
    fn select_patterns(&mut self, mode: Mode, first: PatternId, last: PatternId) {
        let bank = self.selection().bank;
        let memory = self.shared.memory();
        let (first, last) = if mode == Mode::PatternWrite {
            (first, first)
        } else {
            (memory.chain_of(bank, first.min(last)).0, memory.chain_of(bank, first.max(last)).1)
        };
        self.select(mode, first, last);
    }

    fn track_len(&self) -> usize {
        let s = self.selection();
        self.shared.memory().track_len(s.bank, s.track)
    }

    pub fn press(&mut self, key: Key, hold_key: bool) {
        let hold = self.hold;
        self.sustaining |= hold_key;
        self.show = Show::Normal;
        if !matches!(key, Key::Main(_) | Key::Enter) {
            self.last_keys = None;
        }
        match key {
            Key::Shift => self.toggle(Hold::Shift),
            Key::Clear => self.toggle(Hold::Clear),
            Key::LastStep => self.toggle(Hold::LastStep),
            Key::ShuffleFlam => self.toggle(Hold::ShuffleFlam),
            Key::InstrumentSelect => self.toggle(Hold::InstrumentSelect),
            Key::Main(key) => self.main_key(key, hold_key),
            Key::Pattern(group) => self.pattern_key(group),
            Key::Track(track) => self.track_key(track),
            Key::Enter => self.enter(),
            Key::Start => self.shared.start(),
            Key::StopCont => self.shared.stop_continue(),
            Key::Scale => self.next_scale(),
            Key::TempoStep => self.shifted(|this| this.shared.set_tap_write(false), |this| this.toggle(Hold::Tempo)),
            Key::BackTap => self.shifted(|this| this.shared.set_tap_write(true), |this| this.move_cursor(-1)),
            Key::FwdBankI => self.shifted(|this| this.bank(0), |this| this.move_cursor(1)),
            Key::AvailableBankII => self.shifted(|this| this.bank(1), |this| this.show = Show::Available),
            Key::CycleGuide => self.shifted(Self::last_measure, Self::cycle_guide),
            Key::TapeSync => self.shifted(|this| this.shared.next_tempo_mode(), |this| this.hold = None),
            Key::ExtInst => self.hold = None,
        }
        if hold_key && !matches!(key, Key::Pattern(_) | Key::Track(_)) {
            self.hold = self.hold.or(hold);
        }
    }

    /// Lets go of the keys held by the keyboard's shift; a SHIFT sequence stays open for its ENTER.
    pub fn release(&mut self) {
        if !std::mem::take(&mut self.sustaining) {
            return;
        }
        self.held_key = None;
        if self.entry.is_none() {
            self.hold = None;
        }
    }

    fn toggle(&mut self, hold: Hold) {
        self.hold = if self.hold == Some(hold) { None } else { Some(hold) };
        if hold == Hold::Shift {
            self.entry = None;
        }
    }

    fn shifted(&mut self, with_shift: impl FnOnce(&mut Self), plain: impl FnOnce(&mut Self)) {
        if self.hold == Some(Hold::Shift) {
            with_shift(self);
            if self.entry.is_none() {
                self.hold = None;
            }
        } else {
            plain(self);
        }
    }

    fn main_key(&mut self, key: usize, hold_key: bool) {
        let held = self.held_key;
        if hold_key && self.hold.is_none() && held.is_none() && !self.writes_steps() {
            self.held_key = Some(key);
            return;
        }
        self.held_key = match self.hold {
            _ if !hold_key => None,
            Some(_) => Some(key),
            None => held,
        };
        match self.hold {
            Some(Hold::Shift) => self.shift_main(key),
            Some(Hold::InstrumentSelect) => {
                self.instrument = match held {
                    Some(h) if h.min(key) == 12 && h.max(key) == 13 => OPEN_HI_HAT,
                    _ => KEY_INSTRUMENT[key],
                };
                self.flam_write = held.is_some_and(|h| h != key && h / 2 == key / 2 && KEY_INSTRUMENT[key] < FLAMMABLE);
                self.hold = None;
            }
            Some(Hold::LastStep) => self.edit_settings(|s| s.last_step = key + 1),
            Some(Hold::ShuffleFlam) if self.mode() == Mode::TrackPlay => {
                self.shared.set_midi_channel(key as u8);
                self.hold = None;
            }
            Some(Hold::ShuffleFlam) => match key {
                0..7 => self.edit_settings(|s| s.shuffle = key + 1),
                7 => self.edit_settings(|s| s.flam = 7),
                _ => self.edit_settings(|s| s.flam = key - 8),
            },
            Some(Hold::Clear) => {
                let s = self.selection();
                if s.mode == Mode::PatternWrite && self.shared.running() {
                    self.shared.memory().clear_lane(s.bank, s.first, KEY_INSTRUMENT[key]);
                } else if s.mode == Mode::PatternWrite {
                    self.number = key;
                    self.shared.memory().clear_pattern(s.bank, self.pattern());
                    self.select(Mode::PatternWrite, self.pattern(), self.pattern());
                }
                self.hold = None;
            }
            Some(Hold::Tempo) | None => self.plain_main(key, held),
        }
    }

    fn plain_main(&mut self, key: usize, held: Option<usize>) {
        let mode = self.mode();
        let running = self.shared.running();
        match mode {
            _ if self.writes_steps() => self.write_step(key),
            Mode::PatternWrite if running => self.tap(key, held),
            Mode::TrackPlay => self.tap(key, held),
            Mode::PatternPlay | Mode::PatternWrite | Mode::TrackWrite => {
                let base = self.group * PATTERNS_PER_GROUP;
                let first = base + held.unwrap_or(key).min(key);
                let last = base + held.unwrap_or(key).max(key);
                self.number = key;
                self.picked = true;
                self.last_keys = Some((first, last));
                self.select_patterns(mode, first, last);
            }
        }
    }

    /// Manual play and tap write (p.7, 14): the left key of an accentable voice sounds accented.
    fn tap(&self, key: usize, held: Option<usize>) {
        let open = held.is_some_and(|h| h.min(key) == 12 && h.max(key) == 13);
        let lane = if open { OPEN_HI_HAT } else { KEY_INSTRUMENT[key] };
        let accent = !open && key % 2 == 0 && ACCENTABLE.contains(&lane);
        self.shared.hit(lane, accent);
    }

    /// Step write (p.10, 25–26): accentable voices cycle off, weak, strong; a flam toggles, replacing a
    /// weak or strong note; others toggle.
    fn write_step(&self, step: usize) {
        let s = self.selection();
        let memory = self.shared.memory();
        let note = memory.note(s.bank, s.first, self.instrument, step);
        let off = Note { on: false, accent: false, flam: false };
        let next = if self.flam_write {
            if note.flam { off } else { Note { on: true, accent: false, flam: true } }
        } else if !ACCENTABLE.contains(&self.instrument) {
            Note { on: !note.on, ..off }
        } else if !note.on || note.flam {
            Note { on: true, ..off }
        } else if !note.accent {
            Note { on: true, accent: true, flam: false }
        } else {
            off
        };
        memory.set_note(s.bank, s.first, self.instrument, step, next);
    }

    fn edit_settings(&mut self, change: impl FnOnce(&mut tr909::memory::Settings)) {
        let s = self.selection();
        if s.mode == Mode::PatternWrite {
            let mut settings = self.shared.memory().settings(s.bank, s.first);
            change(&mut settings);
            self.shared.memory().set_settings(s.bank, s.first, settings);
        }
        self.hold = None;
    }

    fn next_scale(&mut self) {
        self.edit_settings(|s| {
            s.scale = s.scale.next();
            s.last_step = s.scale.default_last_step();
        });
    }

    fn shift_main(&mut self, key: usize) {
        let mode = self.mode();
        self.entry = Some(match (self.entry, key) {
            (None, COPY) if mode == Mode::PatternWrite => Entry::CopyPattern { bank: None, group: None, number: None },
            (None, COPY) => Entry::CopyMeasures { first: None, digits: None },
            (None, INS) => Entry::Insert,
            (None, DEL) => Entry::Delete { last: None, to_end: false },
            (None, _) => Entry::Measure(append(None, key)),
            (Some(Entry::Measure(n)), _) => Entry::Measure(append(n, key)),
            (Some(Entry::Delete { last, to_end }), _) => Entry::Delete { last: append(last, key), to_end },
            (Some(Entry::CopyMeasures { first, digits }), _) => Entry::CopyMeasures { first, digits: append(digits, key) },
            (Some(Entry::CopyPattern { bank, group, .. }), _) => Entry::CopyPattern { bank, group, number: Some(key) },
            (Some(entry), _) => entry,
        });
    }

    fn pattern_key(&mut self, group: usize) {
        if let Some(Entry::CopyPattern { bank, number, .. }) = self.entry {
            self.entry = Some(Entry::CopyPattern { bank, group: Some(group), number });
            return;
        }
        let mode = match (self.hold, self.mode()) {
            (Some(Hold::Shift), _) => Mode::PatternWrite,
            (_, Mode::TrackWrite) => Mode::TrackWrite,
            (_, Mode::PatternWrite) if !self.shared.running() => Mode::PatternWrite,
            _ => Mode::PatternPlay,
        };
        self.hold = None;
        self.group = group.min(GROUPS - 1);
        self.picked = true;
        self.select_patterns(mode, self.pattern(), self.pattern());
    }

    fn track_key(&mut self, track: usize) {
        let mode = if self.hold == Some(Hold::Shift) { Mode::TrackWrite } else { Mode::TrackPlay };
        let bank = self.selection().bank;
        if self.hold == Some(Hold::Tempo)
            && let Some(bpm) = self.shared.memory().track_tempo(bank, track)
        {
            self.shared.set_tempo(bpm);
        }
        self.hold = None;
        self.shared.select(Selection { mode, track, ..self.selection() });
        self.cursor = 0;
        if mode == Mode::TrackWrite {
            self.recall();
        }
    }

    /// BANK I/II, only from a track mode (p.13).
    fn bank(&mut self, bank: usize) {
        if let Some(Entry::CopyPattern { group, number, .. }) = self.entry {
            self.entry = Some(Entry::CopyPattern { bank: Some(bank), group, number });
        } else if matches!(self.mode(), Mode::TrackPlay | Mode::TrackWrite) {
            self.shared.select(Selection { bank, ..self.selection() });
        }
    }

    fn last_measure(&mut self) {
        self.entry = match self.entry {
            Some(Entry::Delete { last, .. }) => Some(Entry::Delete { last, to_end: true }),
            _ => Some(Entry::LastMeasure),
        };
    }

    fn cycle_guide(&mut self) {
        match self.mode() {
            Mode::PatternWrite => self.shared.set_guide(!self.shared.guide()),
            _ => self.shared.set_cycle(!self.shared.cycle()),
        }
    }

    /// FWD/BACK in track write; the recalled measure's pattern lights and plays (p.16).
    fn move_cursor(&mut self, by: isize) {
        if self.mode() == Mode::TrackWrite {
            self.cursor = self.cursor.saturating_add_signed(by).min(self.track_len());
            self.recall();
        }
    }

    fn recall(&mut self) {
        let s = self.selection();
        if self.cursor < self.track_len() {
            let id = self.shared.memory().measure(s.bank, s.track, self.cursor);
            self.group = id / PATTERNS_PER_GROUP;
            self.number = id % PATTERNS_PER_GROUP;
            self.select_patterns(Mode::TrackWrite, id, id);
        }
        self.picked = false;
    }

    fn enter(&mut self) {
        let s = self.selection();
        let memory = self.shared.memory();
        match (self.hold, self.entry.take()) {
            (Some(Hold::InstrumentSelect), _) => self.instrument = TOTAL_ACCENT,
            (Some(Hold::Tempo), _) => {
                if matches!(s.mode, Mode::TrackPlay | Mode::TrackWrite) {
                    memory.set_track_tempo(s.bank, s.track, self.shared.tempo());
                }
            }
            (_, Some(Entry::Measure(Some(n)))) => {
                let measure = n.max(1) - 1;
                match s.mode {
                    Mode::TrackPlay => self.shared.jump_to(measure),
                    _ => {
                        self.cursor = measure.min(self.track_len());
                        self.recall();
                    }
                }
            }
            (_, Some(Entry::LastMeasure)) => {
                self.cursor = self.track_len().saturating_sub(1);
                self.recall();
            }
            (_, Some(Entry::Delete { last, to_end })) => {
                let last = if to_end { usize::MAX } else { last.map_or(self.cursor, |n| n.max(1) - 1) };
                memory.delete_measures(s.bank, s.track, self.cursor, last);
                self.cursor = self.cursor.min(self.track_len());
                self.recall();
            }
            (_, Some(Entry::Insert)) => {
                let mut at = self.cursor;
                let mut id = s.first;
                while id <= s.last && memory.insert_measure(s.bank, s.track, at, id) {
                    at += 1;
                    id = memory.chain_of(s.bank, id).1 + 1;
                }
            }
            (_, Some(Entry::CopyMeasures { first: None, digits })) => {
                self.entry = Some(Entry::CopyMeasures { first: Some(digits.map_or(self.cursor, |n| n.max(1) - 1)), digits: None });
                return;
            }
            (_, Some(Entry::CopyMeasures { first: Some(first), digits })) => {
                let last = digits.map_or(first, |n| n.max(1) - 1);
                if !memory.copy_measures(s.bank, s.track, first, last, self.cursor) {
                    self.show = Show::Refused;
                }
            }
            (_, Some(Entry::CopyPattern { bank, group: Some(group), number: Some(number) })) => {
                let from = (bank.unwrap_or(s.bank), group * PATTERNS_PER_GROUP + number);
                memory.copy_pattern(from, (s.bank, s.first));
            }
            (_, Some(_)) => {}
            (_, None) => match s.mode {
                Mode::TrackWrite => self.enter_measure(),
                Mode::PatternWrite => {
                    if let Some((first, last)) = self.last_keys.take() {
                        if first == last {
                            memory.unchain(s.bank, first);
                        } else {
                            memory.chain(s.bank, first, last);
                        }
                    }
                }
                Mode::PatternPlay | Mode::TrackPlay => {}
            },
        }
        self.hold = None;
    }

    /// ENTER in track write writes the picked pattern into the measure, or appends it, then moves on;
    /// without a newly picked pattern it only moves on, like FWD (p.15–16).
    fn enter_measure(&mut self) {
        let s = self.selection();
        let at_end = self.cursor >= self.track_len();
        if (self.picked || at_end) && !self.shared.memory().enter_measure(s.bank, s.track, self.cursor, s.first) {
            return;
        }
        self.cursor += 1;
        self.recall();
    }

    pub fn held(&self) -> Option<Key> {
        self.hold.map(|hold| match hold {
            Hold::Shift => Key::Shift,
            Hold::Clear => Key::Clear,
            Hold::LastStep => Key::LastStep,
            Hold::ShuffleFlam => Key::ShuffleFlam,
            Hold::InstrumentSelect => Key::InstrumentSelect,
            Hold::Tempo => Key::TempoStep,
        })
    }

    /// The pair of main keys printed with the selected instrument; none for total accent.
    pub fn instrument_group(&self) -> Option<usize> {
        let printed = if self.instrument == OPEN_HI_HAT { CLOSED_HI_HAT } else { self.instrument };
        KEY_INSTRUMENT.iter().position(|&lane| lane == printed).map(|key| key / 2)
    }

    pub fn scale(&self) -> Scale {
        let s = self.selection();
        self.shared.memory().settings(s.bank, s.first).scale
    }

    /// The MEAS/TEMPO window: tempo in pattern modes, the measure in track modes (p.17–18), digits
    /// while a measure number is keyed in, and measures left after AVAILABLE MEAS (p.17).
    pub fn display(&self) -> String {
        let s = self.selection();
        let memory = self.shared.memory();
        let keyed = match self.entry {
            Some(Entry::Measure(n)) => n,
            Some(Entry::Delete { last, .. }) => last,
            Some(Entry::CopyMeasures { digits, .. }) => digits,
            _ => None,
        };
        let value = match (self.show, keyed) {
            (Show::Refused, _) => return "000".into(),
            (Show::Available, _) => memory.available(s.bank),
            (_, Some(n)) => n,
            _ if self.hold == Some(Hold::Tempo) => self.shared.tempo().round() as usize,
            _ if self.hold == Some(Hold::ShuffleFlam) && s.mode == Mode::TrackPlay => self.midi_channel(),
            _ => match s.mode {
                Mode::PatternPlay | Mode::PatternWrite => self.shared.tempo().round() as usize,
                Mode::TrackPlay if self.track_len() == 0 => 0,
                Mode::TrackPlay => self.shared.measure() + 1,
                Mode::TrackWrite if self.cursor == self.track_len() && memory.available(s.bank) == 0 => 0,
                Mode::TrackWrite => self.cursor + 1,
            },
        };
        format!("{value:!>3}")
    }

    /// MIDI receive channel 1–16, or 0 for OMNI (Owner's Manual, Setting the MIDI Channel).
    fn midi_channel(&self) -> usize {
        if self.shared.midi_omni() { 0 } else { self.shared.midi_channel() as usize + 1 }
    }

    pub fn led(&self, key: Key) -> Led {
        let s = self.selection();
        let on = |lit: bool| if lit { Led::On } else { Led::Off };
        let holding = |hold| on(self.hold == Some(hold));
        match key {
            Key::Main(key) => self.main_led(key),
            Key::Pattern(group) => on(matches!(s.mode, Mode::PatternPlay | Mode::PatternWrite | Mode::TrackWrite) && group == self.group),
            Key::Track(track) => on(matches!(s.mode, Mode::TrackPlay | Mode::TrackWrite) && track == s.track),
            Key::TempoStep => holding(Hold::Tempo),
            Key::FwdBankI => on(s.bank == 0),
            Key::AvailableBankII => on(s.bank == 1 || self.show == Show::Available),
            Key::CycleGuide => on(if s.mode == Mode::PatternWrite { self.shared.guide() } else { self.shared.cycle() }),
            Key::Shift => holding(Hold::Shift),
            Key::Clear => holding(Hold::Clear),
            Key::LastStep => holding(Hold::LastStep),
            Key::ShuffleFlam => holding(Hold::ShuffleFlam),
            Key::InstrumentSelect => holding(Hold::InstrumentSelect),
            Key::Enter => on(self.instrument == TOTAL_ACCENT && s.mode == Mode::PatternWrite),
            Key::ExtInst | Key::TapeSync | Key::BackTap | Key::Scale | Key::Start | Key::StopCont => Led::Off,
        }
    }

    fn main_led(&self, key: usize) -> Led {
        let s = self.selection();
        let memory = self.shared.memory();
        let settings = memory.settings(s.bank, s.first);
        let running = self.shared.running();
        let chase = running && self.shared.playhead() == key;
        if self.held_key == Some(key) {
            return Led::On;
        }
        let state = match self.hold {
            Some(Hold::ShuffleFlam) => key + 1 == settings.shuffle || key == settings.flam + 8,
            Some(Hold::LastStep) => key + 1 == settings.last_step,
            Some(Hold::InstrumentSelect) => KEY_INSTRUMENT[key] == self.instrument,
            _ if s.mode == Mode::PatternWrite && running => {
                let note = memory.note(s.bank, s.first, self.instrument, key);
                return match (note.on != chase, note.accent || !ACCENTABLE.contains(&self.instrument)) {
                    (false, _) => Led::Off,
                    (true, true) => Led::On,
                    (true, false) => Led::Dim,
                };
            }
            _ if s.mode == Mode::TrackPlay => running && self.shared.playing() % PATTERNS_PER_GROUP == key,
            _ => {
                let id = self.group * PATTERNS_PER_GROUP + key;
                (s.first..=s.last).contains(&id)
            }
        };
        if state != chase { Led::On } else { Led::Off }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tr909::machine::TempoMode;

    fn operator() -> Operator {
        Operator::new(Arc::new(Shared::default()))
    }

    fn press(op: &mut Operator, keys: &[Key]) {
        keys.iter().for_each(|&k| op.press(k, false));
    }

    #[test]
    fn two_keys_in_pattern_play_select_a_block() {
        let mut op = operator();
        op.press(Key::Main(0), true);
        op.press(Key::Main(4), false);

        assert_eq!((op.selection().first, op.selection().last), (0, 4));
    }

    #[test]
    fn two_keys_and_enter_in_pattern_write_chain_the_patterns_between() {
        let mut op = operator();
        press(&mut op, &[Key::Shift, Key::Pattern(0)]);
        op.press(Key::Main(6), true);
        press(&mut op, &[Key::Main(9), Key::Enter]);

        assert_eq!(op.shared.memory().chain_of(0, 7), (6, 9));
    }

    #[test]
    fn shift_and_a_pattern_key_enter_pattern_write_and_main_keys_write_steps_when_running() {
        let mut op = operator();
        press(&mut op, &[Key::Shift, Key::Pattern(1), Key::Main(2)]);
        op.shared.set_running(true);
        press(&mut op, &[Key::Main(5), Key::Main(5)]);

        let s = op.selection();
        assert_eq!((s.mode, s.first), (Mode::PatternWrite, 18));
        assert_eq!(op.shared.memory().note(0, 18, 0, 5), Note { on: true, accent: true, flam: false });
    }

    #[test]
    fn both_keys_of_a_drum_under_instrument_select_write_flams() {
        let mut op = operator();
        press(&mut op, &[Key::Shift, Key::Pattern(0), Key::InstrumentSelect]);
        op.press(Key::Main(2), true);
        press(&mut op, &[Key::Main(3)]);
        op.shared.set_running(true);
        press(&mut op, &[Key::Main(0)]);

        assert_eq!(op.shared.memory().note(0, 0, 1, 0), Note { on: true, accent: false, flam: true });
    }

    #[test]
    fn a_held_instrument_select_takes_several_keys_until_released() {
        let mut op = operator();
        op.press(Key::InstrumentSelect, true);
        op.press(Key::Main(0), true);
        op.press(Key::Main(12), true);
        op.press(Key::Main(13), true);
        let while_held = op.led(Key::InstrumentSelect);
        op.release();

        assert_eq!((op.instrument, while_held, op.led(Key::InstrumentSelect)), (OPEN_HI_HAT, Led::On, Led::Off));
    }

    #[test]
    fn the_panel_marks_the_hi_hat_for_the_open_hi_hat_and_nothing_for_total_accent() {
        let mut op = operator();
        op.instrument = OPEN_HI_HAT;
        assert_eq!(op.instrument_group(), Some(6));

        op.instrument = TOTAL_ACCENT;
        assert_eq!(op.instrument_group(), None);
    }

    #[test]
    fn two_main_keys_clicked_while_holding_select_a_block() {
        let mut op = operator();
        op.press(Key::Main(0), true);
        op.press(Key::Main(4), true);

        assert_eq!((op.selection().first, op.selection().last), (0, 4));
    }

    #[test]
    fn steps_are_written_while_shift_is_still_held_after_entering_pattern_write() {
        let mut op = operator();
        op.shared.set_running(true);
        op.press(Key::Shift, true);
        op.press(Key::Pattern(0), true);
        op.press(Key::Main(5), true);

        assert_eq!(op.selection().mode, Mode::PatternWrite);
        assert!(op.shared.memory().note(0, 0, 0, 5).on);
    }

    #[test]
    fn releasing_keeps_a_key_latched_by_a_plain_click() {
        let mut op = operator();
        op.press(Key::InstrumentSelect, false);
        op.release();

        assert_eq!(op.led(Key::InstrumentSelect), Led::On);
    }

    #[test]
    fn a_second_press_in_flam_write_clears_the_flam() {
        let mut op = operator();
        press(&mut op, &[Key::Shift, Key::Pattern(0), Key::InstrumentSelect]);
        op.press(Key::Main(0), true);
        press(&mut op, &[Key::Main(1)]);
        op.shared.set_running(true);
        press(&mut op, &[Key::Main(3), Key::Main(3)]);

        assert_eq!(op.shared.memory().note(0, 0, 0, 3), Note { on: false, accent: false, flam: false });
    }

    #[test]
    fn shuffle_flam_with_key_8_sets_flam_7_like_key_16() {
        let mut op = operator();
        press(&mut op, &[Key::Shift, Key::Pattern(0), Key::ShuffleFlam, Key::Main(7)]);

        assert_eq!(op.shared.memory().settings(0, 0).flam, 7);
    }

    #[test]
    fn scale_resets_the_last_step_for_triplets() {
        let mut op = operator();
        press(&mut op, &[Key::Shift, Key::Pattern(0), Key::Scale, Key::Scale]);

        let settings = op.shared.memory().settings(0, 0);
        assert_eq!((settings.scale, settings.last_step), (Scale::EighthTriplet, 12));
    }

    #[test]
    fn track_write_enters_measures_and_shows_the_next_one() {
        let mut op = operator();
        press(&mut op, &[Key::Shift, Key::Track(1), Key::Main(3), Key::Enter, Key::Pattern(1), Key::Main(0), Key::Enter]);

        assert_eq!((op.shared.memory().measure(0, 1, 0), op.shared.memory().measure(0, 1, 1)), (3, 16));
        assert_eq!(op.display(), "!!3");
    }

    #[test]
    fn shuffle_flam_and_a_main_key_in_track_play_set_the_midi_channel_with_omni_off() {
        let mut op = operator();
        press(&mut op, &[Key::Track(0), Key::ShuffleFlam]);
        let omni = op.display();
        press(&mut op, &[Key::Main(3), Key::ShuffleFlam]);

        assert_eq!((omni, op.display()), ("!!0".into(), "!!4".into()));
    }

    #[test]
    fn shift_tempo_mode_cycles_int_midi_din() {
        let mut op = operator();
        press(&mut op, &[Key::Shift, Key::TapeSync, Key::Shift, Key::TapeSync]);

        assert_eq!(op.shared.tempo_mode(), TempoMode::Din);
    }

    #[test]
    fn in_a_plugin_shift_tempo_mode_switches_between_the_host_and_internal() {
        let mut op = Operator::new(Arc::new(Shared::hosted()));
        press(&mut op, &[Key::Shift, Key::TapeSync]);
        let first = op.shared.tempo_mode();
        press(&mut op, &[Key::Shift, Key::TapeSync]);

        assert_eq!((first, op.shared.tempo_mode()), (TempoMode::Internal, TempoMode::Midi));
    }

    #[test]
    fn shift_delete_last_measure_enter_clears_the_track_from_the_cursor() {
        let mut op = operator();
        press(&mut op, &[Key::Shift, Key::Track(0), Key::Enter, Key::Enter, Key::Enter]);
        press(&mut op, &[Key::Shift, Key::Main(1), Key::Enter]);
        press(&mut op, &[Key::Shift, Key::Main(DEL), Key::CycleGuide, Key::Enter]);

        assert_eq!(op.track_len(), 1);
    }
}
