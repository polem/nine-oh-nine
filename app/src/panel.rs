//! The TR-909 window: a 3D view of the instrument, with real pointer handling.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Context, ImageSource, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, RenderImage, Size, Window, div, img,
    prelude::*, px, rgb,
};
use image::{Frame, RgbaImage};
use tr909::machine::Shared;
use tr909_panel::operation::Operator;
use tr909_panel::pointer::{self, Drag, Hover, Orbit, knob_position, placement, set_knob};
use tr909_panel::view3d::camera::Camera;
use tr909_panel::view3d::layout::{Hit, IMAGE_HEIGHT, IMAGE_WIDTH, KEYS, KNOBS};
use tr909_panel::view3d::{FRAME_HEIGHT, FRAME_WIDTH, PixelOrder, View3d, ViewState};

const BACKDROP: u32 = 0x090b10;
const HINT_WIDTH: f32 = 320.0;
const HINT_MARGIN: f32 = 8.0;

pub struct Panel {
    shared: Arc<Shared>,
    operator: Operator,
    drag: Option<Drag>,
    orbit: Option<Orbit>,
    camera: Camera,
    hover: Hover,
    view: View3d,
    frame: Option<Arc<RenderImage>>,
}

impl Panel {
    pub fn new(shared: Arc<Shared>, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        let operator = Operator::new(shared.clone());
        // gpui reads images as BGRA.
        Self { shared, operator, drag: None, orbit: None, camera: Camera::default(), hover: Hover::default(), view: View3d::new(PixelOrder::Bgra), frame: None }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        match hit(&self.camera, event.position, window.viewport_size()) {
            Some(Hit::Knob(index)) => {
                let target = KNOBS[index].target;
                let start_position = knob_position(&self.shared, target);
                self.drag = Some(Drag { target, start_y: f32::from(event.position.y), start_position });
            }
            Some(Hit::Key(index)) => {
                self.operator.press(KEYS[index].key, event.modifiers.shift);
                cx.notify();
            }
            None if event.click_count == 2 => {
                self.camera = Camera::default();
                cx.notify();
            }
            None => self.orbit = Some(Orbit(coordinates(event.position))),
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        // gpui reports no release outside the window.
        if !event.dragging() {
            self.drag = None;
            self.orbit = None;
        }
        if let Some(orbit) = &mut self.orbit {
            orbit.moved(&mut self.camera, coordinates(event.position), extent(window.viewport_size()));
            cx.notify();
            return;
        }
        let Some(drag) = &self.drag else {
            self.hover.moved(hit(&self.camera, event.position, window.viewport_size()));
            return;
        };
        set_knob(&self.shared, drag.target, drag.position(f32::from(event.position.y)));
        cx.notify();
    }

    fn popover(&self, window: &Window) -> Option<impl IntoElement + use<>> {
        let (width, height) = extent(window.viewport_size());
        let hint = pointer::hint(&self.camera, &self.hover, &self.operator, self.shared.running(), (width, height))?;
        let max_x = (width - HINT_WIDTH - HINT_MARGIN).max(HINT_MARGIN);
        Some(
            div()
                .absolute()
                .left(px((hint.anchor.0 - HINT_WIDTH * 0.5).clamp(HINT_MARGIN, max_x)))
                .map(|popover| match hint.above {
                    true => popover.bottom(px(height - hint.anchor.1 + HINT_MARGIN)),
                    false => popover.top(px(hint.anchor.1 + HINT_MARGIN)),
                })
                .w(px(HINT_WIDTH))
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .rounded_md()
                .shadow_lg()
                .bg(rgb(0x1e1f22))
                .text_color(rgb(0xf2f0ea))
                .text_size(px(12.0))
                .line_height(px(17.0))
                .child(div().text_color(rgb(0xf2711c)).child(hint.title))
                .child(hint.text)
                .children(hint.sustain.map(|line| div().text_color(rgb(0xa9a59b)).child(line))),
        )
    }
}

fn extent(viewport: Size<Pixels>) -> (f32, f32) {
    (f32::from(viewport.width), f32::from(viewport.height))
}

fn coordinates(position: Point<Pixels>) -> (f32, f32) {
    (f32::from(position.x), f32::from(position.y))
}

fn hit(camera: &Camera, position: Point<Pixels>, viewport: Size<Pixels>) -> Option<Hit> {
    pointer::hit(camera, coordinates(position), extent(viewport))
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !window.modifiers().shift {
            self.operator.release();
        }
        let state = ViewState::new(&self.operator, self.camera, |target| knob_position(&self.shared, target));
        if let Some(pixels) = self.view.frame(state) {
            let image = RgbaImage::from_raw(FRAME_WIDTH, FRAME_HEIGHT, pixels).expect("3D frame dimensions");
            self.frame = Some(Arc::new(RenderImage::new(vec![Frame::new(image)])));
        }
        let (width, height) = extent(window.viewport_size());
        let (left, top, scale) = placement(width, height);
        div()
            .id("tr909-window")
            .size_full()
            .bg(rgb(BACKDROP))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| {
                this.drag = None;
                this.orbit = None;
            }))
            .children(self.frame.clone().map(|frame| {
                img(ImageSource::Render(frame))
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(IMAGE_WIDTH as f32 * scale))
                    .h(px(IMAGE_HEIGHT as f32 * scale))
            }))
            .children(self.popover(window))
    }
}
