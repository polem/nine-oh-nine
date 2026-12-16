use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::Consumer;
use tr909::machine::{self, Machine, Shared};
use tr909::midi::Event;
use tr909::rom_voice::Roms;

use crate::midi::{APPLIED, BUFFER_FRAMES, QUEUE, Timed, host_micros};

/// Opens the default output device in its own default configuration; the machine plays on channels 1-2.
pub fn start(shared: Arc<Shared>, midi: Vec<Consumer<Timed>>) -> Stream {
    let device = cpal::default_host().default_output_device().expect("no default output device");
    let supported = device.default_output_config().expect("no default output config");
    let config = supported.config();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, shared, midi),
        SampleFormat::I16 => build::<i16>(&device, &config, shared, midi),
        SampleFormat::I32 => build::<i32>(&device, &config, shared, midi),
        SampleFormat::U16 => build::<u16>(&device, &config, shared, midi),
        other => panic!("unsupported sample format {other}"),
    };
    stream.play().expect("start audio");
    eprintln!(
        "audio: {} — {} ch, {} Hz",
        device.name().unwrap_or_default(),
        config.channels,
        config.sample_rate.0
    );
    stream
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &StreamConfig,
    shared: Arc<Shared>,
    mut midi: Vec<Consumer<Timed>>,
) -> Stream {
    let channels = config.channels as usize;
    let sample_rate = config.sample_rate.0 as f64;
    let mut machine = Machine::new(sample_rate, shared, machine::voices(sample_rate, Roms::load(&rom_dir())));
    let mut mono = vec![0.0f32; 16_384];
    let mut due: Vec<(usize, usize, Event)> = Vec::with_capacity(midi.len() * QUEUE);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let frames = data.len() / channels;
                if mono.len() < frames {
                    mono.resize(frames, 0.0);
                }
                BUFFER_FRAMES.store(frames as u32, std::sync::atomic::Ordering::Relaxed);
                place_midi(&mut midi, &mut due, frames, sample_rate);
                let mut from = 0;
                for (at, _, event) in due.drain(..) {
                    machine.render(&mut mono[from..at]);
                    machine.midi(event);
                    if let Event::Note { track, .. } = event {
                        APPLIED[track].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    from = at;
                }
                machine.render(&mut mono[from..frames]);
                for (frame, &sample) in data.chunks_mut(channels).zip(&mono) {
                    for (channel, out) in frame.iter_mut().enumerate() {
                        *out = T::from_sample(if channel < 2 { sample } else { 0.0 });
                    }
                }
            },
            |error| eprintln!("audio error: {error}"),
            None,
        )
        .expect("build output stream")
}

/// Takes the MIDI events received by now and places each in this buffer one buffer period after it
/// arrived, so callbacks at a steady period keep the events' spacing at a fixed latency: that period plus
/// the output latency.
fn place_midi(midi: &mut [Consumer<Timed>], due: &mut Vec<(usize, usize, Event)>, frames: usize, sample_rate: f64) {
    let now = host_micros();
    let period = frames as f64 * 1e6 / sample_rate;
    for queue in midi {
        while let Ok(timed) = queue.peek()
            && timed.micros <= now
        {
            let at = (timed.micros as f64 + period - now as f64) * sample_rate / 1e6;
            due.push((at.clamp(0.0, frames as f64) as usize, due.len(), timed.event));
            queue.pop().expect("peeked event");
        }
    }
    due.sort_unstable_by_key(|&(at, order, _)| (at, order));
}

/// `$TR909_ROMS`, else `~/.tr909/roms`.
pub fn rom_dir() -> std::path::PathBuf {
    std::env::var_os("TR909_ROMS")
        .map(Into::into)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".tr909/roms"))
}
