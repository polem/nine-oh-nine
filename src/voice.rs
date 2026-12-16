/// One sound circuit of the voicing board.
pub trait Voice: Send {
    /// Starts a hit: TRIG goes high for 2 ms with `accent_volts` on the accent line.
    /// `variant` picks between sounds sharing a circuit (closed/open hi-hat); others ignore it.
    fn trigger(&mut self, variant: usize, accent_volts: f64);
    /// Front-panel knob, position 0..1, in the order of the instrument's knob list.
    fn set_knob(&mut self, knob: usize, position: f64);
    /// Next output sample in volts. `noise` is the shared NOISE net in volts.
    fn process(&mut self, noise: f64) -> f64;
}
