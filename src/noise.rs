//! Shared noise generator (p.11 "NOISE", p.6): two 4006 shift registers (IC32, IC33) chained to
//! 32 stages, XOR feedback from IC31c, clocked by the IC31a/b RC oscillator (R184 10k, C47 100p).

/// 1 / (2.2 R C) for a two-gate CMOS astable; gate delays at 15 V make the real clock a little lower.
pub const CLOCK_HZ: f64 = 1.0 / (2.2 * 10e3 * 100e-12);
pub const HIGH_VOLTS: f64 = 15.0;
/// IC31c's two feedback taps are not readable in the scan; read literally (stages 12 and 28) they give
/// x^28 + x^12 + 1 = (x^7 + x^3 + 1)^4, a ~1 ms cycle that contradicts the manual. Until verified this
/// uses the maximal-length single-XOR register x^31 + x^28 + 1 (docs/noise-reading.md).
const TAPS: [u32; 2] = [27, 30];
const OUTPUT_STAGE: u32 = 30;

pub struct NoiseGenerator {
    register: u32,
    clocks_per_sample: f64,
    phase: f64,
}

impl NoiseGenerator {
    pub fn new(sample_rate: f64) -> Self {
        // D48 holds the input high during power-up, filling the register with ones.
        Self { register: 0x7FFF_FFFF, clocks_per_sample: CLOCK_HZ / sample_rate, phase: 0.0 }
    }

    /// Output volts (IC33 last stage) averaged over the clocks that fall within one sample.
    pub fn next(&mut self) -> f64 {
        self.phase += self.clocks_per_sample;
        let clocks = self.phase as u32;
        self.phase -= clocks as f64;
        let mut high = 0;
        for _ in 0..clocks {
            let feedback = TAPS.iter().fold(0, |bit, &tap| bit ^ (self.register >> tap) & 1);
            self.register = ((self.register << 1) | feedback) & 0x7FFF_FFFF;
            high += (self.register >> OUTPUT_STAGE) & 1;
        }
        HIGH_VOLTS * high as f64 / clocks.max(1) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_averages_half_the_logic_swing() {
        let mut noise = NoiseGenerator::new(48_000.0);

        let mean = (0..48_000).map(|_| noise.next()).sum::<f64>() / 48_000.0;

        assert!((mean - 7.5).abs() < 0.2, "mean {mean} V");
    }
}
