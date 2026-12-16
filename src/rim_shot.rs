//! TR-909 rim shot, modelled block by block from the voicing-board schematic.
//! The reference is `spice/rim_shot.cir`; reads and stubs are listed in `docs/rim-shot-reading.md`.

use crate::linear::{Matrix, Trapezoid, Vector};
use crate::voice::Voice;

const OPAMP_SAT: f64 = 13.5;
const VT: f64 = 0.025_85;
const DIODE_IS: f64 = 2.5e-9;
const DIODE_NVT: f64 = 1.75 * VT;
const BJT_IS: f64 = 1e-14;
const BJT_BF: f64 = 300.0;
const BJT_BR: f64 = 6.0;
const PNP_BF: f64 = 250.0;
const VBE: f64 = 0.65;
const VCE_SAT: f64 = 0.05;

const TRIG_VOLTS: f64 = 5.0;
const TRIG_SECONDS: f64 = 2e-3;
/// The C111 and C119 time constants (~0.1 ms) are shorter than a 48 kHz sample.
const FRONT_END_SUBSTEPS: usize = 8;

// Front end (C111, Q63, D89) and accent gate (Q64)
const C111: f64 = 0.018e-6;
const R399: f64 = 22e3;
const R398: f64 = 10e3;
const R396: f64 = 22e3;
const R395: f64 = 22e3;
const R401: f64 = 2.7e3;
const R402: f64 = 1e6;
const C119: f64 = 0.047e-6;
// Mix, VCA Q65 and output stages
const R408: f64 = 12e3;
const R415: f64 = 12e3;
const R417: f64 = 3.3e3;
const R423: f64 = 12e3;
const R418: f64 = 680.0;
const R403: f64 = 1e6;
const C120: f64 = 220e-12;
const C121: f64 = 0.01e-6;
const C122: f64 = 0.01e-6;
const R422: f64 = 22e3;
const R420: f64 = 220e3;
const R421: f64 = 4.7e3;
const R419: f64 = 4.7e3;

/// Bridged-T resonators F1 (IC48a), F2 (IC49a), F3 (IC49b): series capacitors, 2.2k shunt, bridge resistor.
const RESONATORS: [Resonator; 3] = [
    Resonator { c: 0.01e-6, shunt: 2.2e3, bridge: 470e3 },
    Resonator { c: 0.027e-6, shunt: 2.2e3, bridge: 330e3 },
    Resonator { c: 0.0047e-6, shunt: 2.2e3, bridge: 470e3 },
];

pub struct RimShot {
    h: f64,
    level: f64,
    accent: f64,
    trig_left: u32,
    trig: f64,
    c111: f64,
    env: f64,
    resonators: [Bank; 3],
    sum: f64,
    emitter: f64,
    q65: Vca,
    output: Trapezoid<3, 1>,
}

impl RimShot {
    pub fn new(sample_rate: f64) -> Self {
        let h = 1.0 / sample_rate;
        let level = 0.5;
        let (a, b) = output_matrices(level);
        Self {
            h,
            level,
            accent: 10.0,
            trig_left: 0,
            trig: 0.0,
            c111: 0.0,
            env: 0.0,
            resonators: RESONATORS.map(|r| Bank::new(&r, h)),
            sum: 0.0,
            emitter: 0.0,
            q65: Vca::default(),
            output: Trapezoid::new(&a, &b, h),
        }
    }

    /// Advances C111 and C119 over one sample; returns the resonator drive (R396/R395 midpoint).
    fn front_end(&mut self) -> f64 {
        let h = self.h / FRONT_END_SUBSTEPS as f64;
        let mut excitation = 0.0;
        for _ in 0..FRONT_END_SUBSTEPS {
            let x = self.trig - self.c111;
            let d89 = diode_series_current(x, R396 + R395);
            let q64_base_need = (self.accent - self.env) / (R401 * PNP_BF) + VBE / R402;
            let q63_on = x * R398 / (R399 + R398) > VT * (q64_base_need / BJT_IS).ln();
            let q63_branch = if q63_on { (x - VBE) / R399 } else { x / (R399 + R398) };
            self.c111 += h * (d89 + q63_branch) / C111;
            if q63_on {
                self.env += h * (self.accent - VCE_SAT - self.env) / (R401 * C119);
            }
            excitation += d89 * R395 / FRONT_END_SUBSTEPS as f64;
        }
        excitation
    }
}

impl Voice for RimShot {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.accent = accent_volts;
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
    }

    /// Panel order: LEVEL.
    fn set_knob(&mut self, knob: usize, position: f64) {
        if knob == 0 {
            self.level = position;
            let (a, b) = output_matrices(position);
            self.output.rediscretise(&a, &b, self.h);
        }
    }

    fn process(&mut self, _noise: f64) -> f64 {
        self.trig = if self.trig_left > 0 { TRIG_VOLTS } else { 0.0 };
        self.trig_left = self.trig_left.saturating_sub(1);

        let excitation = self.front_end();
        let [f1, f2, f3] = [0, 1, 2].map(|i| self.resonators[i].step(excitation));

        let sources = f1 / R408 + f2 / R415 + f3 / R417 + self.emitter / R423;
        self.sum =
            solve_clipper(sources, 1.0 / R408 + 1.0 / R415 + 1.0 / R417 + 1.0 / R423, self.sum);
        self.q65.solve(self.env, R403, self.sum * R418 / (R423 + R418), parallel(R423, R418));
        self.emitter = self.q65.emitter;
        self.env -= self.h * self.q65.base_current / C119;

        self.output.step([self.q65.collector_current]);
        output_voltage(&self.output.state).clamp(-OPAMP_SAT, OPAMP_SAT)
    }
}

struct Resonator {
    c: f64,
    shunt: f64,
    bridge: f64,
}

/// A resonator op-amp with its two operating modes: linear (inverting input follows the drive) and
/// saturated (output held at a rail, the network free-running from it).
struct Bank {
    linear: Trapezoid<2, 1>,
    saturated: Trapezoid<2, 1>,
}

impl Bank {
    fn new(r: &Resonator, h: f64) -> Self {
        let (tb, ts) = (r.bridge * r.c, r.shunt * r.c);
        // States: left capacitor (inverting input - shunt node), right capacitor (shunt node - output).
        let linear_a = [[-1.0 / tb, -1.0 / tb], [-1.0 / tb + 1.0 / ts, -1.0 / tb]];
        let linear_b = [[0.0], [-1.0 / ts]];
        let saturated_a = [[-1.0 / tb, -1.0 / tb], [-1.0 / tb, -1.0 / tb - 1.0 / ts]];
        let saturated_b = [[0.0], [-1.0 / ts]];
        Self {
            linear: Trapezoid::new(&linear_a, &linear_b, h),
            saturated: Trapezoid::new(&saturated_a, &saturated_b, h),
        }
    }

    fn step(&mut self, drive: f64) -> f64 {
        self.linear.step([drive]);
        let [left, right] = self.linear.state;
        let output = drive - left - right;
        if output.abs() <= OPAMP_SAT {
            self.saturated.state = self.linear.state;
            return output;
        }
        let rail = OPAMP_SAT.copysign(output);
        self.saturated.state = self.linear.state;
        self.saturated.step([rail]);
        self.linear.state = self.saturated.state;
        rail
    }
}

/// Node between the resonator mix resistors, clipped by D91/D92 to ground.
fn solve_clipper(sources: f64, conductance: f64, guess: f64) -> f64 {
    let mut v = guess;
    for _ in 0..30 {
        let x = v / DIODE_NVT;
        let f = sources - conductance * v - 2.0 * DIODE_IS * x.sinh();
        let slope = conductance + 2.0 * DIODE_IS * x.cosh() / DIODE_NVT;
        let step = (f / slope).clamp(-0.1, 0.1);
        v += step;
        if step.abs() < 1e-10 {
            break;
        }
    }
    v
}

/// Current through a 1SS133 in series with `resistance`, driven by `volts`.
fn diode_series_current(volts: f64, resistance: f64) -> f64 {
    if volts <= 0.0 {
        return 0.0;
    }
    let mut vd = volts.min(0.5);
    for _ in 0..30 {
        let id = DIODE_IS * ((vd / DIODE_NVT).exp() - 1.0);
        let f = id - (volts - vd) / resistance;
        let step = (f / ((id + DIODE_IS) / DIODE_NVT + 1.0 / resistance)).clamp(-0.05, 0.05);
        vd -= step;
        if step.abs() < 1e-10 {
            break;
        }
    }
    (volts - vd) / resistance
}

// Output states: IC50a output (VR19 || C120 feedback), C121, C122. Input: Q65 collector current.
fn output_derivative(x: &Vector<3>, u: &Vector<1>, level: f64) -> Vector<3> {
    let feedback = 100e3 * level + 100.0;
    let h2 = x[0] - x[1] - x[2];
    [(u[0] - x[0] / feedback) / C120, (h2 / R420 + x[2] / R422) / C121, h2 / (R420 * C122)]
}

/// IC50b: gain 1 + R421/R419 on the high-passed node, with R422 returning to the inverting input.
fn output_voltage(x: &Vector<3>) -> f64 {
    let h2 = x[0] - x[1] - x[2];
    h2 * (1.0 + R421 / R419) - R421 * x[2] / R422
}

fn output_matrices(level: f64) -> (Matrix<3, 3>, Matrix<3, 1>) {
    let mut a = [[0.0; 3]; 3];
    for j in 0..3 {
        let mut unit = [0.0; 3];
        unit[j] = 1.0;
        let column = output_derivative(&unit, &[0.0], level);
        for i in 0..3 {
            a[i][j] = column[i];
        }
    }
    let column = output_derivative(&[0.0; 3], &[1.0], level);
    (a, [[column[0]], [column[1]], [column[2]]])
}

/// Saturated transistor (Q65 here, Q37 in the clap) used as a voltage-controlled resistor: base fed
/// from an envelope through a resistor, emitter on a Thevenin source, collector into an op-amp
/// virtual ground.
#[derive(Default)]
pub(crate) struct Vca {
    base: f64,
    pub emitter: f64,
    pub base_current: f64,
    pub collector_current: f64,
}

impl Vca {
    pub fn solve(&mut self, envelope: f64, base_resistor: f64, source: f64, source_resistor: f64) {
        let (mut vb, mut ve) = (self.base.min(1.0), self.emitter);
        for _ in 0..40 {
            let forward = BJT_IS * (((vb - ve) / VT).exp() - 1.0);
            let reverse = BJT_IS * ((vb / VT).exp() - 1.0);
            let (gf, gr) = ((forward + BJT_IS) / VT, (reverse + BJT_IS) / VT);
            let ib = forward / BJT_BF + reverse / BJT_BR;
            let ie = forward * (1.0 + 1.0 / BJT_BF) - reverse;
            let f1 = (envelope - vb) / base_resistor - ib;
            let f2 = (source - ve) / source_resistor + ie;
            let (j11, j12) = (-1.0 / base_resistor - gf / BJT_BF - gr / BJT_BR, gf / BJT_BF);
            let (j21, j22) = (
                gf * (1.0 + 1.0 / BJT_BF) - gr,
                -1.0 / source_resistor - gf * (1.0 + 1.0 / BJT_BF),
            );
            let det = j11 * j22 - j12 * j21;
            let db = ((f1 * j22 - f2 * j12) / det).clamp(-0.05, 0.05);
            let de = ((f2 * j11 - f1 * j21) / det).clamp(-0.05, 0.05);
            vb -= db;
            ve -= de;
            if db.abs() < 1e-10 && de.abs() < 1e-10 {
                break;
            }
        }
        let forward = BJT_IS * (((vb - ve) / VT).exp() - 1.0);
        let reverse = BJT_IS * ((vb / VT).exp() - 1.0);
        self.base = vb;
        self.emitter = ve;
        self.base_current = forward / BJT_BF + reverse / BJT_BR;
        self.collector_current = forward - reverse - reverse / BJT_BR;
    }
}

fn parallel(a: f64, b: f64) -> f64 {
    a * b / (a + b)
}
