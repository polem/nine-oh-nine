//! TR-909 bass drum, modelled block by block from the voicing-board schematic.
//! The reference is `spice/bd.cir`; reads and stubs are listed in `docs/bd-reading.md`.

use crate::linear::{Matrix, Trapezoid, Vector};
use crate::noise;
use crate::voice::Voice;

const RAIL: f64 = 15.0;
const OPAMP_SAT: f64 = 13.5;
const VT: f64 = 0.025_85;

// 1SS133 diode and 2SC2603 transistor, as in bd.cir.
const DIODE_IS: f64 = 2.5e-9;
const DIODE_NVT: f64 = 1.75 * VT;
const DIODE_DROP: f64 = 0.63;
const D4_DROP: f64 = 0.45;
const BJT_IS: f64 = 1e-14;
const BJT_BF: f64 = 300.0;
const BJT_BR: f64 = 6.0;
const VBE: f64 = 0.65;
const VCE_SAT: f64 = 0.03;

const TRIG_SECONDS: f64 = 2e-3;
const RESET_SECONDS: f64 = 200e-6;

// Trigger front end (Q1, Q8)
const R3: f64 = 100e3;
const R4: f64 = 47e3;
const R5: f64 = 100e3;
const R6: f64 = 22e3;
const C6: f64 = 2.2e-9;
const R14: f64 = 22e3;
const C5: f64 = 6.8e-9;
// ENV3 pitch envelope
const R21: f64 = 2.2e3;
const C9: f64 = 0.33e-6;
const R57: f64 = 22e3;
// CV summer IC12a
const R26: f64 = 330e3;
const R27: f64 = 1.5e6;
const R28: f64 = 150e3;
// VCO
const R59: f64 = 47e3;
const C14: f64 = 0.033e-6;
const R49: f64 = 100e3;
const R50: f64 = 47e3;
// Waveshaper
const R52: f64 = 10e3;
const R53: f64 = 2.2e3;
const R43: f64 = 47.0;
// ENV1 amplitude envelope
const R35: f64 = 1.8e3;
const C8: f64 = 0.33e-6;
const R58: f64 = 47e3;
const R54: f64 = 470e3;
// ENV2 click envelope
const R41: f64 = 22e3;
const C12: f64 = 0.033e-6;
const R42: f64 = 470e3;
// Click pulse (Sallen-Key around Q9) and noise
const C2: f64 = 3.3e-9;
const R7: f64 = 100e3;
const R15: f64 = 100e3;
const R16: f64 = 39e3;
const C4: f64 = 100e-12;
const C3: f64 = 4.7e-9;
const C11: f64 = 0.47e-6;
const R44: f64 = 22e3;
const R9: f64 = 4.7e3;
const R10: f64 = 12e3;
const C15: f64 = 0.47e-6;
const R46: f64 = 4.7e3;
const C13: f64 = 0.1e-6;
const R45: f64 = 4.7e3;
const R56: f64 = 330.0;
const R55: f64 = 47.0;

#[derive(Clone, Copy, Debug)]
pub struct Knobs {
    /// VR2 100k(A), 0..1
    pub tune: f64,
    /// VR5 1M(A), 0..1
    pub decay: f64,
    /// VR3 500(B), 0..1
    pub attack: f64,
    /// VR4 100k(B), 0..1
    pub level: f64,
    /// Accent level reaching the envelopes during TRIG, in volts (stubbed Q2 gate).
    pub accent: f64,
}

impl Default for Knobs {
    fn default() -> Self {
        Self { tune: 0.5, decay: 0.5, attack: 1.0, level: 0.5, accent: 10.0 }
    }
}

pub struct BassDrum {
    h: f64,
    knobs: Knobs,
    trig_left: u32,
    reset_left: u32,
    env1: f64,
    env2: f64,
    env3: f64,
    triangle: f64,
    rising: bool,
    shaper: f64,
    q1_collector: f64,
    e8: f64,
    click: Trapezoid<6, 2>,
    q12: Vca,
    q6: Vca,
}

impl BassDrum {
    pub fn new(sample_rate: f64, knobs: Knobs) -> Self {
        let h = 1.0 / sample_rate;
        let (a, b) = click_matrices(knobs.attack);
        let mut click = Trapezoid::new(&a, &b, h);
        for _ in 0..(0.1 / h) as usize {
            click.step([q8_emitter(q1_rest()), noise_input(noise::HIGH_VOLTS / 2.0)]);
        }
        Self {
            h,
            knobs,
            trig_left: 0,
            reset_left: 0,
            env1: 0.0,
            env2: 0.0,
            env3: 0.0,
            triangle: 0.0,
            rising: false,
            shaper: 0.0,
            q1_collector: q1_rest(),
            e8: q8_emitter(q1_rest()),
            click,
            q12: Vca::default(),
            q6: Vca::default(),
        }
    }

    pub fn knobs(&self) -> Knobs {
        self.knobs
    }

    pub fn set_knobs(&mut self, knobs: Knobs) {
        if knobs.attack != self.knobs.attack {
            let (a, b) = click_matrices(knobs.attack);
            self.click.rediscretise(&a, &b, self.h);
        }
        self.knobs = knobs;
    }

    pub fn trigger(&mut self) {
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
        self.reset_left = (RESET_SECONDS / self.h).round() as u32;
    }

    /// `noise` is the shared NOISE net in volts.
    pub fn process(&mut self, noise: f64) -> f64 {
        let h = self.h;
        let k = self.knobs;
        let triggered = self.trig_left > 0;
        self.trig_left = self.trig_left.saturating_sub(1);
        let trg = if triggered { k.accent } else { 0.0 };

        let env3_discharge = parallel(R57 + 100e3 * audio_taper(k.tune), R26);
        let env3_charge = (trg - DIODE_DROP - self.env3).max(0.0) / R21;
        self.env3 += h * (env3_charge - self.env3 / env3_discharge) / C9;

        let env1_charge = (trg - DIODE_DROP - self.env1).max(0.0) / R35;
        let env1_discharge = self.env1 / (R58 + 1e6 * audio_taper(k.decay));
        self.env1 += h * (env1_charge - env1_discharge - self.q12.base_current) / C8;

        self.env2 += h * ((trg - self.env2) / R41 - self.q6.base_current) / C12;

        let cv = R28 / R26 * self.env3 + R28 / R27 * RAIL;
        self.advance_triangle(cv);

        self.shaper = solve_shaper(self.triangle, self.shaper);
        let body = self.shaper * R43 / (R53 + R43) + self.q12.emitter_current * parallel(R43, R53);

        let recovery = parallel(R4 + R3, R5 + R6) * C6;
        self.q1_collector = if triggered {
            VCE_SAT
        } else {
            q1_rest() + (self.q1_collector - q1_rest()) * (-h / recovery).exp()
        };
        self.e8 = q8_emitter(self.q1_collector).max(self.e8 * (-h / (R14 * C5)).exp());
        self.click.step([self.e8, noise_input(noise)]);
        let (attack_node, attack_source) = attack_output(&self.click.state, k.attack);
        let click = attack_node + self.q6.emitter_current * attack_source;

        self.q12.solve(self.env1, body, R54);
        self.q6.solve(self.env2, click, R42);
        let feedback = 100e3 * k.level + 100.0;
        (feedback * (self.q12.collector_current + self.q6.collector_current))
            .clamp(-OPAMP_SAT, OPAMP_SAT)
    }

    fn advance_triangle(&mut self, cv: f64) {
        if self.reset_left > 0 {
            self.reset_left -= 1;
            self.triangle = 0.0;
            self.rising = false;
            return;
        }
        let threshold = OPAMP_SAT * R50 / (R49 + R50);
        let slope = cv / (R59 * C14) * self.h;
        self.triangle += if self.rising { slope } else { -slope };
        if self.triangle > threshold {
            self.triangle = 2.0 * threshold - self.triangle;
            self.rising = false;
        } else if self.triangle < -threshold {
            self.triangle = -2.0 * threshold - self.triangle;
            self.rising = true;
        }
    }
}

impl Voice for BassDrum {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.knobs.accent = accent_volts;
        self.trigger();
    }

    /// Panel order: TUNE, LEVEL, ATTACK, DECAY.
    fn set_knob(&mut self, knob: usize, position: f64) {
        let mut knobs = self.knobs;
        match knob {
            0 => knobs.tune = position,
            1 => knobs.level = position,
            2 => knobs.attack = position,
            3 => knobs.decay = position,
            _ => return,
        }
        self.set_knobs(knobs);
    }

    fn process(&mut self, noise: f64) -> f64 {
        self.process(noise)
    }
}

/// NOISE net through the R10/R9 divider, as a Thevenin source for the click network.
fn noise_input(noise: f64) -> f64 {
    noise * R9 / (R10 + R9)
}

/// Saturated transistor (Q12, Q6) used as a voltage-controlled resistor: emitter on a ~47 ohm
/// signal node, base fed from an envelope through 470k, collector into IC11a's virtual ground.
#[derive(Default)]
struct Vca {
    base: f64,
    base_current: f64,
    collector_current: f64,
    emitter_current: f64,
}

impl Vca {
    fn solve(&mut self, envelope: f64, emitter: f64, base_resistor: f64) {
        let mut vb = self.base.min(1.0);
        let (mut forward, mut reverse, mut ib) = (0.0, 0.0, 0.0);
        for _ in 0..30 {
            forward = BJT_IS * (((vb - emitter) / VT).exp() - 1.0);
            reverse = BJT_IS * ((vb / VT).exp() - 1.0);
            ib = forward / BJT_BF + reverse / BJT_BR;
            let slope = (forward + BJT_IS) / (BJT_BF * VT) + (reverse + BJT_IS) / (BJT_BR * VT);
            let f = (envelope - vb) / base_resistor - ib;
            let step = (f / (1.0 / base_resistor + slope)).clamp(-0.05, 0.05);
            vb += step;
            if step.abs() < 1e-10 {
                break;
            }
        }
        self.base = vb;
        self.base_current = ib;
        self.collector_current = forward - reverse - reverse / BJT_BR;
        self.emitter_current = self.collector_current + ib;
    }
}

/// R52 into the D10/D11 antiparallel pair, loaded by R53 + R43.
fn solve_shaper(triangle: f64, guess: f64) -> f64 {
    let load = R53 + R43;
    let mut v = guess;
    for _ in 0..30 {
        let x = v / DIODE_NVT;
        let f = (triangle - v) / R52 - 2.0 * DIODE_IS * x.sinh() - v / load;
        let slope = 1.0 / R52 + 2.0 * DIODE_IS * x.cosh() / DIODE_NVT + 1.0 / load;
        let step = (f / slope).clamp(-0.1, 0.1);
        v += step;
        if step.abs() < 1e-10 {
            break;
        }
    }
    v
}

/// Q1 collector between hits: the R4/R3/D4 pull-up into the R5/R6 divider. During TRIG it sits at
/// Vce(sat), and it recovers through the pull-up with C6 when TRIG ends.
fn q1_rest() -> f64 {
    (RAIL - D4_DROP) * (R5 + R6) / (R4 + R3 + R5 + R6)
}

fn q8_emitter(q1_collector: f64) -> f64 {
    (q1_collector * R6 / (R5 + R6) - VBE).max(0.0)
}

// Click network states: C2, C4 (= Q9 base, Q9 follows it), C3 (Q9 emitter - Sallen-Key node),
// C11, C15, C13 (= noise filter output). Inputs: Q8 emitter, noise Thevenin source.
fn click_derivative(x: &Vector<6>, u: &Vector<2>, attack: f64) -> Vector<6> {
    let sallen_key = x[1] - x[2];
    let r7_current = (u[0] - x[0] - sallen_key) / R7;
    let mix = mix_node(x, attack);
    let r44_current = (x[1] - x[3] - mix) / R44;
    let r46_current = (u[1] - x[4] - x[5]) / (parallel(R10, R9) + R46);
    [
        r7_current / C2,
        -x[2] / (R16 * C4),
        (sallen_key / R15 - x[2] / R16 - r7_current) / C3,
        r44_current / C11,
        r46_current / C15,
        (r46_current - (x[5] - mix) / R45) / C13,
    ]
}

fn attack_resistance(attack: f64) -> f64 {
    500.0 * (1.0 - attack) + 0.1
}

fn mix_node(x: &Vector<6>, attack: f64) -> f64 {
    let g_attack = 1.0 / (attack_resistance(attack) + R55);
    ((x[1] - x[3]) / R44 + x[5] / R45) / (1.0 / R44 + 1.0 / R45 + 1.0 / R56 + g_attack)
}

/// Voltage at Q6's emitter node (R55), and the source resistance seen from it.
fn attack_output(x: &Vector<6>, attack: f64) -> (f64, f64) {
    let vr3 = attack_resistance(attack);
    let mix_source = 1.0 / (1.0 / R44 + 1.0 / R45 + 1.0 / R56);
    (mix_node(x, attack) * R55 / (vr3 + R55), parallel(R55, vr3 + mix_source))
}

fn click_matrices(attack: f64) -> (Matrix<6, 6>, Matrix<6, 2>) {
    let mut a: Matrix<6, 6> = [[0.0; 6]; 6];
    let mut b: Matrix<6, 2> = [[0.0; 2]; 6];
    for j in 0..6 {
        let mut unit = [0.0; 6];
        unit[j] = 1.0;
        let column = click_derivative(&unit, &[0.0; 2], attack);
        for i in 0..6 {
            a[i][j] = column[i];
        }
    }
    for k in 0..2 {
        let mut unit = [0.0; 2];
        unit[k] = 1.0;
        let column = click_derivative(&[0.0; 6], &unit, attack);
        for i in 0..6 {
            b[i][k] = column[i];
        }
    }
    (a, b)
}

fn audio_taper(position: f64) -> f64 {
    0.1 * (100f64.powf(position) - 1.0) / 9.9 + 1e-3
}

fn parallel(a: f64, b: f64) -> f64 {
    a * b / (a + b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn noise_free_hit(attack: f64) -> Vec<f64> {
        let knobs = Knobs { tune: 0.5, decay: 0.75, attack, level: 0.5, accent: 10.0 };
        let mut drum = BassDrum::new(SR, knobs);
        // A constant NOISE level carries no noise: C15 blocks it.
        drum.trigger();
        (0..(0.012 * SR) as usize).map(|_| drum.process(noise::HIGH_VOLTS / 2.0)).collect()
    }

    /// ngspice (bd.cir, noise source at 0): ATTACK 1 minus ATTACK 0 peaks at -22.4 mV, 2.27 ms after TRIG.
    #[test]
    fn noise_free_click_matches_the_reference() {
        let click: Vec<f64> =
            noise_free_hit(1.0).iter().zip(noise_free_hit(0.0)).map(|(a, b)| a - b).collect();

        let (at, peak) =
            click.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap();
        assert!((peak / -0.0224 - 1.0).abs() < 0.1, "click peak {peak} V");
        assert!((at as f64 / SR - 2.27e-3).abs() < 0.1e-3, "click peak at {at} samples");
    }
}
