use std::sync::Arc;
use tr909::machine::{voices, Machine, Shared, STEPS, TRACKS};
use tr909::memory::Settings;
use tr909::rom_voice::Roms;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let sr = 44100.0;
    let shared = Arc::new(Shared::default());
    let home = std::env::var("HOME").unwrap();
    let mut machine = Machine::new(sr, shared.clone(), voices(sr, Roms::load(std::path::Path::new(&format!("{home}/.tr909/roms")))));
    let mut out: Vec<f32> = Vec::new();
    let track = |name: &str| TRACKS.iter().position(|t| t.name == name).unwrap();
    let cells = |s: &str| -> Vec<bool> { s.bytes().map(|b| b == b'x').collect() };
    for line in std::fs::read_to_string(&args[1]).unwrap().lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        let at = (w[0].parse::<f64>().unwrap() * sr) as usize;
        if at > out.len() {
            let mut buf = vec![0f32; at - out.len()];
            machine.render(&mut buf);
            out.extend_from_slice(&buf);
        }
        let n = |i: usize| w[i].parse::<f32>().unwrap();
        match w[1] {
            "row" => { let t = track(w[2]); for (s, on) in cells(w[3]).into_iter().enumerate().take(STEPS) { if shared.step(t, s) != on { shared.toggle_step(t, s); } } }
            "accents" => for (s, on) in cells(w[2]).into_iter().enumerate().take(STEPS) { if shared.accent(s) != on { shared.toggle_accent(s); } },
            "knob" => shared.set_knob(n(2) as usize, n(3) as usize, n(4)),
            "tempo" => shared.set_tempo(n(2)),
            "total" => shared.set_total_accent(n(2)),
            "shuffle" => { let s = shared.selection(); let st = shared.memory().settings(s.bank, s.first); shared.memory().set_settings(s.bank, s.first, Settings { shuffle: n(2) as usize, ..st }); }
            "start" => shared.start(),
            "stop" => shared.set_running(false),
            other => panic!("unknown {other}"),
        }
    }
    let mut tail = vec![0f32; (2.0 * sr) as usize];
    machine.render(&mut tail);
    out.extend_from_slice(&tail);
    let samples: Vec<f64> = out.iter().map(|&x| x as f64).collect();
    tr909::wav::write_mono(&mut std::io::BufWriter::new(std::fs::File::create(&args[2]).unwrap()), &samples, sr as u32).unwrap();
    eprintln!("rendered {:.1} s", samples.len() as f64 / sr);
}
