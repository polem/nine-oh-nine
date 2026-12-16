//! Reference values come from `spice/hand_clap.cir` (ngspice-47), measured from the hit. In place
//! of noise both sides feed the NOISE net 7.5 V plus a 1 V test sine that starts at the hit, so the
//! envelopes can be compared sample-for-sample.

use std::f64::consts::PI;

use tr909::Voice;
use tr909::hand_clap::HandClap;

const SR: f64 = 48_000.0;

fn render_hit(level: f64, accent_volts: f64, test_hz: f64) -> Vec<f64> {
    let mut clap = HandClap::new(SR);
    clap.set_knob(0, level);
    clap.trigger(0, accent_volts);
    (0..(0.3 * SR) as usize)
        .map(|n| clap.process(7.5 + (2.0 * PI * test_hz * n as f64 / SR).sin()))
        .collect()
}

fn rms(samples: &[f64], from_ms: f64, to_ms: f64) -> f64 {
    let window = &samples[(from_ms / 1000.0 * SR) as usize..(to_ms / 1000.0 * SR) as usize];
    (window.iter().map(|s| s * s).sum::<f64>() / window.len() as f64).sqrt()
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual / expected - 1.0).abs() < tolerance, "{actual} vs reference {expected}");
}

/// The hit count, spacing and decay are untraced stub parameters shared with the netlist (3 hits,
/// 10 ms apart): this checks the clap path they drive (C56, BA662A, C58) over the train; within 4%.
#[test]
fn stubbed_hit_train_passes_through_the_clap_path_like_the_reference() {
    let hit = render_hit(0.5, 10.0, 960.0);

    assert_close(rms(&hit, 0.0, 2.0), 0.1208, 0.04);
    assert_close(rms(&hit, 7.0, 9.0), 0.0514, 0.04);
    assert_close(rms(&hit, 10.0, 12.0), 0.1862, 0.04);
    assert_close(rms(&hit, 17.0, 19.0), 0.1245, 0.04);
    assert_close(rms(&hit, 20.0, 22.0), 0.2091, 0.04);
}

/// The reverb envelope (C59, C61 into Q37's base) swells and dies out; within 2% of ngspice.
#[test]
fn reverb_tail_decays_like_the_reference() {
    let hit = render_hit(0.5, 10.0, 960.0);

    assert_close(rms(&hit, 40.0, 80.0), 0.1625, 0.02);
    assert_close(rms(&hit, 80.0, 150.0), 0.1159, 0.02);
    assert_close(rms(&hit, 150.0, 300.0), 0.0533, 0.02);
}

/// The first hit through the IC26b band-pass and the C58 coupling: an octave below the 960 Hz
/// band-pass centre is three times quieter than at it; within 2% of ngspice.
#[test]
fn first_hit_follows_the_reference_filter_response() {
    assert_close(rms(&render_hit(0.5, 10.0, 480.0), 0.0, 2.0), 0.0406, 0.02);
    assert_close(rms(&render_hit(0.5, 10.0, 960.0), 0.0, 2.0), 0.1208, 0.02);
    assert_close(rms(&render_hit(0.5, 10.0, 1920.0), 0.0, 2.0), 0.1045, 0.02);
}
