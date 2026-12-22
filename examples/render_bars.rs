use std::sync::Arc;
use tr909::machine::{tick_micros, voices, Machine, Shared, STEPS, TRACKS};
use tr909::rom_voice::Roms;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).unwrap();
    let mut lines = text.lines();
    let offset: f64 = lines.next().unwrap().parse().unwrap();
    let sr = 44100.0;
    let shared = Arc::new(Shared::default());
    let home = std::env::var("HOME").unwrap();
    let mut machine = Machine::new(sr, shared.clone(), voices(sr, Roms::load(std::path::Path::new(&format!("{home}/.tr909/roms")))));
    let mut out = vec![0f32; (offset * sr) as usize];
    let mut clock = offset * sr;
    let mut first = true;
    for line in lines {
        let f: Vec<&str> = line.split(' ').collect();
        let bpm: f32 = f[0].parse().unwrap();
        shared.set_tempo(bpm);
        for step in 0..STEPS {
            let want = f[1].as_bytes()[step] == b'x';
            if shared.accent(step) != want { shared.toggle_accent(step); }
        }
        for (track, cells) in f[2..].iter().enumerate().take(TRACKS.len()) {
            for step in 0..STEPS {
                let want = cells.as_bytes()[step] == b'x';
                if shared.step(track, step) != want { shared.toggle_step(track, step); }
            }
        }
        if first { shared.start(); first = false; }
        let end = clock + 192.0 * tick_micros(bpm) as f64 / 1e6 * sr;
        let n = end as usize - clock as usize;
        let mut buf = vec![0f32; n];
        machine.render(&mut buf);
        out.extend_from_slice(&buf);
        clock = end;
    }
    let peak = out.iter().fold(0f32, |m, x| m.max(x.abs()));
    eprintln!("rendered {:.1} s, peak {peak:.3}", out.len() as f64 / sr);
    let samples: Vec<f64> = out.iter().map(|&x| x as f64).collect();
    tr909::wav::write_mono(&mut std::io::BufWriter::new(std::fs::File::create(&args[2]).unwrap()), &samples, sr as u32).unwrap();
}
