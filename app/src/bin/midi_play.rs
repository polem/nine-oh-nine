//! Plays a Standard MIDI File (format 0 or 1, tempo map honoured) to the app's "nine-oh-nine" MIDI destination.
//! `--clock` also sends START, Timing Clock at 24 per quarter note and STOP, for TEMPO MODE MIDI.

use std::time::{Duration, Instant};

use midir::MidiOutput;

const PORT: &str = "nine-oh-nine";

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.iter().find(|a| !a.starts_with("--")).ok_or("usage: midi_play <file.mid> [--clock]")?;
    let smf = Smf::parse(&std::fs::read(path).map_err(|e| format!("{path}: {e}"))?)?;
    let mut messages: Vec<(f64, Vec<u8>)> = Vec::new();
    if args.iter().any(|a| a == "--clock") {
        let end = smf.events.last().map_or(0, |e| e.0) as f64;
        let per_clock = smf.division as f64 / 24.0;
        messages.push((0.0, vec![0xFA]));
        messages.extend((0..).map(|k| k as f64 * per_clock).take_while(|&t| t <= end).map(|t| (smf.seconds(t), vec![0xF8])));
        messages.push((smf.seconds(end), vec![0xFC]));
    }
    messages.extend(smf.events.iter().map(|(tick, message)| (smf.seconds(*tick as f64), message.clone())));
    messages.sort_by(|a, b| a.0.total_cmp(&b.0));

    let output = MidiOutput::new("nine-oh-nine player").map_err(|e| e.to_string())?;
    let port = output
        .ports()
        .into_iter()
        .find(|p| output.port_name(p).is_ok_and(|name| name == PORT))
        .ok_or("no nine-oh-nine MIDI destination: start the app first")?;
    let mut connection = output.connect(&port, "midi_play").map_err(|e| e.to_string())?;
    let start = Instant::now();
    for (seconds, message) in &messages {
        std::thread::sleep((start + Duration::from_secs_f64(*seconds)).saturating_duration_since(Instant::now()));
        connection.send(message).map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct Smf {
    /// Ticks per quarter note.
    division: u16,
    /// Channel messages of every track at their tick, tracks merged in order.
    events: Vec<(u64, Vec<u8>)>,
    /// Tempo changes: tick and microseconds per quarter note.
    tempos: Vec<(u64, u32)>,
}

impl Smf {
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = Reader { bytes, at: 0 };
        if reader.take(4)? != b"MThd" {
            return Err("not a Standard MIDI File".into());
        }
        let header_end = reader.u32()? as usize + reader.at;
        let format = reader.u16()?;
        reader.u16()?;
        let division = reader.u16()?;
        if format > 1 || division & 0x8000 != 0 {
            return Err(format!("format {format}, division {division:#x}: only formats 0 and 1 with ticks per quarter"));
        }
        reader.at = header_end;
        let mut smf = Smf { division, events: Vec::new(), tempos: Vec::new() };
        while reader.at < bytes.len() {
            let id = reader.take(4)?;
            let length = reader.u32()? as usize;
            let chunk = reader.take(length)?;
            if id == b"MTrk" {
                smf.track(chunk)?;
            }
        }
        smf.events.sort_by_key(|e| e.0);
        smf.tempos.sort_by_key(|t| t.0);
        Ok(smf)
    }

    fn track(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut reader = Reader { bytes, at: 0 };
        let (mut tick, mut running) = (0u64, 0u8);
        while reader.at < bytes.len() {
            tick += u64::from(reader.var()?);
            let mut status = reader.take(1)?[0];
            if status < 0x80 {
                reader.at -= 1;
                status = running;
            }
            match status {
                0xFF => {
                    let kind = reader.take(1)?[0];
                    let length = reader.var()? as usize;
                    let data = reader.take(length)?;
                    if kind == 0x51 && length == 3 {
                        self.tempos.push((tick, u32::from_be_bytes([0, data[0], data[1], data[2]])));
                    }
                }
                0xF0 | 0xF7 => {
                    let length = reader.var()? as usize;
                    reader.take(length)?;
                }
                0x80.. => {
                    running = status;
                    let length = if (0xC0..0xE0).contains(&status) { 1 } else { 2 };
                    let mut message = vec![status];
                    message.extend_from_slice(reader.take(length)?);
                    self.events.push((tick, message));
                }
                _ => return Err("data byte without running status".into()),
            }
        }
        Ok(())
    }

    /// Time of `tick` through the tempo map, 120 BPM until the first tempo change.
    fn seconds(&self, tick: f64) -> f64 {
        let (mut from, mut micros, mut seconds) = (0.0, 500_000.0, 0.0);
        for &(at, tempo) in self.tempos.iter().take_while(|t| (t.0 as f64) < tick) {
            seconds += (at as f64 - from) * micros / self.division as f64 / 1e6;
            (from, micros) = (at as f64, tempo as f64);
        }
        seconds + (tick - from) * micros / self.division as f64 / 1e6
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let bytes = self.bytes.get(self.at..self.at + n).ok_or("truncated file")?;
        self.at += n;
        Ok(bytes)
    }

    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().expect("2 bytes")))
    }

    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().expect("4 bytes")))
    }

    /// A variable-length quantity: 7 bits per byte, high bit set on all but the last.
    fn var(&mut self) -> Result<u32, String> {
        let mut value = 0;
        loop {
            let byte = self.take(1)?[0];
            value = value << 7 | u32::from(byte & 0x7F);
            if byte < 0x80 {
                return Ok(value);
            }
        }
    }
}
