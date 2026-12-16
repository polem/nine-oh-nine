//! TR-909 snare drum, modelled block by block from the voicing-board schematic.
//! The reference is `spice/snare.cir`; reads and stubs are listed in `docs/snare-reading.md`.

use crate::linear::{Matrix, Trapezoid, Vector};
use crate::noise;
use crate::voice::Voice;

const RAIL: f64 = 15.0;
const OPAMP_SAT: f64 = 13.5;
const VT: f64 = 0.025_85;

// 1SS133 diode and 2SC2603 / 2SA1115 / 2SD1469 transistors, as in snare.cir.
const DIODE_DROP: f64 = 0.45;
const DIODE_IS: f64 = 2.5e-9;
const DIODE_NVT: f64 = 1.75 * VT;
const VBE: f64 = 0.65;
const VCE_SAT: f64 = 0.005;
const BJT_IS: f64 = 1e-14;
const BJT_BF: f64 = 300.0;
const PNP_BF: f64 = 250.0;
const PNP_BR: f64 = 1.0;
const BR_2SC2603: f64 = 6.0;
const BR_2SD1469: f64 = 50.0;
// IC36 TC4069UBP gate pair: level-1 MOSFET, Kp*W/L and threshold.
const MOS_K: f64 = 6.3e-4;
const MOS_VTO: f64 = 1.5;

const TRIG_SECONDS: f64 = 2e-3;
// Accent: IC34b (R240, R241), IC34a (R255, R243), Q41 gate (R257), Q42 (R256, C68)
const R240: f64 = 4.7e3;
const R241: f64 = 10e3;
const R255: f64 = 100e3;
const R243: f64 = 10e3;
const R256: f64 = 1e6;
const C68: f64 = 0.0068e-6;
/// Q41 saturated while it charges C82/C83/C73, from the ngspice run.
const Q41_VCE: f64 = 0.035;
/// 2SA1115 collector-base capacitance (Cjc in snare.cir).
const Q41_CJC: f64 = 6e-12;
/// How far the gated line falls after TRIG before Q41 conducts again, from the ngspice runs at codes
/// 21 and 47 (at code 10 it never does).
const Q41_KICK: f64 = 2.5;
const ACCENT_GAIN: f64 = 1.0 + R241 / R240;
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
/// +3 % on the printed value, a tolerance offset: it puts the VCOs inside their 3:2 lock band; real
/// units measure at or above 3:2 (snare-reading.md).
const C69: f64 = 0.01e-6 * 1.03;
const C71: f64 = 0.0068e-6;
const R258: f64 = 1e6;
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
const R278: f64 = 2.2e3;
const R279: f64 = 47.0;
// Snappy envelopes and output stage
const C67: f64 = 0.47e-6;
const VR7: f64 = 500e3;
const R254: f64 = 100e3;
const R297: f64 = 220e3;
const R280: f64 = 220e3;
const C73: f64 = 470e-12;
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
    /// Accent DAC open-circuit voltage; IC34b's input draws no current, so its 2.54k drops nothing.
    accent: f64,
    trig_left: u32,
    c66: f64,
    c66_decay: (f64, f64),
    /// C78's per-sample charge fraction through R294.
    c78_step: f64,
    vcos: [Vco; 2],
    env3: f64,
    m50: f64,
    env2: f64,
    m51: f64,
    env4: f64,
    env5: f64,
    q41_back_on: f64,
    /// Q42's base return: the R256 / C68 / D61 node.
    x68: f64,
    /// Q42's last Vbe and collector current, the next solve's starting point.
    q42_guess: (f64, f64),
    shaper1: Shaper,
    shaper2: Shaper,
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
            accent: 0.0,
            trig_left: 0,
            c66: tune_source(tune).0,
            c66_decay: Self::c66_decay(tune, h),
            c78_step: 1.0 - (-h / (R294 * C78)).exp(),
            vcos: [Vco::new(C69, R258), Vco::new(C71, R267)],
            env3: 0.0,
            m50: 0.0,
            env2: 0.0,
            m51: 0.0,
            env4: 0.0,
            env5: 0.0,
            q41_back_on: 0.0,
            x68: 0.0,
            q42_guess: (VBE, 0.0),
            shaper1: Shaper::default(),
            shaper2: Shaper::default(),
            q50: Vca::new(BR_2SC2603),
            q51: Vca::new(BR_2SC2603),
            q47: Vca::new(BR_2SD1469),
            q48: Vca::new(BR_2SD1469),
            filters,
            c78: 0.0,
        }
    }

    /// Starts a hit with the accent DAC at `accent_volts`. C68 carries the DAC step onto Q42's base
    /// return, so Q42 stays off until TRIG pulls that node down.
    pub fn trigger(&mut self, accent_volts: f64) {
        let before = self.acc();
        self.accent = accent_volts;
        self.x68 += self.acc() - before;
        self.trig_left = (TRIG_SECONDS / self.h).round() as u32;
    }

    /// IC34b's output, ACC.
    fn acc(&self) -> f64 {
        (ACCENT_GAIN * self.accent).min(OPAMP_SAT)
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
        let acc = self.acc();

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

        // Q41 passes IC34b's output onto D67/D68/D64 while Q39 conducts; each diode feeds a 220k.
        if triggered {
            let gated = acc - Q41_VCE;
            let charged = gated - diode_volts(gated / R291);
            self.env3 = self.env3.max(charged);
            self.env2 = self.env2.max(charged);
            self.env5 = self.env5.max(charged);
            self.q41_back_on = self.env5 - Q41_KICK;
        }
        self.m50 = mute_or_follow(triggered, self.m50, self.env3, R291, self.q50.base, R290, C70, h);
        self.m51 = mute_or_follow(triggered, self.m51, self.env2, R295, self.q51.base, R293, C79, h);
        self.env3 -= h * (self.env3 - self.m50) / (R291 * C83);
        self.env2 -= h * (self.env2 - self.m51) / (R295 * C82);

        let shaper1 = self.shaper1.solve(self.vcos[0].triangle, R283, R288 + R289);
        let shaper2 = self.shaper2.solve(self.vcos[1].triangle, R305, R304 + R303);
        self.q50.solve(self.m50, R290, shaper1 * R289 / (R288 + R289), parallel(R288, R289));
        self.q51.solve(self.m51, R293, shaper2 * R303 / (R304 + R303), parallel(R304, R303));

        self.filters.step([noise]);
        let (low_pass, high_pass, c80) = filter_outputs(&self.filters.state);

        self.advance_env4(triggered, acc);
        let x48 = (low_pass - c80) * R298 / (R299 + R298);
        self.q48.solve(self.env4, R297, x48, parallel(R299, R298));

        // Q43 holds Q47's base down during TRIG; afterwards C73 empties into it through R280. Q41's
        // base, left floating by D58, is kicked off by D58's capacitance as Q39's collector rises; once
        // the falling line has pulled it back through Cjc, Q41 feeds D64 again as a Miller integrator
        // and C73 looks PNP_BF * Cjc larger.
        let x47 = high_pass * R279 / (R278 + R279);
        if triggered {
            self.q47.solve(VCE_SAT, 1.0, x47, parallel(R278, R279));
        } else {
            let miller = if self.env5 < self.q41_back_on { PNP_BF * Q41_CJC } else { 0.0 };
            let k = self.h / (R280 * (C73 + miller));
            self.env5 = (self.env5 + k * self.q47.base) / (1.0 + k);
            self.q47.solve(self.env5, R280, x47, parallel(R278, R279));
        }

        let snappy_out = (-(VR9 * self.snappy + 1.0) * (self.q47.emitter_current + self.q48.emitter_current))
            .clamp(-OPAMP_SAT, OPAMP_SAT);
        let c78_current = (snappy_out - self.c78) / R294;
        self.c78 += (snappy_out - self.c78) * self.c78_step;
        (-(VR8 * self.level + 100.0) * (self.q50.emitter_current + self.q51.emitter_current + c78_current))
            .clamp(-OPAMP_SAT, OPAMP_SAT)
    }

    /// Q42 (emitter on IC34b's output) charges C67 through D60 with the base current R256 sets:
    /// during TRIG D61 holds R256's lower end one diode above Q39's collector; afterwards that current
    /// charges C68 and runs Q42 out. TONE (VR7) and R254 discharge C67 into IC34a's -0.1 x accent.
    fn advance_env4(&mut self, triggered: bool, acc: f64) {
        let h = self.h;
        if triggered {
            self.x68 = VCE_SAT + diode_volts(q42(acc, VCE_SAT + DIODE_DROP, self.env4, &mut self.q42_guess).0);
        }
        let (base_current, collector_current) = q42(acc, self.x68, self.env4, &mut self.q42_guess);
        if !triggered {
            self.x68 += h * base_current / C68;
        }
        let discharge = (self.env4 + acc * R243 / R255) / (VR7 * self.tone + 1.0 + R254);
        self.env4 += h * (collector_current - discharge - self.q48.base_current) / C67;
        self.env4 = self.env4.max(-DIODE_DROP);
    }

    /// C66 charges from the trigger bus through D56/R247 and relaxes to the TUNE wiper through R248 + R249.
    fn advance_rail(&mut self, triggered: bool) {
        let (w, rw) = tune_source(self.tune);
        let g_rest = 1.0 / (R248 + R249 + rw);
        let (target, decay) = if triggered {
            let g_bus = 1.0 / R247;
            (((BUS_VOLTS - DIODE_DROP) * g_bus + w * g_rest) / (g_bus + g_rest), self.c66_decay.1)
        } else {
            (w, self.c66_decay.0)
        };
        self.c66 = target + (self.c66 - target) * decay;
    }

    /// C66's per-sample decay at rest and during TRIG, for the current TUNE.
    fn c66_decay(tune: f64, h: f64) -> (f64, f64) {
        let g_rest = 1.0 / (R248 + R249 + tune_source(tune).1);
        ((-h * g_rest / C66).exp(), (-h * (g_rest + 1.0 / R247) / C66).exp())
    }
}

impl Voice for Snare {
    fn trigger(&mut self, _variant: usize, accent_volts: f64) {
        self.trigger(accent_volts);
    }

    /// Panel order: TUNE, LEVEL, TONE, SNAPPY.
    fn set_knob(&mut self, knob: usize, position: f64) {
        match knob {
            0 => {
                self.tune = position;
                self.c66_decay = Self::c66_decay(position, self.h);
            }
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

/// Saturated transistor (Q50, Q51, Q47, Q48) used as a voltage-controlled resistor: collector on a
/// ~47 ohm node (Thevenin source), base fed from an envelope through a resistor, emitter into an
/// op-amp virtual ground. Base and collector are solved together: with a high reverse beta the
/// collector current moves the 47 ohm node too much for a one-sample lag.
struct Vca {
    reverse_beta: f64,
    base: f64,
    collector: f64,
    /// Last sample's base and collector changes, to extrapolate the next solve's starting point.
    trend: (f64, f64),
    base_current: f64,
    /// Into the virtual ground; it carries the base current too.
    emitter_current: f64,
}

impl Vca {
    fn new(reverse_beta: f64) -> Self {
        Self { reverse_beta, base: 0.0, collector: 0.0, trend: (0.0, 0.0), base_current: 0.0, emitter_current: 0.0 }
    }

    fn solve(&mut self, envelope: f64, base_resistor: f64, source: f64, source_resistance: f64) {
        const INV_VT: f64 = 1.0 / VT;
        const INV_BF: f64 = 1.0 / BJT_BF;
        let inv_br = 1.0 / self.reverse_beta;
        let (gb, gs) = (1.0 / base_resistor, 1.0 / source_resistance);
        let (mut vb, mut vc) = ((self.base + self.trend.0).min(1.0), self.collector + self.trend.1);
        let (mut forward, mut reverse) = (0.0, 0.0);
        for _ in 0..40 {
            forward = BJT_IS * ((vb * INV_VT).exp() - 1.0);
            reverse = BJT_IS * (((vb - vc) * INV_VT).exp() - 1.0);
            let ib = forward * INV_BF + reverse * inv_br;
            let ic = forward - reverse * (1.0 + inv_br);
            let f1 = (envelope - vb) * gb - ib;
            let f2 = (source - vc) * gs - ic;
            let a = (forward + BJT_IS) * INV_VT;
            let r = (reverse + BJT_IS) * INV_VT;
            let j11 = -gb - a * INV_BF - r * inv_br;
            let j12 = r * inv_br;
            let j21 = r * (1.0 + inv_br) - a;
            let j22 = -gs - r * (1.0 + inv_br);
            let inv_det = 1.0 / (j11 * j22 - j12 * j21);
            let db = ((-f1 * j22 + f2 * j12) * inv_det).clamp(-0.05, 0.05);
            let dc = ((-f2 * j11 + f1 * j21) * inv_det).clamp(-0.05, 0.05);
            vb += db;
            vc += dc;
            // Newton's remaining error is ~step^2 / VT: below 1e-5 V, a linear update of the
            // currents finishes the solve without another pair of exponentials.
            if db.abs().max(dc.abs()) < 1e-5 {
                forward += a * db;
                reverse += r * (db - dc);
                break;
            }
        }
        self.trend = (vb - self.base, vc - self.collector);
        self.base = vb;
        self.collector = vc;
        self.base_current = forward * INV_BF + reverse * inv_br;
        self.emitter_current = forward * (1.0 + INV_BF) - reverse;
    }
}

/// 1SS133 forward drop at `current`.
fn diode_volts(current: f64) -> f64 {
    DIODE_NVT * (current / DIODE_IS).ln_1p()
}

/// Q42 (Ebers-Moll, emitter on `acc`, base through R256 to `x68`, collector one D60 drop above
/// `env4`): base and collector current. It leaves saturation gradually as C68 charges, and long after
/// TRIG still trickles microamps into C67, comparable to TONE's discharge.
fn q42(acc: f64, x68: f64, env4: f64, guess: &mut (f64, f64)) -> (f64, f64) {
    let (mut vbe, mut collector) = *guess;
    let mut exp_vbe = (vbe / VT).exp();
    for _ in 0..40 {
        let vce = (acc - env4 - diode_volts(collector)).max(0.0);
        let reverse = (-vce / VT).exp();
        let base_share = BJT_IS * exp_vbe * (1.0 / PNP_BF + reverse / PNP_BR);
        let f = (acc - x68 - vbe) / R256 - base_share;
        let step = (f / (1.0 / R256 + base_share / VT)).clamp(-0.05, 0.05);
        vbe += step;
        exp_vbe = (vbe / VT).exp();
        let target = (BJT_IS * exp_vbe * (1.0 - reverse * (1.0 + 1.0 / PNP_BR))).max(0.0);
        // Out of saturation the collector no longer feeds back through Vce; in it, damp the loop.
        let next = if reverse < 1e-6 { target } else { 0.5 * (collector + target) };
        let settled = step.abs() < 1e-6 && (reverse < 1e-6 || (next - collector).abs() <= 1e-6 * next + 1e-15);
        collector = next;
        if settled {
            break;
        }
    }
    *guess = (vbe, collector);
    ((acc - x68 - vbe) / R256, collector)
}

/// `series` into an antiparallel 1SS133 pair (D65/D66, D69/D70), loaded by `load`. The solve starts
/// from the last voltage extrapolated by its last change.
#[derive(Default)]
struct Shaper {
    volts: f64,
    trend: f64,
}

impl Shaper {
    fn solve(&mut self, triangle: f64, series: f64, load: f64) -> f64 {
        let v = solve_shaper(triangle, self.volts + self.trend, series, load);
        self.trend = v - self.volts;
        self.volts = v;
        v
    }
}

fn solve_shaper(triangle: f64, guess: f64, series: f64, load: f64) -> f64 {
    let mut v = guess;
    for _ in 0..30 {
        let e = (v / DIODE_NVT).exp();
        let (sinh, cosh) = (0.5 * (e - 1.0 / e), 0.5 * (e + 1.0 / e));
        let f = (triangle - v) / series - 2.0 * DIODE_IS * sinh - v / load;
        let slope = 1.0 / series + 2.0 * DIODE_IS * cosh / DIODE_NVT + 1.0 / load;
        let step = (f / slope).clamp(-0.1, 0.1);
        v += step;
        if step.abs() < 1e-6 {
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
    use crate::voice::accent_dac_volts;

    const SR: f64 = 48_000.0;

    /// Rail and both triangles for 310 ms after a code-10 hit, noise off, after the 200 ms settle
    /// snare.cir uses.
    fn noise_free_hit() -> Vec<(f64, [f64; 2])> {
        let mut snare = Snare::new(SR);
        for _ in 0..(0.2 * SR) as usize {
            snare.process(noise::HIGH_VOLTS / 2.0);
        }
        snare.trigger(accent_dac_volts(10));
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

    /// ngspice: 180.6 Hz and 270.6 Hz averaged over 100-300 ms (the floating trigger line couples the
    /// VCOs and locks them at 3:2). The ngspice comparators slew at 1 V/us, the model's
    /// switch at once: 1-2.5% sharp.
    #[test]
    fn vcos_settle_to_the_reference_pitches() {
        let hit = noise_free_hit();

        assert_close(frequency(&hit, 0, 100.0, 300.0), 180.6, 0.03);
        assert_close(frequency(&hit, 1, 100.0, 300.0), 270.6, 0.03);
    }

    /// ngspice: VCO-2 / VCO-1 = 1.499, inside the 3:2 lock band (C69 +3 %); real units measure 1.499-1.57.
    /// 0.5%: a model that falls out of the lock drifts to 1.46 or 1.53.
    #[test]
    fn vco_ratio_matches_the_reference() {
        let hit = noise_free_hit();

        let ratio = frequency(&hit, 1, 100.0, 300.0) / frequency(&hit, 0, 100.0, 300.0);

        assert_close(ratio, 1.499, 0.005);
    }

    /// ngspice: 229.5 Hz and 366.1 Hz over the first 20 ms, the rail kick's pitch bend. Single cycles
    /// here are 3-4 ms long, so the model's earlier release (no transistor storage time) shows: 5%.
    #[test]
    fn pitch_is_bent_up_after_the_hit_like_the_reference() {
        let hit = noise_free_hit();

        assert_close(frequency(&hit, 0, 2.0, 20.0), 229.5, 0.05);
        assert_close(frequency(&hit, 1, 2.0, 20.0), 366.1, 0.05);
    }

}
