//! Hi-hat, crash and ride: 6-bit PCM from the HN61256P mask ROMs (p.5), clocked at about 30 kHz,
//! through the RA9 resistor DAC and an anti-log VCA. No ROM data ships with this crate: the voices play
//! user-supplied dumps and stay silent without them. Guessed values are listed in docs/rom-voices.md.

use std::path::Path;

use crate::voice::Voice;

/// IC72c/d oscillate at "about 60 kHz", divided by two by IC73.
const ROM_CLOCK_HZ: f64 = 30e3;
const ROM_SIZE: usize = 32 * 1024;
/// HN61256P pins 11, 12, 13, 15, 16, 17 (D0-D5) go to latch IC68.
const DATA_MASK: u8 = 0x3F;
/// DAC full swing at the VCA output, chosen so LEVEL 0.5 peaks near the bass drum.
const FULL_SWING_VOLTS: f64 = 5.0;
/// Address table p.5: open hi-hat 0x0000-0x5FFF, closed hi-hat 0x6000-0x7FFF.
const OPEN_RANGE: (usize, usize) = (0x0000, 0x6000);
const CLOSED_RANGE: (usize, usize) = (0x6000, 0x8000);
/// Decay capacitor value is not legible.
const C135: f64 = 1e-6;
/// The accent gate is not traced; this level gives unity VCA gain.
const ACCENT_REFERENCE_VOLTS: f64 = 10.0;

pub struct Roms {
    pub hihat: Option<Vec<u8>>,
    pub crash: Option<Vec<u8>>,
    pub ride: Option<Vec<u8>>,
}

impl Roms {
    /// Reads `hihat.bin`, `crash.bin` and `ride.bin` (32 KiB each) from `dir`; a missing or
    /// wrong-sized file leaves that voice silent.
    pub fn load(dir: &Path) -> Self {
        let read = |name: &str| std::fs::read(dir.join(name)).ok().filter(|data| data.len() == ROM_SIZE);
        Self { hihat: read("hihat.bin"), crash: read("crash.bin"), ride: read("ride.bin") }
    }
}

struct Playback {
    data: Option<Vec<u8>>,
    position: f64,
    end: usize,
}

impl Playback {
    fn new(data: Option<Vec<u8>>) -> Self {
        Self { data, position: 0.0, end: 0 }
    }

    fn start(&mut self, (start, end): (usize, usize)) {
        self.position = start as f64;
        self.end = end;
    }

    /// DAC volts around zero (the output is AC coupled), or 0 when stopped or without data.
    fn next(&mut self, step: f64) -> f64 {
        let address = self.position as usize;
        let Some(data) = self.data.as_ref().filter(|_| address < self.end) else { return 0.0 };
        self.position += step;
        ((data[address] & DATA_MASK) as f64 / DATA_MASK as f64 - 0.5) * FULL_SWING_VOLTS
    }
}

fn audio_taper(position: f64) -> f64 {
    0.1 * (100f64.powf(position) - 1.0) / 9.9 + 1e-3
}

pub struct HiHat {
    rom: Playback,
    step: f64,
    h: f64,
    envelope: f64,
    open: bool,
    gain: f64,
    level: f64,
    closed_decay: f64,
    open_decay: f64,
}

impl HiHat {
    pub fn new(sample_rate: f64, rom: Option<Vec<u8>>) -> Self {
        Self {
            rom: Playback::new(rom),
            step: ROM_CLOCK_HZ / sample_rate,
            h: 1.0 / sample_rate,
            envelope: 0.0,
            open: false,
            gain: 0.0,
            level: 0.5,
            closed_decay: 0.5,
            open_decay: 0.5,
        }
    }
}

impl Voice for HiHat {
    /// Variant 0 = closed, 1 = open; a closed hit chokes an open one by restarting the shared circuit.
    fn trigger(&mut self, variant: usize, accent_volts: f64) {
        self.open = variant == 1;
        self.rom.start(if self.open { OPEN_RANGE } else { CLOSED_RANGE });
        self.envelope = 1.0;
        self.gain = accent_volts / ACCENT_REFERENCE_VOLTS;
    }

    /// Panel order: LEVEL, CH DECAY (VR21 100k), OH DECAY (VR23 1M).
    fn set_knob(&mut self, knob: usize, position: f64) {
        match knob {
            0 => self.level = position,
            1 => self.closed_decay = position,
            2 => self.open_decay = position,
            _ => {}
        }
    }

    fn process(&mut self, _noise: f64) -> f64 {
        let decay_resistance = if self.open {
            100e3 + 1e6 * audio_taper(self.open_decay)
        } else {
            10e3 + 100e3 * audio_taper(self.closed_decay)
        };
        self.envelope *= (-self.h / (decay_resistance * C135)).exp();
        self.rom.next(self.step) * self.envelope * self.gain * 2.0 * self.level
    }
}

/// Crash or ride: the whole ROM plays once; TUNE moves the ROM clock.
pub struct Cymbal {
    rom: Playback,
    base_step: f64,
    gain: f64,
    level: f64,
    tune: f64,
}

/// The p.5 text says the envelope is rebuilt from the ROM address through an anti-log converter
/// (IC52b, Q70, Q71); its curve is not given. This is the decay over the full ROM, in nepers.
const CYMBAL_DECAY_NEPERS: f64 = 3.0;
/// TUNE range as a clock ratio; not given in the manual.
const TUNE_RANGE: (f64, f64) = (0.75, 1.25);

impl Cymbal {
    pub fn new(sample_rate: f64, rom: Option<Vec<u8>>) -> Self {
        Self { rom: Playback::new(rom), base_step: ROM_CLOCK_HZ / sample_rate, gain: 0.0, level: 0.5, tune: 0.5 }
    }
}

impl Voice for Cymbal {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.rom.start((0, ROM_SIZE));
        self.gain = accent_volts / ACCENT_REFERENCE_VOLTS;
    }

    /// Panel order: LEVEL, TUNE.
    fn set_knob(&mut self, knob: usize, position: f64) {
        match knob {
            0 => self.level = position,
            1 => self.tune = position,
            _ => {}
        }
    }

    fn process(&mut self, _noise: f64) -> f64 {
        let ratio = TUNE_RANGE.0 + (TUNE_RANGE.1 - TUNE_RANGE.0) * self.tune;
        let envelope = (-CYMBAL_DECAY_NEPERS * self.rom.position / ROM_SIZE as f64).exp();
        self.rom.next(self.base_step * ratio) * envelope * self.gain * 2.0 * self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_hihat_plays_the_top_quarter_of_the_rom_and_stops() {
        let mut rom = vec![0u8; ROM_SIZE];
        rom[0x6000..].fill(0x3F);
        let mut hat = HiHat::new(30e3, Some(rom));

        hat.trigger(0, 10.0);
        let first = hat.process(0.0);
        let after_end: f64 = (0..0x2000 + 10).map(|_| hat.process(0.0)).last().unwrap();

        assert!(first > 0.0, "closed hat starts at 0x6000 (full-scale data)");
        assert_eq!(after_end, 0.0);
    }

    #[test]
    fn a_missing_rom_is_silent() {
        let mut ride = Cymbal::new(48e3, None);

        ride.trigger(0, 10.0);

        assert_eq!(ride.process(0.0), 0.0);
    }
}
