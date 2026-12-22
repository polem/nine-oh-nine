mod editor;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nih_plug::params::persist::{deserialize_field, serialize_field};
use nih_plug::prelude::*;
use tr909::machine::{self, HostTransport, Machine, Mode, OUTPUTS, SECTIONS, Selection, Shared, TempoMode, knob_offset};
use tr909::memory::{BANKS, Memory, PATTERNS, TRACKS};
use tr909::midi::{Event, key_track};
use tr909::rom_voice::{Roms, rom_dir};
use tr909_panel::view3d::layout::KnobTarget;

/// Longest render between parameter updates, so VOLUME's smoothing steps every 64 samples at most.
const MAX_BLOCK: usize = 64;

pub struct Tr909 {
    params: Arc<Tr909Params>,
    machine: Option<Machine>,
}

pub struct Tr909Params {
    /// The panel knobs in [`SECTIONS`] order.
    knobs: Vec<FloatParam>,
    total_accent: FloatParam,
    volume: FloatParam,
    /// The sequencer's memory, tempo and selection are saved with the parameters.
    shared: Arc<Shared>,
    /// Set when a saved state replaced the selection the editor works on.
    restored: AtomicBool,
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
        let shared = Shared::hosted();
        Self {
            knobs,
            total_accent: knob("TOTAL ACCENT".into(), shared.total_accent()),
            volume: knob("VOLUME".into(), shared.volume()).with_smoother(SmoothingStyle::Linear(10.0)),
            shared: Arc::new(shared),
            restored: AtomicBool::new(false),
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

    fn serialize_fields(&self) -> BTreeMap<String, String> {
        let Selection { mode, bank, first, last, track } = self.shared.selection();
        let plays_track = matches!(mode, Mode::TrackPlay | Mode::TrackWrite);
        [
            ("memory", serialize_field(&self.shared.memory().to_bytes())),
            ("tempo", serialize_field(&self.shared.tempo())),
            ("follows_host", serialize_field(&self.shared.follows_host())),
            ("selection", serialize_field(&(plays_track, [bank, first, last, track]))),
        ]
        .map(|(name, field)| (name.to_string(), field.expect("plain numbers serialize")))
        .into()
    }

    fn deserialize_fields(&self, serialized: &BTreeMap<String, String>) {
        let field = |name: &str| serialized.get(name).map(String::as_str);
        if let Some(memory) = field("memory").and_then(|f| Memory::from_bytes(&deserialize_field::<Vec<u8>>(f).ok()?)) {
            self.shared.memory().restore(&memory);
        }
        if let Some(tempo) = field("tempo").and_then(|f| deserialize_field(f).ok()) {
            self.shared.set_tempo(tempo);
        }
        // Projects saved before the plugin could follow the host ran on the panel's tempo.
        let follows_host = field("follows_host").and_then(|f| deserialize_field(f).ok()).unwrap_or(false);
        self.shared.set_tempo_mode(if follows_host { TempoMode::Midi } else { TempoMode::Internal });
        if let Some((plays_track, [bank, first, last, track])) =
            field("selection").and_then(|f| deserialize_field::<(bool, [usize; 4])>(f).ok())
            && bank < BANKS
            && first <= last
            && last < PATTERNS
            && track < TRACKS
        {
            let mode = if plays_track { Mode::TrackPlay } else { Mode::PatternPlay };
            self.shared.select(Selection { mode, bank, first, last, track });
        }
        self.restored.store(true, Ordering::Release);
    }
}

impl Tr909Params {
    /// The parameter behind a panel knob; TEMPO has none, tracks recall it from the memory.
    fn knob(&self, target: KnobTarget) -> Option<&FloatParam> {
        match target {
            KnobTarget::Voice(section, knob) => Some(&self.knobs[knob_offset(section) + knob]),
            KnobTarget::TotalAccent => Some(&self.total_accent),
            KnobTarget::Volume => Some(&self.volume),
            KnobTarget::Tempo => None,
        }
    }

    fn take_restored(&self) -> bool {
        self.restored.swap(false, Ordering::Acquire)
    }

    fn apply(&self, samples: usize) {
        let shared = &self.shared;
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
        Self { params: Arc::new(Tr909Params::default()), machine: None }
    }
}

fn note_event(note: u8, velocity: f32) -> Option<Event> {
    let velocity = (velocity * 127.0).round() as u8;
    key_track(note).filter(|_| velocity > 0).map(|track| Event::Note { track, velocity })
}

/// None when the host gives no tempo or position.
fn host_transport(transport: &Transport) -> Option<HostTransport> {
    Some(HostTransport {
        playing: transport.playing,
        tempo: transport.tempo?,
        beats: transport.pos_beats()?,
        loop_beats: transport.loop_range_beats(),
    })
}

impl Plugin for Tr909 {
    const NAME: &'static str = "nine-oh-nine";
    const VENDOR: &'static str = "nine-oh-nine";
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

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone())
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        let rate = buffer_config.sample_rate as f64;
        self.machine = Some(Machine::new(rate, self.params.shared.clone(), machine::voices(rate, Roms::load(&rom_dir()))));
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
        machine.follow_host(host_transport(context.transport()));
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
            self.params.apply(to - from);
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
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Circuit model of the TR-909 drum machine");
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
        let shared = &params.shared;
        shared.set_knob(0, 3, 0.0);
        shared.set_knob(7, 2, 0.0);

        params.apply(1);

        assert_eq!(shared.knob(0, 3), 0.75);
        assert_eq!(shared.knob(7, 2), 0.5);
        let ids: Vec<_> = params.param_map().into_iter().map(|(id, _, group)| format!("{group}/{id}")).collect();
        assert_eq!(ids[3], "BASS DRUM/bass_drum_decay");
        assert_eq!(ids[21], "HI-HAT/hi_hat_oh_decay");
        assert_eq!(ids[26..], ["/total_accent", "/volume"]);
    }

    #[test]
    fn a_saved_project_brings_back_the_patterns_tempo_and_selection() {
        let saved = Tr909Params::default();
        let selection = Selection { bank: 1, first: 5, last: 6, ..Selection::default() };
        saved.shared.select(selection);
        saved.shared.toggle_step(0, 4);
        saved.shared.set_tempo(138.0);

        let loaded = Tr909Params::default();
        loaded.deserialize_fields(&saved.serialize_fields());

        assert_eq!(loaded.shared.selection(), selection);
        assert!(loaded.shared.step(0, 4));
        assert_eq!(loaded.shared.tempo(), 138.0);
    }

    #[test]
    fn a_project_saved_before_host_sync_stays_on_the_panel_tempo() {
        let params = Tr909Params::default();
        let mut saved = params.serialize_fields();
        saved.remove("follows_host");

        params.deserialize_fields(&saved);

        assert_eq!(params.shared.tempo_mode(), TempoMode::Internal);
    }

    #[test]
    fn a_saved_selection_past_the_pattern_memory_is_ignored() {
        let params = Tr909Params::default();

        params.deserialize_fields(&BTreeMap::from([("selection".into(), "[false,[1,60,60,0]]".into())]));

        assert_eq!(params.shared.selection(), Selection::default());
    }
}
