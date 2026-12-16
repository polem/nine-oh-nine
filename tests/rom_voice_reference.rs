//! Reference values come from `spice/hihat.cir` and `spice/cymbal.cir` (ngspice-47), measured from the
//! hit. Both sides play a 3 kHz test tone quantised to the 6-bit DAC, one code per ROM clock; here it
//! is written into ROM images through the wiring read from p.11, so a mismatch in the address or data
//! scrambling shows up as a broken tone.

use std::f64::consts::PI;

use tr909::Voice;
use tr909::rom_voice::{CRASH_STAND_IN, Cymbal, HiHat, RIDE_STAND_IN};

const SR: f64 = 48_000.0;
const HIHAT_CRASH_ADDRESS: [u8; 15] = [0, 1, 11, 10, 12, 9, 3, 4, 2, 5, 6, 8, 7, 14, 13];
const RIDE_ADDRESS: [u8; 15] = [2, 11, 1, 0, 10, 3, 4, 12, 8, 13, 9, 6, 5, 7, 14];
const DATA_WEIGHTS: [u8; 6] = [2, 8, 32, 16, 4, 1];

/// The netlists' tone: sample `n` of a 3 kHz sine at their ROM clock.
fn tone_code(n: usize, rom_hz: f64) -> u8 {
    (32.5 + 31.0 * (2.0 * PI * 3000.0 * n as f64 / rom_hz).sin()).floor() as u8
}

fn write(rom: &mut [u8], counter: usize, wiring: &[u8; 15], code: u8) {
    let address: usize = (0..15).filter(|&bit| counter >> bit & 1 == 1).map(|bit| 1 << wiring[bit]).sum();
    rom[address] = (0..6).filter(|&bit| code & DATA_WEIGHTS[bit] != 0).map(|bit| 1 << bit).sum();
}

fn hihat_rom() -> Vec<u8> {
    let mut rom = vec![0; 32 * 1024];
    for n in 0..0x6000 {
        write(&mut rom, n, &HIHAT_CRASH_ADDRESS, tone_code(n, 38_030.0));
    }
    for n in 0..0x2000 {
        write(&mut rom, n | 0x6000, &HIHAT_CRASH_ADDRESS, tone_code(n, 38_030.0));
    }
    rom
}

fn cymbal_rom(wiring: &[u8; 15]) -> Vec<u8> {
    let mut rom = vec![0; 32 * 1024];
    for n in 0..0x8000 {
        write(&mut rom, n, wiring, tone_code(n, 40_245.0));
    }
    rom
}

fn render(voice: &mut dyn Voice, variant: usize, accent_volts: f64, seconds: f64) -> Vec<f64> {
    voice.trigger(variant, accent_volts);
    (0..(seconds * SR) as usize).map(|_| voice.process(7.5)).collect()
}

fn rms(samples: &[f64], from_ms: f64, to_ms: f64) -> f64 {
    let window = &samples[(from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize];
    (window.iter().map(|s| s * s).sum::<f64>() / window.len() as f64).sqrt()
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual / expected - 1.0).abs() < tolerance, "{actual} vs reference {expected}");
}

/// CH DECAY 0.5: C135 recharges through (R451 + VR21) ∥ (R452 + VR23), τ ≈ 46 ms; playback stops
/// after 0x2000 clocks (215 ms) and RUN mutes the VCA.
#[test]
fn closed_hihat_decays_and_stops_like_the_reference() {
    let hit = render(&mut HiHat::new(SR, Some(hihat_rom())), 0, 5.0, 0.3);

    assert_close(rms(&hit, 0.5, 2.0), CLOSED[0], 0.03);
    assert_close(rms(&hit, 2.0, 9.0), CLOSED[1], 0.03);
    assert_close(rms(&hit, 9.0, 29.0), CLOSED[2], 0.03);
    assert_close(rms(&hit, 29.0, 59.0), CLOSED[3], 0.03);
    assert_close(rms(&hit, 59.0, 119.0), CLOSED[4], 0.04);
    assert_close(rms(&hit, 119.0, 219.0), CLOSED[5], 0.05);
    assert!(rms(&hit, 239.0, 299.0) < 1e-3);
}

/// OH DECAY 0.5: C135 recharges through R452 + VR23 alone, τ ≈ 0.19 s.
#[test]
fn open_hihat_decays_like_the_reference() {
    let hit = render(&mut HiHat::new(SR, Some(hihat_rom())), 1, 5.0, 0.3);

    assert_close(rms(&hit, 0.5, 2.0), OPEN[0], 0.03);
    assert_close(rms(&hit, 9.0, 29.0), OPEN[2], 0.03);
    assert_close(rms(&hit, 59.0, 119.0), OPEN[4], 0.03);
    assert_close(rms(&hit, 239.0, 299.0), OPEN[6], 0.04);
}

/// ACC at 2.5 V moves Q84's left base by −48 mV through R481 / R489.
#[test]
fn hihat_accent_sets_the_gain_like_the_reference() {
    let hit = render(&mut HiHat::new(SR, Some(hihat_rom())), 0, 2.5, 0.03);

    assert_close(rms(&hit, 0.5, 2.0), HALF_ACCENT_CLOSED[0], 0.04);
    assert_close(rms(&hit, 9.0, 29.0), HALF_ACCENT_CLOSED[1], 0.04);
}

/// RA11 falls one step every 512 ROM clocks: the envelope is linear and reaches zero at the end
/// (814 ms). What is left after it is the VCA's base-current offset leaving through C132.
#[test]
fn crash_envelope_follows_the_reference() {
    let hit = render(&mut Cymbal::new(SR, Some(cymbal_rom(&HIHAT_CRASH_ADDRESS)), CRASH_STAND_IN), 0, 5.0, 1.05);

    assert_close(rms(&hit, 0.5, 5.0), CRASH[0], 0.03);
    assert_close(rms(&hit, 5.0, 49.0), CRASH[1], 0.03);
    assert_close(rms(&hit, 49.0, 199.0), CRASH[2], 0.03);
    assert_close(rms(&hit, 199.0, 499.0), CRASH[3], 0.03);
    assert_close(rms(&hit, 499.0, 799.0), CRASH[4], 0.03);
    assert_close(rms(&hit, 799.0, 899.0), CRASH[5], 0.05);
    assert_close(rms(&hit, 949.0, 1049.0), CRASH[6], 0.05);
}

/// The ride's envelope current is 470k- rather than 270k-limited, and its ROM wiring differs.
#[test]
fn ride_envelope_follows_the_reference() {
    let hit = render(&mut Cymbal::new(SR, Some(cymbal_rom(&RIDE_ADDRESS)), RIDE_STAND_IN), 0, 5.0, 0.8);

    assert_close(rms(&hit, 0.5, 5.0), RIDE[0], 0.03);
    assert_close(rms(&hit, 49.0, 199.0), RIDE[2], 0.03);
    assert_close(rms(&hit, 499.0, 799.0), RIDE[4], 0.03);
}

#[test]
fn crash_accent_sets_the_gain_like_the_reference() {
    let hit = render(&mut Cymbal::new(SR, Some(cymbal_rom(&HIHAT_CRASH_ADDRESS)), CRASH_STAND_IN), 0, 2.5, 0.2);

    assert_close(rms(&hit, 0.5, 5.0), HALF_ACCENT_CRASH[0], 0.04);
    assert_close(rms(&hit, 49.0, 199.0), HALF_ACCENT_CRASH[1], 0.04);
}

// ngspice RMS in volts, LEVEL 0.5, ROM clocks 38.03 kHz (hi-hat) and 40.245 kHz (cymbals, TUNE 0.5).
/// Closed, accent 5 V: 0.5–2, 2–9, 9–29, 29–59, 59–119, 119–219 ms.
const CLOSED: [f64; 6] = [3.6638, 3.40249, 2.5552, 1.45184, 0.541068, 0.0968507];
/// Open, accent 5 V: same windows, then 239–299 ms.
const OPEN: [f64; 7] = [3.66086, 3.56076, 3.19995, 2.6107, 1.79913, 0.908593, 0.337431];
/// Closed, accent 2.5 V: 0.5–2 and 9–29 ms.
const HALF_ACCENT_CLOSED: [f64; 2] = [0.699516, 0.459158];
/// Crash, accent 5 V: 0.5–5, 5–49, 49–199, 199–499, 499–799, 799–899, 949–1049 ms.
const CRASH: [f64; 7] = [3.17861, 3.10962, 2.77177, 1.96797, 0.807905, 0.0342865, 0.0167471];
/// Ride, accent 5 V: same windows.
const RIDE: [f64; 6] = [1.9671, 1.91815, 1.69903, 1.18633, 0.475261, 0.0133039];
/// Crash, accent 2.5 V: 0.5–5 and 49–199 ms.
const HALF_ACCENT_CRASH: [f64; 2] = [0.277373, 0.236503];
