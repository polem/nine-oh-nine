//! The editor: the app's 3D view of the machine, in an egui window.

use std::sync::Arc;

use nih_plug::prelude::*;
use nih_plug_egui::egui::{
    self, Align2, Color32, ColorImage, Id, PointerButton, Pos2, Rect, RichText, TextureFilter, TextureHandle, TextureOptions, Vec2,
};
use nih_plug_egui::{EguiState, create_egui_editor};
use tr909_panel::operation::Operator;
use tr909_panel::pointer::{self, Drag, Hover, Orbit, knob_position, placement, set_knob};
use tr909_panel::view3d::camera::Camera;
use tr909_panel::view3d::layout::{Hit, IMAGE_HEIGHT, IMAGE_WIDTH, KEYS, KNOBS, KnobTarget};
use tr909_panel::view3d::{FRAME_HEIGHT, FRAME_WIDTH, PixelOrder, View3d, ViewState};

use crate::Tr909Params;

const SIZE: (u32, u32) = (1200, 750);
const HINT_WIDTH: f32 = 300.0;
const HINT_MARGIN: f32 = 8.0;
/// The frame is drawn below its rendered size.
const DOWNSCALED: TextureOptions = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };

struct Front {
    params: Arc<Tr909Params>,
    operator: Operator,
    drag: Option<Drag>,
    orbit: Option<Orbit>,
    camera: Camera,
    hover: Hover,
    /// Made when the window opens: hosts create the editor object even to scan the plugin.
    view: Option<View3d>,
    texture: Option<TextureHandle>,
}

pub fn create(params: Arc<Tr909Params>) -> Option<Box<dyn Editor>> {
    let operator = Operator::new(params.shared.clone());
    let front = Front { params, operator, drag: None, orbit: None, camera: Camera::default(), hover: Hover::default(), view: None, texture: None };
    create_egui_editor(
        EguiState::from_size(SIZE.0, SIZE.1),
        front,
        |_, front| {
            front.drag = None;
            front.orbit = None;
            front.texture = None;
            front.view = Some(View3d::new(PixelOrder::Rgba));
        },
        |ctx, setter, front| front.update(ctx, setter),
    )
}

impl Front {
    fn position(&self, target: KnobTarget) -> f32 {
        match self.params.knob(target) {
            Some(param) => param.unmodulated_plain_value(),
            None => knob_position(&self.params.shared, target),
        }
    }

    fn update(&mut self, ctx: &egui::Context, setter: &ParamSetter) {
        if self.params.take_restored() {
            self.operator = Operator::new(self.params.shared.clone());
        }
        let size = ctx.screen_rect().size();
        self.point(ctx, setter, (size.x, size.y));

        let state = ViewState::new(&self.operator, self.camera, |target| self.position(target));
        if let Some(pixels) = self.view.as_mut().and_then(|view| view.frame(state)) {
            let image = ColorImage::from_rgba_premultiplied([FRAME_WIDTH as usize, FRAME_HEIGHT as usize], &pixels);
            match &mut self.texture {
                Some(texture) => texture.set(image, DOWNSCALED),
                None => self.texture = Some(ctx.load_texture("tr909", image, DOWNSCALED)),
            }
        }
        if let Some(texture) = &self.texture {
            let (left, top, scale) = placement(size.x, size.y);
            let rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(IMAGE_WIDTH as f32, IMAGE_HEIGHT as f32) * scale);
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            ctx.layer_painter(egui::LayerId::background()).image(texture.id(), rect, uv, Color32::WHITE);
        }
        self.popover(ctx, (size.x, size.y));
    }

    fn point(&mut self, ctx: &egui::Context, setter: &ParamSetter, viewport: (f32, f32)) {
        let (position, pressed, down, double_clicked, shift) = ctx.input(|input| {
            let pointer = &input.pointer;
            let double_clicked = pointer.button_double_clicked(PointerButton::Primary);
            (pointer.latest_pos(), pointer.primary_pressed(), pointer.primary_down(), double_clicked, input.modifiers.shift)
        });
        if !shift {
            self.operator.release();
        }
        if !down && let Some(drag) = self.drag.take() && let Some(param) = self.params.knob(drag.target) {
            setter.end_set_parameter(param);
        }
        let Some(position) = position else {
            self.hover.moved(None);
            return;
        };
        if let Some(drag) = &self.drag {
            let turned = drag.position(position.y);
            match self.params.knob(drag.target) {
                Some(param) if param.unmodulated_plain_value() != turned => setter.set_parameter(param, turned),
                Some(_) => {}
                None => set_knob(&self.params.shared, drag.target, turned),
            }
            return;
        }
        if !down {
            self.orbit = None;
        }
        if let Some(orbit) = &mut self.orbit {
            orbit.moved(&mut self.camera, (position.x, position.y), viewport);
            return;
        }
        let hit = pointer::hit(&self.camera, (position.x, position.y), viewport);
        self.hover.moved(hit);
        if double_clicked && hit.is_none() {
            self.camera = Camera::default();
        }
        if !pressed {
            return;
        }
        match hit {
            Some(Hit::Knob(index)) if down => {
                let target = KNOBS[index].target;
                if let Some(param) = self.params.knob(target) {
                    setter.begin_set_parameter(param);
                }
                self.drag = Some(Drag { target, start_y: position.y, start_position: self.position(target) });
            }
            Some(Hit::Key(index)) => self.operator.press(KEYS[index].key, shift),
            None if down => self.orbit = Some(Orbit((position.x, position.y))),
            _ => {}
        }
    }

    fn popover(&self, ctx: &egui::Context, viewport: (f32, f32)) {
        let Some(hint) = pointer::hint(&self.camera, &self.hover, &self.operator, self.params.shared.running(), viewport) else { return };
        let half = HINT_WIDTH * 0.5 + HINT_MARGIN;
        let x = hint.anchor.0.clamp(half, viewport.0 - half);
        let (y, pivot) = match hint.above {
            true => (hint.anchor.1 - HINT_MARGIN, Align2::CENTER_BOTTOM),
            false => (hint.anchor.1 + HINT_MARGIN, Align2::CENTER_TOP),
        };
        egui::Area::new(Id::new("hint"))
            .fixed_pos(Pos2::new(x, y))
            .pivot(pivot)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new().fill(Color32::from_rgb(0x1e, 0x1f, 0x22)).corner_radius(6.0).inner_margin(12.0).show(ui, |ui| {
                    ui.set_width(HINT_WIDTH - 24.0);
                    ui.label(RichText::new(hint.title).color(Color32::from_rgb(0xf2, 0x71, 0x1c)));
                    ui.label(RichText::new(hint.text).color(Color32::from_rgb(0xf2, 0xf0, 0xea)));
                    if let Some(sustain) = hint.sustain {
                        ui.label(RichText::new(sustain).color(Color32::from_rgb(0xa9, 0xa5, 0x9b)));
                    }
                });
            });
    }
}
