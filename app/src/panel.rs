//! The TR-909 window: a fixed overhead 3D view of the instrument, with real pointer handling.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Context, ImageSource, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, RenderImage, Size, Window, div, img,
    prelude::*, px, rgb,
};
use image::{Frame, RgbaImage};
use tr909::machine::Shared;
use tr909_panel::operation::Operator;
use tr909_panel::pointer::{self, DRAG_PIXELS, Hover, knob_position, placement, set_knob};
use tr909_panel::view3d::layout::{Hit, IMAGE_HEIGHT, IMAGE_WIDTH, KEYS, KNOBS};
use tr909_panel::view3d::{FRAME_HEIGHT, FRAME_WIDTH, PixelOrder, View3d, ViewState};

const BACKDROP: u32 = 0x090b10;
const HINT_WIDTH: f32 = 320.0;
const HINT_MARGIN: f32 = 8.0;

struct Drag {
    knob: usize,
    start_y: Pixels,
    start_position: f32,
}

pub struct Panel {
    shared: Arc<Shared>,
    operator: Operator,
    drag: Option<Drag>,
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
        Self { shared, operator, drag: None, hover: Hover::default(), view: View3d::new(PixelOrder::Bgra), frame: None }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        match hit(event.position, window.viewport_size()) {
            Some(Hit::Knob(index)) => {
                let start_position = knob_position(&self.shared, KNOBS[index].target);
                self.drag = Some(Drag { knob: index, start_y: event.position.y, start_position });
            }
            Some(Hit::Key(index)) => {
                self.operator.press(KEYS[index].key, event.modifiers.shift);
                cx.notify();
            }
            None => {}
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else {
            self.hover.moved(hit(event.position, window.viewport_size()));
            return;
        };
        let delta = f32::from(drag.start_y - event.position.y) / DRAG_PIXELS;
        set_knob(&self.shared, KNOBS[drag.knob].target, drag.start_position + delta);
        cx.notify();
    }

    fn popover(&self, window: &Window) -> Option<impl IntoElement + use<>> {
        let (width, height) = extent(window.viewport_size());
        let hint = pointer::hint(&self.hover, &self.operator, self.shared.running(), (width, height))?;
        let max_x = (width - HINT_WIDTH - HINT_MARGIN).max(HINT_MARGIN);
        Some(
            div()
                .absolute()
                .left(px((hint.anchor.0 - HINT_WIDTH * 0.5).clamp(HINT_MARGIN, max_x)))
                .bottom(px(height - hint.anchor.1 + HINT_MARGIN))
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

fn hit(position: Point<Pixels>, viewport: Size<Pixels>) -> Option<Hit> {
    pointer::hit((f32::from(position.x), f32::from(position.y)), extent(viewport))
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !window.modifiers().shift {
            self.operator.release();
        }
        let state = ViewState::new(&self.operator, |target| knob_position(&self.shared, target));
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
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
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
