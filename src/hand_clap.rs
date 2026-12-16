//! TR-909 hand clap, modelled block by block from the voicing-board schematic.
//! The reference is `spice/hand_clap.cir`; reads and stubs are listed in `docs/hand-clap-reading.md`.

use crate::linear::{Matrix, Trapezoid, Vector};
use crate::noise;
use crate::rim_shot::Vca;
use crate::voice::Voice;

const OPAMP_SAT: f64 = 13.5;
const VT: f64 = 0.025_85;
const DIODE_IS: f64 = 2.5e-9;
const DIODE_NVT: f64 = 1.75 * VT;
const TRIG_SECONDS: f64 = 2e-3;

/// STUB for the IC29 (AN6912) multi-hit generator, Q40/C65 and the Q38 pair: the BA662A control
/// current as a train of decaying hits.
const HITS: u32 = 3;
const HIT_GAP_SECONDS: f64 = 10e-3;
const HIT_DECAY_SECONDS: f64 = 3e-3;
const IABC_PEAK: f64 = 50e-6;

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
    accent: f64,
    trig_left: u32,
    since_trigger: Option<u32>,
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
            accent: 10.0,
            trig_left: 0,
            since_trigger: None,
            filters,
            ota_load: Trapezoid::new(&ota_a, &ota_b, h),
            c59: 0.0,
            c61: 0.0,
            q37: Vca::default(),
        }
    }

    fn control_current(&self) -> f64 {
        let Some(samples) = self.since_trigger else { return 0.0 };
        let t = samples as f64 * self.h;
        let hit = (t / HIT_GAP_SECONDS).floor().min((HITS - 1) as f64);
        IABC_PEAK * (-(t - hit * HIT_GAP_SECONDS) / HIT_DECAY_SECONDS).exp()
    }
}

impl Voice for HandClap {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.accent = accent_volts;
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
        self.since_trigger = Some(0);
    }

    /// Panel order: LEVEL.
    fn set_knob(&mut self, knob: usize, position: f64) {
        if knob == 0 {
            self.level = position;
        }
    }

    fn process(&mut self, noise: f64) -> f64 {
        let h = self.h;
        let trg = if self.trig_left > 0 { self.accent } else { 0.0 };
        self.trig_left = self.trig_left.saturating_sub(1);

        // D32 charging C59 from an ideal source: the exact solution of C v' = Is exp((trg - v) / nVT).
        self.c59 = trg
            + DIODE_NVT
                * (((self.c59 - trg) / DIODE_NVT).exp() + DIODE_IS * h / (C59 * DIODE_NVT)).ln();
        let r233_current = (self.c59 - self.c61) / R233;
        self.c59 -= h * r233_current / C59;
        self.c61 += h * (r233_current - self.q37.base_current) / C61;

        self.filters.step([noise]);
        let [x, y, c56, _, m] = self.filters.state;
        let band_pass = x - y;
        let ota_input = (band_pass - c56) * R201 / (R202 + R201);
        let ota_current = self.control_current() * (ota_input / (2.0 * VT)).tanh();
        self.ota_load.step([ota_current]);
        let c58_current = ota_current - self.ota_load.state[0] / R237;

        self.q37.solve(self.c61, R234, m * R203 / (R205 + R203), R205 * R203 / (R205 + R203));

        self.since_trigger = self.since_trigger.map(|n| n + 1);
        let feedback = 50e3 * self.level + 100.0;
        (feedback * (self.q37.collector_current - c58_current)).clamp(-OPAMP_SAT, OPAMP_SAT)
    }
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
