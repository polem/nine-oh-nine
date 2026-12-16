//! Line commands read from the named pipe at $TR909_CONTROL, so a script can play the machine live:
//! `row BD x...x...x...x...`, `accents ..x...x...x...x.`, `knob <section> <knob> <0..1>`,
//! `tempo <bpm>`, `total <0..1>`, `volume <0..1>`, `shuffle <1..7>`, `hit <track>`, `start`, `stop`,
//! `tempo-mode int|midi|din`.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::sync::Arc;

use tr909::machine::{STEPS, Shared, TRACKS, TempoMode};
use tr909::memory::Settings;

pub fn listen(shared: Arc<Shared>) {
    let Some(path) = std::env::var_os("TR909_CONTROL") else { return };
    std::thread::spawn(move || {
        loop {
            let pipe = File::open(&path).expect("open control pipe");
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if let Err(error) = apply(&shared, &line) {
                    eprintln!("control: {error}: {line}");
                }
            }
        }
    });
}

fn apply(shared: &Shared, line: &str) -> Result<(), String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |index: usize| -> Result<f32, String> {
        words.get(index).and_then(|w| w.parse().ok()).ok_or_else(|| format!("missing number {index}"))
    };
    match words.as_slice() {
        ["row", track, cells] => {
            let track = track_index(track)?;
            for (step, want) in pattern(cells)?.into_iter().enumerate() {
                if shared.step(track, step) != want {
                    shared.toggle_step(track, step);
                }
            }
        }
        ["accents", cells] => {
            for (step, want) in pattern(cells)?.into_iter().enumerate() {
                if shared.accent(step) != want {
                    shared.toggle_accent(step);
                }
            }
        }
        ["knob", ..] => shared.set_knob(number(1)? as usize, number(2)? as usize, number(3)?),
        ["tempo", _] => shared.set_tempo(number(1)?),
        ["total", _] => shared.set_total_accent(number(1)?),
        ["volume", _] => shared.set_volume(number(1)?),
        ["shuffle", _] => {
            let s = shared.selection();
            let settings = shared.memory().settings(s.bank, s.first);
            shared.memory().set_settings(s.bank, s.first, Settings { shuffle: number(1)?.clamp(1.0, 7.0) as usize, ..settings });
        }
        ["start"] => shared.start(),
        ["stop"] => shared.set_running(false),
        ["tempo-mode", mode] => {
            let modes = [("int", TempoMode::Internal), ("midi", TempoMode::Midi), ("din", TempoMode::Din)];
            let (_, mode) = modes.into_iter().find(|(name, _)| name == mode).ok_or("unknown tempo mode")?;
            shared.set_tempo_mode(mode);
        }
        ["hit", track] => shared.hit(track_index(track)?, false),
        _ => return Err("unknown command".into()),
    }
    Ok(())
}

fn track_index(name: &str) -> Result<usize, String> {
    TRACKS.iter().position(|t| t.name == name).ok_or_else(|| format!("unknown track {name}"))
}

fn pattern(cells: &str) -> Result<[bool; STEPS], String> {
    let cells: Vec<bool> = cells.chars().map(|c| c == 'x').collect();
    cells.try_into().map_err(|_| format!("need {STEPS} steps"))
}
