//! A real-time 3D view of the TR-909, seen from above or from an orbiting camera.

pub mod camera;
pub mod layout;

mod decal;
mod gpu;
mod mesh;

use crate::operation::{Led, Operator};
use camera::Camera;
use gpu::Renderer;
use layout::{IMAGE_HEIGHT, IMAGE_WIDTH, KEYS, KNOBS, KnobTarget, SCALES};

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
    pub instrument_group: Option<usize>,
    pub display: String,
    pub camera: Camera,
}

impl ViewState {
    pub fn new(operator: &Operator, camera: Camera, knob_position: impl Fn(KnobTarget) -> f32) -> Self {
        let scale = operator.scale();
        Self {
            knobs: KNOBS.iter().map(|spec| knob_position(spec.target)).collect(),
            leds: KEYS.iter().map(|spec| operator.led(spec.key)).collect(),
            scale_row: SCALES.iter().position(|(candidate, _, _)| *candidate == scale).unwrap_or(3),
            instrument_group: operator.instrument_group(),
            display: operator.display(),
            camera,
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

    /// The new [`FRAME_WIDTH`]×[`FRAME_HEIGHT`] frame when the instrument or the camera moved.
    pub fn frame(&mut self, state: ViewState) -> Option<Vec<u8>> {
        if self.state.as_ref() == Some(&state) {
            return None;
        }
        let pixels = self.renderer.render(&state);
        self.state = Some(state);
        Some(pixels)
    }
}
