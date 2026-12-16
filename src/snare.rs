//! TR-909 snare drum, modelled block by block from the voicing-board schematic.
//! The reference is `spice/snare.cir`; reads and stubs are listed in `docs/snare-reading.md`.

use crate::linear::{Matrix, Trapezoid, Vector};
use crate::noise;
use crate::voice::Voice;

const RAIL: f64 = 15.0;
const OPAMP_SAT: f64 = 13.5;
const VT: f64 = 0.025_85;

// 1SS133 diode and 2SC2603 / 2SD1469 transistors, as in snare.cir.
const DIODE_DROP: f64 = 0.45;
const VBE: f64 = 0.65;
const VCE_SAT: f64 = 0.005;
const BJT_IS: f64 = 1e-14;
const BJT_BF: f64 = 300.0;
const BR_2SC2603: f64 = 6.0;
const BR_2SD1469: f64 = 150.0;
// IC36 TC4069UBP gate pair: level-1 MOSFET, Kp*W/L and threshold.
const MOS_K: f64 = 6.3e-4;
const MOS_VTO: f64 = 1.5;

const TRIG_SECONDS: f64 = 2e-3;
/// Q40 collector (trigger bus) during TRIG, from the ngspice run.
const BUS_VOLTS: f64 = 14.8;

// IC35 rail generator (ENV1)
const R287: f64 = 100e3;
const VR6: f64 = 10e3;
const R284: f64 = 10e3;
const R249: f64 = 100e3;
const R248: f64 = 470e3;
const R247: f64 = 47e3;
const C66: f64 = 0.01e-6;
// VCO-1 / VCO-2
const R260: f64 = 100e3;
const R262: f64 = 100e3;
const R275: f64 = 10e3;
const R261: f64 = 47e3;
const R263: f64 = 10e3;
const C69: f64 = 0.01e-6;
const C71: f64 = 0.0068e-6;
const R258: f64 = 100e3;
const R267: f64 = 1e6;
const RESET_BR: f64 = BR_2SC2603;
/// Q44/Q45 base-collector drop at tens of microamps.
const RESET_VBC: f64 = 0.55;
/// Trigger-bus loads to ground at rest: Q46, Q49, Q43 base dividers (100k + 22k each).
const R_BUS: f64 = 122e3 / 3.0;
// Body paths
const R283: f64 = 10e3;
const R288: f64 = 1.5e3;
const R289: f64 = 47.0;
const R305: f64 = 10e3;
const R304: f64 = 2.2e3;
const R303: f64 = 47.0;
const C83: f64 = 0.1e-6;
const R291: f64 = 220e3;
const C70: f64 = 0.0047e-6;
const R290: f64 = 22e3;
const C82: f64 = 0.047e-6;
const R295: f64 = 220e3;
const C79: f64 = 0.01e-6;
const R293: f64 = 220e3;
// Snappy filters
const R286: f64 = 10e3;
const R285: f64 = 3.3e3;
const C85: f64 = 0.015e-6;
const R302: f64 = 220e3;
const R301: f64 = 22e3;
const R300: f64 = 22e3;
const C81: f64 = 0.0033e-6;
const C84: f64 = 220e-12;
const C76: f64 = 0.0022e-6;
const C75: f64 = 0.0022e-6;
const R276: f64 = 6.8e3;
const R277: f64 = 47e3;
const C80: f64 = 0.022e-6;
const R299: f64 = 4.7e3;
const R298: f64 = 47.0;
const R278: f64 = 22e3;
const R279: f64 = 47.0;
// Snappy envelopes and output stage
const C67: f64 = 0.47e-6;
const VR7: f64 = 500e3;
const R254: f64 = 100e3;
const R297: f64 = 220e3;
const R280: f64 = 220e3;
/// ENV5 stub decay: C68 0.0068u * R256 1M.
const ENV5_TAU: f64 = 6.8e-3;
const VR9: f64 = 10e3;
const C78: f64 = 0.47e-6;
const R294: f64 = 47e3;
const VR8: f64 = 50e3;

pub struct Snare {
    h: f64,
    tune: f64,
    level: f64,
    tone: f64,
    snappy: f64,
    accent: f64,
    trig_left: u32,
    since_trig: f64,
    c66: f64,
    vcos: [Vco; 2],
    env3: f64,
    m50: f64,
    env2: f64,
    m51: f64,
    env4: f64,
    shaper1: f64,
    shaper2: f64,
    q50: Vca,
    q51: Vca,
    q47: Vca,
    q48: Vca,
    filters: Trapezoid<6, 1>,
    c78: f64,
}

impl Snare {
    pub fn new(sample_rate: f64) -> Self {
        let h = 1.0 / sample_rate;
        let (a, b) = filter_matrices();
        let mut filters = Trapezoid::new(&a, &b, h);
        for _ in 0..(0.1 / h) as usize {
            filters.step([noise::HIGH_VOLTS / 2.0]);
        }
        let tune = 0.5;
        Self {
            h,
            tune,
            level: 0.5,
            tone: 0.5,
            snappy: 0.5,
            accent: 10.0,
            trig_left: 0,
            since_trig: f64::INFINITY,
            c66: tune_source(tune).0,
            vcos: [Vco::new(C69, R258), Vco::new(C71, R267)],
            env3: 0.0,
            m50: 0.0,
            env2: 0.0,
            m51: 0.0,
            env4: 0.0,
            shaper1: 0.0,
            shaper2: 0.0,
            q50: Vca::new(BR_2SC2603),
            q51: Vca::new(BR_2SC2603),
            q47: Vca::new(BR_2SD1469),
            q48: Vca::new(BR_2SD1469),
            filters,
            c78: 0.0,
        }
    }

    pub fn trigger(&mut self) {
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
        self.since_trig = 0.0;
    }

    /// IC36 supply: VDD = +rail, VSS = -rail. IC35a follows the R249/R248 divider between the TUNE
    /// wiper (with its source resistance) and C66.
    fn rail(&self) -> f64 {
        let (w, rw) = tune_source(self.tune);
        w + (self.c66 - w) * (R249 + rw) / (R248 + R249 + rw)
    }

    /// `noise` is the shared NOISE net in volts.
    pub fn process(&mut self, noise: f64) -> f64 {
        let h = self.h;
        let triggered = self.trig_left > 0;
        self.trig_left = self.trig_left.saturating_sub(1);
        self.since_trig += h;
        let source = if triggered { self.accent } else { 0.0 };

        self.advance_rail(triggered);
        let rail = self.rail();
        if triggered {
            for vco in &mut self.vcos {
                vco.reset(rail, h);
            }
        } else {
            let bus = bus_at_rest(&self.vcos);
            for vco in &mut self.vcos {
                vco.advance(rail, bus, h);
            }
        }

        if triggered {
            self.env3 = self.env3.max(source - DIODE_DROP);
            self.env2 = self.env2.max(source - DIODE_DROP);
            self.env4 = self.env4.max(source - VBE - DIODE_DROP);
        }
        self.m50 = mute_or_follow(triggered, self.m50, self.env3, R291, self.q50.base, R290, C70, h);
        self.m51 = mute_or_follow(triggered, self.m51, self.env2, R295, self.q51.base, R293, C79, h);
        self.env3 -= h * (self.env3 - self.m50) / (R291 * C83);
        self.env2 -= h * (self.env2 - self.m51) / (R295 * C82);

        self.shaper1 = solve_shaper(self.vcos[0].triangle, self.shaper1, R283, R288 + R289);
        self.shaper2 = solve_shaper(self.vcos[1].triangle, self.shaper2, R305, R304 + R303);
        self.q50.solve(self.m50, R290, self.shaper1 * R289 / (R288 + R289), parallel(R288, R289));
        self.q51.solve(self.m51, R293, self.shaper2 * R303 / (R304 + R303), parallel(R304, R303));

        self.filters.step([noise]);
        let (low_pass, high_pass, c80) = filter_outputs(&self.filters.state);

        let env4_discharge = self.env4 / (VR7 * self.tone + 1.0 + R254) + self.q48.base_current;
        self.env4 -= h * env4_discharge / C67;
        let e48 = (low_pass - c80) * R298 / (R299 + R298);
        self.q48.solve(self.env4, R297, e48, parallel(R299, R298));

        // C73 470p * R280 220k is far shorter than the stub decay, so D64 keeps conducting.
        let env5 = if triggered {
            0.0
        } else {
            self.accent * (-(self.since_trig - TRIG_SECONDS) / ENV5_TAU).exp() - DIODE_DROP
        };
        self.q47.solve(env5, R280, high_pass * R279 / (R278 + R279), parallel(R278, R279));

        let snappy_out = ((VR9 * self.snappy + 1.0)
            * (self.q47.collector_current + self.q48.collector_current))
            .clamp(-OPAMP_SAT, OPAMP_SAT);
        let c78_current = (snappy_out - self.c78) / R294;
        self.c78 += (snappy_out - self.c78) * (1.0 - (-h / (R294 * C78)).exp());
        ((VR8 * self.level + 100.0)
            * (self.q50.collector_current + self.q51.collector_current - c78_current))
            .clamp(-OPAMP_SAT, OPAMP_SAT)
    }

    /// C66 charges from the trigger bus through D56/R247 and relaxes to the TUNE wiper through R248 + R249.
    fn advance_rail(&mut self, triggered: bool) {
        let (w, rw) = tune_source(self.tune);
        let g_rest = 1.0 / (R248 + R249 + rw);
        let (target, g) = if triggered {
            let g_bus = 1.0 / R247;
            (((BUS_VOLTS - DIODE_DROP) * g_bus + w * g_rest) / (g_bus + g_rest), g_bus + g_rest)
        } else {
            (w, g_rest)
        };
        self.c66 = target + (self.c66 - target) * (-self.h * g / C66).exp();
    }
}

impl Voice for Snare {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.accent = accent_volts;
        self.trigger();
    }

    /// Panel order: TUNE, LEVEL, TONE, SNAPPY.
    fn set_knob(&mut self, knob: usize, position: f64) {
        match knob {
            0 => self.tune = position,
            1 => self.level = position,
            2 => self.tone = position,
            3 => self.snappy = position,
            _ => {}
        }
    }

    fn process(&mut self, noise: f64) -> f64 {
        self.process(noise)
    }
}

/// IC37a/IC38a Schmitt comparator, IC36 inverters, IC37b/IC38b integrator and its reset transistor
/// (Q44/Q45, base from the trigger bus through `reset_base`, collector through R263/R268 10k).
struct Vco {
    capacitor: f64,
    reset_base: f64,
    triangle: f64,
    high: bool,
}

impl Vco {
    fn new(capacitor: f64, reset_base: f64) -> Self {
        Self { capacitor, reset_base, triangle: 0.0, high: true }
    }

    /// Integrator input current with the comparator high: the inverters sit at VSS.
    fn ramp_current(rail: f64) -> f64 {
        rail / (R261 + inverter_resistance(rail))
    }

    /// TRIG: D62 forces the comparator high and Q44 saturates across C69 through R263; Q44's base
    /// current also flows into the integrator's summing node.
    fn reset(&mut self, rail: f64, h: f64) {
        self.high = true;
        let tau = R263 * self.capacitor;
        let settled = R263 * (Self::ramp_current(rail) - (BUS_VOLTS - VBE) / self.reset_base);
        self.triangle = settled + (self.triangle - settled) * (-h / tau).exp();
    }

    fn advance(&mut self, rail: f64, bus: f64, h: f64) {
        let ramp = Self::ramp_current(rail);
        let current = if self.high { ramp } else { -ramp } + RESET_BR * self.reset_base_current(bus);
        self.triangle += current * h / self.capacitor;
        let high_threshold = OPAMP_SAT * R262 / (R260 + R262);
        let source_resistance = parallel(R260, R262);
        let low_threshold = -high_threshold
            + (bus - DIODE_DROP + high_threshold) * source_resistance / (R275 + source_resistance);
        if self.high && self.triangle > high_threshold {
            self.triangle = 2.0 * high_threshold - self.triangle;
            self.high = false;
        } else if !self.high && self.triangle < low_threshold {
            self.triangle = 2.0 * low_threshold - self.triangle;
            self.high = true;
        }
    }

    /// Between hits the bus sits below ground; once the triangle swings lower still, the reset
    /// transistor's base-collector junction conducts and it runs inverted, pulling RESET_BR times its
    /// base current out of the summing node.
    fn reset_base_current(&self, bus: f64) -> f64 {
        (bus - RESET_VBC - self.triangle).max(0.0) / self.reset_path()
    }

    fn reset_path(&self) -> f64 {
        self.reset_base + (1.0 + RESET_BR) * R263
    }
}

/// Three paralleled 4069UB gates in triode: the selected rail drives R261 through 1/(3 K (Vgs - Vto)),
/// with the gate clamped one diode beyond the opposite rail by the input protection.
fn inverter_resistance(rail: f64) -> f64 {
    1.0 / (3.0 * MOS_K * (2.0 * rail + DIODE_DROP - MOS_VTO))
}

/// Trigger bus between hits: Q40 is off and the bus has only R_BUS to ground. A low comparator pulls
/// its + node towards -6.75 V, so D62/D63 conduct from the bus, and a reset transistor whose triangle
/// is below the bus conducts base-collector: the bus couples the two VCOs' lower thresholds.
fn bus_at_rest(vcos: &[Vco; 2]) -> f64 {
    let source = -OPAMP_SAT * R262 / (R260 + R262);
    let g_diode = 1.0 / (R275 + parallel(R260, R262));
    let mut bus = 0.0;
    for _ in 0..4 {
        let (mut g, mut i) = (1.0 / R_BUS, 0.0);
        for vco in vcos {
            if !vco.high {
                g += g_diode;
                i += g_diode * (source + DIODE_DROP);
            }
            if bus - RESET_VBC > vco.triangle {
                g += 1.0 / vco.reset_path();
                i += (vco.triangle + RESET_VBC) / vco.reset_path();
            }
        }
        bus = i / g;
    }
    bus
}

/// Q46/Q49 hold the VCA base node at Vce(sat) during TRIG; afterwards it follows the envelope
/// through `r_env` and feeds the base through `r_base` (implicit step around the last base voltage).
#[allow(clippy::too_many_arguments)]
fn mute_or_follow(
    muted: bool,
    node: f64,
    envelope: f64,
    r_env: f64,
    base: f64,
    r_base: f64,
    capacitor: f64,
    h: f64,
) -> f64 {
    if muted {
        return VCE_SAT;
    }
    let k = h / capacitor;
    (node + k * (envelope / r_env + base / r_base)) / (1.0 + k * (1.0 / r_env + 1.0 / r_base))
}

/// R287 / VR6 10k(B) / R284 divider from +15 V: the TUNE wiper as a Thevenin source.
fn tune_source(tune: f64) -> (f64, f64) {
    let (upper, lower) = (R287 + VR6 * (1.0 - tune), VR6 * tune + R284);
    (RAIL * lower / (upper + lower), parallel(upper, lower))
}

/// Saturated transistor (Q50, Q51, Q47, Q48) used as a voltage-controlled resistor: emitter on a ~47 ohm
/// node (Thevenin source), base fed from an envelope through a resistor, collector into an op-amp
/// virtual ground. Base and emitter are solved together: with a high reverse beta the emitter current
/// moves the 47 ohm node too much for a one-sample lag.
struct Vca {
    reverse_beta: f64,
    base: f64,
    emitter: f64,
    base_current: f64,
    collector_current: f64,
}

impl Vca {
    fn new(reverse_beta: f64) -> Self {
        Self { reverse_beta, base: 0.0, emitter: 0.0, base_current: 0.0, collector_current: 0.0 }
    }

    fn solve(&mut self, envelope: f64, base_resistor: f64, source: f64, source_resistance: f64) {
        let br = self.reverse_beta;
        let (mut vb, mut ve) = (self.base.min(1.0), self.emitter);
        let (mut forward, mut reverse) = (0.0, 0.0);
        for _ in 0..40 {
            forward = BJT_IS * (((vb - ve) / VT).exp() - 1.0);
            reverse = BJT_IS * ((vb / VT).exp() - 1.0);
            let ib = forward / BJT_BF + reverse / br;
            let ie = forward * (1.0 + 1.0 / BJT_BF) - reverse;
            let f1 = (envelope - vb) / base_resistor - ib;
            let f2 = (source - ve) / source_resistance + ie;
            let a = (forward + BJT_IS) / VT;
            let r = (reverse + BJT_IS) / VT;
            let j11 = -1.0 / base_resistor - a / BJT_BF - r / br;
            let j12 = a / BJT_BF;
            let j21 = a * (1.0 + 1.0 / BJT_BF) - r;
            let j22 = -1.0 / source_resistance - a * (1.0 + 1.0 / BJT_BF);
            let det = j11 * j22 - j12 * j21;
            let db = ((-f1 * j22 + f2 * j12) / det).clamp(-0.05, 0.05);
            let de = ((-f2 * j11 + f1 * j21) / det).clamp(-0.05, 0.05);
            vb += db;
            ve += de;
            if db.abs().max(de.abs()) < 1e-10 {
                break;
            }
        }
        self.base = vb;
        self.emitter = ve;
        self.base_current = forward / BJT_BF + reverse / br;
        self.collector_current = forward - reverse - reverse / br;
    }
}

/// `series` into an antiparallel 1SS133 pair (D65/D66, D69/D70), loaded by `load`.
fn solve_shaper(triangle: f64, guess: f64, series: f64, load: f64) -> f64 {
    const IS: f64 = 2.5e-9;
    const NVT: f64 = 1.75 * VT;
    let mut v = guess;
    for _ in 0..30 {
        let x = v / NVT;
        let f = (triangle - v) / series - 2.0 * IS * x.sinh() - v / load;
        let slope = 1.0 / series + 2.0 * IS * x.cosh() / NVT + 1.0 / load;
        let step = (f / slope).clamp(-0.1, 0.1);
        v += step;
        if step.abs() < 1e-10 {
            break;
        }
    }
    v
}

// Snappy filter states: C85, C81, C84 (= IC40a output), C76, C75, C80. Input: NOISE net.
fn filter_derivative(x: &Vector<6>, u: &Vector<1>) -> Vector<6> {
    let source = u[0] * R285 / (R286 + R285);
    let source_resistance = parallel(R286, R285);
    let low_pass = x[2];
    let l1 = x[1] + low_pass;
    let h85 = (source - x[0] + source_resistance * l1 / R301)
        / (1.0 + source_resistance / R302 + source_resistance / R301);
    let r301_current = (h85 - l1) / R301;
    let r300_current = (l1 - low_pass) / R300;
    let (_, high_pass, _) = filter_outputs(x);
    let h1 = low_pass - x[3];
    let c75_current = high_pass / R277;
    [
        (h85 / R302 + r301_current) / C85,
        (r301_current - r300_current) / C81,
        r300_current / C84,
        (c75_current + (h1 - high_pass) / R276) / C76,
        c75_current / C75,
        (low_pass - x[5]) / (R299 + R298) / C80,
    ]
}

/// IC40a low-pass output, IC39a high-pass output, C80 voltage.
fn filter_outputs(x: &Vector<6>) -> (f64, f64, f64) {
    let low_pass = x[2];
    (low_pass, low_pass - x[3] - x[4], x[5])
}

fn filter_matrices() -> (Matrix<6, 6>, Matrix<6, 1>) {
    let mut a: Matrix<6, 6> = [[0.0; 6]; 6];
    let mut b: Matrix<6, 1> = [[0.0; 1]; 6];
    for j in 0..6 {
        let mut unit = [0.0; 6];
        unit[j] = 1.0;
        let column = filter_derivative(&unit, &[0.0]);
        for i in 0..6 {
            a[i][j] = column[i];
        }
    }
    let column = filter_derivative(&[0.0; 6], &[1.0]);
    for i in 0..6 {
        b[i][0] = column[i];
    }
    (a, b)
}

fn parallel(a: f64, b: f64) -> f64 {
    a * b / (a + b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    /// Rail and both triangles for 310 ms after a hit, noise off, after the 200 ms settle snare.cir uses.
    fn noise_free_hit() -> Vec<(f64, [f64; 2])> {
        let mut snare = Snare::new(SR);
        for _ in 0..(0.2 * SR) as usize {
            snare.process(noise::HIGH_VOLTS / 2.0);
        }
        snare.trigger();
        (0..(0.31 * SR) as usize)
            .map(|_| {
                snare.process(noise::HIGH_VOLTS / 2.0);
                (snare.rail(), [snare.vcos[0].triangle, snare.vcos[1].triangle])
            })
            .collect()
    }

    /// Mean frequency between the first and last rising zero crossings in the window.
    fn frequency(hit: &[(f64, [f64; 2])], vco: usize, from_ms: f64, to_ms: f64) -> f64 {
        let ups: Vec<usize> = ((from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize)
            .filter(|&i| hit[i].1[vco] < 0.0 && hit[i + 1].1[vco] >= 0.0)
            .collect();
        SR * (ups.len() - 1) as f64 / (ups[ups.len() - 1] - ups[0]) as f64
    }

    fn assert_close(actual: f64, expected: f64, tolerance: f64) {
        assert!((actual / expected - 1.0).abs() < tolerance, "{actual} vs reference {expected}");
    }

    /// ngspice (snare.cir): IC35 lifts the IC36 rails from 1.875 V to 4.095 V during TRIG, 2.439 V 10 ms on.
    #[test]
    fn trigger_kicks_the_inverter_rails_like_the_reference() {
        let hit = noise_free_hit();

        assert_close(hit[(1.9e-3 * SR) as usize].0, 4.095, 0.01);
        assert_close(hit[(10e-3 * SR) as usize].0, 2.439, 0.01);
    }

    /// ngspice: 191.3 Hz and 266.7 Hz averaged over 100-300 ms (the shared trigger bus makes single
    /// periods alternate). The ngspice comparators slew at 1 V/us, the model's switch at once: ~2% sharp.
    #[test]
    fn vcos_settle_to_the_reference_pitches() {
        let hit = noise_free_hit();

        assert_close(frequency(&hit, 0, 100.0, 300.0), 191.3, 0.03);
        assert_close(frequency(&hit, 1, 100.0, 300.0), 266.7, 0.03);
    }

    /// ngspice: the first cycle after TRIG runs at 383.6 Hz and 476.2 Hz, about twice the rest pitch.
    #[test]
    fn first_cycle_after_the_hit_is_bent_up_like_the_reference() {
        let hit = noise_free_hit();

        assert_close(frequency(&hit, 0, 2.0, 7.0), 383.6, 0.04);
        assert_close(frequency(&hit, 1, 2.0, 7.0), 476.2, 0.04);
    }
}
