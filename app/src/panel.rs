//! Front panel laid out after the TR-909 (without the maker's logo).

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Bounds, Context, Div, ElementId, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder,
    Pixels, SharedString, Stateful, Window, canvas, div, point, prelude::*, px, rgb,
};
use tr909::machine::{STEPS, Shared, TRACKS};

const BODY: u32 = 0xe9e7e1;
const SLATE: u32 = 0x4d5566;
const ORANGE: u32 = 0xf2711c;
const INK: u32 = 0x3b414d;
const KNOB: u32 = 0x1f2533;
const KEY: u32 = 0xe4ddcb;
const KEY_SHADOW: u32 = 0xa39c8a;
const SMALL_KEY: u32 = 0xd9d5cb;
const LED_OFF: u32 = 0x3a3550;
const LED_ON: u32 = 0xff2a14;
const DISPLAY: u32 = 0xa8141b;
const DISPLAY_DIGITS: u32 = 0xff5a44;
const TEMPO_RANGE: (f32, f32) = (37.0, 290.0);
/// Pixels of vertical drag for a full knob turn.
const DRAG_PIXELS: f32 = 160.0;
const SECTION_WIDTH: f32 = 150.0;
const KEY_PITCH: f32 = 74.0;

#[derive(Clone, Copy, PartialEq)]
enum Control {
    Voice(usize, usize),
    Tempo,
    TotalAccent,
    Volume,
}

type Cell = Option<(&'static str, Control)>;

/// Knob strip as printed on the panel: header and a 2x2 grid of knobs per section.
const STRIP: [(&str, [Cell; 4]); 9] = [
    ("TOTAL ACCENT", [None, None, Some(("", Control::TotalAccent)), None]),
    ("BASS DRUM", knobs4(0, ["TUNE", "LEVEL", "ATTACK", "DECAY"])),
    ("SNARE DRUM", knobs4(1, ["TUNE", "LEVEL", "TONE", "SNAPPY"])),
    ("LOW TOM", tom(2)),
    ("MID TOM", tom(3)),
    ("HI TOM", tom(4)),
    (
        "RIM SHOT  HAND CLAP",
        [Some(("LEVEL", Control::Voice(5, 0))), Some(("LEVEL", Control::Voice(6, 0))), None, None],
    ),
    (
        "HI HAT",
        [None, Some(("LEVEL", Control::Voice(7, 0))), Some(("CH DECAY", Control::Voice(7, 1))), Some(("OH DECAY", Control::Voice(7, 2)))],
    ),
    (
        "CYMBAL",
        [
            Some(("LEVEL", Control::Voice(8, 0))),
            Some(("LEVEL", Control::Voice(9, 0))),
            Some(("CRASH TUNE", Control::Voice(8, 1))),
            Some(("RIDE TUNE", Control::Voice(9, 1))),
        ],
    ),
];

const fn knobs4(section: usize, labels: [&'static str; 4]) -> [Cell; 4] {
    [
        Some((labels[0], Control::Voice(section, 0))),
        Some((labels[1], Control::Voice(section, 1))),
        Some((labels[2], Control::Voice(section, 2))),
        Some((labels[3], Control::Voice(section, 3))),
    ]
}

const fn tom(section: usize) -> [Cell; 4] {
    [
        Some(("TUNE", Control::Voice(section, 0))),
        Some(("LEVEL", Control::Voice(section, 1))),
        Some(("DECAY", Control::Voice(section, 2))),
        None,
    ]
}

/// Instrument picked by each step key in INSTRUMENT SELECT mode (index into TRACKS).
const KEY_INSTRUMENT: [usize; STEPS] = [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 6, 7, 8, 9, 10];
const KEY_FUNCTIONS: [&str; STEPS] =
    ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "COPY", "INS", "DEL", "SAVE", "VERIFY", "LOAD"];
/// Labels under the key row and how many keys each spans.
const INSTRUMENT_LABELS: [(&[&str], usize); 8] = [
    (&["BASS DRUM"], 2),
    (&["SNARE DRUM"], 2),
    (&["LOW TOM"], 2),
    (&["MID TOM"], 2),
    (&["HI TOM"], 2),
    (&["RIM SHOT", "HAND CLAP"], 2),
    (&["CLOSED", "OPEN", "CLOSED"], 2),
    (&["CRASH", "RIDE"], 2),
];

struct Drag {
    control: Control,
    start_y: Pixels,
    start_position: f32,
}

pub struct Panel {
    shared: Arc<Shared>,
    /// Track being edited; `None` is the accent track.
    selected: Option<usize>,
    selecting: bool,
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
        Self { shared, selected: Some(0), selecting: false, drag: None }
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

    fn knob(&self, id: ElementId, diameter: f32, control: Control, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let position = self.position(control);
        div()
            .id(id)
            .size(px(diameter * 1.5))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.drag = Some(Drag { control, start_y: event.position.y, start_position: position });
                    cx.stop_propagation();
                }),
            )
            .child(canvas(|_, _, _| {}, move |bounds, _, window, _| paint_knob(bounds, diameter, position, window)).size_full())
    }

    fn labelled_knob(&self, cell: Cell, id: String, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let content = cell.map(|(label, control)| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(small_label(label))
                .child(self.knob(SharedString::from(id).into(), 34.0, control, cx))
        });
        div().w(px(SECTION_WIDTH / 2.0)).h(px(86.)).flex().justify_center().children(content)
    }

    fn knob_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div().flex().children(STRIP.iter().enumerate().map(|(index, (name, cells))| {
            div()
                .w(px(SECTION_WIDTH))
                .flex()
                .flex_col()
                .border_l_1()
                .border_color(rgb(SLATE))
                .when(index == STRIP.len() - 1, |s| s.border_r_1())
                .child(
                    div()
                        .h(px(20.))
                        .mx(px(3.))
                        .bg(rgb(SLATE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ORANGE))
                        .child(*name),
                )
                .child(
                    div().flex().flex_wrap().pt_2().children(
                        cells.iter().enumerate().map(|(i, cell)| self.labelled_knob(*cell, format!("knob-{index}-{i}"), cx)),
                    ),
                )
        }))
    }

    fn select_instrument_key(&mut self, step: usize) {
        self.selected = Some(KEY_INSTRUMENT[step]);
        self.selecting = false;
    }

    fn step_key(&self, step: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = match self.selected {
            Some(track) => self.shared.step(track, step),
            None => self.shared.accent(step),
        };
        let chasing = self.shared.running() && self.shared.playhead() == step;
        let lit = if self.selecting {
            self.selected.is_some_and(|t| KEY_INSTRUMENT[step] == t)
        } else {
            on != chasing
        };
        div()
            .w(px(KEY_PITCH))
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(div().text_size(px(13.)).text_color(rgb(INK)).child((step + 1).to_string()))
            .child(
                div()
                    .id(SharedString::from(format!("step-{step}")))
                    .w(px(58.))
                    .h(px(64.))
                    .rounded_sm()
                    .bg(rgb(KEY))
                    .border_b_4()
                    .border_color(rgb(KEY_SHADOW))
                    .flex()
                    .justify_center()
                    .pt(px(8.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.selecting {
                            this.select_instrument_key(step);
                        } else {
                            match this.selected {
                                Some(track) => this.shared.toggle_step(track, step),
                                None => this.shared.toggle_accent(step),
                            }
                        }
                        cx.notify();
                    }))
                    .child(div().w(px(18.)).h(px(7.)).rounded_sm().bg(rgb(if lit { LED_ON } else { LED_OFF }))),
            )
    }

    fn controls_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let running = self.shared.running();
        let selected = self.selected;
        div()
            .flex()
            .items_center()
            .gap(px(22.))
            .child(column("START", big_key("start").on_click(cx.listener(|this, _, _, cx| {
                this.shared.set_running(true);
                cx.notify();
            }))))
            .child(column("STOP/CONT", big_key("stop").on_click(cx.listener(move |this, _, _, cx| {
                this.shared.set_running(!running && false);
                cx.notify();
            }))))
            .child(column(
                "MEAS/TEMPO",
                div()
                    .w(px(150.))
                    .h(px(70.))
                    .bg(rgb(DISPLAY))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(44.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(DISPLAY_DIGITS))
                    .child(format!("{:>3.0}", self.shared.tempo())),
            ))
            .child(column("TEMPO", self.knob("tempo".into(), 62.0, Control::Tempo, cx)))
            .child(small_key_group("TRACK PLAY", &["1", "2", "3", "4"], "TRACK WRITE"))
            .child(small_key_group("PATTERN PLAY", &["1", "2", "3", ""], "PATTERN WRITE"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(div().flex().gap_2().child(small_label("TEMPO")).child(small_label("BACK")))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(small_key("tempo-mode"))
                            .child(small_key("tap").on_click(cx.listener(move |this, _, _, _| {
                                if let Some(track) = selected {
                                    this.shared.hit(track);
                                }
                            }))),
                    )
                    .child(div().flex().gap_2().child(small_label("STEP")).child(small_label("TAP"))),
            )
            .child(div().flex_1())
            .child(column(
                "CARTRIDGE /ENTER",
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(big_key("enter").on_click(cx.listener(|this, _, _, cx| {
                        if this.selecting {
                            this.selected = None;
                            this.selecting = false;
                            cx.notify();
                        }
                    })))
                    .child(small_label("TOTAL ACCENT")),
            ))
            .child(column("VOLUME", self.knob("volume".into(), 62.0, Control::Volume, cx)))
    }

    fn left_column(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selecting = self.selecting;
        let selected = self.selected;
        let pair = |a: Stateful<Div>, la: &'static str, b: Stateful<Div>, lb: &'static str| {
            div()
                .flex()
                .gap_3()
                .child(div().flex().flex_col().items_center().gap_1().child(a).child(small_label(la)))
                .child(div().flex().flex_col().items_center().gap_1().child(b).child(small_label(lb)))
        };
        div()
            .w(px(120.))
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .py_3()
            .border_1()
            .border_color(rgb(SLATE))
            .child(pair(small_key("last-step"), "LAST STEP", small_key("scale"), "SCALE"))
            .child(pair(
                small_key("shuffle"),
                "SHUFFLE /FLAM",
                small_key("clear").on_click(cx.listener(move |this, _, _, cx| {
                    match selected {
                        Some(track) => this.shared.clear_track(track),
                        None => this.shared.clear_accents(),
                    }
                    cx.notify();
                })),
                "CLEAR",
            ))
            .child(pair(
                small_key("instrument-select")
                    .when(selecting, |k| k.border_2().border_color(rgb(ORANGE)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selecting = !this.selecting;
                        cx.notify();
                    })),
                "INSTRUMENT SELECT",
                small_key("shift"),
                "SHIFT",
            ))
    }

    fn sequencer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let keys_width = KEY_PITCH * STEPS as f32;
        div()
            .flex()
            .gap_3()
            .child(self.left_column(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .children([16usize, 12, 2, 4].map(|segments| scale_band(segments, keys_width)))
                    .child(div().flex().children((0..STEPS).map(|step| self.step_key(step, cx))))
                    .child(
                        div().w(px(keys_width)).h(px(20.)).bg(rgb(SLATE)).flex().children(KEY_FUNCTIONS.map(|label| {
                            div()
                                .w(px(KEY_PITCH))
                                .flex()
                                .justify_center()
                                .text_size(px(12.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0xf2f0ea))
                                .child(label)
                        })),
                    )
                    .child(div().flex().children(INSTRUMENT_LABELS.map(|(names, keys)| {
                        let selected_here = self.selected.is_some_and(|t| {
                            KEY_INSTRUMENT.iter().enumerate().any(|(k, &i)| i == t && k / 2 == 0 && false) || false
                        });
                        div().w(px(KEY_PITCH * keys as f32)).px(px(4.)).child(
                            div()
                                .h(px(20.))
                                .border_1()
                                .border_color(rgb(SLATE))
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .justify_around()
                                .text_size(px(11.))
                                .text_color(rgb(if selected_here { ORANGE } else { INK }))
                                .children(names.iter().map(|n| div().child(*n))),
                        )
                    }))),
            )
    }
}

fn small_label(text: &'static str) -> impl IntoElement {
    div().text_size(px(10.)).text_color(rgb(INK)).child(text)
}

fn column(label: &'static str, content: impl IntoElement) -> impl IntoElement {
    div().flex().flex_col().items_center().gap_1().child(small_label(label)).child(content)
}

fn big_key(id: &'static str) -> Stateful<Div> {
    div().id(id).w(px(70.)).h(px(70.)).rounded_sm().bg(rgb(0xf3eccd)).border_b_4().border_color(rgb(KEY_SHADOW)).cursor_pointer()
}

fn small_key(id: &'static str) -> Stateful<Div> {
    div().id(id).size(px(28.)).rounded_sm().bg(rgb(SMALL_KEY)).border_1().border_color(rgb(0x9d988c)).cursor_pointer()
}

fn small_key_group(title: &'static str, numbers: &'static [&'static str], band: &'static str) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .child(small_label(title))
        .child(div().flex().gap_3().children(numbers.iter().enumerate().map(move |(i, _)| {
            small_key(match (title, i) {
                ("TRACK PLAY", 0) => "tp1",
                ("TRACK PLAY", 1) => "tp2",
                ("TRACK PLAY", 2) => "tp3",
                ("TRACK PLAY", _) => "tp4",
                (_, 0) => "pp1",
                (_, 1) => "pp2",
                (_, 2) => "pp3",
                _ => "pp4",
            })
            .bg(rgb(0xd8b7ae))
        })))
        .child(div().flex().gap_3().children(numbers.iter().map(|n| div().w(px(28.)).flex().justify_center().child(small_label(n)))))
        .child(
            div().px_4().h(px(18.)).bg(rgb(ORANGE)).flex().items_center().text_size(px(10.)).text_color(rgb(0x4a2a10)).child(band),
        )
}

/// Decorative scale bands above the keys, split into `segments` equal parts.
fn scale_band(segments: usize, width: f32) -> impl IntoElement {
    let gap = 3.0;
    let segment = (width - gap * (segments as f32 - 1.0)) / segments as f32;
    div().flex().gap(px(gap)).children((0..segments).map(move |_| div().w(px(segment)).h(px(14.)).bg(rgb(SLATE))))
}

/// Navy knob with an orange pointer and a scale of tick marks, -135° to +135° from straight up.
fn paint_knob(bounds: Bounds<Pixels>, diameter: f32, position: f32, window: &mut Window) {
    let center = bounds.center();
    let radius = diameter / 2.0;
    let polar = |r: f32, angle: f32| point(center.x + px(r * angle.sin()), center.y - px(r * angle.cos()));

    for tick in 0..=10 {
        let angle = (-135.0 + 27.0 * tick as f32).to_radians();
        let mut path = PathBuilder::stroke(px(1.));
        path.move_to(polar(radius + 3.0, angle));
        path.line_to(polar(radius + 7.0, angle));
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(INK));
        }
    }

    let mut body = PathBuilder::fill();
    body.add_polygon(&(0..48).map(|i| polar(radius, i as f32 * std::f32::consts::TAU / 48.0)).collect::<Vec<_>>(), true);
    if let Ok(path) = body.build() {
        window.paint_path(path, rgb(KNOB));
    }

    let angle = (-135.0 + 270.0 * position).to_radians();
    let mut pointer = PathBuilder::stroke(px(2.5));
    pointer.move_to(polar(radius * 0.25, angle));
    pointer.line_to(polar(radius * 1.05, angle));
    if let Ok(path) = pointer.build() {
        window.paint_path(path, Hsla::from(rgb(ORANGE)));
    }
}

impl Render for Panel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .px(px(36.))
            .py(px(24.))
            .bg(rgb(BODY))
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
                    .items_end()
                    .pt(px(30.))
                    .child(
                        div()
                            .text_size(px(72.))
                            .font_weight(FontWeight::BLACK)
                            .text_color(rgb(SLATE))
                            .child("TR-909"),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .pb(px(10.))
                            .text_size(px(30.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(SLATE))
                            .child("RHYTHM COMPOSER"),
                    ),
            )
            .child(self.knob_strip(cx))
            .child(self.controls_row(cx))
            .child(self.sequencer(cx))
    }
}
