//! Pointer handling on the panel image, letterboxed in a window of any size.

use std::time::{Duration, Instant};

use tr909::machine::{Mode, Shared, TEMPO_RANGE};

use crate::operation::{Key, Operator};
use crate::view3d::camera::Camera;
use crate::view3d::layout::{self, Hit, IMAGE_HEIGHT, IMAGE_WIDTH, KEYS, KnobTarget};

/// Pixels of vertical drag for a full knob turn.
const DRAG_PIXELS: f32 = 160.0;
const HINT_DELAY: Duration = Duration::from_millis(500);
/// Room the tallest hint needs, in window pixels.
const HINT_ROOM: f32 = 180.0;

/// Where the letterboxed image sits in the window: left, top and scale.
pub fn placement(width: f32, height: f32) -> (f32, f32, f32) {
    let scale = (width / IMAGE_WIDTH as f32).min(height / IMAGE_HEIGHT as f32);
    ((width - IMAGE_WIDTH as f32 * scale) * 0.5, (height - IMAGE_HEIGHT as f32 * scale) * 0.5, scale)
}

/// The control under a window position, honouring the image's letterboxing.
pub fn hit(camera: &Camera, (x, y): (f32, f32), (width, height): (f32, f32)) -> Option<Hit> {
    let (left, top, scale) = placement(width, height);
    if scale <= 0.0 {
        return None;
    }
    let x = (x - left) / scale;
    let y = (y - top) / scale;
    if x < 0.0 || y < 0.0 || x > IMAGE_WIDTH as f32 || y > IMAGE_HEIGHT as f32 {
        return None;
    }
    layout::hit_test(&camera.ray(x, y))
}

pub fn knob_position(shared: &Shared, target: KnobTarget) -> f32 {
    match target {
        KnobTarget::Voice(section, knob) => shared.knob(section, knob),
        KnobTarget::TotalAccent => shared.total_accent(),
        KnobTarget::Tempo => (shared.tempo() - TEMPO_RANGE.0) / (TEMPO_RANGE.1 - TEMPO_RANGE.0),
        KnobTarget::Volume => shared.volume(),
    }
}

pub fn set_knob(shared: &Shared, target: KnobTarget, position: f32) {
    match target {
        KnobTarget::Voice(section, knob) => shared.set_knob(section, knob, position),
        KnobTarget::TotalAccent => shared.set_total_accent(position),
        KnobTarget::Tempo => shared.set_tempo(TEMPO_RANGE.0 + position * (TEMPO_RANGE.1 - TEMPO_RANGE.0)),
        KnobTarget::Volume => shared.set_volume(position),
    }
}

/// A knob held by the pointer.
pub struct Drag {
    pub target: KnobTarget,
    pub start_y: f32,
    pub start_position: f32,
}

impl Drag {
    /// The knob's position once the pointer is at `y`.
    pub fn position(&self, y: f32) -> f32 {
        (self.start_position + (self.start_y - y) / DRAG_PIXELS).clamp(0.0, 1.0)
    }
}

/// The machine held by the pointer, at its last position.
pub struct Orbit(pub (f32, f32));

impl Orbit {
    pub fn moved(&mut self, camera: &mut Camera, position: (f32, f32), viewport: (f32, f32)) {
        let (_, _, scale) = placement(viewport.0, viewport.1);
        camera.orbit((position.0 - self.0.0) / scale, (position.1 - self.0.1) / scale);
        self.0 = position;
    }
}

/// The key under the pointer, and since when.
#[derive(Default)]
pub struct Hover(Option<(usize, Instant)>);

impl Hover {
    pub fn moved(&mut self, hit: Option<Hit>) {
        let key = match hit {
            Some(Hit::Key(index)) => Some(index),
            _ => None,
        };
        if key != self.0.map(|(index, _)| index) {
            self.0 = key.map(|index| (index, Instant::now()));
        }
    }
}

pub struct Hint {
    pub title: &'static str,
    pub text: &'static str,
    pub sustain: Option<&'static str>,
    /// Middle of the key's edge the hint opens from, in window pixels.
    pub anchor: (f32, f32),
    /// Whether the hint opens above the key, or under it for lack of room.
    pub above: bool,
}

/// The hint of the key under the pointer, or else of the one held down.
pub fn hint(camera: &Camera, hover: &Hover, operator: &Operator, (width, height): (f32, f32)) -> Option<Hint> {
    let hovered = hover.0.filter(|(_, since)| since.elapsed() >= HINT_DELAY).map(|(index, _)| KEYS[index].key);
    let hint = |key| key_hint(key, operator.mode(), &operator.shared);
    // A main key completes the combination of the held key, whose hint then matters more.
    let held = operator.held();
    let key = hovered.filter(|&key| hint(key).is_some() && !(held.is_some() && matches!(key, Key::Main(_)))).or(held)?;
    let (title, text) = hint(key)?;
    let spec = KEYS.iter().find(|spec| spec.key == key)?;
    let (left, top, scale) = placement(width, height);
    let corners = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)]
        .map(|(x, z)| camera.project([spec.center.0 + x * spec.width, spec.height, spec.center.1 + z * spec.depth]));
    let x = corners.iter().map(|corner| corner.0).sum::<f32>() / 4.0;
    let key_top = top + corners.iter().map(|corner| corner.1).fold(f32::INFINITY, f32::min) * scale;
    let key_bottom = top + corners.iter().map(|corner| corner.1).fold(f32::NEG_INFINITY, f32::max) * scale;
    let above = key_top >= HINT_ROOM;
    let anchor = (left + x * scale, if above { key_top } else { key_bottom });
    let sustain = (!matches!(key, Key::Pattern(_) | Key::Main(_) | Key::TapeSync))
        .then_some("Click: stays down for one combination.\nHold keyboard Shift and click: stays down until you release it.");
    Some(Hint { title, text, sustain, anchor, above })
}

/// Title and next step for the keys whose effect depends on another key or on the mode.
fn key_hint(key: Key, mode: Mode, shared: &Shared) -> Option<(&'static str, &'static str)> {
    Some(match key {
        Key::Shift => ("SHIFT", "Then click a TRACK or PATTERN key to write it, or a key with an orange label."),
        Key::Clear => ("CLEAR", "In PATTERN WRITE, then click 1–16: clears that pattern when stopped, that instrument when running."),
        Key::LastStep => ("LAST STEP", "In PATTERN WRITE, then click 1–16 to set the last step."),
        Key::ShuffleFlam => {
            ("SHUFFLE / FLAM", "In PATTERN WRITE, then click 1–7 for the shuffle or 8–16 for the flam. In TRACK PLAY, 1–16 set the MIDI channel.")
        }
        Key::InstrumentSelect => (
            "INSTRUMENT SELECT",
            "Then click 1–16 to pick the instrument, or ENTER for total accent. With keyboard Shift held, click 13 and 14 for the open hi-hat, or both keys of a drum for flams.",
        ),
        Key::TempoStep => ("TEMPO", "In a track mode, then click ENTER to store the tempo in the track, or a TRACK key to recall it."),
        Key::TapeSync if shared.is_hosted() => (
            "TEMPO MODE",
            if shared.follows_host() {
                "The sequencer follows your DAW. Click SHIFT, then this key, to run it with START at the panel's own TEMPO."
            } else {
                "The sequencer runs with START, on its own. Click SHIFT, then this key, to follow your DAW."
            },
        ),
        Key::Pattern(_) => (
            "PATTERN",
            "Click to play. To edit steps, click SHIFT, then this key. Hold keyboard Shift and click two of the keys 1–16 to select all the patterns between them.",
        ),
        Key::Main(_) if mode == Mode::PatternPlay => {
            ("PATTERN PLAY", "These keys pick the pattern to play. To edit its steps, click SHIFT, then the lit PATTERN key, with the machine running.")
        }
        Key::Main(_) if mode == Mode::PatternWrite && !shared.running() => (
            "PATTERN WRITE",
            if shared.follows_host() {
                "Stopped, these keys pick the pattern to write. Start your DAW to edit its steps."
            } else {
                "Stopped, these keys pick the pattern to write. Click START to edit its steps."
            },
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_click_lands_on_the_key_drawn_under_it_in_a_letterboxed_window() {
        let select = KEYS.iter().position(|spec| spec.key == Key::InstrumentSelect).unwrap();
        // At 2560×1440 the image is 2304×1440, 128 px from the left edge.
        let position = (128.0 + 176.0 * 1.6, 737.0 * 1.6);

        assert_eq!(hit(&Camera::default(), position, (2560.0, 1440.0)), Some(Hit::Key(select)));
    }

    #[test]
    fn a_hint_opens_under_its_key_when_a_small_window_has_no_room_above() {
        let mut operator = Operator::new(Arc::new(Shared::default()));
        operator.press(Key::InstrumentSelect, false);
        let mut from_behind = Camera::default();
        from_behind.orbit(std::f32::consts::PI / 0.006, 0.0);
        let above = |camera: &Camera| hint(camera, &Hover::default(), &operator, (960.0, 600.0)).unwrap().above;

        assert_eq!((above(&Camera::default()), above(&from_behind)), (true, false));
    }
}
