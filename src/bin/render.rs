use std::{env, fs::File, io::BufWriter, process};

use tr909::{BassDrum, Knobs, NoiseGenerator, wav};

const SAMPLE_RATE: u32 = 48_000;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: render <out.wav> [tune decay attack level]  (knobs 0..1)");
        process::exit(2);
    };
    let knob = |i: usize, default: f64| args.get(i).map_or(default, |s| s.parse().expect("knob"));
    let knobs = Knobs {
        tune: knob(1, 0.5),
        decay: knob(2, 0.75),
        attack: knob(3, 1.0),
        level: knob(4, 0.5),
        ..Knobs::default()
    };

    let mut drum = BassDrum::new(SAMPLE_RATE as f64, knobs);
    let mut noise = NoiseGenerator::new(SAMPLE_RATE as f64);
    let samples: Vec<f64> = (0..SAMPLE_RATE * 6 / 10)
        .map(|n| {
            if n == SAMPLE_RATE / 1000 {
                drum.trigger();
            }
            drum.process(noise.next())
        })
        .collect();
    let peak = samples.iter().fold(0.0_f64, |m, s| m.max(s.abs()));
    println!("peak {peak:.3} V");
    wav::write_mono(&mut BufWriter::new(File::create(path).expect("create")), &samples, SAMPLE_RATE)
        .expect("write");
}
