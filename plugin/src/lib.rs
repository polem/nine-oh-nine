use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nih_plug::prelude::*;
use nih_plug_egui::{EguiState, create_egui_editor, egui, widgets};
use tr909::voice::accent_dac_volts;
use tr909::{BassDrum, Knobs, NoiseGenerator};

/// The circuit's output swing in volts that maps to digital full scale.
const VOLTS_AT_FULL_SCALE: f32 = 5.0;
/// Accent DAC codes at velocity 0 and 1: the machine's weak step and its strong step at full TOTAL ACCENT.
const ACCENT_CODES: (u8, u8) = (10, 47);

pub struct Tr909Bd {
    params: Arc<BdParams>,
    hit_from_editor: Arc<AtomicBool>,
    drum: Option<BassDrum>,
    noise: Option<NoiseGenerator>,
}

#[derive(Params)]
struct BdParams {
    #[persist = "editor-state"]
    editor_state: Arc<EguiState>,
    #[id = "tune"]
    tune: FloatParam,
    #[id = "decay"]
    decay: FloatParam,
    #[id = "attack"]
    attack: FloatParam,
    #[id = "level"]
    level: FloatParam,
}

fn knob(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(formatters::v2s_f32_rounded(2))
}

impl Default for BdParams {
    fn default() -> Self {
        Self {
            editor_state: EguiState::from_size(320, 260),
            tune: knob("Tune", 0.5),
            decay: knob("Decay", 0.75),
            attack: knob("Attack", 1.0),
            level: knob("Level", 0.5),
        }
    }
}

impl BdParams {
    fn knobs(&self, accent: f64) -> Knobs {
        Knobs {
            tune: self.tune.value() as f64,
            decay: self.decay.value() as f64,
            attack: self.attack.value() as f64,
            level: self.level.value() as f64,
            accent,
        }
    }
}

impl Default for Tr909Bd {
    fn default() -> Self {
        Self { params: Arc::new(BdParams::default()), hit_from_editor: Arc::new(AtomicBool::new(false)), drum: None, noise: None }
    }
}

impl Plugin for Tr909Bd {
    const NAME: &'static str = "TR-909 BD";
    const VENDOR: &'static str = "perso";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Hosts get the stereo layout. The second one lets the standalone open interfaces that only take
    // their full channel count (a Traktor Audio 6); the drum plays on outputs 1-2.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: None,
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: None,
            main_output_channels: NonZeroU32::new(6),
            names: PortNames { layout: Some("Stereo on outputs 1-2 of 6"), ..PortNames::const_default() },
            ..AudioIOLayout::const_default()
        },
    ];
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let params = self.params.clone();
        let hit = self.hit_from_editor.clone();
        create_egui_editor(self.params.editor_state.clone(), (), |_, _| {}, move |ctx, setter, _| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("TR-909 Bass Drum");
                for (label, param) in [
                    ("Tune", &params.tune),
                    ("Attack", &params.attack),
                    ("Decay", &params.decay),
                    ("Level", &params.level),
                ] {
                    ui.label(label);
                    ui.add(widgets::ParamSlider::for_param(param, setter));
                }
                ui.add_space(8.0);
                let pad = ui.add_sized([ui.available_width(), 48.0], egui::Button::new("HIT  (space)"));
                if pad.clicked() || ui.input(|i| i.key_pressed(egui::Key::Space)) {
                    hit.store(true, Ordering::Relaxed);
                }
            });
        })
    }

    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.drum = Some(BassDrum::new(buffer_config.sample_rate as f64, self.params.knobs(accent_dac_volts(ACCENT_CODES.1))));
        self.noise = Some(NoiseGenerator::new(buffer_config.sample_rate as f64));
        true
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let (Some(drum), Some(noise)) = (self.drum.as_mut(), self.noise.as_mut()) else {
            return ProcessStatus::Normal;
        };
        let mut accent = drum.knobs().accent;
        drum.set_knobs(self.params.knobs(accent));
        if self.hit_from_editor.swap(false, Ordering::Relaxed) {
            accent = accent_dac_volts(ACCENT_CODES.1);
            drum.set_knobs(self.params.knobs(accent));
            drum.trigger();
        }

        let mut next_event = context.next_event();
        for (sample_id, channel_samples) in buffer.iter_samples().enumerate() {
            while let Some(event) = next_event {
                if event.timing() > sample_id as u32 {
                    break;
                }
                if let NoteEvent::NoteOn { velocity, .. } = event {
                    let (low, high) = ACCENT_CODES;
                    accent = accent_dac_volts(low + ((high - low) as f32 * velocity).round() as u8);
                    drum.set_knobs(self.params.knobs(accent));
                    drum.trigger();
                }
                next_event = context.next_event();
            }
            let out = drum.process(noise.next()) as f32 / VOLTS_AT_FULL_SCALE;
            for (channel, sample) in channel_samples.into_iter().enumerate() {
                *sample = if channel < 2 { out } else { 0.0 };
            }
        }
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for Tr909Bd {
    const CLAP_ID: &'static str = "perso.tr909.bass-drum";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("TR-909 bass drum, circuit model");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::Instrument, ClapFeature::Drum, ClapFeature::Mono];
}

impl Vst3Plugin for Tr909Bd {
    const VST3_CLASS_ID: [u8; 16] = *b"Tr909BassDrumCir";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum];
}

nih_export_clap!(Tr909Bd);
nih_export_vst3!(Tr909Bd);
