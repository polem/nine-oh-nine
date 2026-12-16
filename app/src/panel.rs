//! Front panel drawn after the TR-909 (without the maker's logo); measurements follow the design canvas.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Bounds, Context, Div, ElementId, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder,
    Pixels, Point, SharedString, Stateful, Window, canvas, div, point, prelude::*, px, rgb,
};
use tr909::machine::{STEPS, Shared};

const BODY: u32 = 0xe8e6e0;
const CHEEK: u32 = 0xcbc6ba;
const SLATE: u32 = 0x4c5468;
const LOGO: u32 = 0x3d4452;
const ORANGE: u32 = 0xf26c1f;
const BAND: u32 = 0xf2711c;
const BAND_INK: u32 = 0x4a2508;
const INK: u32 = 0x3b414d;
const KNOB_SKIRT: u32 = 0x2b2c2f;
const KNOB_KNURL: u32 = 0x55575c;
const KNOB_FACE: u32 = 0x38393d;
const POINTER: u32 = 0xe9952c;
const KEY: u32 = 0xebe4d2;
const KEY_EDGE: u32 = 0xbfb7a2;
const BIG_KEY: u32 = 0xf1ead2;
const SMALL_KEY: u32 = 0xd8d5cd;
const SMALL_KEY_EDGE: u32 = 0xa7a399;
const LED_RED: u32 = 0xff2a14;
const LED_ORANGE: u32 = 0xff5a2a;
const LED_DARK: u32 = 0x3a3a58;
const LED_DIM: u32 = 0x8f6f6a;
const DISPLAY: u32 = 0x5c0a10;
const DISPLAY_GHOST: u32 = 0x771a1c;
const DISPLAY_LIT: u32 = 0xff3b2a;
const SELECTED: u32 = 0xd9560f;
const NOTE: u32 = 0xeceae4;
const BRACKET: u32 = 0xaab0bc;

const LABEL_FONT: &str = "Helvetica Neue";
const LOGO_FONT: &str = "TR-909";
const SEGMENT_FONT: &str = "DSEG7 Classic";

const CONTENT_WIDTH: f32 = 1210.0;
const SECTION_WIDTH: f32 = 134.0;
const STEP_PITCH: f32 = 68.0;
const SMALL_PITCH: f32 = 35.0;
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

type Cell = Option<(&'static str, Control)>;

const fn knob(label: &'static str, section: usize, index: usize) -> Cell {
    Some((label, Control::Voice(section, index)))
}

/// The knob strip as printed: a header and a 2x2 grid per section.
const STRIP: [(&str, [Cell; 4]); 9] = [
    ("TOTAL ACCENT", [None, None, Some(("", Control::TotalAccent)), None]),
    ("BASS DRUM", [knob("TUNE", 0, 0), knob("LEVEL", 0, 1), knob("ATTACK", 0, 2), knob("DECAY", 0, 3)]),
    ("SNARE DRUM", [knob("TUNE", 1, 0), knob("LEVEL", 1, 1), knob("TONE", 1, 2), knob("SNAPPY", 1, 3)]),
    ("LOW TOM", [knob("TUNE", 2, 0), knob("LEVEL", 2, 1), knob("DECAY", 2, 2), None]),
    ("MID TOM", [knob("TUNE", 3, 0), knob("LEVEL", 3, 1), knob("DECAY", 3, 2), None]),
    ("HI TOM", [knob("TUNE", 4, 0), knob("LEVEL", 4, 1), knob("DECAY", 4, 2), None]),
    ("RIM SHOT  HAND CLAP", [knob("LEVEL", 5, 0), knob("LEVEL", 6, 0), None, None]),
    ("HI HAT", [None, knob("LEVEL", 7, 0), knob("CH DECAY", 7, 1), knob("OH DECAY", 7, 2)]),
    ("CYMBAL", [knob("LEVEL", 8, 0), knob("LEVEL", 9, 0), knob("CRASH  TUNE", 8, 1), knob("RIDE  TUNE", 9, 1)]),
];

/// Track picked by each step key in INSTRUMENT SELECT mode (index into `machine::TRACKS`).
const KEY_INSTRUMENT: [usize; STEPS] = [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 6, 7, 8, 9, 10];
const TRACK_NAMES: [&str; 11] = ["bd", "sd", "lt", "mt", "ht", "rs", "cp", "ch", "oh", "cr", "rd"];
const KEY_FUNCTIONS: [&str; STEPS] =
    ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "COPY", "INS", "DEL", "SAVE", "VERIFY", "LOAD"];
const INSTRUMENT_LABELS: [&[&str]; 8] = [
    &["BASS DRUM"],
    &["SNARE DRUM"],
    &["LOW TOM"],
    &["MID TOM"],
    &["HI TOM"],
    &["RIM SHOT", "HAND CLAP"],
    &["CLOSED", "OPEN", "CLOSED"],
    &["CRASH", "RIDE"],
];
/// Scale bands above the step keys: key groups and the keys carrying a note.
const SCALES: [(&[usize], &[usize]); 4] = [
    (&[6, 6, 4], &[0, 2, 4, 6, 8, 10, 12, 14]),
    (&[3, 3, 3, 3, 3, 1], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]),
    (&[8, 8], &[0, 8]),
    (&[4, 4, 4, 4], &[0, 4, 8, 12]),
];

struct SmallKey {
    id: &'static str,
    top: &'static [&'static str],
    bottom: &'static str,
    lit: bool,
}

struct KeyGroup {
    title: &'static str,
    keys: &'static [SmallKey],
    bands: &'static [(&'static [&'static str], usize)],
}

const KEY_GROUPS: [KeyGroup; 4] = [
    KeyGroup {
        title: "TRACK PLAY",
        keys: &[
            SmallKey { id: "track-1", top: &[], bottom: "1", lit: true },
            SmallKey { id: "track-2", top: &[], bottom: "2", lit: false },
            SmallKey { id: "track-3", top: &[], bottom: "3", lit: false },
            SmallKey { id: "track-4", top: &[], bottom: "4", lit: false },
        ],
        bands: &[(&["TRACK  WRITE"], 4)],
    },
    KeyGroup {
        title: "PATTERN PLAY",
        keys: &[
            SmallKey { id: "pattern-1", top: &[], bottom: "1", lit: true },
            SmallKey { id: "pattern-2", top: &[], bottom: "2", lit: false },
            SmallKey { id: "pattern-3", top: &[], bottom: "3", lit: false },
            SmallKey { id: "ext-inst", top: &[], bottom: "", lit: false },
        ],
        bands: &[(&["PATTERN  WRITE"], 3), (&["EXT", "INST"], 1)],
    },
    KeyGroup {
        title: "",
        keys: &[
            SmallKey { id: "tempo-step", top: &["TEMPO"], bottom: "STEP", lit: false },
            SmallKey { id: "tap", top: &["BACK"], bottom: "TAP", lit: false },
            SmallKey { id: "fwd", top: &["FWD"], bottom: "I", lit: true },
            SmallKey { id: "available-meas", top: &["AVAILABLE", "MEAS"], bottom: "II", lit: false },
        ],
        bands: &[(&["PATTERN WRITE", "MODE"], 2), (&["BANK"], 2)],
    },
    KeyGroup {
        title: "",
        keys: &[
            SmallKey { id: "cycle-guide", top: &["CYCLE", "/GUIDE"], bottom: "", lit: false },
            SmallKey { id: "tape-sync", top: &["TAPE", "SYNC"], bottom: "", lit: false },
        ],
        bands: &[(&["LAST", "MEAS"], 1), (&["TEMPO", "MODE"], 1)],
    },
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

    /// A knob drawn in a `size`-pixel square; `big` is the dense-scale TEMPO/VOLUME style.
    fn knob(&self, id: ElementId, size: f32, big: bool, control: Control, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let position = self.position(control);
        div()
            .id(id)
            .size(px(size))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.drag = Some(Drag { control, start_y: event.position.y, start_position: position });
                    cx.stop_propagation();
                }),
            )
            .child(canvas(|_, _, _| {}, move |bounds, _, window, _| paint_knob(bounds, big, position, window)).size_full())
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
                        .h(px(17.))
                        .mx(px(4.))
                        .bg(rgb(SLATE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(LABEL_FONT)
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ORANGE))
                        .child(*name),
                )
                .child(div().flex().flex_wrap().pt(px(6.)).pb(px(4.)).children(cells.iter().enumerate().map(|(i, cell)| {
                    div()
                        .w(px((SECTION_WIDTH - 2.0) / 2.0))
                        .h(px(68.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .children(cell.map(|(label, control)| {
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .child(label_text(label, 8.0).h(px(10.)))
                                .child(self.knob(SharedString::from(format!("knob-{index}-{i}")).into(), 56.0, false, control, cx))
                        }))
                })))
        }))
    }

    fn display(&self) -> impl IntoElement + use<> {
        let text = if self.selecting {
            format!("!{}", self.selected.map_or("ac", |t| TRACK_NAMES[t]))
        } else {
            format!("{:!>3}", self.shared.tempo().round() as u32)
        };
        let digits = |content: String, color: u32| {
            div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .font_family(SEGMENT_FONT)
                .text_size(px(32.))
                .text_color(rgb(color))
                .child(content)
        };
        div()
            .relative()
            .w(px(118.))
            .h(px(58.))
            .bg(rgb(DISPLAY))
            .child(digits("888".into(), DISPLAY_GHOST))
            .child(digits(text, DISPLAY_LIT))
    }

    fn key_group(&self, group: &'static KeyGroup, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = self.selected;
        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(div().h(px(10.)).w_full().flex().justify_center().child(label_text(group.title, 8.0)))
            .child(div().flex().children(group.keys.iter().map(|key| {
                let button = small_key(key.id.into(), key.lit).when(key.id == "tap", |b| {
                    b.on_click(cx.listener(move |this, _, _, _| {
                        if let Some(track) = selected {
                            this.shared.hit(track);
                        }
                    }))
                });
                div()
                    .w(px(SMALL_PITCH))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.))
                    .child(div().h(px(17.)).flex().flex_col().justify_end().items_center().children(key.top.iter().map(|l| label_text(l, 7.5))))
                    .child(button)
                    .child(label_text(key.bottom, 8.0).h(px(10.)))
            })))
            .child(div().flex().gap(px(4.)).children(group.bands.iter().map(|(lines, keys)| {
                div()
                    .w(px(SMALL_PITCH * *keys as f32 - 4.0))
                    .min_h(px(15.))
                    .py(px(1.))
                    .bg(rgb(BAND))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .children(lines.iter().map(|l| label_text(l, 7.5).text_color(rgb(BAND_INK))))
            })))
    }

    fn controls_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .w(px(CONTENT_WIDTH))
            .h(px(104.))
            .mt(px(26.))
            .flex()
            .items_start()
            .child(titled_column("START", 72.0, big_key("start").on_click(cx.listener(|this, _, _, cx| {
                this.shared.set_running(true);
                cx.notify();
            }))))
            .child(titled_column("STOP/CONT", 72.0, big_key("stop").on_click(cx.listener(|this, _, _, cx| {
                this.shared.set_running(false);
                cx.notify();
            }))))
            .child(div().ml(px(20.)).child(titled_column("MEAS/TEMPO", 118.0, self.display())))
            .child(
                div()
                    .ml(px(26.))
                    .mt(px(-6.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(label_text("TEMPO", 9.0))
                    .child(self.knob("tempo".into(), 88.0, true, Control::Tempo, cx))
                    .child(div().w(px(88.)).mt(px(-12.)).flex().justify_between().child(label_text("SLOW", 7.5)).child(label_text("FAST", 7.5))),
            )
            .child(div().ml(px(40.)).flex().gap(px(30.)).children(KEY_GROUPS.iter().map(|group| self.key_group(group, cx))))
            .child(div().flex_1())
            .child(
                div()
                    .w(px(80.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(div().flex().flex_col().items_center().child(label_text("CARTRIDGE", 9.0)).child(label_text("/ENTER", 9.0)))
                    .child(
                        big_key("enter")
                            .bg(rgb(0xece6d3))
                            .flex()
                            .justify_center()
                            .pt(px(7.))
                            .child(div().w(px(14.)).h(px(6.)).rounded_sm().bg(rgb(LED_DARK)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.selecting {
                                    this.selected = None;
                                    this.selecting = false;
                                    cx.notify();
                                }
                            })),
                    )
                    .child(label_text("TOTAL ACCENT", 8.0)),
            )
            .child(
                div()
                    .ml(px(34.))
                    .mt(px(-6.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(label_text("VOLUME", 9.0))
                    .child(self.knob("volume".into(), 92.0, true, Control::Volume, cx))
                    .child(div().w(px(92.)).mt(px(-12.)).flex().justify_between().child(label_text("MIN", 7.5)).child(label_text("MAX", 7.5))),
            )
    }

    fn function_box(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let selected = self.selected;
        let entry = |button: Stateful<Div>, lines: &'static [&'static str]| {
            div()
                .w(px(45.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .child(button)
                .child(div().flex().flex_col().items_center().children(lines.iter().map(|l| label_text(l, 7.5))))
        };
        div()
            .w(px(98.))
            .h(px(214.))
            .border_1()
            .border_color(rgb(SLATE))
            .pt(px(18.))
            .px(px(3.))
            .flex()
            .flex_wrap()
            .gap_y(px(10.))
            .child(entry(small_key("last-step".into(), false), &["LAST STEP"]))
            .child(entry(small_key("scale".into(), false), &["SCALE"]))
            .child(entry(small_key("shuffle".into(), false), &["SHUFFLE", "/FLAM"]))
            .child(entry(
                small_key("clear".into(), false).on_click(cx.listener(move |this, _, _, cx| {
                    match selected {
                        Some(track) => this.shared.clear_track(track),
                        None => this.shared.clear_accents(),
                    }
                    cx.notify();
                })),
                &["CLEAR"],
            ))
            .child(entry(
                small_key("instrument-select".into(), false)
                    .when(self.selecting, |k| k.border_2().border_color(rgb(BAND)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selecting = !this.selecting;
                        cx.notify();
                    })),
                &["INSTRUMENT", "SELECT"],
            ))
            .child(
                div()
                    .w(px(45.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(small_key("shift".into(), false))
                    .child(div().px(px(3.)).bg(rgb(BAND)).child(label_text("SHIFT", 7.5).text_color(rgb(BAND_INK)))),
            )
    }

    fn scale_bands(&self) -> impl IntoElement + use<> {
        div().flex().flex_col().children(SCALES.iter().enumerate().map(|(row, (groups, notes))| {
            let mut start = 0;
            let segments: Vec<_> = groups
                .iter()
                .map(|&keys| {
                    let first = start;
                    start += keys;
                    let notes: Vec<usize> = notes.iter().filter(|&&k| k >= first && k < first + keys).map(|k| k - first).collect();
                    div()
                        .w(px(STEP_PITCH * keys as f32 - 3.0))
                        .h(px(16.))
                        .bg(rgb(SLATE))
                        .child(canvas(|_, _, _| {}, move |bounds, _, window, _| paint_band_marks(bounds, &notes, window)).size_full())
                })
                .collect();
            div()
                .relative()
                .h(px(16.))
                .mb(px(6.))
                .flex()
                .gap(px(3.))
                .child(
                    div()
                        .absolute()
                        .left(px(-11.))
                        .top(px(4.5))
                        .size(px(7.))
                        .rounded_full()
                        .bg(rgb(if row == 0 { LED_RED } else { 0x24161a })),
                )
                .children(segments)
        }))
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
            .w(px(STEP_PITCH))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(3.))
            .child(label_text(&(step + 1).to_string(), 11.0))
            .child(
                div()
                    .id(SharedString::from(format!("step-{step}")))
                    .w(px(53.))
                    .h(px(53.))
                    .rounded_sm()
                    .bg(rgb(KEY))
                    .border_1()
                    .border_color(rgb(KEY_EDGE))
                    .border_b(px(6.))
                    .flex()
                    .justify_center()
                    .pt(px(6.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.selecting {
                            this.selected = Some(KEY_INSTRUMENT[step]);
                            this.selecting = false;
                        } else {
                            match this.selected {
                                Some(track) => this.shared.toggle_step(track, step),
                                None => this.shared.toggle_accent(step),
                            }
                        }
                        cx.notify();
                    }))
                    .child(div().w(px(15.)).h(px(6.)).rounded_sm().bg(rgb(if lit { LED_RED } else { LED_DARK }))),
            )
    }

    fn sequencer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let keys_width = STEP_PITCH * STEPS as f32;
        let selected = self.selected;
        div()
            .w(px(CONTENT_WIDTH))
            .mt(px(8.))
            .flex()
            .gap(px(14.))
            .child(self.function_box(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(self.scale_bands())
                    .child(div().mt(px(2.)).flex().children((0..STEPS).map(|step| self.step_key(step, cx))))
                    .child(div().w(px(keys_width)).h(px(16.)).mt(px(6.)).bg(rgb(SLATE)).flex().children(KEY_FUNCTIONS.map(|label| {
                        div()
                            .w(px(STEP_PITCH))
                            .flex()
                            .justify_center()
                            .items_center()
                            .font_family(LABEL_FONT)
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xf2f0ea))
                            .child(label)
                    })))
                    .child(div().mt(px(5.)).flex().children(INSTRUMENT_LABELS.iter().enumerate().map(|(group, names)| {
                        let here = selected.is_some_and(|t| KEY_INSTRUMENT[group * 2] == t || KEY_INSTRUMENT[group * 2 + 1] == t);
                        let color = if here { SELECTED } else { 0x6a7080 };
                        div().w(px(STEP_PITCH * 2.0)).px(px(5.)).child(
                            div()
                                .h(px(17.))
                                .border_1()
                                .border_color(rgb(color))
                                .rounded(px(3.))
                                .flex()
                                .items_center()
                                .justify_around()
                                .children(names.iter().map(|n| label_text(n, 9.5).when(here, |l| l.text_color(rgb(SELECTED))))),
                        )
                    }))),
            )
    }
}

fn label_text(text: &str, size: f32) -> Div {
    div()
        .font_family(LABEL_FONT)
        .text_size(px(size))
        .line_height(px(size * 1.15))
        .whitespace_nowrap()
        .text_color(rgb(INK))
        .child(text.to_string())
}

fn titled_column(title: &'static str, width: f32, content: impl IntoElement) -> impl IntoElement {
    div().w(px(width)).flex().flex_col().items_center().gap(px(6.)).child(label_text(title, 9.0)).child(content)
}

fn big_key(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(54.))
        .h(px(54.))
        .rounded_sm()
        .bg(rgb(BIG_KEY))
        .border_1()
        .border_color(rgb(0xc9c1aa))
        .border_b(px(5.))
        .cursor_pointer()
}

fn small_key(id: SharedString, lit: bool) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(23.))
        .rounded_sm()
        .bg(rgb(SMALL_KEY))
        .border_1()
        .border_color(rgb(SMALL_KEY_EDGE))
        .border_b(px(3.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(div().w(px(9.)).h(px(5.)).rounded_sm().bg(rgb(if lit { LED_ORANGE } else { LED_DIM })))
}

fn stroke(window: &mut Window, width: f32, color: u32, from: Point<Pixels>, to: Point<Pixels>) {
    let mut path = PathBuilder::stroke(px(width));
    path.move_to(from);
    path.line_to(to);
    if let Ok(path) = path.build() {
        window.paint_path(path, Hsla::from(rgb(color)));
    }
}

fn ellipse(window: &mut Window, center: Point<Pixels>, rx: f32, ry: f32, color: u32) {
    let mut path = PathBuilder::fill();
    let points: Vec<_> = (0..64)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 64.0;
            point(center.x + px(rx * a.cos()), center.y + px(ry * a.sin()))
        })
        .collect();
    path.add_polygon(&points, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, Hsla::from(rgb(color)));
    }
}

/// Knurled knob with an orange pointer and a scale of ticks, -135° to +135° from straight up.
/// Geometry is in the design canvas's units: 60 across for small knobs, 104 for TEMPO and VOLUME.
fn paint_knob(bounds: Bounds<Pixels>, big: bool, position: f32, window: &mut Window) {
    let center = bounds.center();
    let unit = f32::from(bounds.size.width) / if big { 104.0 } else { 60.0 };
    let polar = |r: f32, degrees: f32| {
        let a = degrees.to_radians();
        point(center.x + px(r * unit * a.sin()), center.y - px(r * unit * a.cos()))
    };
    let (ticks, inner, outer, skirt, face) = if big { (41, 36.0, 43.0, 30.0, 24.0) } else { (7, 21.0, 26.0, 17.0, 13.0) };
    for i in 0..ticks {
        let angle = -135.0 + 270.0 * i as f32 / (ticks - 1) as f32;
        let reach = if big && i % 5 == 0 { outer + 3.0 } else { outer };
        stroke(window, if big { 0.8 } else { 1.0 }, INK, polar(inner, angle), polar(reach, angle));
    }
    ellipse(window, center, (skirt + 1.5) * unit, (skirt + 1.5) * unit, KNOB_KNURL);
    for i in 0..72 {
        let angle = i as f32 * 5.0;
        stroke(window, 1.2, KNOB_SKIRT, polar(skirt - 1.5, angle), polar(skirt + 1.6, angle));
    }
    ellipse(window, center, (skirt - 1.5) * unit, (skirt - 1.5) * unit, KNOB_SKIRT);
    ellipse(window, center, face * unit, face * unit, KNOB_FACE);
    let angle = -135.0 + 270.0 * position;
    stroke(window, if big { 3.0 } else { 2.0 }, POINTER, polar(if big { 6.0 } else { 3.0 }, angle), polar(skirt, angle));
}

/// Bracket line and eighth-note marks inside one scale band segment.
fn paint_band_marks(bounds: Bounds<Pixels>, notes: &[usize], window: &mut Window) {
    let origin = bounds.origin;
    let width = f32::from(bounds.size.width);
    let at = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
    stroke(window, 1.0, BRACKET, at(12.0, 9.0), at(width - 6.0, 9.0));
    stroke(window, 1.0, BRACKET, at(width - 6.0, 9.0), at(width - 6.0, 12.0));
    for &note in notes {
        let x = note as f32 * STEP_PITCH + 26.0;
        ellipse(window, at(x, 11.5), 2.6, 1.9, NOTE);
        stroke(window, 1.0, NOTE, at(x + 2.4, 11.5), at(x + 2.4, 3.0));
        stroke(window, 1.0, NOTE, at(x + 2.4, 3.0), at(x + 5.5, 6.5));
    }
}

impl Render for Panel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .bg(rgb(BODY))
            .border_l(px(20.))
            .border_r(px(20.))
            .border_b(px(12.))
            .border_color(rgb(CHEEK))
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
                    .w(px(CONTENT_WIDTH))
                    .h(px(260.))
                    .pb(px(18.))
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(div().font_family(LOGO_FONT).text_size(px(78.)).line_height(px(64.)).text_color(rgb(LOGO)).child("TR-909"))
                    .child(div().font_family(LOGO_FONT).text_size(px(33.)).line_height(px(33.)).text_color(rgb(LOGO)).child("RHYTHM COMPOSER")),
            )
            .child(self.knob_strip(cx))
            .child(self.controls_row(cx))
            .child(self.sequencer(cx))
    }
}
