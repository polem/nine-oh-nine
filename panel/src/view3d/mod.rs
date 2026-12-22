//! A real-time 3D view of the TR-909 seen from a fixed overhead camera.

pub mod layout;

mod decal;
mod gpu;
mod mesh;

use crate::operation::{Led, Operator};
use gpu::Renderer;
use layout::{IMAGE_HEIGHT, IMAGE_WIDTH, INSTRUMENT_GROUPS, KEYS, KNOBS, KnobTarget, SCALES};

pub const FRAME_WIDTH: u32 = IMAGE_WIDTH * 2;
pub const FRAME_HEIGHT: u32 = IMAGE_HEIGHT * 2;

/// Byte order of the rendered pixels.
#[derive(Clone, Copy)]
pub enum PixelOrder {
    Rgba,
    Bgra,
}

/// Everything that moves on the instrument, in the order `layout::KNOBS` and `layout::KEYS` use.
#[derive(Clone, PartialEq)]
pub struct ViewState {
    pub knobs: Vec<f32>,
    pub leds: Vec<Led>,
    pub scale_row: usize,
    pub instrument_group: usize,
    pub display: String,
}

impl ViewState {
    pub fn new(operator: &Operator, knob_position: impl Fn(KnobTarget) -> f32) -> Self {
        let scale = operator.scale();
        let instrument = operator.instrument();
        Self {
            knobs: KNOBS.iter().map(|spec| knob_position(spec.target)).collect(),
            leds: KEYS.iter().map(|spec| operator.led(spec.key)).collect(),
            scale_row: SCALES.iter().position(|(candidate, _, _)| *candidate == scale).unwrap_or(3),
            instrument_group: INSTRUMENT_GROUPS.iter().position(|pair| pair.contains(&instrument)).unwrap_or(0),
            display: operator.display(),
        }
    }
}

pub struct View3d {
    renderer: Renderer,
    state: Option<ViewState>,
}

impl View3d {
    pub fn new(order: PixelOrder) -> Self {
        Self { renderer: Renderer::new(order), state: None }
    }

    /// The new [`FRAME_WIDTH`]×[`FRAME_HEIGHT`] frame when the instrument changed; the overhead view itself never moves.
    pub fn frame(&mut self, state: ViewState) -> Option<Vec<u8>> {
        if self.state.as_ref() == Some(&state) {
            return None;
        }
        let pixels = self.renderer.render(&state);
        self.state = Some(state);
        Some(pixels)
    }
}
