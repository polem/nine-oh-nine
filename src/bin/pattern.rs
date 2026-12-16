use std::{env, fs::File, io::BufWriter, path::PathBuf, sync::Arc};

use tr909::machine::{self, Machine, Shared, TRACKS};
use tr909::rom_voice::Roms;
use tr909::wav;

const SAMPLE_RATE: u32 = 48_000;

/// One bar per row, 16 steps; `x` plays, `X` plays accented.
const PATTERN: [(&str, &str); 7] = [
    ("BD", "x...x...x...x..."),
    ("SD", "....x.......X..."),
    ("CH", "x.x.x.x.x.x.x..."),
    ("OH", "..............x."),
    ("CP", "....x.......x..."),
    ("LT", "...........x..x."),
    ("RS", "..x.......x....."),
];

fn main() {
    let path = env::args().nth(1).unwrap_or_else(|| "pattern.wav".into());
    let shared = Arc::new(Shared::default());
    shared.set_tempo(128.0);
    for (name, steps) in PATTERN {
        let track = TRACKS.iter().position(|t| t.name == name).expect("track");
        for (step, symbol) in steps.chars().enumerate() {
            if symbol != '.' {
                shared.toggle_step(track, step);
            }
            if symbol == 'X' && !shared.accent(step) {
                shared.toggle_accent(step);
            }
        }
    }
    let rom_dir = env::var_os("TR909_ROMS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".tr909/roms"));
    let mut machine =
        Machine::new(SAMPLE_RATE as f64, shared.clone(), machine::voices(SAMPLE_RATE as f64, Roms::load(&rom_dir)));
    shared.set_running(true);
    let bars = 2.0;
    let mut out = vec![0.0f32; (SAMPLE_RATE as f64 * bars * 4.0 * 60.0 / 128.0) as usize];
    machine.render(&mut out);
    let samples: Vec<f64> = out.iter().map(|&s| s as f64).collect();
    wav::write_mono(&mut BufWriter::new(File::create(&path).expect("create")), &samples, SAMPLE_RATE)
        .expect("write");
    println!("{path}: {} bars at 128 BPM", bars);
}
