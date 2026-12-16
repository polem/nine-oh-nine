use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use tr909::machine::{self, Machine, Shared};
use tr909::rom_voice::Roms;

/// Opens the default output device in its own default configuration; the machine plays on channels 1-2.
pub fn start(shared: Arc<Shared>) -> Stream {
    let device = cpal::default_host().default_output_device().expect("no default output device");
    let supported = device.default_output_config().expect("no default output config");
    let config = supported.config();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, shared),
        SampleFormat::I16 => build::<i16>(&device, &config, shared),
        SampleFormat::I32 => build::<i32>(&device, &config, shared),
        SampleFormat::U16 => build::<u16>(&device, &config, shared),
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
) -> Stream {
    let channels = config.channels as usize;
    let sample_rate = config.sample_rate.0 as f64;
    let mut machine = Machine::new(sample_rate, shared, machine::voices(sample_rate, Roms::load(&rom_dir())));
    let mut mono = vec![0.0f32; 16_384];
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let frames = data.len() / channels;
                if mono.len() < frames {
                    mono.resize(frames, 0.0);
                }
                machine.render(&mut mono[..frames]);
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

/// `$TR909_ROMS`, else `~/.tr909/roms`.
pub fn rom_dir() -> std::path::PathBuf {
    std::env::var_os("TR909_ROMS")
        .map(Into::into)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".tr909/roms"))
}
