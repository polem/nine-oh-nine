//! TR-909 LOW / MID / HIGH TOM and the TOM NOISE they share, modelled block by block from the voicing-board schematic.
//! The three toms share one circuit and differ only in capacitors and R167. Component refs are the LOW TOM's.
//! The reference is `spice/tom.cir`; reads and inferences are listed in `docs/tom-reading.md`.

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
// 2SA1115
const PNP_BF: f64 = 250.0;

const TRIG_SECONDS: f64 = 2e-3;
// Newton converges quadratically: once a step falls below this, what is left is far below it.
const NEWTON_TOLERANCE: f64 = 1e-5;
// Below this base drive a VCA conducts under 1e-10 A, microvolts at the output: treat it as off.
const VCA_CUTOFF: f64 = 0.25;

// Accent buffer IC18b: R118 to -15 V
const R118: f64 = 220e3;
const R119: f64 = 10e3;
const R120: f64 = 4.7e3;
// Q17 base resistor
const R97: f64 = 100e3;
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
// Shapers and VCA collector nodes (VCO1: R103, R104, R99)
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
// TOM NOISE, late board (SN 426700 up): R190/C161 low-pass, Sallen-Key high-pass IC27b, IC27a inverting sum
const R190: f64 = 22e3;
const C161: f64 = 4.7e-9;
const C51: f64 = 4.7e-9;
const C52: f64 = 4.7e-9;
const R191: f64 = 10e3;
const R192: f64 = 220e3;
const R193: f64 = 22e3;
const R194: f64 = 100e3;
const C53: f64 = 0.047e-6;
const R195: f64 = 1e3;
const R199: f64 = 47.0;
const C54: f64 = 4.7e-9;
const R198: f64 = 100e3;
const R200: f64 = 100e3;

/// The parts that set each tom apart (LOW / MID / HIGH refs in the doc comments).
struct Parts {
    /// C18 / C32 / C97, C19 / C33 / C102, C20 / C34 / C103: VCO1, VCO2, VCO3 integrators.
    vco: [f64; 3],
    /// C24 / C38 / C101: Q18 one-shot.
    boost: f64,
    /// C22 / C36 / C99
    env1: f64,
    /// C23 / C37 / C100
    env2: f64,
    /// C25 / C39 / C106
    env3: f64,
    /// C21 / C35 / C98: DECAY hold.
    hold: f64,
    /// R106 / R167 / R355: VCO2 shaper into its VCA node.
    vco2_series: f64,
}

const PARTS: [Parts; 3] = [
    Parts { vco: [22e-9, 33e-9, 12e-9], boost: 10e-9, env1: 0.22e-6, env2: 0.68e-6, env3: 0.056e-6, hold: 0.68e-6, vco2_series: 2.2e3 },
    Parts { vco: [18e-9, 27e-9, 10e-9], boost: 6.8e-9, env1: 0.15e-6, env2: 0.47e-6, env3: 0.056e-6, hold: 0.47e-6, vco2_series: 22e3 },
    Parts { vco: [15e-9, 22e-9, 8.2e-9], boost: 5.6e-9, env1: 0.15e-6, env2: 0.47e-6, env3: 0.047e-6, hold: 0.47e-6, vco2_series: 2.2e3 },
];

/// LOW, MID and HIGH TOM with their shared TOM NOISE. `variant` 0/1/2 picks the tom; knob `tom * 3 + k`
/// with k = TUNE, LEVEL, DECAY. Each tom has its own output on the multi-jack board; `process` sums them.
pub struct Toms {
    toms: [Tom; 3],
    tom_noise: TomNoise,
}

impl Toms {
    pub fn new(sample_rate: f64) -> Self {
        let h = 1.0 / sample_rate;
        Self { toms: PARTS.each_ref().map(|parts| Tom::new(h, parts)), tom_noise: TomNoise::new(h) }
    }
}

impl Voice for Toms {
    fn trigger(&mut self, variant: usize, accent_volts: f64) {
        self.toms[variant].trigger(accent_volts);
    }

    fn set_knob(&mut self, knob: usize, position: f64) {
        let tom = &mut self.toms[knob / 3];
        match knob % 3 {
            0 => tom.tune = position,
            1 => tom.level = position,
            _ => tom.decay = position,
        }
    }

    fn process(&mut self, noise: f64) -> f64 {
        let mut out = [0.0; 3];
        self.process_outputs(noise, &mut out);
        out.iter().sum()
    }

    fn process_outputs(&mut self, noise: f64, out: &mut [f64]) {
        let lines = self.toms.each_ref().map(|tom| tom.accent_line());
        let trig = lines.iter().any(Option::is_some);
        let accent_line = lines.into_iter().flatten().reduce(f64::max);
        let tom_noise = self.tom_noise.process(noise, trig, accent_line);
        for ((tom, line), out) in self.toms.iter_mut().zip(lines).zip(out) {
            *out = tom.process(tom_noise, line);
        }
    }
}

struct Tom {
    h: f64,
    parts: &'static Parts,
    tune: f64,
    level: f64,
    decay: f64,
    trig_left: u32,
    /// IC18b output, held by the accent DAC latch for the hit.
    accent: f64,
    /// C16, C17
    env4: [f64; 2],
    /// VCO1, VCO2, VCO3
    vco: [Vco; 3],
    shaper: [Shaper; 3],
    vca: [Vca; 3],
    boost: f64,
    env1: f64,
    env2: f64,
    env3: f64,
    hold: f64,
}

impl Tom {
    fn new(h: f64, parts: &'static Parts) -> Self {
        Self {
            h,
            parts,
            tune: 0.5,
            level: 0.5,
            decay: 0.5,
            trig_left: 0,
            accent: 0.0,
            env4: [0.0; 2],
            vco: parts.vco.map(Vco::new),
            shaper: [Shaper::new(R104), Shaper::new(parts.vco2_series), Shaper::new(R104)],
            vca: Default::default(),
            boost: 0.0,
            env1: 0.0,
            env2: 0.0,
            env3: 0.0,
            hold: 0.0,
        }
    }

    fn trigger(&mut self, accent_dac_volts: f64) {
        let v = accent_dac_volts;
        self.accent = (v + R119 * (v / R120 + (v + RAIL) / R118)).clamp(-OPAMP_SAT, OPAMP_SAT);
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
    }

    /// Q17 gates IC18b onto the envelope line (and D26 into C54) during TRIG; it floats otherwise.
    /// Its base current through R97 (D18 onto Q16) caps what it can pour into the envelope capacitors,
    /// so the line ramps for the first few hundred microseconds.
    fn accent_line(&self) -> Option<f64> {
        if self.trig_left == 0 {
            return None;
        }
        let line = self.accent - VCE_SAT;
        let limit = PNP_BF * (self.accent - 2.0 * VBE) / R97;
        if self.charging_current(line) <= limit {
            return Some(line);
        }
        let (mut low, mut high) = (0.0, line);
        for _ in 0..30 {
            let mid = 0.5 * (low + high);
            if self.charging_current(mid) > limit { high = mid } else { low = mid }
        }
        Some(low)
    }

    fn charging_current(&self, line: f64) -> f64 {
        let [env1, env3, hold] = self.charge_envelopes(Some(line));
        let p = self.parts;
        (p.env1 * (env1 - self.env1) + p.env3 * (env3 - self.env3) + p.hold * (hold - self.hold)) / self.h
            + self.envelope_loads().iter().sum::<f64>()
    }

    /// C22 drains into Q19's base, C25 into Q21's, C21 into DECAY and ENV2.
    fn envelope_loads(&self) -> [f64; 3] {
        let [vca1, _, vca3] = &self.vca;
        [
            (self.env1 - vca1.base) * (1.0 / R107),
            (self.env3 - vca3.base) * (1.0 / R110),
            self.hold / (VR11 * self.decay + R111) + (self.hold - self.env2) * (1.0 / R100),
        ]
    }

    /// ENV1, ENV3 and the DECAY hold after one sample, charged from `accent_line` through D24, D25, D19.
    fn charge_envelopes(&self, accent_line: Option<f64>) -> [f64; 3] {
        let (p, h) = (self.parts, self.h);
        let [i107, i110, hold_load] = self.envelope_loads();
        [
            charge(self.env1, accent_line, p.env1, i107, h),
            charge(self.env3, accent_line, p.env3, i110, h),
            charge(self.hold, accent_line, p.hold, hold_load, h),
        ]
    }

    fn process(&mut self, tom_noise: f64, accent_line: Option<f64>) -> f64 {
        let h = self.h;
        let p = self.parts;
        let triggered = accent_line.is_some();
        self.trig_left = self.trig_left.saturating_sub(1);
        // Q15 pulls the reset line to +15 V during TRIG.
        let reset_line = triggered.then_some(RAIL - VCE_SAT);

        let vdd = (R112 + VR10 * self.tune) * (RAIL / (R113 + VR10 + R112));
        let vss = -(vdd * (R64 / R66) + self.env4[0] * (R64 / R60) + self.env4[1] * (R64 / R61));
        self.env4[0] = charge(self.env4[0], reset_line, C16, self.env4[0] * (1.0 / R60), h);
        self.env4[1] = charge(self.env4[1], reset_line, C17, self.env4[1] * (1.0 / R61), h);

        let threshold = OPAMP_SAT * R67 / (R67 + R69);
        for vco in &mut self.vco {
            vco.advance(triggered, vdd, vss, threshold, h);
        }

        // Q18's base conducts into whichever junction is lower: the shaper node, or VCO1 on its negative swing.
        let q18_drive = (self.boost - VBE - self.shaper[0].v.min(self.vco[0].triangle)).max(0.0) * (1.0 / R101);
        self.boost = charge(self.boost, reset_line, p.boost, q18_drive, h);
        self.shaper[0].solve(self.vco[0].triangle, q18_drive);
        self.shaper[1].solve(self.vco[1].triangle, 0.0);
        self.shaper[2].solve(self.vco[2].triangle, 0.0);

        let [env1, env3, hold] = self.charge_envelopes(accent_line);
        let [vca1, vca2, vca3] = &mut self.vca;
        let i108 = (self.env2 - vca1.base) * (1.0 / R108);
        let i109 = (self.env2 - vca2.base) * (1.0 / R109);
        self.env2 += h * ((self.hold - self.env2) * (1.0 / R100) - i108 - i109) / p.env2;
        (self.env1, self.env3, self.hold) = (env1, env3, hold);

        let node1 = parallel(R99, R104);
        let node2 = parallel(R99, p.vco2_series);
        let c1 = self.shaper[0].v * (R99 / (R104 + R99));
        let c2 = self.shaper[1].v * R99 / (p.vco2_series + R99);
        let noisy = parallel(node1, R114);
        let c3 = self.shaper[2].v * (noisy / R104) + tom_noise * (noisy / R114);
        let q19_base = self.env1 * (R108 / (R107 + R108)) + self.env2 * (R107 / (R107 + R108));
        vca1.solve(q19_base, parallel(R107, R108), c1, node1);
        vca2.solve(self.env2, R109, c2, node2);
        vca3.solve(self.env3, R110, c3, noisy);

        let feedback = VR12 * self.level + 100.0;
        let emitters = vca1.emitter_current + vca2.emitter_current + vca3.emitter_current;
        (-feedback * emitters).clamp(-OPAMP_SAT, OPAMP_SAT)
    }
}

/// Schmitt comparator, 4069UB inverter pair swinging between VDD and VSS, and R73 integrator.
/// The triangle rises at |VSS| / R73 C and falls at VDD / R73 C, so the pitch bend on VSS
/// only stretches the rising half.
struct Vco {
    triangle: f64,
    rising: bool,
    /// 1 / R73 C
    rate: f64,
}

impl Vco {
    fn new(c: f64) -> Self {
        Self { triangle: 0.0, rising: false, rate: 1.0 / (R73 * c) }
    }

    fn advance(&mut self, reset: bool, vdd: f64, vss: f64, threshold: f64, h: f64) {
        if reset {
            // Comparator held low through D13/R62, inverters at VDD, Q13 puts R71 across the capacitor.
            // Q13's collector faces R71, so a negative triangle drives it in reverse, limited to Br Ib.
            let ib = (RAIL - VCE_SAT - VBE) / R72;
            let q13 = (self.triangle / R71).clamp(-BJT_BR * ib, BJT_BF * ib);
            self.triangle -= h * (vdd + q13 * R73) * self.rate;
            self.rising = false;
            return;
        }
        let (up, down) = (-vss * self.rate, vdd * self.rate);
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

/// The shared filter, IC27b's Sallen-Key high-pass, and the burst VCA Q33 summed with R194 by IC27a.
struct TomNoise {
    h: f64,
    /// C161, C51, C52. Input: NOISE net.
    filter: Trapezoid<3, 1>,
    c53: f64,
    c54: f64,
    q33: Vca,
}

impl TomNoise {
    fn new(h: f64) -> Self {
        let (a, b) = filter_matrices();
        let mut filter = Trapezoid::new(&a, &b, h);
        for _ in 0..(0.1 / h) as usize {
            filter.step([noise::HIGH_VOLTS / 2.0]);
        }
        Self { h, filter, c53: 0.0, c54: 0.0, q33: Vca::default() }
    }

    /// `trig`: any tom's TRIG holds Q34 on. `accent_line`: the highest gated accent line, through D26/D44/D45.
    fn process(&mut self, noise: f64, trig: bool, accent_line: Option<f64>) -> f64 {
        let h = self.h;
        self.filter.step([noise]);
        let x = self.filter.state;
        let ic27b = x[0] - x[1] - x[2];

        let node = (ic27b - self.c53) * R199 / (R195 + R199);

        // Q34 grounds the R198/R200 junction during TRIG.
        let (drive, drain) = if trig {
            (0.0, self.c54 / R198)
        } else {
            (self.c54, (self.c54 - self.q33.base) / (R198 + R200))
        };
        self.c54 = charge(self.c54, accent_line, C54, drain, h);
        let base_resistor = if trig { R200 } else { R198 + R200 };
        self.q33.solve(drive, base_resistor, node, parallel(R195, R199));
        self.c53 += h * (ic27b - self.c53 - self.q33.collector) / R195 / C53;

        (-R193 * (ic27b / R194 + self.q33.emitter_current)).clamp(-OPAMP_SAT, OPAMP_SAT)
    }
}

// Filter states: C161 (= R190 node), C51, C52. IC27b follows C52's far node; R191 feeds it back to C51/C52.
fn filter_derivative(x: &Vector<3>, u: &Vector<1>) -> Vector<3> {
    let n2 = x[0] - x[1];
    let n3 = n2 - x[2];
    let c52_current = n3 / R192;
    let c51_current = c52_current - (n3 - n2) / R191;
    [((u[0] - x[0]) / R190 - c51_current) / C161, c51_current / C51, c52_current / C52]
}

fn filter_matrices() -> (Matrix<3, 3>, Matrix<3, 1>) {
    let mut a: Matrix<3, 3> = [[0.0; 3]; 3];
    for j in 0..3 {
        let mut unit = [0.0; 3];
        unit[j] = 1.0;
        let column = filter_derivative(&unit, &[0.0]);
        for i in 0..3 {
            a[i][j] = column[i];
        }
    }
    let column = filter_derivative(&[0.0; 3], &[1.0]);
    (a, column.map(|v| [v]))
}

/// Capacitor fed through a 1SS133 from `line` (when it is driven) and drained by `load` amps;
/// backward Euler, since the diode's conductance is far stiffer than the sample period.
fn charge(v: f64, line: Option<f64>, c: f64, load: f64, h: f64) -> f64 {
    let free = v - h * load / c;
    let Some(line) = line else { return free };
    let mut x = free.max(line - 0.6);
    for _ in 0..50 {
        let e = ((line - x) / DIODE_NVT).exp();
        let f = c * (x - free) / h - DIODE_IS * (e - 1.0);
        let slope = c / h + DIODE_IS * e / DIODE_NVT;
        let step = (f / slope).clamp(-0.1, 0.1);
        x -= step;
        if step.abs() < 1e-9 {
            break;
        }
    }
    x
}

/// R103 into the antiparallel diode pair, loaded by `series` + R99. For VCO1, Q18 bridges R103 with R102
/// while C24 keeps its base driven: forward up to Bf Ib, reverse up to Br Ib.
struct Shaper {
    series: f64,
    v: f64,
    triangle: f64,
    /// dv / dtriangle at the last Newton solution: predicts the next one.
    gain: f64,
    /// With Q18 off, v depends on the triangle alone: (v, dv / dtriangle) every CURVE_STEP volts
    /// across +-CURVE_SPAN, for cubic Hermite interpolation.
    curve: Box<[(f64, f64)]>,
}

// The VCO triangles stay within +-7.3 V; Newton covers anything beyond.
const CURVE_SPAN: f64 = 8.0;
const CURVE_STEP: f64 = 1.0 / 32.0;

impl Shaper {
    fn new(series: f64) -> Self {
        let mut shaper = Self { series, v: 0.0, triangle: 0.0, gain: 0.0, curve: Box::new([]) };
        let points = (2.0 * CURVE_SPAN / CURVE_STEP) as usize + 1;
        let curve = (0..points)
            .map(|i| {
                let triangle = -CURVE_SPAN + i as f64 * CURVE_STEP;
                // Twice: the second pass refines v and takes the slope at the converged point.
                shaper.newton(triangle, 0.0);
                shaper.newton(triangle, 0.0);
                (shaper.v, shaper.gain)
            })
            .collect();
        Self { series, v: 0.0, triangle: 0.0, gain: 0.0, curve }
    }

    fn solve(&mut self, triangle: f64, q18_base_current: f64) {
        match self.interpolate(triangle) {
            Some(v) if q18_base_current == 0.0 => (self.v, self.triangle) = (v, triangle),
            _ => self.newton(triangle, q18_base_current),
        }
    }

    fn interpolate(&self, triangle: f64) -> Option<f64> {
        let x = (triangle + CURVE_SPAN) * (1.0 / CURVE_STEP);
        if x < 0.0 {
            return None;
        }
        let i = x as usize;
        let (&(v0, d0), &(v1, d1)) = (self.curve.get(i)?, self.curve.get(i + 1)?);
        let u = x - i as f64;
        let w = 1.0 - u;
        Some(w * w * ((1.0 + 2.0 * u) * v0 + u * CURVE_STEP * d0) + u * u * ((3.0 - 2.0 * u) * v1 - w * CURVE_STEP * d1))
    }

    fn newton(&mut self, triangle: f64, q18_base_current: f64) {
        let g_load = 1.0 / (self.series + R99);
        let limit = (-BJT_BR * q18_base_current, BJT_BF * q18_base_current);
        // Clamped like a Newton step.
        let mut v = self.v + (self.gain * (triangle - self.triangle)).clamp(-0.1, 0.1);
        for _ in 0..30 {
            let e = (v * (1.0 / DIODE_NVT)).exp();
            let inv_e = 1.0 / e;
            let bridge = (triangle - v) * (1.0 / R102);
            let q18 = bridge.clamp(limit.0, limit.1);
            let q18_slope = if bridge > limit.0 && bridge < limit.1 { 1.0 / R102 } else { 0.0 };
            let f = (triangle - v) * (1.0 / R103) + q18 - DIODE_IS * (e - inv_e) - v * g_load;
            let slope = 1.0 / R103 + q18_slope + DIODE_IS / DIODE_NVT * (e + inv_e) + g_load;
            let inv_slope = 1.0 / slope;
            let step = (f * inv_slope).clamp(-0.1, 0.1);
            v += step;
            self.gain = (1.0 / R103 + q18_slope) * inv_slope;
            if step.abs() < NEWTON_TOLERANCE {
                break;
            }
        }
        (self.v, self.triangle) = (v, triangle);
    }
}

/// Saturated transistor (Q19, Q20, Q21, Q33) used as a voltage-controlled resistor: collector on a 47 ohm
/// signal node, base fed from an envelope, emitter into an op-amp's virtual ground.
#[derive(Default)]
struct Vca {
    base: f64,
    collector: f64,
    emitter_current: f64,
    /// Inputs and inverse Jacobian of the last solve: predict the next solution.
    inputs: (f64, f64),
    inverse: [[f64; 2]; 2],
}

impl Vca {
    /// Solves base and collector together: once saturated, the transistor's conductance outgrows the
    /// node's, and a collector voltage lagged by one sample would oscillate.
    // Inlined so that the constant resistances' reciprocals fold.
    #[inline(always)]
    fn solve(&mut self, envelope: f64, base_resistor: f64, node: f64, node_resistance: f64) {
        if envelope < VCA_CUTOFF {
            (self.base, self.collector, self.emitter_current) = (envelope, node, 0.0);
            self.inverse = [[0.0; 2]; 2];
            return;
        }
        let (gb, gn) = (1.0 / base_resistor, 1.0 / node_resistance);
        let (de, dn) = ((envelope - self.inputs.0) * gb, (node - self.inputs.1) * gn);
        let [[i11, i12], [i21, i22]] = self.inverse;
        let mut vb = self.base.min(1.0) - (i11 * de + i12 * dn).clamp(-0.05, 0.05);
        let mut vc = self.collector - (i21 * de + i22 * dn).clamp(-0.05, 0.05);
        let mut emitter = 0.0;
        for _ in 0..30 {
            let forward = BJT_IS * ((vb * (1.0 / VT)).exp() - 1.0);
            let reverse = BJT_IS * (((vb - vc) * (1.0 / VT)).exp() - 1.0);
            let (gf, gr) = ((forward + BJT_IS) * (1.0 / VT), (reverse + BJT_IS) * (1.0 / VT));
            let f1 = (envelope - vb) * gb - forward * (1.0 / BJT_BF) - reverse * (1.0 / BJT_BR);
            let f2 = (node - vc) * gn - forward + reverse * (1.0 + 1.0 / BJT_BR);
            let j11 = -gb - gf * (1.0 / BJT_BF) - gr * (1.0 / BJT_BR);
            let j12 = gr * (1.0 / BJT_BR);
            let j21 = -gf + gr * (1.0 + 1.0 / BJT_BR);
            let j22 = -gn - gr * (1.0 + 1.0 / BJT_BR);
            let inv_det = 1.0 / (j11 * j22 - j12 * j21);
            self.inverse = [[j22 * inv_det, -j12 * inv_det], [-j21 * inv_det, j11 * inv_det]];
            let db = ((f1 * j22 - f2 * j12) * inv_det).clamp(-0.05, 0.05);
            let dc = ((f2 * j11 - f1 * j21) * inv_det).clamp(-0.05, 0.05);
            vb -= db;
            vc -= dc;
            // Emitter current at the corrected point, to first order.
            emitter = forward * (1.0 + 1.0 / BJT_BF) - reverse - (gf * (1.0 + 1.0 / BJT_BF) - gr) * db - gr * dc;
            if db.abs() < NEWTON_TOLERANCE && dc.abs() < NEWTON_TOLERANCE {
                break;
            }
        }
        (self.base, self.collector, self.emitter_current) = (vb, vc, emitter);
        self.inputs = (envelope, node);
    }
}

fn parallel(a: f64, b: f64) -> f64 {
    a * b / (a + b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    /// VCO1 triangle of tom `variant` for `seconds`, the hit (if any) at sample 0. NOISE is held constant (noise off).
    fn vco1(variant: usize, hit: bool, seconds: f64) -> Vec<f64> {
        let mut toms = Toms::new(SR);
        if hit {
            toms.trigger(variant, 0.79);
        }
        (0..(seconds * SR) as usize)
            .map(|_| {
                toms.process(noise::HIGH_VOLTS / 2.0);
                toms.toms[variant].vco[0].triangle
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
        assert_close(frequency_at(&vco1(0, false, 0.3), 200.0), 90.99, 0.01);
        assert_close(frequency_at(&vco1(1, false, 0.3), 200.0), 111.08, 0.01);
        assert_close(frequency_at(&vco1(2, false, 0.3), 200.0), 133.13, 0.01);
    }

    #[test]
    fn vco1_bends_down_from_the_hit_like_the_reference() {
        let low = vco1(0, true, 0.3);

        assert_close(frequency_at(&low, 10.0), 115.0, 0.01);
        assert_close(frequency_at(&low, 40.0), 104.5, 0.01);
        assert_close(frequency_at(&low, 150.0), 96.35, 0.01);
        assert_close(frequency_at(&vco1(1, true, 0.1), 10.0), 142.7, 0.01);
        assert_close(frequency_at(&vco1(2, true, 0.1), 10.0), 168.4, 0.01);
    }
}
