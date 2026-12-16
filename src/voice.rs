/// Output resistance of an accent DAC (RM0621 resistor array driven by a 4174 latch, p.5).
pub const ACCENT_DAC_OHMS: f64 = 2.54e3;

/// Accent DAC open-circuit voltage for a 6-bit code (p.5: "converted to analog equivalent at the output
/// of associated resistor array RM0621").
pub fn accent_dac_volts(code: u8) -> f64 {
    5.0 * code.min(63) as f64 / 63.0
}

/// One sound circuit of the voicing board.
pub trait Voice: Send {
    /// Starts a hit: TRIG goes to 5 V for 2 ms while the voice's accent DAC holds `accent_volts`
    /// (its open-circuit voltage, behind [`ACCENT_DAC_OHMS`]). Each voice models its own accent
    /// buffer and gate from that node. `variant` picks between sounds sharing a circuit (closed/open
    /// hi-hat); others ignore it.
    fn trigger(&mut self, variant: usize, accent_volts: f64);
    /// The voice's accent DAC changed without a hit: another voice sharing its latch was triggered.
    fn hold_accent(&mut self, _accent_volts: f64) {}
    /// Front-panel knob, position 0..1, in the order of the instrument's knob list.
    fn set_knob(&mut self, knob: usize, position: f64);
    /// Next output sample in volts. `noise` is the shared NOISE net in volts.
    fn process(&mut self, noise: f64) -> f64;
    /// Next samples of the voice's individual outputs, which sum to [`Voice::process`]: one per output,
    /// three for the toms.
    fn process_outputs(&mut self, noise: f64, out: &mut [f64]) {
        out[0] = self.process(noise);
    }
}
