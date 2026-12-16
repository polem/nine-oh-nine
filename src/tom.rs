//! TR-909 LOW / MID / HIGH TOM, modelled block by block from the voicing-board schematic.
//! The three toms share one circuit and differ only in capacitors. Component refs are the LOW TOM's.
//! The reference is `spice/tom.cir`; reads and stubs are listed in `docs/tom-reading.md`.

use crate::linear::{Matrix, Trapezoid, Vector};
use crate::noise;
use crate::voice::Voice;

const RAIL: f64 = 15.0;
const OPAMP_SAT: f64 = 13.5;
const OPAMP_SLEW: f64 = 1e6;
const VT: f64 = 0.025_85;

// 1SS133 diode and 2SC2603 transistor, as in tom.cir.
const DIODE_IS: f64 = 2.5e-9;
const DIODE_NVT: f64 = 1.75 * VT;
const BJT_IS: f64 = 1e-14;
const BJT_BF: f64 = 300.0;
const BJT_BR: f64 = 6.0;
const VBE: f64 = 0.65;
const VCE_SAT: f64 = 0.03;

const TRIG_SECONDS: f64 = 2e-3;

// TUNE divider and CV generator IC14a/b
const R113: f64 = 68e3;
const VR10: f64 = 10e3;
const R112: f64 = 10e3;
const R60: f64 = 2.2e6;
const R61: f64 = 470e3;
const R64: f64 = 100e3;
const R66: f64 = 100e3;
const C16: f64 = 0.1e-6;
const C17: f64 = 0.047e-6;
// VCO: comparator hysteresis R69/R67, integrator input R73, reset R71 / R72
const R67: f64 = 100e3;
const R69: f64 = 100e3;
const R73: f64 = 47e3;
const R71: f64 = 10e3;
const R72: f64 = 1e6;
// Shapers and VCA emitter nodes (VCO1: R103, R104, R99; the other two use the same values)
const R103: f64 = 10e3;
const R104: f64 = 2.2e3;
const R99: f64 = 47.0;
const R102: f64 = 1e3;
const R101: f64 = 1e6;
const R114: f64 = 22e3;
// VCA base resistors and envelopes
const R107: f64 = 470e3;
const R108: f64 = 220e3;
const R109: f64 = 220e3;
const R110: f64 = 470e3;
const R100: f64 = 100e3;
const R111: f64 = 56e3;
const VR11: f64 = 500e3;
const VR12: f64 = 50e3;
// TOM NOISE: R190/C161 low-pass, Sallen-Key high-pass IC27b, inverting sum IC27a
const R190: f64 = 22e3;
const C161: f64 = 4.7e-9;
const C51: f64 = 4.7e-9;
const C52: f64 = 4.7e-9;
const R191: f64 = 10e3;
const R192: f64 = 220e3;
const R194: f64 = 47e3;
const R193: f64 = 22e3;
const C27: f64 = 4.7e-9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TomKind {
    Low,
    Mid,
    High,
}

/// The capacitors that set each tom apart (LOW / MID / HIGH refs in the doc comments).
struct Parts {
    /// C18 / C32 / C97, C19 / C33 / C102, C20 / C34 / C103: VCO1, VCO2, VCO3 integrators.
    vco: [f64; 3],
    /// C24 / C38 / C101: Q18 one-shot.
    boost: f64,
    /// C22 / C36 / C99
    env1: f64,
    /// C23 / C37 / (unnumbered)
    env2: f64,
    /// C25 / C39 / C106
    env3: f64,
    /// C21 / C35 / C98: DECAY hold.
    hold: f64,
}

impl TomKind {
    fn parts(self) -> Parts {
        match self {
            TomKind::Low => Parts {
                vco: [22e-9, 33e-9, 12e-9],
                boost: 10e-9,
                env1: 0.22e-6,
                env2: 0.68e-6,
                env3: 0.056e-6,
                hold: 0.68e-6,
            },
            TomKind::Mid => Parts {
                vco: [18e-9, 27e-9, 10e-9],
                boost: 6.8e-9,
                env1: 0.15e-6,
                env2: 0.47e-6,
                env3: 0.056e-6,
                hold: 0.47e-6,
            },
            TomKind::High => Parts {
                vco: [15e-9, 22e-9, 8.2e-9],
                boost: 5.6e-9,
                env1: 0.15e-6,
                env2: 0.47e-6,
                env3: 0.047e-6,
                hold: 0.47e-6,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Knobs {
    /// VR10 10k(B), 0..1
    pub tune: f64,
    /// VR12 50k(B), 0..1
    pub level: f64,
    /// VR11 500k(B), 0..1
    pub decay: f64,
    /// ACCENT level gated onto the envelopes during TRIG, in volts (stubbed IC18b level).
    pub accent: f64,
}

impl Default for Knobs {
    fn default() -> Self {
        Self { tune: 0.5, level: 0.5, decay: 0.5, accent: 10.0 }
    }
}

pub struct Tom {
    h: f64,
    parts: Parts,
    knobs: Knobs,
    trig_left: u32,
    /// C16, C17
    env4: [f64; 2],
    /// VCO1, VCO2, VCO3
    vco: [Vco; 3],
    shaper: [f64; 3],
    vca: [Vca; 3],
    boost: f64,
    env1: f64,
    env2: f64,
    env3: f64,
    hold: f64,
    tom_noise: Trapezoid<4, 1>,
}

impl Tom {
    pub fn new(sample_rate: f64, kind: TomKind) -> Self {
        let h = 1.0 / sample_rate;
        let (a, b) = tom_noise_matrices();
        let mut tom_noise = Trapezoid::new(&a, &b, h);
        for _ in 0..(0.1 / h) as usize {
            tom_noise.step([noise::HIGH_VOLTS / 2.0]);
        }
        Self {
            h,
            parts: kind.parts(),
            knobs: Knobs::default(),
            trig_left: 0,
            env4: [0.0; 2],
            vco: [Vco::default(); 3],
            shaper: [0.0; 3],
            vca: Default::default(),
            boost: 0.0,
            env1: 0.0,
            env2: 0.0,
            env3: 0.0,
            hold: 0.0,
            tom_noise,
        }
    }

    pub fn knobs(&self) -> Knobs {
        self.knobs
    }

    pub fn set_knobs(&mut self, knobs: Knobs) {
        self.knobs = knobs;
    }

    pub fn trigger(&mut self) {
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
    }

    /// `noise` is the shared NOISE net in volts.
    pub fn process(&mut self, noise: f64) -> f64 {
        let h = self.h;
        let k = self.knobs;
        let p = &self.parts;
        let triggered = self.trig_left > 0;
        self.trig_left = self.trig_left.saturating_sub(1);
        // Q15 pulls the reset line to +15 V, Q17 gates ACCENT onto the envelope line.
        let reset_line = triggered.then_some(RAIL - VCE_SAT);
        let accent_line = triggered.then_some(k.accent - VCE_SAT);

        let vdd = RAIL * (R112 + VR10 * k.tune) / (R113 + VR10 + R112);
        let vss = -R64 * (vdd / R66 + self.env4[0] / R60 + self.env4[1] / R61);
        self.env4[0] = charge(self.env4[0], reset_line, C16, self.env4[0] / R60, h);
        self.env4[1] = charge(self.env4[1], reset_line, C17, self.env4[1] / R61, h);

        let threshold = OPAMP_SAT * R67 / (R67 + R69);
        for (vco, c) in self.vco.iter_mut().zip(p.vco) {
            vco.advance(triggered, vdd, vss, threshold, R73 * c, h);
        }

        // Q18's base conducts into whichever junction is lower: the shaper node, or VCO1 on its negative swing.
        let q18_drive = (self.boost - VBE - self.shaper[0].min(self.vco[0].triangle)).max(0.0) / R101;
        self.boost = charge(self.boost, reset_line, p.boost, q18_drive, h);
        self.shaper[0] = solve_shaper(self.vco[0].triangle, self.shaper[0], q18_drive);
        self.shaper[1] = solve_shaper(self.vco[1].triangle, self.shaper[1], 0.0);
        self.shaper[2] = solve_shaper(self.vco[2].triangle, self.shaper[2], 0.0);

        self.tom_noise.step([noise]);
        let tom_noise = -self.tom_noise.state[3];

        let [vca1, vca2, vca3] = &mut self.vca;
        let i107 = (self.env1 - vca1.base) / R107;
        let i108 = (self.env2 - vca1.base) / R108;
        let i109 = (self.env2 - vca2.base) / R109;
        let i110 = (self.env3 - vca3.base) / R110;
        let hold_load = self.hold / (VR11 * k.decay + R111) + (self.hold - self.env2) / R100;
        self.env1 = charge(self.env1, accent_line, p.env1, i107, h);
        self.env3 = charge(self.env3, accent_line, p.env3, i110, h);
        self.hold = charge(self.hold, accent_line, p.hold, hold_load, h);
        self.env2 += h * ((self.hold - self.env2) / R100 - i108 - i109) / p.env2;

        let node = parallel(R99, R104);
        let e1 = self.shaper[0] * R99 / (R104 + R99) + vca1.emitter_current * node;
        let e2 = self.shaper[1] * R99 / (R104 + R99) + vca2.emitter_current * node;
        let noisy = parallel(node, R114);
        let e3 = (self.shaper[2] / R104 + tom_noise / R114) * noisy + vca3.emitter_current * noisy;
        let q19_base = (self.env1 / R107 + self.env2 / R108) * parallel(R107, R108);
        vca1.solve(q19_base, e1, parallel(R107, R108));
        vca2.solve(self.env2, e2, R109);
        vca3.solve(self.env3, e3, R110);

        let feedback = VR12 * k.level + 100.0;
        let collectors = vca1.collector_current + vca2.collector_current + vca3.collector_current;
        (feedback * collectors).clamp(-OPAMP_SAT, OPAMP_SAT)
    }
}

impl Voice for Tom {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.knobs.accent = accent_volts;
        self.trigger();
    }

    /// Panel order: TUNE, LEVEL, DECAY.
    fn set_knob(&mut self, knob: usize, position: f64) {
        match knob {
            0 => self.knobs.tune = position,
            1 => self.knobs.level = position,
            2 => self.knobs.decay = position,
            _ => {}
        }
    }

    fn process(&mut self, noise: f64) -> f64 {
        self.process(noise)
    }
}

/// Schmitt comparator, 4069UB inverter pair swinging between VDD and VSS, and R73 integrator.
/// The triangle rises at |VSS| / R73 C and falls at VDD / R73 C, so the pitch bend on VSS
/// only stretches the rising half.
#[derive(Clone, Copy, Default)]
struct Vco {
    triangle: f64,
    rising: bool,
}

impl Vco {
    fn advance(&mut self, reset: bool, vdd: f64, vss: f64, threshold: f64, rc: f64, h: f64) {
        if reset {
            // Comparator held low through D13/R62, inverters at VDD, Q13 puts R71 across the capacitor.
            // Q13's emitter faces R71, so a positive triangle drives it in reverse, limited to Br Ib.
            let ib = (RAIL - VCE_SAT - VBE) / R72;
            let q13 = (self.triangle / R71).clamp(-BJT_BF * ib, BJT_BR * ib);
            self.triangle -= h * (vdd / R73 + q13) * R73 / rc;
            self.rising = false;
            return;
        }
        let (up, down) = (-vss / rc, vdd / rc);
        // The inverters flip once the comparator has slewed half its swing.
        let delay = OPAMP_SAT / OPAMP_SLEW;
        if self.rising {
            self.triangle += up * h;
            let turn = threshold + up * delay;
            if self.triangle > turn {
                self.triangle = turn - (self.triangle - turn) / up * down;
                self.rising = false;
            }
        } else {
            self.triangle -= down * h;
            let turn = -threshold - down * delay;
            if self.triangle < turn {
                self.triangle = turn + (turn - self.triangle) / down * up;
                self.rising = true;
            }
        }
    }
}

/// Capacitor fed through a 1SS133 from `line` (when it is driven) and drained by `load` amps;
/// backward Euler, since the diode's conductance is far stiffer than the sample period.
fn charge(v: f64, line: Option<f64>, c: f64, load: f64, h: f64) -> f64 {
    let free = v - h * load / c;
    let Some(line) = line else { return free };
    let mut x = free.max(line - 0.6);
    for _ in 0..50 {
        let diode = DIODE_IS * (((line - x) / DIODE_NVT).exp() - 1.0);
        let f = c * (x - free) / h - diode;
        let slope = c / h + DIODE_IS * ((line - x) / DIODE_NVT).exp() / DIODE_NVT;
        let step = (f / slope).clamp(-0.1, 0.1);
        x -= step;
        if step.abs() < 1e-9 {
            break;
        }
    }
    x
}

/// R103 into the antiparallel diode pair, loaded by R104 + R99. For VCO1, Q18 bridges R103 with R102
/// while C24 keeps its base driven: forward up to Bf Ib, reverse up to Br Ib.
fn solve_shaper(triangle: f64, guess: f64, q18_base_current: f64) -> f64 {
    let load = R104 + R99;
    let mut v = guess;
    for _ in 0..30 {
        let x = v / DIODE_NVT;
        let bridge = (triangle - v) / R102;
        let limit = (-BJT_BR * q18_base_current, BJT_BF * q18_base_current);
        let q18 = bridge.clamp(limit.0, limit.1);
        let q18_slope = if bridge > limit.0 && bridge < limit.1 { 1.0 / R102 } else { 0.0 };
        let f = (triangle - v) / R103 + q18 - 2.0 * DIODE_IS * x.sinh() - v / load;
        let slope = 1.0 / R103 + q18_slope + 2.0 * DIODE_IS * x.cosh() / DIODE_NVT + 1.0 / load;
        let step = (f / slope).clamp(-0.1, 0.1);
        v += step;
        if step.abs() < 1e-10 {
            break;
        }
    }
    v
}

/// Saturated transistor (Q19, Q20, Q21) used as a voltage-controlled resistor: emitter on a 47 ohm
/// signal node, base fed from an envelope, collector into IC18a's virtual ground.
#[derive(Default)]
struct Vca {
    base: f64,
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
        self.collector_current = forward - reverse - reverse / BJT_BR;
        self.emitter_current = self.collector_current + ib;
    }
}

// TOM NOISE states: C161 (= R190 node), C51, C52, C27 (= -IC27a output). Input: NOISE net.
fn tom_noise_derivative(x: &Vector<4>, u: &Vector<1>) -> Vector<4> {
    let n2 = x[0] - x[1];
    let n3 = n2 - x[2];
    let c52_current = n3 / R192;
    let c51_current = c52_current - (n3 - n2) / R191;
    [
        ((u[0] - x[0]) / R190 - c51_current) / C161,
        c51_current / C51,
        c52_current / C52,
        (n3 / R194 - x[3] / R193) / C27,
    ]
}

fn tom_noise_matrices() -> (Matrix<4, 4>, Matrix<4, 1>) {
    let mut a: Matrix<4, 4> = [[0.0; 4]; 4];
    for j in 0..4 {
        let mut unit = [0.0; 4];
        unit[j] = 1.0;
        let column = tom_noise_derivative(&unit, &[0.0]);
        for i in 0..4 {
            a[i][j] = column[i];
        }
    }
    let column = tom_noise_derivative(&[0.0; 4], &[1.0]);
    (a, column.map(|v| [v]))
}

fn parallel(a: f64, b: f64) -> f64 {
    a * b / (a + b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    /// VCO1 triangle for `seconds`, the hit (if any) at sample 0. NOISE is held constant (noise off).
    fn vco1(kind: TomKind, hit: bool, seconds: f64) -> Vec<f64> {
        let mut tom = Tom::new(SR, kind);
        if hit {
            tom.trigger();
        }
        (0..(seconds * SR) as usize)
            .map(|_| {
                tom.process(noise::HIGH_VOLTS / 2.0);
                tom.vco[0].triangle
            })
            .collect()
    }

    /// Mean frequency over the two periods that follow `ms`, as spice/tom.cir's analysis measures it.
    fn frequency_at(triangle: &[f64], ms: f64) -> f64 {
        let up: Vec<f64> = ((ms / 1000.0 * SR) as usize..triangle.len())
            .filter(|&i| triangle[i - 1] < 0.0 && triangle[i] >= 0.0)
            .map(|i| i as f64 - triangle[i] / (triangle[i] - triangle[i - 1]))
            .take(3)
            .collect();
        2.0 * SR / (up[2] - up[0])
    }

    fn assert_close(actual: f64, expected: f64, tolerance: f64) {
        assert!((actual / expected - 1.0).abs() < tolerance, "{actual} vs reference {expected}");
    }

    // Within 1%: ngspice's triangle is read from its 10 us output grid.

    #[test]
    fn vco1_rests_at_the_reference_pitch_of_each_tom() {
        assert_close(frequency_at(&vco1(TomKind::Low, false, 0.3), 200.0), 91.03, 0.01);
        assert_close(frequency_at(&vco1(TomKind::Mid, false, 0.3), 200.0), 111.08, 0.01);
        assert_close(frequency_at(&vco1(TomKind::High, false, 0.3), 200.0), 133.21, 0.01);
    }

    #[test]
    fn vco1_bends_down_from_the_hit_like_the_reference() {
        let low = vco1(TomKind::Low, true, 0.3);

        assert_close(frequency_at(&low, 10.0), 114.8, 0.01);
        assert_close(frequency_at(&low, 40.0), 104.4, 0.01);
        assert_close(frequency_at(&low, 150.0), 96.3, 0.01);
        assert_close(frequency_at(&vco1(TomKind::Mid, true, 0.1), 10.0), 142.7, 0.01);
        assert_close(frequency_at(&vco1(TomKind::High, true, 0.1), 10.0), 168.4, 0.01);
    }
}
