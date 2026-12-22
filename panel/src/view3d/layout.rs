//! Where every control sits on the real-sized panel, in world units (one unit is one design pixel).

use std::sync::LazyLock;

use super::camera::Ray;
use crate::operation::Key;

/// Seen from above, the image shows this much of the table, at 1440×900 logical pixels.
pub const WORLD_WIDTH: f32 = 1536.0;
pub const IMAGE_WIDTH: u32 = 1440;
pub const IMAGE_HEIGHT: u32 = 900;

/// Top-left of the printed content, matching the 1210×767 design canvas.
pub const X0: f32 = -605.0;
pub const Z0: f32 = -384.0;
pub const CONTENT_WIDTH: f32 = 1210.0;

/// Half sizes of the painted top panel, between the side panels.
pub const PANEL_HALF_W: f32 = 676.0;
pub const PANEL_HALF_D: f32 = 420.0;
pub const DEVICE_HALF_W: f32 = 702.0;
/// How far the side panels rise above the top panel.
pub const SIDE_LIP: f32 = 3.0;

/// The case measures 486 × 105 × 300 mm (service notes p.1); its proportions come from the photos there.
/// The top panel is the plane y = 0, so the table slopes away under it.
pub const UNITS_PER_MM: f32 = 2.0 * DEVICE_HALF_W / 486.0;
pub const PANEL_SLOPE: f32 = 0.1937;
const REAR_HEIGHT: f32 = 99.0;
pub const FEET_HEIGHT: f32 = 6.0;
/// Height of the jack plate, square to the top panel.
pub const REAR_PLATE: f32 = 74.0 * UNITS_PER_MM;

/// From the table's (front, up) to the top panel's (z, y).
pub fn from_table(front: f32, up: f32) -> (f32, f32) {
    let (sin, cos) = PANEL_SLOPE.sin_cos();
    (front * cos - up * sin, front * sin + up * cos)
}

/// The (z, y) of a point given in millimetres in front of the rear top edge and above the base.
pub fn from_base(forward: f32, height: f32) -> (f32, f32) {
    let (z, y) = from_table(forward, height - REAR_HEIGHT);
    (UNITS_PER_MM * z - PANEL_HALF_D, UNITS_PER_MM * y)
}

/// The case seen from the side, as (z, y): rear top edge, front top edge, foot of the front face, front and
/// rear ends of the base, foot of the jack plate.
pub fn profile() -> [(f32, f32); 6] {
    [
        (-PANEL_HALF_D, 0.0),
        (PANEL_HALF_D, 0.0),
        from_base(285.4, 18.0),
        from_base(276.0, 0.0),
        from_base(4.0, 0.0),
        (-PANEL_HALF_D, -REAR_PLATE),
    ]
}

/// A connector on the jack plate, in units from its top left corner seen from behind.
pub const MASTER_JACKS: [(&str, f32); 2] = [("R(MONO)", 234.0), ("L", 285.0)];
pub const MULTI_JACKS: [(&str, f32); 10] = [
    ("RIDE", 350.0),
    ("CRASH", 402.0),
    ("HI HAT", 459.5),
    ("CLAP", 512.0),
    ("RIM SHOT", 569.0),
    ("HI TOM", 619.5),
    ("MID TOM", 674.0),
    ("LOW TOM", 725.5),
    ("SNARE", 780.5),
    ("BASS DRUM", 832.0),
];
pub const CONTROL_JACKS: [f32; 4] = [347.5, 400.0, 478.5, 531.0];
pub const DIN_SOCKETS: [f32; 4] = [252.0, 618.0, 712.5, 809.0];
pub const JACK_ROW: f32 = 91.5;
pub const CONTROL_ROW: f32 = 171.0;
pub const DIN_ROW: f32 = 162.5;

pub const STEP_PITCH: f32 = 68.0;
pub const SECTION_WIDTH: f32 = 134.0;
pub const SMALL_PITCH: f32 = 35.0;

pub fn at(x: f32, z: f32) -> (f32, f32) {
    (X0 + x, Z0 + z)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnobTarget {
    Voice(usize, usize),
    TotalAccent,
    Tempo,
    Volume,
}

pub type KnobCell = Option<(&'static str, KnobTarget)>;

pub const fn knob(label: &'static str, section: usize, index: usize) -> KnobCell {
    Some((label, KnobTarget::Voice(section, index)))
}

pub const STRIP: [(&str, [KnobCell; 4]); 9] = [
    ("TOTAL ACCENT", [None, None, Some(("", KnobTarget::TotalAccent)), None]),
    ("BASS DRUM", [knob("TUNE", 0, 0), knob("LEVEL", 0, 1), knob("ATTACK", 0, 2), knob("DECAY", 0, 3)]),
    ("SNARE DRUM", [knob("TUNE", 1, 0), knob("LEVEL", 1, 1), knob("TONE", 1, 2), knob("SNAPPY", 1, 3)]),
    ("LOW TOM", [knob("TUNE", 2, 0), knob("LEVEL", 2, 1), knob("DECAY", 2, 2), None]),
    ("MID TOM", [knob("TUNE", 3, 0), knob("LEVEL", 3, 1), knob("DECAY", 3, 2), None]),
    ("HI TOM", [knob("TUNE", 4, 0), knob("LEVEL", 4, 1), knob("DECAY", 4, 2), None]),
    ("RIM SHOT  HAND CLAP", [knob("LEVEL", 5, 0), knob("LEVEL", 6, 0), None, None]),
    ("HI HAT", [None, knob("LEVEL", 7, 0), knob("CH DECAY", 7, 1), knob("OH DECAY", 7, 2)]),
    ("CYMBAL", [knob("LEVEL", 8, 0), knob("LEVEL", 9, 0), knob("CRASH  TUNE", 8, 1), knob("RIDE  TUNE", 9, 1)]),
];

#[derive(Clone, Copy, Debug)]
pub struct KnobSpec {
    pub target: KnobTarget,
    pub center: (f32, f32),
    pub big: bool,
}

/// The strip's knobs in reading order, then TEMPO and VOLUME.
pub static KNOBS: LazyLock<Vec<KnobSpec>> = LazyLock::new(|| {
    let mut knobs = Vec::new();
    for (section, (_, cells)) in STRIP.iter().enumerate() {
        for (cell, entry) in cells.iter().enumerate() {
            if let Some((_, target)) = entry {
                let column = cell % 2;
                let row = cell / 2;
                let center = at(134.0 * section as f32 + 34.0 + 66.0 * column as f32, 321.0 + 68.0 * row as f32);
                knobs.push(KnobSpec { target: *target, center, big: false });
            }
        }
    }
    knobs.push(KnobSpec { target: KnobTarget::Tempo, center: at(352.0, 497.3), big: true });
    knobs.push(KnobSpec { target: KnobTarget::Volume, center: at(1168.0, 499.35), big: true });
    knobs
});

pub fn knob_radius(big: bool) -> f32 {
    if big { 34.0 } else { 18.5 }
}

pub fn knob_height(big: bool) -> f32 {
    if big { 27.0 } else { 21.0 }
}

pub fn knob_tick_count(big: bool) -> usize {
    if big { 41 } else { 7 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Step,
    Big,
    Small,
}

#[derive(Clone, Copy, Debug)]
pub struct LedSpec {
    pub offset: (f32, f32),
    pub width: f32,
    pub depth: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct KeySpec {
    pub key: Key,
    pub center: (f32, f32),
    pub kind: KeyKind,
    pub width: f32,
    pub depth: f32,
    pub height: f32,
    pub led: Option<LedSpec>,
}

pub struct SmallKeyDesc {
    pub top: &'static [&'static str],
    pub bottom: &'static str,
    pub key: Key,
}

pub struct KeyGroup {
    pub title: &'static str,
    pub keys: &'static [SmallKeyDesc],
    pub bands: &'static [(&'static [&'static str], usize)],
}

pub const KEY_GROUPS: [KeyGroup; 4] = [
    KeyGroup {
        title: "TRACK PLAY",
        keys: &[
            SmallKeyDesc { top: &[], bottom: "1", key: Key::Track(0) },
            SmallKeyDesc { top: &[], bottom: "2", key: Key::Track(1) },
            SmallKeyDesc { top: &[], bottom: "3", key: Key::Track(2) },
            SmallKeyDesc { top: &[], bottom: "4", key: Key::Track(3) },
        ],
        bands: &[(&["TRACK  WRITE"], 4)],
    },
    KeyGroup {
        title: "PATTERN PLAY",
        keys: &[
            SmallKeyDesc { top: &[], bottom: "1", key: Key::Pattern(0) },
            SmallKeyDesc { top: &[], bottom: "2", key: Key::Pattern(1) },
            SmallKeyDesc { top: &[], bottom: "3", key: Key::Pattern(2) },
            SmallKeyDesc { top: &[], bottom: "", key: Key::ExtInst },
        ],
        bands: &[(&["PATTERN  WRITE"], 3), (&["EXT", "INST"], 1)],
    },
    KeyGroup {
        title: "",
        keys: &[
            SmallKeyDesc { top: &["TEMPO"], bottom: "STEP", key: Key::TempoStep },
            SmallKeyDesc { top: &["BACK"], bottom: "TAP", key: Key::BackTap },
            SmallKeyDesc { top: &["FWD"], bottom: "I", key: Key::FwdBankI },
            SmallKeyDesc { top: &["AVAILABLE", "MEAS"], bottom: "II", key: Key::AvailableBankII },
        ],
        bands: &[(&["PATTERN WRITE", "MODE"], 2), (&["BANK"], 2)],
    },
    KeyGroup {
        title: "",
        keys: &[
            SmallKeyDesc { top: &["CYCLE", "/GUIDE"], bottom: "", key: Key::CycleGuide },
            SmallKeyDesc { top: &["TAPE", "SYNC"], bottom: "", key: Key::TapeSync },
        ],
        bands: &[(&["LAST", "MEAS"], 1), (&["TEMPO", "MODE"], 1)],
    },
];

pub const KEY_GROUP_X: [f32; 4] = [436.0, 606.0, 776.0, 946.0];
/// Top of the small keys under each key group's caption, before the 3 px gap.
const GROUP_KEY_TOP: f32 = 479.0;

pub const FUNCTION_BOX: (f32, f32, f32, f32) = (0.0, 561.0, 98.0, 214.0);
pub const FUNCTION_LABELS: [(&str, [&str; 2]); 6] = [
    ("last", ["LAST STEP", ""]),
    ("scale", ["SCALE", ""]),
    ("shuffle", ["SHUFFLE", "/FLAM"]),
    ("clear", ["CLEAR", ""]),
    ("select", ["INSTRUMENT", "SELECT"]),
    ("shift", ["SHIFT", ""]),
];
const FUNCTION_KEYS: [Key; 6] = [Key::LastStep, Key::Scale, Key::ShuffleFlam, Key::Clear, Key::InstrumentSelect, Key::Shift];
/// Centre of each of the function-box keys, row by row.
pub const FUNCTION_KEY_CENTERS: [(f32, f32); 6] = [
    (26.5, 590.5),
    (71.5, 590.5),
    (26.5, 636.125),
    (71.5, 636.125),
    (26.5, 690.375),
    (71.5, 690.375),
];

pub const SCALE_BANDS_TOP: f32 = 561.0;
pub const SCALE_BAND_HEIGHT: f32 = 22.0;
pub const SCALE_BAND_WIDTH: f32 = 16.0;
pub const STEP_KEY_CENTER_Z: f32 = 693.0;

/// Scale band layout: the scale, its group lengths and the keys that carry a note, top to bottom.
pub const SCALES: [(tr909::memory::Scale, &[usize], &[usize]); 4] = [
    (tr909::memory::Scale::SixteenthTriplet, &[6, 6, 4], &[0, 2, 4, 6, 8, 10, 12, 14]),
    (tr909::memory::Scale::EighthTriplet, &[3, 3, 3, 3, 3, 1], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]),
    (tr909::memory::Scale::ThirtySecond, &[8, 8], &[0, 8]),
    (tr909::memory::Scale::Sixteenth, &[4, 4, 4, 4], &[0, 4, 8, 12]),
];
pub const KEY_FUNCTIONS: [&str; 16] =
    ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "COPY", "INS", "DEL", "SAVE", "VERIFY", "LOAD"];
pub const INSTRUMENT_LABELS: [&[&str]; 8] = [
    &["BASS DRUM"],
    &["SNARE DRUM"],
    &["LOW TOM"],
    &["MID TOM"],
    &["HI TOM"],
    &["RIM SHOT", "HAND CLAP"],
    &["CLOSED", "OPEN", "CLOSED"],
    &["CRASH", "RIDE"],
];

pub fn scale_led_center(row: usize) -> (f32, f32) {
    at(104.5, SCALE_BANDS_TOP + 8.0 + SCALE_BAND_HEIGHT * row as f32)
}

pub fn step_key_center(index: usize) -> (f32, f32) {
    at(146.0 + STEP_PITCH * index as f32, STEP_KEY_CENTER_Z)
}

/// Every physical key in geometry/state order: 16 step keys, START, STOP, ENTER, the six
/// function-box keys and the fourteen key-group keys.
pub static KEYS: LazyLock<Vec<KeySpec>> = LazyLock::new(|| {
    let mut keys = Vec::new();
    let step_led = Some(LedSpec { offset: (0.0, -16.5), width: 15.0, depth: 6.2 });
    for step in 0..16 {
        keys.push(KeySpec {
            key: Key::Main(step),
            center: step_key_center(step),
            kind: KeyKind::Step,
            width: 53.0,
            depth: 53.0,
            height: 10.0,
            led: step_led,
        });
    }
    for (key, center, led) in [
        (Key::Start, at(36.0, 492.4), None),
        (Key::StopCont, at(108.0, 492.4), None),
        (Key::Enter, at(1058.0, 500.7), Some(LedSpec { offset: (0.0, -16.0), width: 14.0, depth: 6.0 })),
    ] {
        keys.push(KeySpec {
            key,
            center,
            kind: KeyKind::Big,
            width: 54.0,
            depth: 54.0,
            height: 11.0,
            led,
        });
    }
    for (index, &(x, z)) in FUNCTION_KEY_CENTERS.iter().enumerate() {
        keys.push(KeySpec {
            key: FUNCTION_KEYS[index],
            center: at(x, z),
            kind: KeyKind::Small,
            width: 23.0,
            depth: 23.0,
            height: 6.0,
            led: Some(LedSpec { offset: (0.0, 0.0), width: 9.0, depth: 4.6 }),
        });
    }
    for (group, description) in KEY_GROUPS.iter().enumerate() {
        for (column, key) in description.keys.iter().enumerate() {
            keys.push(KeySpec {
                key: key.key,
                center: at(KEY_GROUP_X[group] + 17.5 + SMALL_PITCH * column as f32, GROUP_KEY_TOP + 11.5),
                kind: KeyKind::Small,
                width: 23.0,
                depth: 23.0,
                height: 6.0,
                led: Some(LedSpec { offset: (0.0, 0.0), width: 9.0, depth: 4.6 }),
            });
        }
    }
    keys
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Knob(usize),
    Key(usize),
}

/// Span of a ray inside `min..max` along one axis, as distances from its origin.
fn slab(origin: f32, direction: f32, min: f32, max: f32) -> (f32, f32) {
    if direction == 0.0 {
        return if (min..=max).contains(&origin) { (f32::NEG_INFINITY, f32::INFINITY) } else { (f32::INFINITY, f32::NEG_INFINITY) };
    }
    let (a, b) = ((min - origin) / direction, (max - origin) / direction);
    (a.min(b), a.max(b))
}

/// Distance at which a ray enters a key's box or a knob's cylinder.
fn enter(spans: impl IntoIterator<Item = (f32, f32)>) -> Option<f32> {
    let (near, far) = spans.into_iter().fold((f32::NEG_INFINITY, f32::INFINITY), |(near, far), span| (near.max(span.0), far.min(span.1)));
    (near <= far).then_some(near)
}

fn enter_key(ray: &Ray, key: &KeySpec) -> Option<f32> {
    let (half_w, half_d) = (key.width * 0.5 + 1.0, key.depth * 0.5 + 1.0);
    enter([
        slab(ray.origin[0], ray.direction[0], key.center.0 - half_w, key.center.0 + half_w),
        slab(ray.origin[1], ray.direction[1], 0.0, key.height),
        slab(ray.origin[2], ray.direction[2], key.center.1 - half_d, key.center.1 + half_d),
    ])
}

fn enter_knob(ray: &Ray, knob: &KnobSpec) -> Option<f32> {
    let radius = knob_radius(knob.big) + 5.0;
    let (x, z) = (ray.origin[0] - knob.center.0, ray.origin[2] - knob.center.1);
    let (dx, dz) = (ray.direction[0], ray.direction[2]);
    let a = dx * dx + dz * dz;
    let c = x * x + z * z - radius * radius;
    let around = if a == 0.0 {
        (c <= 0.0).then_some((f32::NEG_INFINITY, f32::INFINITY))?
    } else {
        let b = x * dx + z * dz;
        let root = b * b - a * c;
        (root >= 0.0).then(|| ((-b - root.sqrt()) / a, (-b + root.sqrt()) / a))?
    };
    enter([around, slab(ray.origin[1], ray.direction[1], 0.0, knob_height(knob.big))])
}

/// The first control a ray meets.
pub fn hit_test(ray: &Ray) -> Option<Hit> {
    let keys = KEYS.iter().enumerate().filter_map(|(index, key)| Some((enter_key(ray, key)?, Hit::Key(index))));
    let knobs = KNOBS.iter().enumerate().filter_map(|(index, knob)| Some((enter_knob(ray, knob)?, Hit::Knob(index))));
    keys.chain(knobs).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, hit)| hit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view3d::camera::Camera;

    fn assert_every_control_is_hit_where_it_is_drawn(camera: Camera) {
        for (index, knob) in KNOBS.iter().enumerate() {
            let (x, y) = camera.project([knob.center.0, knob_height(knob.big), knob.center.1]);
            assert_eq!(hit_test(&camera.ray(x, y)), Some(Hit::Knob(index)), "knob {:?}", knob.target);
        }
        for (index, key) in KEYS.iter().enumerate() {
            let (x, y) = camera.project([key.center.0, key.height, key.center.1]);
            assert_eq!(hit_test(&camera.ray(x, y)), Some(Hit::Key(index)), "key {:?}", key.key);
        }
    }

    #[test]
    fn every_control_is_hit_where_it_is_drawn_from_above() {
        assert_every_control_is_hit_where_it_is_drawn(Camera::default());
    }

    #[test]
    fn every_control_is_hit_where_it_is_drawn_from_a_low_corner() {
        let mut camera = Camera::default();
        camera.orbit(120.0, -160.0);

        assert_every_control_is_hit_where_it_is_drawn(camera);
    }

    #[test]
    fn the_table_beside_the_machine_is_not_a_control() {
        assert_eq!(hit_test(&Camera::default().ray(10.0, 880.0)), None);
    }

    #[test]
    fn the_whole_machine_stays_in_the_image_from_a_low_corner() {
        let mut camera = Camera::default();
        camera.orbit(120.0, -1000.0);

        let (x, y) = camera.project([-DEVICE_HALF_W, SIDE_LIP, PANEL_HALF_D]);
        assert!((0.0..=IMAGE_WIDTH as f32).contains(&x) && (0.0..=IMAGE_HEIGHT as f32).contains(&y), "{x}, {y}");
    }

    #[test]
    fn the_case_is_300_mm_deep_on_the_table() {
        let (sin, cos) = PANEL_SLOPE.sin_cos();
        let forward = profile().map(|(z, y)| (z * cos + y * sin) / UNITS_PER_MM);
        let depth = forward.iter().copied().fold(f32::MIN, f32::max) - forward.iter().copied().fold(f32::MAX, f32::min);

        assert!((depth - 300.0).abs() < 1.0, "{depth}");
    }
}
