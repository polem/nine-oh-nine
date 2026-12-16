//! TR-909 rim shot, modelled block by block from the voicing-board schematic.
//! The reference is `spice/rim_shot.cir`; reads and stubs are listed in `docs/rim-shot-reading.md`.

use crate::linear::Trapezoid;
use crate::voice::{Voice, accent_dac_volts};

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
/// Diode Newton step (V) after which the next is below 1e-12 V: convergence is quadratic, with a
/// curvature of order 1/(2·n·VT).
const NEWTON_DONE: f64 = 1e-7;

const TRIG_VOLTS: f64 = 5.0;
/// IC48b: the shared accent DAC times 1 + R406/R397.
const ACCENT_GAIN: f64 = 1.0 + 10e3 / 4.7e3;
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
// Mix, VCA Q65 and output stage IC50a
const R408: f64 = 12e3;
const R415: f64 = 12e3;
const R417: f64 = 3.3e3;
const R423: f64 = 12e3;
const R418: f64 = 680.0;
const R403: f64 = 1e6;
const C120: f64 = 220e-12;

/// Bridged-T resonators F1 (IC48a), F2 (IC49a), F3 (IC49b): series capacitors, 2.2k shunt, bridge resistor.
const RESONATORS: [Resonator; 3] = [
    Resonator {
        c: 0.01e-6,
        shunt: 2.2e3,
        bridge: 470e3,
    },
    Resonator {
        c: 0.027e-6,
        shunt: 2.2e3,
        bridge: 330e3,
    },
    Resonator {
        c: 0.0047e-6,
        shunt: 2.2e3,
        bridge: 470e3,
    },
];

pub struct RimShot {
    h: f64,
    level: f64,
    accent: f64,
    trig_left: u32,
    trig: f64,
    c111: f64,
    /// D89's drop.
    d89: f64,
    env: f64,
    resonators: [Bank; 3],
    sum: f64,
    q65: Vca,
    output: Trapezoid<1, 1>,
}

impl RimShot {
    pub fn new(sample_rate: f64) -> Self {
        let h = 1.0 / sample_rate;
        let level = 0.5;
        let (a, b) = output_matrices(level);
        Self {
            h,
            level,
            accent: ACCENT_GAIN * accent_dac_volts(10),
            trig_left: 0,
            trig: 0.0,
            c111: 0.0,
            d89: 0.5,
            env: 0.0,
            resonators: RESONATORS.map(|r| Bank::new(&r, h)),
            sum: 0.0,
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
            let d89 = diode_series_current(x, R396 + R395, &mut self.d89);
            let q63_on = self.q63_conducts(x * (R398 / (R399 + R398)));
            let q63_branch = if q63_on {
                (x - VBE) * (1.0 / R399)
            } else {
                x * (1.0 / (R399 + R398))
            };
            self.c111 += h * (d89 + q63_branch) * (1.0 / C111);
            if q63_on {
                self.env += h * (self.accent - VCE_SAT - self.env) * (1.0 / (R401 * C119));
            }
            excitation += d89 * (R395 / FRONT_END_SUBSTEPS as f64);
        }
        excitation
    }

    /// Whether Q63, its base at `base` volts (R399/R398 divider), can feed Q64's base.
    fn q63_conducts(&self, base: f64) -> bool {
        let q64_base_need = (self.accent - self.env) * (1.0 / (R401 * PNP_BF)) + VBE / R402;
        // The threshold below is ≥ 0 V whenever the need is ≥ Is: skip its logarithm between hits.
        if base <= 0.0 && q64_base_need >= BJT_IS {
            return false;
        }
        base > VT * (q64_base_need / BJT_IS).ln()
    }
}

impl Voice for RimShot {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.hold_accent(accent_volts);
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
    }

    fn hold_accent(&mut self, accent_volts: f64) {
        self.accent = (ACCENT_GAIN * accent_volts).min(OPAMP_SAT);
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

        let sources = f1 * (1.0 / R408)
            + f2 * (1.0 / R415)
            + f3 * (1.0 / R417)
            + self.q65.collector * (1.0 / R423);
        self.sum = solve_clipper(
            sources,
            1.0 / R408 + 1.0 / R415 + 1.0 / R417 + 1.0 / R423,
            self.sum,
        );
        self.q65.solve(
            self.env,
            R403,
            self.sum * (R418 / (R423 + R418)),
            parallel(R423, R418),
        );
        self.env -= self.h * self.q65.base_current * (1.0 / C119);

        self.output.step([-self.q65.emitter_current]);
        self.output.state[0].clamp(-OPAMP_SAT, OPAMP_SAT)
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
        let e = (v * (1.0 / DIODE_NVT)).exp();
        let inverse = 1.0 / e;
        let f = sources - conductance * v - DIODE_IS * (e - inverse);
        let slope = conductance + DIODE_IS * (e + inverse) * (1.0 / DIODE_NVT);
        let step = (f / slope).clamp(-0.1, 0.1);
        v += step;
        if step.abs() < NEWTON_DONE {
            break;
        }
    }
    v
}

/// Current through a 1SS133 in series with `resistance`, driven by `volts`. `drop` is the diode
/// voltage, kept between calls to warm-start Newton.
pub(crate) fn diode_series_current(volts: f64, resistance: f64, drop: &mut f64) -> f64 {
    if volts <= 0.0 {
        return 0.0;
    }
    let conductance = 1.0 / resistance;
    let mut vd = volts.min(*drop);
    for _ in 0..30 {
        let e = (vd * (1.0 / DIODE_NVT)).exp();
        let f = DIODE_IS * (e - 1.0) - (volts - vd) * conductance;
        let step = (f / (DIODE_IS * e * (1.0 / DIODE_NVT) + conductance)).clamp(-0.05, 0.05);
        vd -= step;
        if step.abs() < NEWTON_DONE {
            break;
        }
    }
    *drop = vd;
    (volts - vd) * conductance
}

/// IC50a: VR19 || C120 as feedback, fed the current leaving its virtual ground.
fn output_matrices(level: f64) -> ([[f64; 1]; 1], [[f64; 1]; 1]) {
    let feedback = 100e3 * level + 100.0;
    ([[-1.0 / (feedback * C120)]], [[1.0 / C120]])
}

/// Saturated (S) transistor used as a voltage-controlled resistor (Q65 here, Q37 in the clap): base
/// fed from an envelope through a resistor, collector on a Thevenin source, emitter on an op-amp's
/// virtual ground.
#[derive(Default)]
pub(crate) struct Vca {
    base: f64,
    pub collector: f64,
    /// Last change of base and collector, to extrapolate the next Newton start.
    trend: (f64, f64),
    pub base_current: f64,
    /// Into the virtual ground.
    pub emitter_current: f64,
}

impl Vca {
    /// Newton from the previous solution; stops once the next step would be under 1 nV, keeping
    /// the currents already evaluated at that point.
    pub fn solve(&mut self, envelope: f64, base_resistor: f64, source: f64, source_resistor: f64) {
        const INV_VT: f64 = 1.0 / VT;
        const INV_BF: f64 = 1.0 / BJT_BF;
        const INV_BR: f64 = 1.0 / BJT_BR;
        let (g_base, g_source) = (1.0 / base_resistor, 1.0 / source_resistor);
        let (mut vb, mut vc) = ((self.base + self.trend.0).min(1.0), self.collector + self.trend.1);
        let previous = (self.base, self.collector);
        for _ in 0..40 {
            let forward = BJT_IS * ((vb * INV_VT).exp() - 1.0);
            let reverse = BJT_IS * (((vb - vc) * INV_VT).exp() - 1.0);
            self.base = vb;
            self.collector = vc;
            self.base_current = forward * INV_BF + reverse * INV_BR;
            self.emitter_current = forward * (1.0 + INV_BF) - reverse;

            let (gf, gr) = ((forward + BJT_IS) * INV_VT, (reverse + BJT_IS) * INV_VT);
            let ic = forward - reverse * (1.0 + INV_BR);
            let f1 = (envelope - vb) * g_base - self.base_current;
            let f2 = (source - vc) * g_source - ic;
            let (j11, j12) = (-g_base - gf * INV_BF - gr * INV_BR, gr * INV_BR);
            let (j21, j22) = (-gf + gr * (1.0 + INV_BR), -g_source - gr * (1.0 + INV_BR));
            let inv_det = 1.0 / (j11 * j22 - j12 * j21);
            let db = ((f1 * j22 - f2 * j12) * inv_det).clamp(-0.05, 0.05);
            let dc = ((f2 * j11 - f1 * j21) * inv_det).clamp(-0.05, 0.05);
            if db.abs() < 1e-9 && dc.abs() < 1e-9 {
                self.trend = (vb - previous.0, vc - previous.1);
                return;
            }
            vb -= db;
            vc -= dc;
        }
    }
}

fn parallel(a: f64, b: f64) -> f64 {
    a * b / (a + b)
}
