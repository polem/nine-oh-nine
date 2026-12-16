//! TR-909 bass drum, modelled block by block from the voicing-board schematic (late board).
//! The reference is `spice/bd.cir`; reads and inferences are listed in `docs/bd-reading.md`.

use crate::linear::{Matrix, Trapezoid, Vector};
use crate::noise;
use crate::voice::{Voice, accent_dac_volts};

const RAIL: f64 = 15.0;
const OPAMP_SAT: f64 = 13.5;
const OPAMP_SLEW: f64 = 1e6;
const VT: f64 = 0.025_85;

// 1SS133 diode, 2SC2603 and 2SA1115 transistors, as in bd.cir.
const DIODE_IS: f64 = 2.5e-9;
const DIODE_NVT: f64 = 1.75 * VT;
const DIODE_DROP: f64 = 0.63;
const D4_DROP: f64 = 0.49;
const BJT_IS: f64 = 1e-14;
const NPN_BF: f64 = 300.0;
const PNP_BF: f64 = 250.0;
const BJT_BR: f64 = 6.0;
const VBE: f64 = 0.65;
const VCE_SAT: f64 = 0.05;

const TRIG_SECONDS: f64 = 2e-3;

// Trigger front end: Q2 base network and load, Q8 base divider
const R3: f64 = 100e3;
const R4: f64 = 47e3;
const C6: f64 = 2.2e-9;
const R19: f64 = 2.2e3;
const R5: f64 = 100e3;
const R6: f64 = 22e3;
// Accent buffer IC11b and the C7 hold timer
const R37: f64 = 10e3;
const R38: f64 = 4.7e3;
const R20: f64 = 6.8e3;
const C7: f64 = 0.033e-6;
const R18: f64 = 470e3;
const R17: f64 = 470e3;
const R32: f64 = 47e3;
const R33: f64 = 1e6;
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
const R36: f64 = 47e3;
const R22: f64 = 10e3;
const C8: f64 = 0.33e-6;
const R58: f64 = 47e3;
const R54: f64 = 470e3;
// ENV2 click envelope
const R41: f64 = 22e3;
const C12: f64 = 0.033e-6;
const R42: f64 = 470e3;
// Click pulse (Q8, Sallen-Key around Q9) and noise
const R14: f64 = 22e3;
const C5: f64 = 6.8e-9;
const C2: f64 = 3.3e-9;
const R7: f64 = 100e3;
const R15: f64 = 100e3;
const R16: f64 = 39e3;
const C4: f64 = 100e-12;
const C3: f64 = 4.7e-9;
const R8: f64 = 10e3;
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
    /// Accent DAC open-circuit voltage (see `voice::accent_dac_volts`).
    pub accent: f64,
}

impl Default for Knobs {
    fn default() -> Self {
        Self { tune: 0.5, decay: 0.5, attack: 1.0, level: 0.5, accent: accent_dac_volts(21) }
    }
}

pub struct BassDrum {
    h: f64,
    knobs: Knobs,
    trig_left: u32,
    d4_anode: f64,
    c7: f64,
    env1_drive: f64,
    env1_junction: f64,
    d8_drop: f64,
    env1: f64,
    env2: f64,
    env3: f64,
    triangle: f64,
    rising: bool,
    shaper: f64,
    e9: f64,
    q8_on: bool,
    click: Trapezoid<7, 2>,
    q12: Vca,
    q6: Vca,
}

impl BassDrum {
    pub fn new(sample_rate: f64, knobs: Knobs) -> Self {
        let h = 1.0 / sample_rate;
        let (a, b) = click_matrices(knobs.attack, true);
        let mut click = Trapezoid::new(&a, &b, h);
        click.state[0] = Q8_ON;
        for _ in 0..(0.2 / h) as usize {
            click.step([0.0, noise_input(noise::HIGH_VOLTS / 2.0)]);
        }
        Self {
            h,
            knobs,
            trig_left: 0,
            d4_anode: RAIL,
            c7: 0.0,
            env1_drive: 0.0,
            env1_junction: 0.0,
            d8_drop: 0.0,
            env1: 0.0,
            env2: 0.0,
            env3: 0.0,
            triangle: 0.0,
            rising: false,
            shaper: 0.0,
            e9: click_nodes(&click.state, &[0.0, 0.0], knobs.attack).e9,
            q8_on: true,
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
            let (a, b) = click_matrices(knobs.attack, self.q8_on);
            self.click.rediscretise(&a, &b, self.h);
        }
        self.knobs = knobs;
    }

    pub fn trigger(&mut self) {
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
    }

    /// `noise` is the shared NOISE net in volts.
    pub fn process(&mut self, noise: f64) -> f64 {
        let h = self.h;
        let k = self.knobs;
        // Q1 holds n1 low for TRIG. Meanwhile Q7 (kicked through C1) resets the VCO and D5 opens Q5;
        // both let go when TRIG ends, as C1 lifts n1 to ~11 V at once.
        let triggered = self.trig_left > 0;
        self.trig_left = self.trig_left.saturating_sub(1);
        let accent = k.accent * (1.0 + R37 / R38);

        let q2_base_current = if triggered {
            self.d4_anode = D4_DROP;
            (RAIL - VBE - D4_DROP) / R3 - VBE / R4
        } else {
            let r3_current = (RAIL - VBE - self.d4_anode) / R3;
            let on = r3_current > VBE / R4;
            let charging = if on { r3_current } else { (RAIL - self.d4_anode) / (R3 + R4) };
            self.d4_anode += h * charging / C6;
            if on { r3_current - VBE / R4 } else { 0.0 }
        };
        let n2 = self.solve_n2(PNP_BF * q2_base_current);
        let q8_on = (RAIL - VBE - n2) / R5 > VBE / R6;

        // Q3 and Q4 let go gradually as C7 runs down: at the microamps their 470k/1M base-emitter
        // resistors leave them, V_BE is well under 0.65 V.
        let q3_vbe = junction(self.c7 / R18, parallel(R18, R17), NPN_BF);
        self.c7 += h * (diode_line(n2, self.c7, R20) - (self.c7 - q3_vbe) / R18) / C7;
        let q3_collector =
            (BJT_IS * ((q3_vbe / VT).exp() - 1.0)).min((accent - VBE - VCE_SAT) / R32);
        let q4_vbe = junction(q3_collector, R33, PNP_BF);
        let d9_current = self.solve_env1_drive(accent, BJT_IS * ((q4_vbe / VT).exp() - 1.0));
        self.env1 += h
            * (d9_current - self.env1 / (R58 + 1e6 * audio_taper(k.decay)) - self.q12.base_current)
            / C8;

        let q5_line = if triggered { (accent - VCE_SAT - self.env2) / R41 } else { 0.0 };
        self.env2 += h * (q5_line - self.q6.base_current) / C12;

        let env3_discharge = parallel(R57 + 100e3 * audio_taper(k.tune), R26);
        self.env3 += h * (diode_line(n2, self.env3, R21) - self.env3 / env3_discharge) / C9;

        let cv = R28 / R26 * self.env3 + R28 / R27 * RAIL;
        self.advance_triangle(cv, triggered);
        self.shaper = solve_shaper(self.triangle, self.shaper);
        let body =
            self.shaper * R43 / (R53 + R43) - self.q12.collector_current * parallel(R43, R53);

        if q8_on != self.q8_on {
            let (a, b) = click_matrices(k.attack, q8_on);
            self.click.rediscretise(&a, &b, h);
            if q8_on {
                self.click.state[0] = Q8_ON;
            }
            self.q8_on = q8_on;
        }
        let input = [self.env1_drive, noise_input(noise)];
        self.click.step(input);
        let nodes = click_nodes(&self.click.state, &input, k.attack);
        self.e9 = nodes.e9;
        let (attack_node, attack_source) = attack_output(nodes.mix, k.attack);
        let click = attack_node - self.q6.collector_current * attack_source;

        self.q12.solve(self.env1, body, R54);
        self.q6.solve(self.env2, click, R42);
        let feedback = 100e3 * k.level + 100.0;
        (-feedback * (self.q12.emitter_current + self.q6.emitter_current))
            .clamp(-OPAMP_SAT, OPAMP_SAT)
    }

    /// Q2's collector (n2) given the current Q2 can pass: R19, the D6 and D7 charging paths, and
    /// Q8's base through R5. Saturated, it sits at the rail.
    fn solve_n2(&self, available: f64) -> f64 {
        let load = |n2: f64| {
            let r5 = if (RAIL - VBE - n2) / R5 > VBE / R6 {
                (n2 - RAIL + VBE) / R5
            } else {
                (n2 - RAIL) / (R5 + R6)
            };
            n2 / R19 + diode_line(n2, self.c7, R20) + diode_line(n2, self.env3, R21) + r5
        };
        let (mut low, mut high) = (0.0, RAIL - VCE_SAT);
        if load(high) <= available {
            return high;
        }
        for _ in 0..40 {
            let mid = 0.5 * (low + high);
            if load(mid) > available { high = mid } else { low = mid }
        }
        low
    }

    /// Q4's collector (`env1_drive`, also R8's return) and the R35 junction: D9 into C8, D8 into the
    /// R36/R22 divider. Saturated, Q4 holds the line at the accent level; off, it floats with Q9's
    /// emitter. Returns D9's current.
    fn solve_env1_drive(&mut self, accent: f64, q4_current: f64) -> f64 {
        let (d8_source, d8_resistance) = (RAIL * R22 / (R36 + R22), parallel(R36, R22));
        let floating_gain = (1.0 / R35) / (1.0 / R8 + 1.0 / R35);
        let mut j = self.env1_junction;
        let (mut drive, mut d9) = (0.0, 0.0);
        for _ in 0..100 {
            let floating = (self.e9 / R8 + q4_current + j / R35) / (1.0 / R8 + 1.0 / R35);
            let saturated = floating > accent - VCE_SAT;
            drive = if saturated { accent - VCE_SAT } else { floating };
            let d9_exp = ((j - self.env1) / DIODE_NVT).exp();
            d9 = DIODE_IS * (d9_exp - 1.0);
            let (d8, d8_slope) = diode_series(j - d8_source, d8_resistance, &mut self.d8_drop);
            let f = (drive - j) / R35 - d9 - d8;
            let drive_slope = if saturated { 0.0 } else { floating_gain };
            let slope = (drive_slope - 1.0) / R35 - DIODE_IS * d9_exp / DIODE_NVT - d8_slope;
            let step = (f / slope).clamp(-1.0, 1.0);
            j -= step;
            if step.abs() < 1e-9 {
                break;
            }
        }
        self.env1_junction = j;
        self.env1_drive = drive;
        d9
    }

    fn advance_triangle(&mut self, cv: f64, reset: bool) {
        if reset {
            // Q11 shorts C14 through R51 while D12 holds the comparator high: the ramp restarts upwards.
            self.triangle = 0.0;
            self.rising = true;
            return;
        }
        let threshold = OPAMP_SAT * R50 / (R49 + R50);
        let slope = cv / (R59 * C14);
        // Q10 flips the ramp once the comparator has slewed half its swing.
        let turn = threshold + slope * OPAMP_SAT / OPAMP_SLEW;
        self.triangle += if self.rising { slope * self.h } else { -slope * self.h };
        if self.triangle > turn {
            self.triangle = 2.0 * turn - self.triangle;
            self.rising = false;
        } else if self.triangle < -turn {
            self.triangle = -2.0 * turn - self.triangle;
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

/// Current through a 1SS133 and a resistor from a stiff `line` into a capacitor at `v`.
fn diode_line(line: f64, v: f64, resistor: f64) -> f64 {
    (line - DIODE_DROP - v).max(0.0) / resistor
}

/// 1SS133 in series with `resistance` across `volts`: current and its slope. `drop` is the diode
/// voltage, kept between calls as the Newton start.
fn diode_series(volts: f64, resistance: f64, drop: &mut f64) -> (f64, f64) {
    let mut vd = drop.min(volts);
    for _ in 0..50 {
        let i = DIODE_IS * ((vd / DIODE_NVT).exp() - 1.0);
        let f = i * resistance + vd - volts;
        let slope = DIODE_IS * (vd / DIODE_NVT).exp() / DIODE_NVT * resistance + 1.0;
        let step = (f / slope).clamp(-0.1, 0.1);
        vd -= step;
        if step.abs() < 1e-10 {
            break;
        }
    }
    *drop = vd;
    let conductance = DIODE_IS * (vd / DIODE_NVT).exp() / DIODE_NVT;
    (DIODE_IS * ((vd / DIODE_NVT).exp() - 1.0), conductance / (1.0 + conductance * resistance))
}

/// Base-emitter voltage of a transistor fed `current` into its base node, shunted by `shunt`.
fn junction(current: f64, shunt: f64, beta: f64) -> f64 {
    let mut v = 0.5;
    for _ in 0..60 {
        let e = (v / VT).exp();
        let f = BJT_IS * (e - 1.0) / beta + v / shunt - current;
        let step = (f / (BJT_IS * e / (beta * VT) + 1.0 / shunt)).clamp(-0.05, 0.05);
        v -= step;
        if step.abs() < 1e-10 {
            break;
        }
    }
    v
}

/// NOISE net through the R10/R9 divider, as a Thevenin source for the click network.
fn noise_input(noise: f64) -> f64 {
    noise * R9 / (R10 + R9)
}

/// Saturated transistor (Q12, Q6) used as a voltage-controlled resistor: collector on a ~47 ohm
/// signal node, base fed from an envelope through 470k, emitter into IC11a's virtual ground.
#[derive(Default)]
struct Vca {
    base: f64,
    base_current: f64,
    collector_current: f64,
    emitter_current: f64,
}

impl Vca {
    fn solve(&mut self, envelope: f64, collector: f64, base_resistor: f64) {
        let mut vb = self.base.min(1.0);
        let (mut forward, mut reverse, mut ib) = (0.0, 0.0, 0.0);
        for _ in 0..30 {
            forward = BJT_IS * ((vb / VT).exp() - 1.0);
            reverse = BJT_IS * (((vb - collector) / VT).exp() - 1.0);
            ib = forward / NPN_BF + reverse / BJT_BR;
            let slope = (forward + BJT_IS) / (NPN_BF * VT) + (reverse + BJT_IS) / (BJT_BR * VT);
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

/// Q8's collector while Q8 is on (its base pulled through R5 to n2 at rest): C5 then holds still.
const Q8_ON: f64 = RAIL - VCE_SAT;

struct ClickNodes {
    sk: f64,
    e9: f64,
    mix: f64,
}

// Click network states: C5 (= Q8 collector), C2, C4 (= Q9 base), C3 (Q9 emitter - Sallen-Key node),
// C11, C15, C13 (= noise filter output). Inputs: Q4's collector (R8's return), noise Thevenin source.
// Q9 stays off: R8 holds its emitter at or above the base.
fn click_nodes(x: &Vector<7>, u: &Vector<2>, attack: f64) -> ClickNodes {
    let g_mix = 1.0 / R44 + 1.0 / R45 + 1.0 / R56 + 1.0 / (attack_resistance(attack) + R55);
    let nodes = |sk: f64| {
        let e9 = sk + x[3];
        let c11 = e9 - x[4];
        let mix = (c11 / R44 + x[6] / R45) / g_mix;
        let c3_current = (u[0] - e9) / R8 - (c11 - mix) / R44;
        let residual = (x[0] - x[1] - sk) / R7 + c3_current - sk / R15 - (sk - x[2]) / R16;
        (ClickNodes { sk, e9, mix }, residual)
    };
    let (r0, r1) = (nodes(0.0).1, nodes(1.0).1);
    nodes(r0 / (r0 - r1)).0
}

fn click_derivative(x: &Vector<7>, u: &Vector<2>, attack: f64, q8_on: bool) -> Vector<7> {
    let n = click_nodes(x, u, attack);
    let c2_current = (x[0] - x[1] - n.sk) / R7;
    let c11_current = (n.e9 - x[4] - n.mix) / R44;
    let r46_current = (u[1] - x[5] - x[6]) / (parallel(R10, R9) + R46);
    [
        if q8_on { 0.0 } else { (-x[0] / R14 - c2_current) / C5 },
        c2_current / C2,
        (n.sk - x[2]) / (R16 * C4),
        ((u[0] - n.e9) / R8 - c11_current) / C3,
        c11_current / C11,
        r46_current / C15,
        (r46_current - (x[6] - n.mix) / R45) / C13,
    ]
}

fn attack_resistance(attack: f64) -> f64 {
    500.0 * (1.0 - attack) + 0.1
}

/// Voltage at Q6's collector node (R55) with Q6 open, and the source resistance seen from it.
fn attack_output(mix: f64, attack: f64) -> (f64, f64) {
    let vr3 = attack_resistance(attack);
    let mix_source = 1.0 / (1.0 / R44 + 1.0 / R45 + 1.0 / R56);
    (mix * R55 / (vr3 + R55), parallel(R55, vr3 + mix_source))
}

fn click_matrices(attack: f64, q8_on: bool) -> (Matrix<7, 7>, Matrix<7, 2>) {
    let mut a: Matrix<7, 7> = [[0.0; 7]; 7];
    let mut b: Matrix<7, 2> = [[0.0; 2]; 7];
    for j in 0..7 {
        let mut unit = [0.0; 7];
        unit[j] = 1.0;
        let column = click_derivative(&unit, &[0.0; 2], attack, q8_on);
        for i in 0..7 {
            a[i][j] = column[i];
        }
    }
    for k in 0..2 {
        let mut unit = [0.0; 2];
        unit[k] = 1.0;
        let column = click_derivative(&[0.0; 7], &unit, attack, q8_on);
        for i in 0..7 {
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
