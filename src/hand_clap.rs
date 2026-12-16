//! TR-909 hand clap, modelled block by block from the voicing-board schematic.
//! The reference is `spice/hand_clap.cir`; reads and inferences are listed in `docs/hand-clap-reading.md`.

use crate::linear::{Matrix, Trapezoid, Vector};
use crate::noise;
use crate::rim_shot::{Vca, diode_series_current};
use crate::voice::{Voice, accent_dac_volts};

const OPAMP_SAT: f64 = 13.5;
const RAIL: f64 = 15.0;
const VT: f64 = 0.025_85;
const DIODE_IS: f64 = 2.5e-9;
const DIODE_NVT: f64 = 1.75 * VT;
const VBE: f64 = 0.65;
const VCE_SAT: f64 = 0.05;
const NPN_BF: f64 = 300.0;
const PNP_IS: f64 = 1e-14;
const PNP_BF: f64 = 250.0;
const PNP_VAF: f64 = 80.0;
const TRIG_SECONDS: f64 = 2e-3;
/// The Q40 reset (R223·C65, ~155 µs) and the C63 hold (R225·C63, ~220 µs) span a few 48 kHz samples.
const SUBSTEPS: usize = 8;

/// TM 10k(B) wiper, 0 at the −15 V end: the p.11 ADJUSTMENT (LEVEL at centre, 2 Vp-p at MULTI OUT)
/// done on `spice/hand_clap.cir` at accent code 21, the lowest the firmware gives the clap.
const TM: f64 = 0.232;

// Accent buffer IC26a and trigger gate Q35/Q36
const R206: f64 = 4.7e3;
const R212: f64 = 10e3;
const R496: f64 = 100e3;
const ACCENT_GAIN: f64 = 1.0 + R212 / R206 + R212 / R496;
const ACCENT_OFFSET: f64 = RAIL * R212 / R496;
const R210: f64 = 22e3;
const R211: f64 = 10e3;
// IC29 (AN6912) multi-hit generator, Q40 reset
const SINK_OHMS: f64 = 100.0;
const R229: f64 = 1e6;
const C62: f64 = 0.027e-6;
const R227: f64 = 2.7e3;
const R228: f64 = 5.6e3;
const R220: f64 = 82e3;
/// Printed 0.47µ/50; 0.39µ (−17 %, an electrolytic's tolerance) gives the evenly spaced teeth of the
/// p.9 oscillogram and of measured units (hand-clap-reading.md).
const C65: f64 = 0.39e-6;
const R225: f64 = 1e6;
const C63: f64 = 220e-12;
const R222: f64 = 10e3;
const R221: f64 = 18e3;
const C64: f64 = 0.001e-6;
const R226: f64 = 68e3;
const D55_DROP: f64 = 0.6;
const R223: f64 = 330.0;
// Q38 pair into the BA662A's I_ABC (pin 1, two diode drops above −15 V)
const R224: f64 = 470e3;
const R238: f64 = 15e3;
const R235: f64 = 15e3;
const R230: f64 = 2.2e3;
const R494: f64 = 47e3;
const TM_OHMS: f64 = 10e3;
const ABC_PIN: f64 = -RAIL + 1.2;
// Band-pass IC26b
const R208: f64 = 47e3;
const R209: f64 = 10e3;
const C42: f64 = 0.0047e-6;
const C43: f64 = 0.0047e-6;
const R207: f64 = 150e3;
// Clap path into the BA662A
const C56: f64 = 0.022e-6;
const R202: f64 = 39e3;
const R201: f64 = 1e3;
const R237: f64 = 82e3;
const C58: f64 = 0.001e-6;
// Reverb path into Q37
const C55: f64 = 0.47e-6;
const R204: f64 = 1e3;
const C57: f64 = 0.47e-6;
const R205: f64 = 3.3e3;
const R203: f64 = 47.0;
// Reverb envelope
const C59: f64 = 0.1e-6;
const R233: f64 = 470e3;
const C61: f64 = 0.1e-6;
const R234: f64 = 470e3;

pub struct HandClap {
    h: f64,
    level: f64,
    buffer: f64,
    trig_left: u32,
    generator: Generator,
    filters: Trapezoid<5, 1>,
    ota_load: Trapezoid<1, 1>,
    c59: f64,
    c61: f64,
    q37: Vca,
}

impl HandClap {
    pub fn new(sample_rate: f64) -> Self {
        let h = 1.0 / sample_rate;
        let (a, b) = filter_matrices();
        let mut filters = Trapezoid::new(&a, &b, h);
        for _ in 0..(0.2 / h) as usize {
            filters.step([noise::HIGH_VOLTS / 2.0]);
        }
        let ota_a = [[-1.0 / (R237 * C58)]];
        let ota_b = [[1.0 / C58]];
        Self {
            h,
            level: 0.5,
            buffer: accent_buffer(accent_dac_volts(10)),
            trig_left: 0,
            generator: Generator::at_rest(),
            filters,
            ota_load: Trapezoid::new(&ota_a, &ota_b, h),
            c59: 0.0,
            c61: 0.0,
            q37: Vca::default(),
        }
    }
}

impl Voice for HandClap {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.hold_accent(accent_volts);
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
    }

    fn hold_accent(&mut self, accent_volts: f64) {
        self.buffer = accent_buffer(accent_volts);
    }

    /// Panel order: LEVEL.
    fn set_knob(&mut self, knob: usize, position: f64) {
        if knob == 0 {
            self.level = position;
        }
    }

    fn process(&mut self, noise: f64) -> f64 {
        let h = self.h;
        // Q35 saturates on TRIG; Q36 conducts only if R210 can pull its base below R211's VBE drop.
        let q36_on = (self.buffer - VBE - VCE_SAT) / R210 > VBE / R211;
        let gate = self.trig_left > 0 && q36_on;
        self.trig_left = self.trig_left.saturating_sub(1);

        if gate {
            // D52 charging C59 from Q36: the exact solution of C v' = Is exp((source - v) / nVT).
            let source = self.buffer - VCE_SAT;
            self.c59 = source
                + DIODE_NVT
                    * (((self.c59 - source) / DIODE_NVT).exp() + DIODE_IS * h / (C59 * DIODE_NVT))
                        .ln();
        }
        let r233_current = (self.c59 - self.c61) / R233;
        self.c59 -= h * r233_current / C59;
        self.c61 += h * (r233_current - self.q37.base_current) / C61;

        let sub_h = h / SUBSTEPS as f64;
        let c40 = (0..SUBSTEPS)
            .map(|_| self.generator.step(gate, sub_h))
            .sum::<f64>()
            / SUBSTEPS as f64;
        let abc = abc_current(self.buffer, c40);

        self.filters.step([noise]);
        let [x, y, c56, _, m] = self.filters.state;
        let band_pass = x - y;
        let ota_minus = (band_pass - c56) * R201 / (R202 + R201);
        let ota_current = -abc * (ota_minus / (2.0 * VT)).tanh();
        self.ota_load.step([ota_current]);
        let c58_current = ota_current - self.ota_load.state[0] / R237;

        self.q37.solve(
            self.c61,
            R234,
            m * R203 / (R205 + R203),
            R205 * R203 / (R205 + R203),
        );

        let feedback = 50e3 * self.level + 100.0;
        (-feedback * (c58_current + self.q37.emitter_current)).clamp(-OPAMP_SAT, OPAMP_SAT)
    }
}

/// IC26a's output for the accent DAC's open-circuit voltage (its (+) input draws no current).
fn accent_buffer(dac_volts: f64) -> f64 {
    (ACCENT_GAIN * dac_volts + ACCENT_OFFSET).min(OPAMP_SAT)
}

/// IC29 a–d with C62, C63, C64, C65 and Q40. Comparators are open collectors to −15 V, decided
/// from the previous substep's inputs; Q40 has a fixed VBE and saturates through R223.
struct Generator {
    oa: f64,
    ob: f64,
    od: f64,
    v63: f64,
    v64: f64,
    env1: f64,
}

impl Generator {
    /// Comparator d sinking with Q40 off. ENV1 sits at d's threshold (p = 0 V), held 1 mV below it
    /// as D54's reverse leakage does in ngspice; the AN6912's offset decides it on a real board.
    fn at_rest() -> Self {
        let env1 = -1e-3;
        Self {
            oa: 0.0,
            ob: 0.0,
            od: -RAIL,
            v63: env1 + RAIL,
            v64: RAIL,
            env1,
        }
    }

    /// Advances one substep; returns Q40's collector (the R224 end).
    fn step(&mut self, a_sinks: bool, h: f64) -> f64 {
        let (target, tau) = if a_sinks {
            (
                -RAIL * R229 / (R229 + SINK_OHMS),
                SINK_OHMS * R229 / (SINK_OHMS + R229) * C62,
            )
        } else {
            (0.0, R229 * C62)
        };
        self.oa = target + (self.oa - target) * (-h / tau).exp();
        let ladder = -RAIL / 3.0;
        let b_sinks = self.oa < ladder;
        let c_sinks = self.ob > ladder;
        let d_sinks = self.ob * R228 / (R227 + R228) > self.od + self.v63;

        let mut nodes = self.solve(b_sinks, d_sinks);
        if nodes.ob - self.v64 < -RAIL - D55_DROP {
            self.v64 = nodes.ob + RAIL + D55_DROP;
            nodes = self.solve(b_sinks, d_sinks);
        }
        let Nodes {
            ob,
            od,
            b40,
            base_current,
        } = nodes;

        let g2438 = 1.0 / (R224 + R238);
        let c40 = match base_current {
            Some(ib) => {
                ((self.env1 / R223 - NPN_BF * ib) / (1.0 / R223 + g2438)).max(-RAIL + VCE_SAT)
            }
            None => self.env1 / R223 / (1.0 / R223 + g2438),
        };
        let d54 = if c_sinks {
            0.0
        } else {
            diode_series_current(-self.env1, R220)
        };
        let r225_current = (self.env1 - od - self.v63) / R225;
        self.env1 += h * (d54 - (self.env1 - c40) / R223 - r225_current) / C65;
        self.v63 += h * r225_current / C63;
        self.v64 += h * (ob - self.v64 - b40) / (R226 * C64);
        self.ob = ob;
        self.od = od;
        c40
    }

    /// Nodes ob, od and Q40's base, linear once the comparators and Q40 are set: Q40 off first,
    /// clamped at VBE if its base would rise past it.
    fn solve(&self, b_sinks: bool, d_sinks: bool) -> Nodes {
        let gb = if b_sinks { 1.0 / SINK_OHMS } else { 0.0 };
        let gd = if d_sinks { 1.0 / SINK_OHMS } else { 0.0 };
        let (g221, g226) = (1.0 / R221, 1.0 / R226);
        let a1 = gb + 1.0 / (R227 + R228) + g226;
        let k1 = -gb * RAIL + self.v64 * g226;
        let a2 = gd + 1.0 / R222 + g221 + 1.0 / R225;
        let k2 = -gd * RAIL + (self.env1 - self.v63) / R225;
        let free = (-self.v64 * g226 + g226 * k1 / a1 + g221 * k2 / a2)
            / (g221 + g226 - g226 * g226 / a1 - g221 * g221 / a2);
        let on = free > -RAIL + VBE;
        let b40 = if on { -RAIL + VBE } else { free };
        let ob = (k1 + g226 * b40) / a1;
        let od = (k2 + g221 * b40) / a2;
        let base_current = on.then(|| (od - b40) * g221 + (ob - self.v64 - b40) * g226);
        Nodes {
            ob,
            od,
            b40,
            base_current,
        }
    }
}

struct Nodes {
    ob: f64,
    od: f64,
    b40: f64,
    base_current: Option<f64>,
}

/// Q38a's collector current: R235's current from IC26a split between ENV1's side (R224/R238)
/// and TM's (R494/R230), with base currents and the Early effect.
fn abc_current(buffer: f64, c40: f64) -> f64 {
    let (left, left_ohms) = (c40 * R238 / (R224 + R238), R224 * R238 / (R224 + R238));
    let wiper_ohms = TM_OHMS * TM * (1.0 - TM);
    let wiper_side = R494 + wiper_ohms;
    let (right, right_ohms) = (
        -RAIL * (1.0 - TM) * R230 / (R230 + wiper_side),
        R230 * wiper_side / (R230 + wiper_side),
    );
    let (mut bl, mut br) = (left, right);
    let mut ve = bl.min(br) + 0.6;
    let mut collector = 0.0;
    for _ in 0..4 {
        for _ in 0..30 {
            let (il, ir) = (
                PNP_IS * ((ve - bl) / VT).exp(),
                PNP_IS * ((ve - br) / VT).exp(),
            );
            let emitter = il * (1.0 + (bl - ABC_PIN) / PNP_VAF + 1.0 / PNP_BF)
                + ir * (1.0 + (br + RAIL) / PNP_VAF + 1.0 / PNP_BF);
            let f = (buffer - ve) / R235 - emitter;
            let step = (f / (1.0 / R235 + emitter / VT)).clamp(-0.05, 0.05);
            ve += step;
            if step.abs() < 1e-9 {
                break;
            }
        }
        let (il, ir) = (
            PNP_IS * ((ve - bl) / VT).exp(),
            PNP_IS * ((ve - br) / VT).exp(),
        );
        collector = il * (1.0 + (bl - ABC_PIN) / PNP_VAF);
        bl = left + left_ohms * il / PNP_BF;
        br = right + right_ohms * ir / PNP_BF;
    }
    collector
}

// States: C42 (= band-pass input node, the inverting input being a virtual ground), C43, C56, C55, C57.
// Input: NOISE net.
fn filter_derivative(x: &Vector<5>, u: &Vector<1>) -> Vector<5> {
    let [input_node, c43, c56, c55, m] = *x;
    let band_pass = input_node - c43;
    let c42_current = -band_pass / R207;
    let r204_current = (band_pass - c55 - m) / R204;
    [
        c42_current / C42,
        ((u[0] - input_node) / R208 - input_node / R209 - c42_current) / C43,
        (band_pass - c56) / ((R202 + R201) * C56),
        r204_current / C55,
        (r204_current - m / (R205 + R203)) / C57,
    ]
}

fn filter_matrices() -> (Matrix<5, 5>, Matrix<5, 1>) {
    let mut a = [[0.0; 5]; 5];
    for j in 0..5 {
        let mut unit = [0.0; 5];
        unit[j] = 1.0;
        let column = filter_derivative(&unit, &[0.0]);
        for i in 0..5 {
            a[i][j] = column[i];
        }
    }
    let column = filter_derivative(&[0.0; 5], &[1.0]);
    (a, column.map(|v| [v]))
}
