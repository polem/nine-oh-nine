//! Shared noise generator (p.11 "NOISE", p.6): two 4006 shift registers (IC32, IC33) of which 31
//! stages are used, XOR feedback from IC31c, clocked by the IC31a/b oscillator (R184 10k, C47 100p).
//! Stage count, taps and clock rate follow Electric Druid's analysis of the circuit
//! (https://electricdruid.net/tr-909-noise-generator/); the service notes' "32 stages" is inaccurate.

/// About 300 kHz on real units (C47 is ±20 %); the 1/(2.2RC) estimate of 455 kHz ignores the
/// 4070's propagation delay at 15 V.
pub const CLOCK_HZ: f64 = 300e3;
pub const HIGH_VOLTS: f64 = 15.0;
/// Stages 13 and 31 (counted from 1) into IC31c: the maximal-length register x^31 + x^13 + 1.
const TAPS: [u32; 2] = [12, 30];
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
