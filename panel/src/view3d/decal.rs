//! The ink printed on the top panel and the jack plate, and the digits behind the glass, drawn at twice world scale.

use std::sync::LazyLock;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point as glyph_point};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use super::layout::*;

const S: f32 = 2.0;
pub const TEX_WIDTH: u32 = (PANEL_HALF_W * 2.0 * S) as u32;
pub const TEX_HEIGHT: u32 = ((PANEL_HALF_D * 2.0 + REAR_PLATE) * S) as u32;
pub const DISPLAY_WIDTH: u32 = 472;
pub const DISPLAY_HEIGHT: u32 = 232;

const OX: f32 = PANEL_HALF_W - 605.0;
const OY: f32 = PANEL_HALF_D - 384.0;

const SLATE: u32 = 0x4c5468;
const LOGO: u32 = 0x3d4452;
const ORANGE: u32 = 0xf26c1f;
const BAND: u32 = 0xf2711c;
const BAND_INK: u32 = 0x4a2508;
const INK: u32 = 0x3b414d;
const NIGHT: u32 = 0x2b2d3c;
const REAR_INK: u32 = 0x2e2c2a;
const NOTE: u32 = 0xeceae4;
const BRACKET: u32 = 0xaab0bc;
const CREAM: u32 = 0xf2f0ea;
const SELECTED: u32 = 0xd9560f;
const IDLE_GROUP: u32 = 0x6a7080;

type Rgba = (u8, u8, u8, u8);

fn rgba(hex: u32) -> Rgba {
    (((hex >> 16) & 0xff) as u8, ((hex >> 8) & 0xff) as u8, (hex & 0xff) as u8, 255)
}

struct Fonts {
    bold: FontVec,
    logo: FontVec,
    segment: FontVec,
}

static FONTS: LazyLock<Fonts> = LazyLock::new(Fonts::load);

impl Fonts {
    fn load() -> Self {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        let families = ["Helvetica Neue", "Arial", "Helvetica"].map(fontdb::Family::Name);
        let query = fontdb::Query { families: &families, weight: fontdb::Weight::BOLD, ..Default::default() };
        let face = database.query(&query).expect("a system sans-serif font");
        let (data, index) = database.with_face_data(face, |data, index| (data.to_vec(), index)).expect("a readable font");
        let bold = FontVec::try_from_vec_and_index(data, index).expect("a valid font");
        let logo = FontVec::try_from_vec_and_index(include_bytes!("../../assets/fonts/PanelDisplay-Bold.ttf").to_vec(), 0)
            .expect("embedded logo font");
        let segment = FontVec::try_from_vec_and_index(include_bytes!("../../assets/fonts/DSEG7Classic-Bold.ttf").to_vec(), 0)
            .expect("embedded segment font");
        Self { bold, logo, segment }
    }
}

fn blend_pixel(pixmap: &mut Pixmap, px: i32, py: i32, color: Rgba, coverage: f32) {
    let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
    if px < 0 || py < 0 || px >= w || py >= h {
        return;
    }
    let a = coverage.clamp(0.0, 1.0) * color.3 as f32 / 255.0;
    if a <= 0.0 {
        return;
    }
    let data = pixmap.data_mut();
    let i = ((py * w + px) * 4) as usize;
    let inv = 1.0 - a;
    data[i] = (color.0 as f32 * a + data[i] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    data[i + 1] = (color.1 as f32 * a + data[i + 1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    data[i + 2] = (color.2 as f32 * a + data[i + 2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
    data[i + 3] = (color.3 as f32 * a + data[i + 3] as f32 * inv).round().clamp(0.0, 255.0) as u8;
}

/// `x` and `baseline` are in content coordinates, `align` is 0 (left), 0.5 (centre) or 1 (right).
fn draw_text(pixmap: &mut Pixmap, font: &FontVec, size: f32, color: Rgba, text: &str, x: f32, baseline: f32, align: f32) {
    if text.is_empty() {
        return;
    }
    let scale = PxScale::from(size * S);
    let scaled = font.as_scaled(scale);
    let width = width_run(font, size * S, text);
    let mut cursor = (OX + x) * S - width * align;
    let y_px = (OY + baseline) * S;
    let mut previous = None;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        if let Some(last) = previous {
            cursor += scaled.kern(last, id);
        }
        let glyph = id.with_scale_and_position(scale, glyph_point(cursor, y_px));
        if let Some(outlined) = scaled.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            let ox = bounds.min.x as i32;
            let oy = bounds.min.y as i32;
            outlined.draw(|gx, gy, coverage| {
                blend_pixel(pixmap, ox + gx as i32, oy + gy as i32, color, coverage);
            });
        }
        cursor += scaled.h_advance(id);
        previous = Some(id);
    }
}

#[allow(clippy::too_many_arguments)]
fn label(pixmap: &mut Pixmap, fonts: &Fonts, size: f32, hex: u32, text: &str, x: f32, y: f32, align: f32) {
    draw_text(pixmap, &fonts.bold, size, rgba(hex), text, x, y, align);
}

struct Canvas {
    pixmap: Pixmap,
}

impl Canvas {
    fn new(width: u32, height: u32) -> Self {
        Self { pixmap: Pixmap::new(width, height).expect("pixmap") }
    }

    fn transform(&self) -> Transform {
        Transform::from_scale(S, S)
    }

    fn paint(hex: u32) -> Paint<'static> {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(((hex >> 16) & 0xff) as u8, ((hex >> 8) & 0xff) as u8, (hex & 0xff) as u8, 255));
        paint.anti_alias = true;
        paint
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, hex: u32) {
        let Some(rect) = Rect::from_xywh(OX + x, OY + y, w, h) else { return };
        self.pixmap.fill_rect(rect, &Self::paint(hex), self.transform(), None);
    }

    fn rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, hex: u32) {
        let Some(rect) = Rect::from_xywh(OX + x, OY + y, w, h) else { return };
        let mut builder = PathBuilder::new();
        push_round_rect(&mut builder, rect, radius);
        let Some(path) = builder.finish() else { return };
        let stroke = Stroke { width: 1.0, line_join: LineJoin::Round, ..Default::default() };
        self.pixmap.stroke_path(&path, &Self::paint(hex), &stroke, self.transform(), None);
    }

    fn circle(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, hex: u32) {
        let mut builder = PathBuilder::new();
        builder.push_oval(Rect::from_xywh(OX + cx - rx, OY + cy - ry, rx * 2.0, ry * 2.0).unwrap());
        if let Some(path) = builder.finish() {
            self.pixmap.fill_path(&path, &Self::paint(hex), FillRule::Winding, self.transform(), None);
        }
    }

    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, hex: u32) {
        let mut builder = PathBuilder::new();
        builder.move_to(OX + x1, OY + y1);
        builder.line_to(OX + x2, OY + y2);
        let Some(path) = builder.finish() else { return };
        let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.pixmap.stroke_path(&path, &Self::paint(hex), &stroke, self.transform(), None);
    }
}

fn push_round_rect(builder: &mut PathBuilder, rect: Rect, radius: f32) {
    let (x, y, w, h) = (rect.x(), rect.y(), rect.width(), rect.height());
    let r = radius.min(w * 0.5).min(h * 0.5);
    let k = 0.5522848 * r;
    builder.move_to(x + r, y);
    builder.line_to(x + w - r, y);
    builder.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    builder.line_to(x + w, y + h - r);
    builder.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    builder.line_to(x + r, y + h);
    builder.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    builder.line_to(x, y + r);
    builder.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    builder.close();
}

/// Prints the jack plate under the top panel, as seen from behind the machine.
fn rear_ink(canvas: &mut Canvas, fonts: &Fonts) {
    let (left, top) = (-OX, PANEL_HALF_D * 2.0 - OY);
    let mut print = |size: f32, text: &str, x: f32, y: f32| label(&mut canvas.pixmap, fonts, size, REAR_INK, text, left + x, top + y, 0.5);
    for (name, x) in MASTER_JACKS.into_iter().chain(MULTI_JACKS) {
        print(7.2, name, x, 70.0);
    }
    for (size, text, x, y) in [
        (9.4, "CARTRIDGE", 135.0, 58.0),
        (7.2, "M-64C", 135.0, 70.0),
        (9.4, "MASTER OUT", 259.5, 58.0),
        (9.4, "MULTI OUT", 591.0, 58.0),
        (7.2, "SYNC  IN", DIN_SOCKETS[0], 133.0),
        (7.2, "START/STOP", CONTROL_JACKS[0], 150.0),
        (7.2, "TRIG OUT", CONTROL_JACKS[1], 145.0),
        (7.2, "(RIM SHOT)", CONTROL_JACKS[1], 153.0),
        (7.2, "SAVE/OUT", CONTROL_JACKS[2], 150.0),
        (7.2, "LOAD/IN", CONTROL_JACKS[3], 150.0),
        (7.2, "OUT", (DIN_SOCKETS[1] + DIN_SOCKETS[2]) * 0.5, 131.5),
        (7.2, "IN", DIN_SOCKETS[3], 131.5),
        (9.4, "EXT CONTROL", 322.0, 205.5),
        (9.4, "TAPE MEMORY/SYNC", 505.0, 205.5),
        (9.4, "MIDI", 713.0, 205.5),
        (9.4, "POWER", 1259.0, 37.0),
        (7.2, "ON", 1243.0, 51.0),
        (7.2, "OFF", 1275.0, 51.0),
        (9.4, "AC", 1259.0, 120.0),
    ] {
        print(size, text, x, y);
    }
    for (x1, y1, x2, y2) in [
        (205.0, 61.5, 306.0, 61.5),
        (322.0, 61.5, 861.0, 61.5),
        (205.0, 194.5, 432.0, 194.5),
        (440.0, 194.5, 569.0, 194.5),
        (577.0, 194.5, 861.0, 194.5),
        (DIN_SOCKETS[1], 134.5, DIN_SOCKETS[2], 134.5),
        (DIN_SOCKETS[1], 134.5, DIN_SOCKETS[1], 140.0),
        (DIN_SOCKETS[2], 134.5, DIN_SOCKETS[2], 140.0),
    ] {
        canvas.line(left + x1, top + y1, left + x2, top + y2, 0.9, REAR_INK);
    }
}

/// Builds the transparent ink layer printed on the cream case. Colours are premultiplied.
pub fn panel_ink(active_group: Option<usize>) -> Vec<u8> {
    let fonts = &*FONTS;
    let mut canvas = Canvas::new(TEX_WIDTH, TEX_HEIGHT);
    // Logotype across the back of the machine.
    draw_text(&mut canvas.pixmap, &fonts.logo, 60.0, rgba(LOGO), "nine-oh-nine", 0.0, 238.0, 0.0);
    draw_text(&mut canvas.pixmap, &fonts.logo, 27.0, rgba(LOGO), "RHYTHM COMPOSER", CONTENT_WIDTH, 238.0, 1.0);

    // Knob strip: dividers, orange-on-slate headers, captions and the printed scales.
    for (section, (name, cells)) in STRIP.iter().enumerate() {
        let x0 = SECTION_WIDTH * section as f32;
        canvas.line(x0, 260.0, x0, 423.0, 1.0, SLATE);
        if section == STRIP.len() - 1 {
            canvas.line(x0 + SECTION_WIDTH, 260.0, x0 + SECTION_WIDTH, 423.0, 1.0, SLATE);
        }
        canvas.rect(x0 + 4.0, 260.0, SECTION_WIDTH - 8.0, 17.0, SLATE);
        label(&mut canvas.pixmap, fonts, 10.0, ORANGE, name, x0 + SECTION_WIDTH * 0.5, 272.3, 0.5);

        for (cell, entry) in cells.iter().enumerate() {
            let column = cell % 2;
            let row = cell / 2;
            let cx = x0 + 34.0 + 66.0 * column as f32;
            let cell_top = 283.0 + 68.0 * row as f32;
            if let Some((caption, _)) = entry {
                if !caption.is_empty() {
                    label(&mut canvas.pixmap, fonts, 8.0, INK, caption, cx, cell_top + 7.6, 0.5);
                }
            }
        }
    }

    for knob in KNOBS.iter() {
        let (wx, wz) = knob.center;
        let cx = wx - X0;
        let cz = wz - Z0;
        let unit = if knob.big { 88.0 / 104.0 } else { 56.0 / 60.0 };
        let (inner, outer) = if knob.big { (36.0, 43.0) } else { (21.0, 26.0) };
        let count = knob_tick_count(knob.big);
        for tick in 0..count {
            let angle = (-135.0 + 270.0 * tick as f32 / (count - 1) as f32).to_radians();
            let reach = if knob.big && tick % 5 == 0 { outer + 3.0 } else { outer };
            let (sin, cos) = (angle.sin(), -angle.cos());
            canvas.line(
                cx + inner * unit * sin,
                cz + inner * unit * cos,
                cx + reach * unit * sin,
                cz + reach * unit * cos,
                if knob.big { 0.8 } else { 1.0 },
                INK,
            );
        }
    }
    label(&mut canvas.pixmap, fonts, 9.0, INK, "TEMPO", 352.0, 451.0, 0.5);
    label(&mut canvas.pixmap, fonts, 7.5, INK, "SLOW", 308.0, 536.5, 0.0);
    label(&mut canvas.pixmap, fonts, 7.5, INK, "FAST", 396.0, 536.5, 1.0);
    label(&mut canvas.pixmap, fonts, 9.0, INK, "VOLUME", 1168.0, 451.0, 0.5);
    label(&mut canvas.pixmap, fonts, 7.5, INK, "MIN", 1122.0, 541.5, 0.0);
    label(&mut canvas.pixmap, fonts, 7.5, INK, "MAX", 1214.0, 541.5, 1.0);

    // Transport captions and level display caption.
    label(&mut canvas.pixmap, fonts, 9.0, INK, "START", 36.0, 457.3, 0.5);
    label(&mut canvas.pixmap, fonts, 9.0, INK, "STOP/CONT", 108.0, 457.3, 0.5);
    label(&mut canvas.pixmap, fonts, 9.0, INK, "MEAS/TEMPO", 223.0, 457.3, 0.5);
    label(&mut canvas.pixmap, fonts, 9.0, INK, "CARTRIDGE", 1058.0, 457.3, 0.5);
    label(&mut canvas.pixmap, fonts, 9.0, INK, "/ENTER", 1058.0, 467.7, 0.5);
    label(&mut canvas.pixmap, fonts, 8.0, INK, "TOTAL ACCENT", 1058.0, 538.7, 0.5);

    // Key groups above the transport keys.
    for (group_index, group) in KEY_GROUPS.iter().enumerate() {
        let gx = KEY_GROUP_X[group_index];
        let width = group.keys.len() as f32 * SMALL_PITCH;
        if !group.title.is_empty() {
            label(&mut canvas.pixmap, fonts, 8.0, INK, group.title, gx + width * 0.5, 456.7, 0.5);
        }
        for (column, key) in group.keys.iter().enumerate() {
            let cx = gx + 17.5 + SMALL_PITCH * column as f32;
            let lines = key.top.len();
            for (line, text) in key.top.iter().enumerate() {
                let baseline = 477.6 - (lines - 1 - line) as f32 * 8.6;
                label(&mut canvas.pixmap, fonts, 7.5, INK, text, cx, baseline, 0.5);
            }
            if !key.bottom.is_empty() {
                label(&mut canvas.pixmap, fonts, 8.0, INK, key.bottom, cx, 511.0, 0.5);
            }
        }
        let mut band_x = gx;
        for (lines, count) in group.bands.iter() {
            let band_width = SMALL_PITCH * *count as f32 - 4.0;
            canvas.rect(band_x, 516.5, band_width, 15.0, BAND);
            let total = lines.len() as f32 * 8.625;
            let top = 516.5 + (15.0 - total) * 0.5;
            for (line, text) in lines.iter().enumerate() {
                label(&mut canvas.pixmap, fonts, 7.5, BAND_INK, text, band_x + band_width * 0.5, top + 6.9 + line as f32 * 8.625, 0.5);
            }
            band_x += bar_width(*count);
        }
    }

    // Function box and its captions.
    let (fx, fy, fw, fh) = FUNCTION_BOX;
    canvas.rounded_rect(fx, fy, fw, fh, 0.5, SLATE);
    for (index, &center) in FUNCTION_KEY_CENTERS.iter().enumerate() {
        let (_, lines) = FUNCTION_LABELS[index];
        let cx = center.0;
        let key_bottom = center.1 + 11.5;
        if index == 5 {
            canvas.rect(cx - 15.0, key_bottom + 4.0, 30.0, 10.5, BAND);
            label(&mut canvas.pixmap, fonts, 7.5, BAND_INK, "SHIFT", cx, key_bottom + 11.8, 0.5);
            continue;
        }
        let active: Vec<&str> = lines.iter().copied().filter(|line| !line.is_empty()).collect();
        for (line, text) in active.iter().enumerate() {
            label(&mut canvas.pixmap, fonts, 7.5, INK, text, cx, key_bottom + 10.8 + line as f32 * 8.625, 0.5);
        }
    }

    // Scale guide bands, with a bracket and an eighth note on every sounding key.
    for (row, (_, groups, notes)) in SCALES.iter().enumerate() {
        let top = SCALE_BANDS_TOP + SCALE_BAND_HEIGHT * row as f32;
        canvas.circle(104.5, top + 8.0, 3.5, 3.5, NIGHT);
        let mut first = 0;
        for &keys in groups.iter() {
            let sx = 112.0 + STEP_PITCH * first as f32;
            let width = STEP_PITCH * keys as f32 - 3.0;
            canvas.rect(sx, top, width, SCALE_BAND_WIDTH, SLATE);
            canvas.line(sx + 12.0, top + 9.0, sx + width - 6.0, top + 9.0, 1.0, BRACKET);
            canvas.line(sx + width - 6.0, top + 9.0, sx + width - 6.0, top + 12.0, 1.0, BRACKET);
            for &note in notes.iter().filter(|&&note| note >= first && note < first + keys) {
                let x = sx + (note - first) as f32 * STEP_PITCH + 26.0;
                let y = top + 11.5;
                canvas.circle(x, y, 2.6, 1.9, NOTE);
                canvas.line(x + 2.4, y, x + 2.4, top + 3.0, 1.0, NOTE);
                canvas.line(x + 2.4, top + 3.0, x + 5.5, top + 6.5, 1.0, NOTE);
            }
            first += keys;
        }
    }

    // Step numbers, function names and instrument boxes.
    for step in 0..16 {
        let cx = 112.0 + 34.0 + STEP_PITCH * step as f32;
        label(&mut canvas.pixmap, fonts, 11.0, INK, &(step + 1).to_string(), cx, 660.8, 0.5);
    }
    canvas.rect(112.0, 724.5, STEP_PITCH * 16.0, 16.0, SLATE);
    for (step, name) in KEY_FUNCTIONS.iter().enumerate() {
        label(&mut canvas.pixmap, fonts, 11.0, CREAM, name, 112.0 + 34.0 + STEP_PITCH * step as f32, 736.6, 0.5);
    }
    for (group, names) in INSTRUMENT_LABELS.iter().enumerate() {
        let x = 112.0 + 136.0 * group as f32 + 5.0;
        let active = Some(group) == active_group;
        let color = if active { SELECTED } else { IDLE_GROUP };
        canvas.rounded_rect(x, 745.5, 126.0, 17.0, 3.0, color);
        let cx = x + 63.0;
        for (slot, name) in names.iter().enumerate() {
            let fx = cx + ((slot as f32 + 0.5) / names.len() as f32 - 0.5) * 112.0;
            label(&mut canvas.pixmap, fonts, 9.5, if active { SELECTED } else { INK }, name, fx, 757.0, 0.5);
        }
    }

    rear_ink(&mut canvas, fonts);
    canvas.pixmap.data().to_vec()
}

fn bar_width(keys: usize) -> f32 {
    SMALL_PITCH * keys as f32
}

/// The dark glass with both the unlit "888" ghost and the active digits. Opaque RGBA.
pub fn display_glass(text: &str) -> Vec<u8> {
    let fonts = &*FONTS;
    let mut pixmap = Pixmap::new(DISPLAY_WIDTH, DISPLAY_HEIGHT).expect("display pixmap");
    let width = DISPLAY_WIDTH as f32;
    let height = DISPLAY_HEIGHT as f32;
    // Deep burgundy glass with a soft light falloff from the top-left.
    let data = pixmap.data_mut();
    for y in 0..DISPLAY_HEIGHT {
        for x in 0..DISPLAY_WIDTH {
            let u = x as f32 / width;
            let v = y as f32 / height;
            let sheen = (1.0 - u * 0.5 - v * 0.5).clamp(0.0, 1.0);
            let vignette = 1.0 - ((u - 0.5).powi(2) + (v - 0.5).powi(2)) * 1.4;
            let i = ((y * DISPLAY_WIDTH + x) * 4) as usize;
            let level = (0.78 + sheen * 0.3) * vignette.max(0.55);
            data[i] = (92.0 * level) as u8;
            data[i + 1] = (13.0 * level) as u8;
            data[i + 2] = (17.0 * level) as u8;
            data[i + 3] = 255;
        }
    }

    let draw_digits = |pixmap: &mut Pixmap, color: Rgba, content: &str, blur: bool| {
        let mut layer = Pixmap::new(DISPLAY_WIDTH, DISPLAY_HEIGHT).expect("digit layer");
        let scale = 34.0 * 4.0;
        let scaled = fonts.segment.as_scaled(PxScale::from(scale));
        let mut x = width * 0.5 - width_run(&fonts.segment, scale, content) * 0.5;
        let baseline = height * 0.5 + scale * 0.36;
        for ch in content.chars() {
            let id = fonts.segment.glyph_id(ch);
            let glyph = id.with_scale_and_position(PxScale::from(scale), glyph_point(x, baseline));
            if let Some(outlined) = scaled.outline_glyph(glyph) {
                let ox = outlined.px_bounds().min.x as i32;
                let oy = outlined.px_bounds().min.y as i32;
                let spread = if blur { 2 } else { 0 };
                outlined.draw(|gx, gy, coverage| {
                    for dy in -spread..=spread {
                        for dx in -spread..=spread {
                            let weight = if blur {
                                coverage * 0.11 / (1.0 + (dx * dx + dy * dy) as f32 * 0.45)
                            } else {
                                coverage
                            };
                            blend_pixel(&mut layer, ox + gx as i32 + dx, oy + gy as i32 + dy, color, weight);
                        }
                    }
                });
            }
            x += scaled.h_advance(id);
        }
        pixmap.draw_pixmap(0, 0, layer.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
    };

    draw_digits(&mut pixmap, (119, 26, 28, 255), "888", false);
    draw_digits(&mut pixmap, (255, 62, 40, 255), text, true);
    draw_digits(&mut pixmap, (255, 104, 76, 255), text, false);

    // Glass highlight: a faint diagonal reflection in the upper-left corner.
    let data = pixmap.data_mut();
    for y in 0..DISPLAY_HEIGHT {
        for x in 0..DISPLAY_WIDTH {
            let u = x as f32 / width;
            let v = y as f32 / height;
            let band = (1.0 - (u * 0.9 + v * 1.1 - 0.28).abs() * 5.0).clamp(0.0, 1.0).powf(2.0);
            let a = band * 0.055;
            let i = ((y * DISPLAY_WIDTH + x) * 4) as usize;
            data[i] = (data[i] as f32 + 255.0 * a).min(255.0) as u8;
            data[i + 1] = (data[i + 1] as f32 + 235.0 * a).min(255.0) as u8;
            data[i + 2] = (data[i + 2] as f32 + 220.0 * a).min(255.0) as u8;
        }
    }
    data.to_vec()
}

fn width_run(font: &FontVec, scale: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(PxScale::from(scale));
    let mut width = 0.0;
    let mut previous = None;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        if let Some(last) = previous {
            width += scaled.kern(last, id);
        }
        width += scaled.h_advance(id);
        previous = Some(id);
    }
    width
}
