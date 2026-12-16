use std::sync::Arc;

use nih_plug::prelude::*;
use tr909::machine::{self, Machine, OUTPUTS, SECTIONS, Shared};
use tr909::midi::{Event, key_track};
use tr909::rom_voice::{Roms, rom_dir};

/// Longest render between parameter updates, so VOLUME's smoothing steps every 64 samples at most.
const MAX_BLOCK: usize = 64;

pub struct Tr909 {
    params: Arc<Tr909Params>,
    shared: Arc<Shared>,
    machine: Option<Machine>,
}

pub struct Tr909Params {
    /// The panel knobs in [`SECTIONS`] order.
    knobs: Vec<FloatParam>,
    total_accent: FloatParam,
    volume: FloatParam,
}

fn knob(name: String, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(formatters::v2s_f32_rounded(2))
}

fn id(name: &str) -> String {
    name.to_lowercase().replace([' ', '-'], "_")
}

impl Default for Tr909Params {
    fn default() -> Self {
        let knobs = SECTIONS
            .iter()
            .flat_map(|s| s.knobs.iter().map(|&(name, default)| knob(format!("{} {name}", s.name), default)))
            .collect();
        let shared = Shared::default();
        Self {
            knobs,
            total_accent: knob("TOTAL ACCENT".into(), shared.total_accent()),
            volume: knob("VOLUME".into(), shared.volume()).with_smoother(SmoothingStyle::Linear(10.0)),
        }
    }
}

unsafe impl Params for Tr909Params {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        let sections = SECTIONS.iter().flat_map(|s| s.knobs.iter().map(move |&(name, _)| (s.name, name)));
        let knobs = sections
            .zip(&self.knobs)
            .map(|((section, name), param)| (id(&format!("{section} {name}")), param.as_ptr(), section.to_string()));
        let master = [("total_accent", &self.total_accent), ("volume", &self.volume)]
            .map(|(id, param)| (id.to_string(), param.as_ptr(), String::new()));
        knobs.chain(master).collect()
    }
}

impl Tr909Params {
    fn apply(&self, shared: &Shared, samples: usize) {
        let mut knobs = self.knobs.iter();
        for (section, spec) in SECTIONS.iter().enumerate() {
            for (knob, param) in (0..spec.knobs.len()).zip(&mut knobs) {
                shared.set_knob(section, knob, param.value());
            }
        }
        shared.set_total_accent(self.total_accent.value());
        shared.set_volume(self.volume.smoothed.next_step(samples as u32));
    }
}

impl Default for Tr909 {
    fn default() -> Self {
        Self { params: Arc::new(Tr909Params::default()), shared: Arc::new(Shared::default()), machine: None }
    }
}

fn note_event(note: u8, velocity: f32) -> Option<Event> {
    let velocity = (velocity * 127.0).round() as u8;
    key_track(note).filter(|_| velocity > 0).map(|track| Event::Note { track, velocity })
}

impl Plugin for Tr909 {
    const NAME: &'static str = "TR-909";
    const VENDOR: &'static str = "tr909 emulation";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        // Mono jacks would be truer, but clap-wrapper's AUv2 then offers mono on the main bus and fails auval.
        aux_output_ports: &[new_nonzero_u32(2); OUTPUTS.len()],
        names: PortNames { main_output: Some("Mix"), aux_outputs: &OUTPUTS, ..PortNames::const_default() },
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        let rate = buffer_config.sample_rate as f64;
        self.machine = Some(Machine::new(rate, self.shared.clone(), machine::voices(rate, Roms::load(&rom_dir()))));
        true
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(machine) = self.machine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let len = buffer.samples();
        let [left, right] = buffer.as_slice() else { unreachable!("the main output is stereo") };
        let mut from = 0;
        let mut next = context.next_event();
        while from < len {
            while let Some(event) = next
                && event.timing() as usize <= from
            {
                if let NoteEvent::NoteOn { note, velocity, .. } = event
                    && let Some(event) = note_event(note, velocity)
                {
                    machine.midi(event);
                }
                next = context.next_event();
            }
            let to = next.map_or(len, |e| e.timing() as usize).min(len).min(from + MAX_BLOCK);
            self.params.apply(&self.shared, to - from);
            machine.render_outputs(&mut left[from..to], |index, outputs| {
                // A host that leaves an output unconnected passes it empty.
                for (jack, sample) in aux.outputs.iter_mut().zip(outputs) {
                    for channel in jack.as_slice() {
                        if let Some(out) = channel.get_mut(from + index) {
                            *out = sample;
                        }
                    }
                }
            });
            right[from..to].copy_from_slice(&left[from..to]);
            from = to;
        }
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for Tr909 {
    const CLAP_ID: &'static str = "org.tr909-emulation.tr909";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("TR-909 rhythm composer, circuit model");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::Drum, ClapFeature::DrumMachine];
}

impl Vst3Plugin for Tr909 {
    const VST3_CLASS_ID: [u8; 16] = *b"Tr909EmuMachine1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum];
}

nih_export_clap!(Tr909);
nih_export_vst3!(Tr909);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_take_the_909_key_map_and_their_velocity_as_the_firmware_does() {
        assert_eq!(note_event(38, 1.0), Some(Event::Note { track: 1, velocity: 127 }));
        assert_eq!(note_event(46, 0.5), Some(Event::Note { track: 8, velocity: 64 }));
        assert_eq!(note_event(34, 1.0), None);
        assert_eq!(note_event(36, 0.0), None);
    }

    #[test]
    fn knob_parameters_drive_their_panel_knobs() {
        let params = Tr909Params::default();
        let shared = Shared::default();
        shared.set_knob(0, 3, 0.0);
        shared.set_knob(7, 2, 0.0);

        params.apply(&shared, 1);

        assert_eq!(shared.knob(0, 3), 0.75);
        assert_eq!(shared.knob(7, 2), 0.5);
        let ids: Vec<_> = params.param_map().into_iter().map(|(id, _, group)| format!("{group}/{id}")).collect();
        assert_eq!(ids[3], "BASS DRUM/bass_drum_decay");
        assert_eq!(ids[21], "HI-HAT/hi_hat_oh_decay");
        assert_eq!(ids[26..], ["/total_accent", "/volume"]);
    }
}
