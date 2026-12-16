use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Context, ElementId, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Rgba, SharedString,
    Window, canvas, div, point, prelude::*, px, rgb,
};
use tr909::machine::{SECTIONS, STEPS, Shared, TRACKS};

const PANEL: u32 = 0xc8c6bf;
const PANEL_DARK: u32 = 0x2e2d2b;
const INK: u32 = 0x1d1c1a;
const ORANGE: u32 = 0xe2571e;
const KNOB: u32 = 0x262524;
/// Step key colours, four keys each.
const KEY_GROUPS: [u32; 4] = [0xd8402c, 0xe8892c, 0xead24a, 0xefeee8];
const TEMPO_RANGE: (f32, f32) = (37.0, 290.0);
/// Pixels of vertical drag for a full knob turn.
const DRAG_PIXELS: f32 = 160.0;

#[derive(Clone, Copy, PartialEq)]
enum Control {
    Voice(usize, usize),
    Tempo,
    TotalAccent,
    Volume,
}

struct Drag {
    control: Control,
    start_y: Pixels,
    start_position: f32,
}

pub struct Panel {
    shared: Arc<Shared>,
    /// `None` edits the accent track.
    selected: Option<usize>,
    drag: Option<Drag>,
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
        Self { shared, selected: Some(0), drag: None }
    }

    fn position(&self, control: Control) -> f32 {
        match control {
            Control::Voice(section, knob) => self.shared.knob(section, knob),
            Control::Tempo => (self.shared.tempo() - TEMPO_RANGE.0) / (TEMPO_RANGE.1 - TEMPO_RANGE.0),
            Control::TotalAccent => self.shared.total_accent(),
            Control::Volume => self.shared.volume(),
        }
    }

    fn set_position(&self, control: Control, position: f32) {
        let position = position.clamp(0.0, 1.0);
        match control {
            Control::Voice(section, knob) => self.shared.set_knob(section, knob, position),
            Control::Tempo => self.shared.set_tempo(TEMPO_RANGE.0 + position * (TEMPO_RANGE.1 - TEMPO_RANGE.0)),
            Control::TotalAccent => self.shared.set_total_accent(position),
            Control::Volume => self.shared.set_volume(position),
        }
    }

    fn knob(&self, id: ElementId, label: &str, control: Control, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let position = self.position(control);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .w(px(50.))
            .child(
                div()
                    .id(id)
                    .size(px(34.))
                    .rounded_full()
                    .bg(rgb(KNOB))
                    .border_2()
                    .border_color(rgb(0x55534f))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.drag = Some(Drag { control, start_y: event.position.y, start_position: position });
                            cx.stop_propagation();
                        }),
                    )
                    .child(canvas(|_, _, _| {}, move |bounds, _, window, _| pointer(bounds, position, window)).size_full()),
            )
            .child(div().text_size(px(9.)).text_color(rgb(INK)).child(label.to_string()))
    }

    fn section(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let section = &SECTIONS[index];
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .border_1()
            .border_color(rgb(0x9b9890))
            .child(div().text_size(px(10.)).text_color(rgb(ORANGE)).child(section.name))
            .child(div().flex().gap_1().children(section.knobs.iter().enumerate().map(|(knob, (label, _))| {
                self.knob(SharedString::from(format!("knob-{index}-{knob}")).into(), label, Control::Voice(index, knob), cx)
            })))
    }

    fn track_button(&self, track: Option<usize>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let label = track.map_or("AC", |t| TRACKS[t].name);
        let selected = self.selected == track;
        div()
            .id(SharedString::from(format!("track-{label}")))
            .w(px(40.))
            .py_1()
            .flex()
            .justify_center()
            .rounded_sm()
            .text_size(px(11.))
            .bg(rgb(if selected { ORANGE } else { PANEL_DARK }))
            .text_color(rgb(0xf2f0ea))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = track;
                cx.notify();
            }))
            .child(label)
    }

    fn step_key(&self, step: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = match self.selected {
            Some(track) => self.shared.step(track, step),
            None => self.shared.accent(step),
        };
        let playing = self.shared.running() && self.shared.playhead() == step;
        let led: Rgba = rgb(if playing { 0xffe9a0 } else if on { 0xff3b1f } else { 0x4a1a12 });
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(div().size(px(8.)).rounded_full().bg(led))
            .child(
                div()
                    .id(SharedString::from(format!("step-{step}")))
                    .w(px(52.))
                    .h(px(40.))
                    .rounded_sm()
                    .bg(rgb(KEY_GROUPS[step / 4]))
                    .border_1()
                    .border_color(rgb(if playing { 0xffffff } else { 0x6b6862 }))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match this.selected {
                            Some(track) => this.shared.toggle_step(track, step),
                            None => this.shared.toggle_accent(step),
                        }
                        cx.notify();
                    })),
            )
            .child(div().text_size(px(9.)).text_color(rgb(INK)).child((step + 1).to_string()))
    }

    fn button(&self, id: &'static str, label: &'static str, color: u32) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .px_4()
            .py_2()
            .rounded_sm()
            .bg(rgb(color))
            .text_color(rgb(0xf2f0ea))
            .text_size(px(12.))
            .cursor_pointer()
            .child(label)
    }
}

/// Knob pointer, -135° to +135° from straight up.
fn pointer(bounds: gpui::Bounds<Pixels>, position: f32, window: &mut Window) {
    let angle = (-135.0 + 270.0 * position).to_radians();
    let center = bounds.center();
    let radius = f32::from(bounds.size.width) / 2.0;
    let at = |r: f32| point(center.x + px(r * angle.sin()), center.y - px(r * angle.cos()));
    let mut path = PathBuilder::stroke(px(2.5));
    path.move_to(at(radius * 0.2));
    path.line_to(at(radius * 0.85));
    if let Ok(path) = path.build() {
        window.paint_path(path, Hsla::white());
    }
}

impl Render for Panel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.shared.running();
        let selected = self.selected;
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(rgb(PANEL))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some(drag) = &this.drag {
                    let delta = f32::from(drag.start_y - event.position.y) / DRAG_PIXELS;
                    this.set_position(drag.control, drag.start_position + delta);
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(26.)).text_color(rgb(INK)).child("TR-909"))
                            .child(div().text_size(px(10.)).text_color(rgb(ORANGE)).child("RHYTHM COMPOSER · CIRCUIT MODEL")),
                    )
                    .child(div().flex_1())
                    .child(self.knob("tempo".into(), &format!("TEMPO {:.0}", self.shared.tempo()), Control::Tempo, cx))
                    .child(self.knob("total-accent".into(), "ACCENT", Control::TotalAccent, cx))
                    .child(self.knob("volume".into(), "VOLUME", Control::Volume, cx))
                    .child(
                        self.button("start", if running { "STOP" } else { "START" }, if running { ORANGE } else { PANEL_DARK })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.shared.set_running(!running);
                                cx.notify();
                            })),
                    ),
            )
            .child(div().flex().flex_wrap().gap_2().children((0..SECTIONS.len()).map(|i| self.section(i, cx))))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(self.track_button(None, cx))
                    .children((0..TRACKS.len()).map(|t| self.track_button(Some(t), cx)))
                    .child(div().flex_1())
                    .when_some(selected, |row, track| {
                        row.child(self.button("tap", "TAP", PANEL_DARK).on_click(cx.listener(move |this, _, _, _| {
                            this.shared.hit(track);
                        })))
                    }),
            )
            .child(div().flex().gap_1().children((0..STEPS).map(|step| self.step_key(step, cx))))
    }
}
