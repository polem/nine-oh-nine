//! MIDI IN after the service notes p.15 and the v4.0 firmware's receive interrupt (docs/firmware-reading.md):
//! a byte-wise parser with running status, OMNI and channel filtering, and the key map.

use crate::machine::Shared;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A trigger of a [`crate::machine::TRACKS`] index at a velocity of 1..=127.
    Note { track: usize, velocity: u8 },
    Clock,
    Start,
    Continue,
    Stop,
    /// Song Position Pointer, in MIDI beats (sixteenths, 6 clocks).
    SongPosition(u16),
    SongSelect(u8),
}

/// Track of each key from 35 (p.15).
const KEY_MAP: [usize; 17] = [0, 0, 5, 1, 6, 1, 2, 7, 2, 7, 3, 8, 3, 4, 9, 4, 10];
const FIRST_KEY: u8 = 35;

pub fn key_track(key: u8) -> Option<usize> {
    KEY_MAP.get(key.wrapping_sub(FIRST_KEY) as usize).copied()
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum State {
    /// Data bytes are ignored.
    #[default]
    Idle,
    Key,
    Velocity(u8),
    PositionLow,
    PositionHigh(u8),
    Song,
    Controller,
    ControllerValue(u8),
}

#[derive(Default)]
pub struct Receiver {
    state: State,
}

impl Receiver {
    pub fn receive(&mut self, shared: &Shared, byte: u8) -> Option<Event> {
        match byte {
            0xF8 => Some(Event::Clock),
            0xFA => Some(Event::Start),
            0xFB => Some(Event::Continue),
            0xFC => Some(Event::Stop),
            0xF9.. => None,
            0xF2 => self.next(State::PositionLow),
            0xF3 => self.next(State::Song),
            0xF0..=0xF7 => self.next(State::Idle),
            0x80.. => {
                let channel = byte & 0x0F;
                let state = match byte & 0xF0 {
                    0x90 if shared.midi_receives(channel) => State::Key,
                    0xB0 if channel == shared.midi_channel() => State::Controller,
                    _ => State::Idle,
                };
                self.next(state)
            }
            data => self.data(shared, data),
        }
    }

    fn next(&mut self, state: State) -> Option<Event> {
        self.state = state;
        None
    }

    fn data(&mut self, shared: &Shared, data: u8) -> Option<Event> {
        let (next, event) = match self.state {
            State::Idle => (State::Idle, None),
            State::Key => (State::Velocity(data), None),
            State::Velocity(key) => {
                (State::Key, key_track(key).filter(|_| data > 0).map(|track| Event::Note { track, velocity: data }))
            }
            State::PositionLow => (State::PositionHigh(data), None),
            State::PositionHigh(low) => (State::Idle, Some(Event::SongPosition(u16::from(data) << 7 | u16::from(low)))),
            State::Song => (State::Idle, Some(Event::SongSelect(data))),
            State::Controller => (State::ControllerValue(data), None),
            State::ControllerValue(controller) => {
                match (controller, data) {
                    (124, 0) => shared.set_midi_omni(false),
                    (125, 0) => shared.set_midi_omni(true),
                    (126, m) => shared.set_midi_voices(m.max(1)),
                    (127, 0) => shared.set_midi_voices(1),
                    _ => {}
                }
                (State::Controller, None)
            }
        };
        self.state = next;
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receive(shared: &Shared, bytes: &[u8]) -> Vec<Event> {
        let mut receiver = Receiver::default();
        bytes.iter().filter_map(|&b| receiver.receive(shared, b)).collect()
    }

    fn note(track: usize, velocity: u8) -> Event {
        Event::Note { track, velocity }
    }

    #[test]
    fn keys_35_to_51_map_to_the_voices_of_p_15() {
        let tracks: Vec<_> = (34..=52).map(key_track).collect();

        let [bd, sd, lt, mt, ht, rs, cp, ch, oh, cr, rd] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(Some);
        assert_eq!(tracks, [None, bd, bd, rs, sd, cp, sd, lt, ch, lt, ch, mt, oh, mt, ht, cr, ht, rd, None]);
    }

    #[test]
    fn note_on_with_running_status_triggers_and_velocity_0_or_note_off_does_not() {
        let shared = Shared::default();

        let events = receive(&shared, &[0x99, 36, 100, 42, 0, 39, 1, 0x89, 36, 64, 60, 30]);

        assert_eq!(events, vec![note(0, 100), note(6, 1)]);
    }

    #[test]
    fn real_time_bytes_do_not_break_running_status() {
        let shared = Shared::default();

        let events = receive(&shared, &[0x99, 36, 0xF8, 100]);

        assert_eq!(events, vec![Event::Clock, note(0, 100)]);
    }

    #[test]
    fn omni_on_at_power_up_receives_every_channel() {
        let shared = Shared::default();

        let events = receive(&shared, &[0x90, 38, 64, 0x9F, 38, 64]);

        assert_eq!(events, vec![note(1, 64), note(1, 64)]);
    }

    #[test]
    fn omni_off_on_channel_10_then_receives_channel_10_only() {
        let shared = Shared::default();

        let events = receive(&shared, &[0xB9, 124, 0, 0x90, 38, 64, 0x99, 38, 64]);

        assert_eq!(events, vec![note(1, 64)]);
    }

    #[test]
    fn mode_messages_on_another_channel_are_ignored() {
        let shared = Shared::default();

        receive(&shared, &[0xB0, 124, 0]);

        assert!(shared.midi_receives(0));
    }

    #[test]
    fn mono_mode_receives_m_channels_from_the_set_one() {
        let shared = Shared::default();
        shared.set_midi_channel(2);

        let events = receive(&shared, &[0xB2, 126, 2, 0x91, 36, 9, 0x92, 36, 9, 0x93, 36, 9, 0x94, 36, 9]);

        assert_eq!(events, vec![note(0, 9), note(0, 9)]);
    }

    #[test]
    fn song_position_joins_its_two_seven_bit_bytes() {
        let shared = Shared::default();

        assert_eq!(receive(&shared, &[0xF2, 0x05, 0x02, 0xF3, 6]), vec![Event::SongPosition(261), Event::SongSelect(6)]);
    }
}
