//! Hi-hat, crash and ride, modelled block by block from the voicing-board schematic: 4011UB ROM clock,
//! scrambled address counter, HN61256P ROM, 6-bit RM0621 DAC, anti-log converter, saturated-transistor
//! VCA, reconstruction filters and LEVEL amplifier. References: `spice/rom_clock.cir`, `spice/hihat.cir`,
//! `spice/cymbal.cir`; reads in `docs/rom-voices-reading.md`. No ROM data ships with this crate: without
//! user dumps a stand-in synth, which is not the 909 sound, feeds the same DAC.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::linear::{Matrix, Trapezoid};
use crate::voice::{ACCENT_DAC_OHMS, Voice};

const VT: f64 = 0.025_85;
const BJT_BF: f64 = 300.0;
const BJT_BR: f64 = 6.0;
/// 2SA1115 / 2SA798 as the netlists' PNP model.
const PNP_BF: f64 = 250.0;
const PNP_BR: f64 = 1.0;
const PNP_VAF: f64 = 80.0;
const VBE: f64 = 0.65;
const LOGIC_VOLTS: f64 = 5.0;
const TRIG_SECONDS: f64 = 2e-3;
const ROM_SIZE: usize = 32 * 1024;

// 4011UB astables at +5 V (gate figures as the snare's TC4069UB: 455 ohm outputs; 5 pF inputs)
const GATE_OHMS: f64 = 455.0;
const GATE_INPUT_FARADS: f64 = 5e-12;
const CLAMP_IS: f64 = 1e-14;
const R492: f64 = 12e3;
const R493: f64 = 33e3;
const C160: f64 = 470e-12;
/// R443 / R441 6.8k in series with VR25 / VR27 10k(B); R442 / R440 10k (SN 392600 and up); C131 / C130.
const CYMBAL_TIMING_OHMS: f64 = 6.8e3;
const TUNE_OHMS: f64 = 10e3;
const CYMBAL_INPUT_OHMS: f64 = 10e3;
const CYMBAL_FARADS: f64 = 470e-12;

/// RM0621, R = 5k: 5 V * code / 63 behind 5k / 1.96875.
const DAC_OHMS: f64 = ACCENT_DAC_OHMS;
const MID_CODE: f64 = 32.0;

// DAC coupling and VCA (hi-hat C157, R482, Q85, R483; crash C127, R431, Q71, R425; ride C128, R438, Q69, R424)
const C_COUPLING: f64 = 10e-6;
const R_SHUNT: f64 = 22.0;
const R_VCA_FEEDBACK: f64 = 47e3;
/// M5218 macro-model of the netlists: 1 mA·tanh(20·vd) into 1 MΩ ∥ 1 nF (~3 MHz GBW, 1 V/µs).
const OPAMP_AMPS: f64 = 1e-3;
const OPAMP_GAIN: f64 = 20.0;
const OPAMP_OHMS: f64 = 1e6;
const OPAMP_FARADS: f64 = 1e-9;
/// The transimpedance loop closes near 20 kHz.
const VCA_SUBSTEPS: usize = 4;
// Reconstruction filters: two Sallen-Key stages, 5.6k each, emitter-follower buffered
const R_FILTER: f64 = 5.6e3;
const FILTER_FARADS: [f64; 4] = [1200e-12, 1000e-12, 2700e-12, 390e-12];
// LEVEL amplifier: R444 / R445 / R446 22k, VR22 / VR24 / VR26 50k(B)
const R_LEVEL_INPUT: f64 = 22e3;
const LEVEL_OHMS: f64 = 50e3;
/// C134 from SN 415300 (10µ before); C132 / C133 10µ.
const C134: f64 = 0.01e-6;
const C_CYMBAL_OUTPUT: f64 = 10e-6;

// Hi-hat envelope and anti-log converter
const C135: f64 = 1e-6;
const R451: f64 = 10e3;
const VR21: f64 = 100e3;
const R452: f64 = 100e3;
const VR23: f64 = 1e6;
const R453: f64 = 220e3;
/// Q73 saturated by Q72 through R449 22k (R450 10k across its base-emitter).
const Q73_BASE_AMPS: f64 = (LOGIC_VOLTS - VBE) / 22e3 - VBE / 10e3;
const R454: f64 = 22e3;
const R455: f64 = 10e3;
const ENVELOPE_SUBSTEPS: usize = 16;
const HIHAT_BASE: AntiLogBase = AntiLogBase { reference: 150.0, run: 2.2e3, accent: 4.7e3 };
// Cymbal anti-log converters: R428 / R433 220, R427 / R437 2.2k, R426 / R435 4.7k
const CYMBAL_BASE: AntiLogBase = AntiLogBase { reference: 220.0, run: 2.2e3, accent: 4.7e3 };

pub struct Roms {
    pub hihat: Option<Vec<u8>>,
    pub crash: Option<Vec<u8>>,
    pub ride: Option<Vec<u8>>,
}

/// `$TR909_ROMS`, else `~/.tr909/roms`.
pub fn rom_dir() -> PathBuf {
    std::env::var_os("TR909_ROMS")
        .map(Into::into)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".tr909/roms"))
}

impl Roms {
    /// Reads `hihat.bin`, `crash.bin` and `ride.bin` (32 KiB each, in chip address order, as an EPROM
    /// reader with the HN61256 pinout dumps them) from `dir`; a missing or wrong-sized file selects the
    /// stand-in.
    pub fn load(dir: &Path) -> Self {
        let read = |name: &str| std::fs::read(dir.join(name)).ok().filter(|data| data.len() == ROM_SIZE);
        Self { hihat: read("hihat.bin"), crash: read("crash.bin"), ride: read("ride.bin") }
    }
}

/// The samples sit in D2..D7 in straight binary, and a dump read in address order plays in counter
/// order: the crash and ride decay and the closed hat restarts at 0x6000 only that way
/// (rom-voices-reading.md).
fn dac_code(byte: u8) -> u8 {
    byte >> 2
}

/// Two-gate 4011UB astable: the first gate inverts node X (through `input_ohms`, clamped by its
/// protection diodes) and drives X through `timing_ohms`; the second, its complement, through `farads`.
/// The second gate follows the first's logic state (gate delay settles the race at each edge). Implicit
/// Euler on the gate input, as `spice/rom_clock.cir`; returns the oscillator frequency.
fn astable_hz(timing_ohms: f64, input_ohms: f64, farads: f64) -> f64 {
    let dt = 2.2 * timing_ohms * farads / 4000.0;
    let timing = timing_ohms + GATE_OHMS;
    let conductance = 1.0 / GATE_OHMS + 1.0 / timing + 1.0 / input_ohms;
    let k1 = 1.0 / (input_ohms * conductance);
    let (mut held, mut input, mut t) = (0.0, 0.0, 0.0);
    let mut rises = Vec::with_capacity(13);
    while rises.len() < 13 {
        let a = if input < LOGIC_VOLTS / 2.0 { LOGIC_VOLTS } else { 0.0 };
        let b = LOGIC_VOLTS - a;
        let k0 = ((b - held) / GATE_OHMS + a / timing) / conductance;
        let mut next = input;
        for _ in 0..30 {
            let (high, low) = (((next - LOGIC_VOLTS) / VT).exp(), (-next / VT).exp());
            let x = k0 + k1 * next;
            let f = next - input - dt / GATE_INPUT_FARADS * ((x - next) / input_ohms - CLAMP_IS * (high - low));
            let df = 1.0 - dt / GATE_INPUT_FARADS * ((k1 - 1.0) / input_ohms - CLAMP_IS / VT * (high + low));
            let step = (f / df).clamp(-0.2, 0.2);
            next -= step;
            if step.abs() < 1e-9 {
                break;
            }
        }
        let x = k0 + k1 * next;
        held += dt * (b - x - held) / (GATE_OHMS * farads);
        if input < LOGIC_VOLTS / 2.0 && next >= LOGIC_VOLTS / 2.0 {
            rises.push(t + dt * (LOGIC_VOLTS / 2.0 - input) / (next - input));
        }
        input = next;
        t += dt;
    }
    10.0 / (rises[12] - rises[2])
}

/// Hi-hat ROM read rate measured on recordings of a 909 (eh2k/squares-and-circles, TR-909 kit notes),
/// in line with p.5's "about 60 kHz" oscillator. The ideal-threshold astable gives ~38 kHz: real 4011UB
/// thresholds and delays slow every ROM clock by the same ratio, so the cymbal clocks take it too.
const MEASURED_HIHAT_ROM_HZ: f64 = 30_540.0;

fn gate_correction() -> f64 {
    static RATIO: OnceLock<f64> = OnceLock::new();
    *RATIO.get_or_init(|| MEASURED_HIHAT_ROM_HZ / (astable_hz(R492, R493, C160) / 2.0))
}

/// IC72c/d, halved by IC73b.
fn hihat_rom_hz() -> f64 {
    MEASURED_HIHAT_ROM_HZ
}

const TUNE_POINTS: usize = 11;

/// Crash / ride ROM clock over TUNE (VR25 / VR27 rheostat, clockwise shorter), interpolated in period.
fn cymbal_rom_hz(tune: f64) -> f64 {
    static PERIODS: OnceLock<[f64; TUNE_POINTS]> = OnceLock::new();
    let periods = PERIODS.get_or_init(|| {
        std::array::from_fn(|i| {
            let vr = TUNE_OHMS * (1.0 - i as f64 / (TUNE_POINTS - 1) as f64);
            2.0 / (gate_correction() * astable_hz(CYMBAL_TIMING_OHMS + vr, CYMBAL_INPUT_OHMS, CYMBAL_FARADS))
        })
    });
    let x = tune.clamp(0.0, 1.0) * (TUNE_POINTS - 1) as f64;
    let i = (x as usize).min(TUNE_POINTS - 2);
    1.0 / (periods[i] + (x - i as f64) * (periods[i + 1] - periods[i]))
}

/// Ebers-Moll collector current, and its slope, of a transistor driven with base current `ib` at
/// `vce` (`vec` for a PNP).
fn collector_current(vce: f64, ib: f64, bf: f64, br: f64) -> (f64, f64) {
    let reverse = (vce * (-1.0 / VT)).exp();
    let inverse_d = 1.0 / (1.0 / bf + reverse * (1.0 / br));
    let ic = ib * (1.0 - (1.0 + 1.0 / br) * reverse) * inverse_d;
    (ic, ib * ((1.0 + 1.0 / br) / bf + 1.0 / br) * (1.0 / VT) * reverse * inverse_d * inverse_d)
}

/// Counter, ROM (or stand-in) and latch: DAC codes per ROM clock, averaged over each audio sample.
struct Playback {
    data: Option<Vec<u8>>,
    stand_in: StandIn,
    position: f64,
    forced: usize,
    stop: usize,
    running: bool,
    latched: usize,
    latch: f64,
}

impl Playback {
    fn new(data: Option<Vec<u8>>, stand_in: StandInSound) -> Self {
        Self {
            data,
            stand_in: StandIn::new(stand_in),
            position: 0.0,
            forced: 0,
            stop: 0,
            running: false,
            latched: usize::MAX,
            latch: MID_CODE,
        }
    }

    /// TRIG resets the counters; `forced` counter bits are ORed in (closed hi-hat), RUN drops at `stop`.
    fn start(&mut self, forced: usize, stop: usize) {
        (self.position, self.forced, self.stop, self.running, self.latched) = (0.0, forced, stop, true, usize::MAX);
    }

    fn counter(&self) -> usize {
        self.position as usize
    }

    fn code(&mut self, n: usize, rom_hz: f64, noise: f64) -> f64 {
        if n != self.latched {
            self.latched = n;
            self.latch = match &self.data {
                Some(data) => dac_code(data[n | self.forced]) as f64,
                None => (MID_CODE + 63.0 * self.stand_in.next(rom_hz, noise)).round().clamp(0.0, 63.0),
            };
        }
        self.latch
    }

    /// Mean DAC code over the next `step` ROM clocks.
    fn next(&mut self, step: f64, rom_hz: f64, noise: f64) -> f64 {
        if !self.running {
            return self.latch;
        }
        let (mut t, end, mut sum) = (self.position, self.position + step, 0.0);
        while t < end {
            let n = t as usize;
            if n >= self.stop {
                self.running = false;
                sum += self.latch * (end - t);
                break;
            }
            let until = (n as f64 + 1.0).min(end);
            sum += self.code(n, rom_hz, noise) * (until - t);
            t = until;
        }
        self.position = end;
        sum / step
    }

    /// DAC open-circuit volts over the next `step` ROM clocks, one mean per VCA substep.
    fn dac_volts(&mut self, step: f64, rom_hz: f64, noise: f64) -> [f64; VCA_SUBSTEPS] {
        std::array::from_fn(|_| LOGIC_VOLTS * self.next(step / VCA_SUBSTEPS as f64, rom_hz, noise) / 63.0)
    }
}

#[derive(Clone, Copy)]
pub struct StandInSound {
    highpass_hz: f64,
    noise_mix: f64,
    cymbal: CymbalCircuit,
}

#[derive(Clone, Copy)]
struct CymbalCircuit {
    /// R432 (crash) / R439 (ride) into the anti-log converter.
    envelope_ohms: f64,
}

const HIHAT_STAND_IN: StandInSound = StandInSound { highpass_hz: 7000.0, noise_mix: 0.3, cymbal: CRASH };
pub const CRASH_STAND_IN: StandInSound = StandInSound { highpass_hz: 4000.0, noise_mix: 0.4, cymbal: CRASH };
pub const RIDE_STAND_IN: StandInSound = StandInSound { highpass_hz: 6500.0, noise_mix: 0.15, cymbal: RIDE };
const CRASH: CymbalCircuit = CymbalCircuit { envelope_ohms: 270e3 };
const RIDE: CymbalCircuit = CymbalCircuit { envelope_ohms: 470e3 };
/// Six detuned square waves, the classic analog metallic source (not the 909's ROM sound).
const SQUARE_HZ: [f64; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];

/// Squares plus the NOISE net through two one-pole high-passes, one value per ROM clock, clipped to
/// ±0.5 (the DAC range: the real data is normalised for S/N, p.5).
/// Its pitch follows the ROM clock as a dump's would.
struct StandIn {
    sound: StandInSound,
    phases: [f64; 6],
    highpass: [(f64, f64); 2],
}

impl StandIn {
    fn new(sound: StandInSound) -> Self {
        Self { sound, phases: [0.0; 6], highpass: [(0.0, 0.0); 2] }
    }

    fn next(&mut self, rom_hz: f64, noise: f64) -> f64 {
        let ratio = rom_hz / hihat_rom_hz();
        let mut squares = 0.0;
        for (phase, hz) in self.phases.iter_mut().zip(SQUARE_HZ) {
            *phase = (*phase + hz * ratio / rom_hz).fract();
            squares += if *phase < 0.5 { 1.0 } else { -1.0 };
        }
        let centred_noise = (noise - crate::noise::HIGH_VOLTS / 2.0) / 2.5;
        let mut x = (1.0 - self.sound.noise_mix) * squares / 6.0 + self.sound.noise_mix * centred_noise;
        let rc = 1.0 / (std::f64::consts::TAU * self.sound.highpass_hz * ratio);
        let a = rc / (rc + 1.0 / rom_hz);
        for (last_in, last_out) in &mut self.highpass {
            let y = a * (*last_out + x - *last_in);
            *last_in = x;
            *last_out = y;
            x = y;
        }
        x.clamp(-0.5, 0.5)
    }
}

/// Left base of the dual PNP: to +5 V (`reference`), RUN through `run`, ACC through `accent` plus the
/// accent DAC. Returns its offset from the +5 V right base.
/// The left PNP's collector sits at the +5 V summing node (Vec ≈ VBE), the right one's at the VCA base
/// (Vec ≈ 5 V): Early effect on the converter's ratio.
const EARLY_RATIO: f64 = (1.0 + LOGIC_VOLTS / PNP_VAF) / (1.0 + VBE / PNP_VAF);

struct AntiLogBase {
    reference: f64,
    run: f64,
    accent: f64,
}

impl AntiLogBase {
    fn offset(&self, run_volts: f64, accent_volts: f64) -> f64 {
        let accent = self.accent + ACCENT_DAC_OHMS;
        ((run_volts - LOGIC_VOLTS) / self.run + (accent_volts - LOGIC_VOLTS) / accent)
            / (1.0 / self.reference + 1.0 / self.run + 1.0 / accent)
    }

    /// Base current per amp of envelope current, with RUN low and high.
    fn gains(&self, accent_volts: f64) -> [f64; 2] {
        [0.0, LOGIC_VOLTS].map(|run| EARLY_RATIO * (self.offset(run, accent_volts) / VT).exp())
    }
}

/// DAC → coupling capacitor → 22 ohm node → VCA transistor → 47k transimpedance → two Sallen-Key
/// low-passes → output capacitor → LEVEL amplifier. The transimpedance stage runs at a noise gain of
/// ~160, so its op-amp's gain-bandwidth shapes the VCA: it is the netlists' M5218 macro-model.
struct Chain {
    /// C_COUPLING's volts per DAC-resistor volt in one substep.
    coupling_rate: f64,
    /// 1 / (1 + dt / (R C)): the op-amp's leaky integrator, implicit Euler.
    hold: f64,
    /// Op-amp output volts per unit of tanh swing in one substep.
    slew: f64,
    coupling: f64,
    node: f64,
    virtual_ground: f64,
    opamp: f64,
    /// Last substep's drive, held op-amp output and inverse Jacobian: a chord step from them predicts
    /// the next solution.
    last: (f64, f64, [f64; 4]),
    filter: Trapezoid<5, 1>,
    level: f64,
}

/// Newton stop: the solve converges quadratically, so a step this small leaves an error far below it.
const NEWTON_VOLTS: f64 = 1e-6;
/// A chord step this small is kept without Newton: renders move by under 0.002 % of their RMS.
const CHORD_VOLTS: f64 = 1e-4;

impl Chain {
    fn new(sample_rate: f64, output_farads: f64) -> Self {
        let h = 1.0 / sample_rate;
        let dt = h / VCA_SUBSTEPS as f64;
        let hold = 1.0 / (1.0 + dt / (OPAMP_OHMS * OPAMP_FARADS));
        let (a, b) = filter_matrices(output_farads);
        Self {
            coupling_rate: dt / (DAC_OHMS * C_COUPLING),
            hold,
            slew: dt / OPAMP_FARADS * OPAMP_AMPS * hold,
            coupling: LOGIC_VOLTS * MID_CODE / 63.0,
            node: 0.0,
            virtual_ground: 0.0,
            opamp: 0.0,
            last: (0.0, 0.0, [0.0; 4]),
            filter: Trapezoid::new(&a, &b, h),
            level: 0.5,
        }
    }

    /// `dac_volts`: the DAC's mean over each substep, so the loop sees the ROM steps.
    fn process(&mut self, dac_volts: [f64; VCA_SUBSTEPS], base_current: f64) -> f64 {
        for (substep, dac) in dac_volts.into_iter().enumerate() {
            let drive = dac - self.coupling;
            let held = self.opamp * self.hold;
            let (last_drive, last_held, [i11, i12, i21, i22]) = self.last;
            let (f1, f2) = ((drive - last_drive) * (1.0 / DAC_OHMS), (held - last_held) * (1.0 / R_VCA_FEEDBACK));
            let (chord_n, chord_vg) = (i11 * f1 + i12 * f2, i21 * f1 + i22 * f2);
            let mut n = self.node - chord_n;
            let mut vg = self.virtual_ground - chord_vg;
            // The base current only moves between samples, so within one the last Jacobian stays close.
            if substep > 0 && chord_n.abs() < CHORD_VOLTS && chord_vg.abs() < CHORD_VOLTS {
                (self.node, self.virtual_ground) = (n, vg);
                self.opamp = held + self.slew * tanh(-OPAMP_GAIN * vg);
                (self.last.0, self.last.1) = (drive, held);
                self.coupling += self.coupling_rate * (drive - n);
                continue;
            }
            let mut output = held;
            let mut inverse = [0.0; 4];
            for _ in 0..30 {
                let swing = tanh(-OPAMP_GAIN * vg);
                output = held + self.slew * swing;
                let d_output = -self.slew * OPAMP_GAIN * (1.0 - swing * swing);
                // `collector_current` with the system scaled by its denominator squared: one division.
                let reverse = ((vg - n) * (-1.0 / VT)).exp();
                let d = 1.0 / BJT_BF + reverse * (1.0 / BJT_BR);
                let d2 = d * d;
                let ic = base_current * (1.0 - (1.0 + 1.0 / BJT_BR) * reverse) * d;
                let slope = base_current * ((1.0 + 1.0 / BJT_BR) / BJT_BF + 1.0 / BJT_BR) / VT * reverse;
                let f1 = ((drive - n) * (1.0 / DAC_OHMS) - n * (1.0 / R_SHUNT) + base_current) * d2 + ic;
                let f2 = (output - vg) * (1.0 / R_VCA_FEEDBACK) * d2 - ic;
                let j11 = (-1.0 / DAC_OHMS - 1.0 / R_SHUNT) * d2 - slope;
                let j22 = (d_output - 1.0) * (1.0 / R_VCA_FEEDBACK) * d2 - slope;
                let inverse_det = 1.0 / (j11 * j22 - slope * slope);
                let dn = ((f1 * j22 - f2 * slope) * inverse_det).clamp(-0.02, 0.02);
                let dvg = ((f2 * j11 - f1 * slope) * inverse_det).clamp(-0.02, 0.02);
                let unscaled = inverse_det * d2;
                inverse = [j22 * unscaled, -slope * unscaled, -slope * unscaled, j11 * unscaled];
                n -= dn;
                vg -= dvg;
                if dn.abs() < NEWTON_VOLTS && dvg.abs() < NEWTON_VOLTS {
                    output -= d_output * dvg;
                    break;
                }
            }
            (self.node, self.virtual_ground, self.opamp) = (n, vg, output);
            self.last = (drive, held, inverse);
            self.coupling += self.coupling_rate * (drive - n);
        }
        self.filter.step([self.opamp]);
        let s = &self.filter.state;
        -LEVEL_OHMS * self.level * (s[3] - s[4]) / R_LEVEL_INPUT
    }

    fn set_level(&mut self, position: f64) {
        self.level = position;
    }
}

/// tanh, by its odd series where the op-amp input sits (millivolts); the series' remainder is below
/// an ulp there.
fn tanh(x: f64) -> f64 {
    if x.abs() > 0.05 {
        return x.tanh();
    }
    let x2 = x * x;
    x * (1.0
        + x2 * (-1.0 / 3.0
            + x2 * (2.0 / 15.0 + x2 * (-17.0 / 315.0 + x2 * (62.0 / 2835.0 + x2 * (-1382.0 / 155_925.0))))))
}

/// States: C148, C149 (Q80 base), C150, C151 (Q81 base), output capacitor; input: IC67b output.
fn filter_matrices(output_farads: f64) -> (Matrix<5, 5>, Matrix<5, 1>) {
    let [c1, c2, c3, c4] = FILTER_FARADS;
    let r = R_FILTER;
    let mut a = [[0.0; 5]; 5];
    a[0][0] = -2.0 / (r * c1);
    a[0][1] = -1.0 / (r * c1);
    a[1][0] = 1.0 / (r * c2);
    a[2][1] = 1.0 / (r * c3);
    a[2][2] = -2.0 / (r * c3);
    a[2][3] = -1.0 / (r * c3);
    a[3][2] = 1.0 / (r * c4);
    a[4][3] = 1.0 / (R_LEVEL_INPUT * output_farads);
    a[4][4] = -1.0 / (R_LEVEL_INPUT * output_farads);
    let mut b = [[0.0; 1]; 5];
    b[0][0] = 1.0 / (r * c1);
    (a, b)
}

fn audio_taper(position: f64) -> f64 {
    0.1 * (100f64.powf(position) - 1.0) / 9.9 + 1e-3
}

pub struct HiHat {
    rom: Playback,
    rom_hz: f64,
    step: f64,
    h: f64,
    chain: Chain,
    c135: f64,
    q73: f64,
    trig_left: u32,
    closed: bool,
    gains: [f64; 2],
    closed_ohms: f64,
    /// Through R452 + VR23 and R453.
    open_siemens: f64,
    /// What is left of 5 V − C135 after one sample of open recharge (all substeps at once).
    open_recharge: f64,
}

impl HiHat {
    pub fn new(sample_rate: f64, rom: Option<Vec<u8>>) -> Self {
        let rom_hz = hihat_rom_hz();
        let mut hihat = Self {
            rom: Playback::new(rom, HIHAT_STAND_IN),
            rom_hz,
            step: rom_hz / sample_rate,
            h: 1.0 / sample_rate,
            chain: Chain::new(sample_rate, C134),
            c135: LOGIC_VOLTS,
            q73: 0.0,
            trig_left: 0,
            closed: false,
            gains: HIHAT_BASE.gains(LOGIC_VOLTS),
            closed_ohms: 0.0,
            open_siemens: 0.0,
            open_recharge: 0.0,
        };
        hihat.set_knob(1, 0.5);
        hihat.set_knob(2, 0.5);
        hihat
    }

    /// C135 charges from +5 V through R452 + VR23 and through R453 from IC67a's +5 V summing node, plus
    /// R451 + VR21 via Q73 when closed; Q74
    /// empties it during TRIG.
    fn envelope_step(&mut self) {
        let triggered = self.trig_left > 0;
        self.trig_left = self.trig_left.saturating_sub(1);
        let dt = self.h / ENVELOPE_SUBSTEPS as f64;
        if !triggered {
            let u = LOGIC_VOLTS - self.c135;
            if !self.closed {
                self.c135 = LOGIC_VOLTS - u * self.open_recharge;
                return;
            }
            // Q73's current, linearised over one sample, makes the substeps an affine recurrence in u.
            let gain = self.settle_q73(u);
            let k = dt / C135;
            let decay = k * (self.open_siemens + gain);
            let shift = k * (self.q73 - gain * u);
            let a = (1.0 - decay).powi(ENVELOPE_SUBSTEPS as i32);
            let next = a * u - shift * (1.0 - a) / decay;
            self.q73 += gain * (next - u);
            self.c135 = LOGIC_VOLTS - next;
            return;
        }
        let trig_base = (LOGIC_VOLTS - VBE) / R454 - VBE / R455;
        for _ in 0..ENVELOPE_SUBSTEPS {
            let mut charge = (LOGIC_VOLTS - self.c135) * self.open_siemens;
            if self.closed {
                self.settle_q73(LOGIC_VOLTS - self.c135);
                charge += self.q73;
            }
            charge -= collector_current(self.c135, trig_base, BJT_BF, BJT_BR).0;
            self.c135 += dt * charge / C135;
        }
    }

    /// Solves Q73's collector current for 5 V − C135 = `u` from its last value; returns its slope in u.
    fn settle_q73(&mut self, u: f64) -> f64 {
        let closed = self.closed_ohms;
        let mut gain = 0.0;
        for _ in 0..4 {
            let (ic, slope) = collector_current(u - self.q73 * closed, Q73_BASE_AMPS, PNP_BF, PNP_BR);
            let step = (self.q73 - ic) / (1.0 + slope * closed);
            gain = slope / (1.0 + slope * closed);
            self.q73 -= step;
            if step.abs() <= 1e-6 * self.q73.abs() {
                break;
            }
        }
        gain
    }
}

impl Voice for HiHat {
    /// Variant 0 = closed, 1 = open; a closed hit chokes an open one by restarting the shared circuit.
    fn trigger(&mut self, variant: usize, accent_volts: f64) {
        self.closed = variant == 0;
        if self.closed {
            self.rom.start(0x6000, 0x2000);
        } else {
            self.rom.start(0, 0x6000);
        }
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
        self.gains = HIHAT_BASE.gains(accent_volts);
    }

    /// Panel order: LEVEL (VR22 50k(B)), CH DECAY (VR21 100k(B)), OH DECAY (VR23 1M(A)).
    fn set_knob(&mut self, knob: usize, position: f64) {
        match knob {
            0 => self.chain.set_level(position),
            1 => self.closed_ohms = R451 + VR21 * position,
            2 => {
                self.open_siemens = 1.0 / (R452 + VR23 * audio_taper(position)) + 1.0 / R453;
                let dt = self.h / ENVELOPE_SUBSTEPS as f64;
                self.open_recharge = (1.0 - dt * self.open_siemens / C135).powi(ENVELOPE_SUBSTEPS as i32);
            }
            _ => {}
        }
    }

    fn process(&mut self, noise: f64) -> f64 {
        self.envelope_step();
        let dac = self.rom.dac_volts(self.step, self.rom_hz, noise);
        let envelope = ((LOGIC_VOLTS - self.c135) / R453).max(0.0);
        let base = envelope * self.gains[self.rom.running as usize];
        self.chain.process(dac, base)
    }
}

/// Crash or ride: the whole ROM plays once; TUNE moves the ROM clock; counter bits c9-c14 make the
/// envelope.
pub struct Cymbal {
    rom: Playback,
    circuit: CymbalCircuit,
    sample_rate: f64,
    rom_hz: f64,
    chain: Chain,
    gains: [f64; 2],
}

impl Cymbal {
    pub fn new(sample_rate: f64, rom: Option<Vec<u8>>, stand_in: StandInSound) -> Self {
        Self {
            rom: Playback::new(rom, stand_in),
            circuit: stand_in.cymbal,
            sample_rate,
            rom_hz: cymbal_rom_hz(0.5),
            chain: Chain::new(sample_rate, C_CYMBAL_OUTPUT),
            gains: CYMBAL_BASE.gains(LOGIC_VOLTS),
        }
    }
}

impl Voice for Cymbal {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.rom.start(0, ROM_SIZE);
        self.gains = CYMBAL_BASE.gains(accent_volts);
    }

    fn hold_accent(&mut self, accent_volts: f64) {
        self.gains = CYMBAL_BASE.gains(accent_volts);
    }

    /// Panel order: LEVEL (VR24 / VR26 50k(B)), TUNE (VR25 / VR27 10k(B)).
    fn set_knob(&mut self, knob: usize, position: f64) {
        match knob {
            0 => self.chain.set_level(position),
            1 => self.rom_hz = cymbal_rom_hz(position),
            _ => {}
        }
    }

    fn process(&mut self, noise: f64) -> f64 {
        let envelope_code = if self.rom.running { (self.rom.counter() >> 9 & 63) as f64 } else { 0.0 };
        let dac = self.rom.dac_volts(self.rom_hz / self.sample_rate, self.rom_hz, noise);
        let envelope = LOGIC_VOLTS * (1.0 - envelope_code / 63.0) / (self.circuit.envelope_ohms + DAC_OHMS);
        let base = envelope * self.gains[self.rom.running as usize];
        self.chain.process(dac, base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `spice/rom_clock.cir`: hi-hat 76.06 kHz; crash / ride 57.88, 80.49, 134.16 kHz at TUNE 0, 0.5, 1.
    #[test]
    fn rom_clocks_follow_the_reference_astables_slowed_to_the_measured_rate() {
        let close = |actual: f64, expected: f64| (actual / expected - 1.0).abs() < 0.002;
        let slow = 30_540.0 / (76.06e3 / 2.0);

        assert!(close(astable_hz(R492, R493, C160), 76.06e3));
        assert_eq!(hihat_rom_hz(), 30_540.0);
        assert!(close(2.0 * cymbal_rom_hz(0.0), slow * 57.88e3), "{}", 2.0 * cymbal_rom_hz(0.0));
        assert!(close(2.0 * cymbal_rom_hz(0.5), slow * 80.49e3), "{}", 2.0 * cymbal_rom_hz(0.5));
        assert!(close(2.0 * cymbal_rom_hz(1.0), slow * 134.16e3), "{}", 2.0 * cymbal_rom_hz(1.0));
    }

    #[test]
    fn data_bits_d2_to_d7_are_the_dac_code_in_straight_binary() {
        assert_eq!(dac_code(1 << 2), 1);
        assert_eq!(dac_code(1 << 7), 32);
        assert_eq!(dac_code(0xFC), 63);
    }

    #[test]
    fn closed_hihat_plays_counter_0x6000_up_and_stops_after_0x2000_clocks() {
        let mut rom = vec![0u8; ROM_SIZE];
        rom[0x6000] = 0xFC;
        let mut playback = Playback::new(Some(rom), HIHAT_STAND_IN);

        playback.start(0x6000, 0x2000);
        let first = playback.next(1.0, 35e3, 7.5);
        let second = playback.next(1.0, 35e3, 7.5);
        playback.next(0x2000 as f64, 35e3, 7.5);

        assert_eq!((first, second), (63.0, 0.0));
        assert!(!playback.running);
    }

    /// After the stop only a slow drift is left: the VCA's base-current offset leaving through C133.
    #[test]
    fn without_a_rom_the_stand_in_plays_the_whole_rom_then_the_voice_mutes() {
        let mut ride = Cymbal::new(48e3, None, RIDE_STAND_IN);
        let stop = (ROM_SIZE as f64 / cymbal_rom_hz(0.5) * 48e3) as usize;

        ride.trigger(0, 5.0);
        let sound: Vec<f64> = (0..stop + 4800).map(|_| ride.process(7.5)).collect();

        let largest_step = |range: std::ops::Range<usize>| {
            sound[range].windows(2).fold(0f64, |m, pair| m.max((pair[1] - pair[0]).abs()))
        };
        assert!(largest_step(0..4800) > 0.5);
        assert!(largest_step(stop + 480..stop + 4800) < 1e-3);
    }
}
