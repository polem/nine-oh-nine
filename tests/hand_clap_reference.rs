//! Reference values come from `spice/hand_clap.cir` (ngspice-47), measured from the hit, LEVEL 0.5.
//! In place of noise both sides feed the NOISE net 7.5 V plus a 1 V, 960 Hz test sine that starts
//! at the hit, so the envelopes can be compared sample for sample.

use std::f64::consts::PI;

use tr909::Voice;
use tr909::hand_clap::HandClap;
use tr909::voice::accent_dac_volts;

const SR: f64 = 48_000.0;

fn render_hit(accent_code: u8) -> Vec<f64> {
    let mut clap = HandClap::new(SR);
    clap.set_knob(0, 0.5);
    clap.trigger(0, accent_dac_volts(accent_code));
    (0..(0.3 * SR) as usize)
        .map(|n| clap.process(7.5 + (2.0 * PI * 960.0 * n as f64 / SR).sin()))
        .collect()
}

fn rms(samples: &[f64], from_ms: f64, to_ms: f64) -> f64 {
    let window = &samples[(from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize];
    (window.iter().map(|s| s * s).sum::<f64>() / window.len() as f64).sqrt()
}

/// Start (ms) of each 0.25 ms RMS frame over the first 40 ms that doubles the frame 1 ms earlier
/// and reaches a sixth of the loudest: a tooth's onset. Onsets closer than 3 ms count once.
fn tooth_onsets(samples: &[f64]) -> Vec<f64> {
    let frames: Vec<f64> = (0..160)
        .map(|k| rms(samples, k as f64 * 0.25, (k + 1) as f64 * 0.25))
        .collect();
    let loudest = frames.iter().cloned().fold(0.0, f64::max);
    let mut onsets: Vec<f64> = Vec::new();
    for (k, &frame) in frames.iter().enumerate() {
        let earlier = k.checked_sub(4).map_or(0.0, |j| frames[j]);
        let ms = k as f64 * 0.25;
        if frame > 2.0 * earlier
            && frame > loudest / 6.0
            && onsets.last().is_none_or(|&t| ms - t > 3.0)
        {
            onsets.push(ms);
        }
    }
    onsets
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual / expected - 1.0).abs() < tolerance,
        "{actual} vs reference {expected}"
    );
}

/// With C65 at 0.39µ the ngspice output's teeth start in the frames below, evenly spaced as on p.9;
/// the last comes from C64 at the window's end. One frame (0.25 ms) of slack.
#[test]
fn generator_fires_four_teeth_at_the_reference_times() {
    let onsets = tooth_onsets(&render_hit(10));

    assert_eq!(onsets.len(), 4, "onsets {onsets:?}");
    for (onset, reference) in onsets.iter().zip([0.0, 11.25, 22.0, 31.75]) {
        assert!((onset - reference).abs() <= 0.26, "onsets {onsets:?}");
    }
}

/// After the fourth tooth the reverb envelope (C59, C61 into Q37) carries the sound; within 4%.
#[test]
fn reverb_tail_decays_like_the_reference() {
    let hit = render_hit(10);

    assert_close(rms(&hit, 40.0, 80.0), 0.0432, 0.04);
    assert_close(rms(&hit, 80.0, 150.0), 0.0281, 0.04);
    assert_close(rms(&hit, 150.0, 300.0), 0.0131, 0.04);
}

/// IC26a's output (3.23 x DAC + 1.5 V) feeds both R235 (I_ABC) and C59 (the tail), so the level
/// rises with the accent code; within 3% of ngspice over the first 40 ms.
#[test]
fn level_follows_the_accent_code_like_the_reference() {
    assert_close(rms(&render_hit(10), 0.0, 40.0), 0.0710, 0.03);
    assert_close(rms(&render_hit(21), 0.0, 40.0), 0.1300, 0.03);
    assert_close(rms(&render_hit(47), 0.0, 40.0), 0.2701, 0.03);
}
