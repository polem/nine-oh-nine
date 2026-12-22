//! Builds the machine out of real triangles: case, connectors, knurled knobs, keycaps and LEDs.

use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};

use crate::operation::Led;

use super::layout::*;
use super::ViewState;

pub const KIND_PLAIN: f32 = 0.0;
pub const KIND_PANEL: f32 = 1.0;
pub const KIND_GLASS: f32 = 2.0;
pub const KIND_STAGE: f32 = 3.0;
pub const KIND_GLOW: f32 = 5.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub uv: [f32; 2],
    /// texture kind, gloss, emissive, baked ambient occlusion / glow strength
    pub params: [f32; 4],
}

pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub opaque_indices: u32,
}

fn srgb(hex: u32) -> [f32; 3] {
    let channel = |shift: u32| {
        let v = ((hex >> shift) & 0xff) as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    [channel(16), channel(8), channel(0)]
}

fn scale_color(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / length, v[1] / length, v[2] / length]
}

/// A rounded rectangle outline in the XZ plane, with outward normals.
fn outline(cx: f32, cz: f32, hw: f32, hd: f32, r: f32, segments: usize) -> Vec<(f32, f32, f32, f32)> {
    let r = r.min(hw).min(hd).max(0.05);
    let corners = [
        (cx + hw - r, cz + hd - r, 0.0_f32),
        (cx - hw + r, cz + hd - r, std::f32::consts::FRAC_PI_2),
        (cx - hw + r, cz - hd + r, std::f32::consts::PI),
        (cx + hw - r, cz - hd + r, std::f32::consts::PI * 1.5),
    ];
    let mut points = Vec::with_capacity((segments + 1) * 4);
    for (ox, oz, start) in corners {
        for step in 0..=segments {
            let angle = start + std::f32::consts::FRAC_PI_2 * step as f32 / segments as f32;
            let (sin, cos) = angle.sin_cos();
            points.push((ox + cos * r, oz + sin * r, cos, sin));
        }
    }
    points
}

/// The ink texture holds the top panel, then the jack plate under it.
fn panel_uv(x: f32, z: f32) -> [f32; 2] {
    [(x + PANEL_HALF_W) / (2.0 * PANEL_HALF_W), (z + PANEL_HALF_D) / (2.0 * PANEL_HALF_D + REAR_PLATE)]
}

/// Moves every edge of a convex outline towards its centre.
fn inset(outline: &[(f32, f32)], by: f32) -> Vec<(f32, f32)> {
    let count = outline.len();
    let center = centroid(outline);
    let edge = |k: usize| {
        let (a, b) = (outline[k % count], outline[(k + 1) % count]);
        let (nx, ny) = outward(a, b, center);
        (nx, ny, nx * a.0 + ny * a.1 - by)
    };
    (0..count)
        .map(|k| {
            let ((ax, ay, ad), (bx, by, bd)) = (edge(k + count - 1), edge(k));
            let determinant = ax * by - ay * bx;
            ((ad * by - ay * bd) / determinant, (ax * bd - ad * bx) / determinant)
        })
        .collect()
}

fn centroid(outline: &[(f32, f32)]) -> (f32, f32) {
    let count = outline.len() as f32;
    (outline.iter().map(|p| p.0).sum::<f32>() / count, outline.iter().map(|p| p.1).sum::<f32>() / count)
}

fn outward(a: (f32, f32), b: (f32, f32), center: (f32, f32)) -> (f32, f32) {
    let (nx, ny) = (b.1 - a.1, a.0 - b.0);
    let length = nx.hypot(ny) * if nx * (a.0 - center.0) + ny * (a.1 - center.1) < 0.0 { -1.0 } else { 1.0 };
    (nx / length, ny / length)
}

fn circle(cx: f32, cy: f32, radius: f32) -> Vec<(f32, f32)> {
    let segments = if radius < 3.0 { 8 } else { 28 };
    (0..segments).map(|k| (TAU * k as f32 / segments as f32).sin_cos()).map(|(sin, cos)| (cx + radius * cos, cy + radius * sin)).collect()
}

fn rectangle(x0: f32, y0: f32, x1: f32, y1: f32) -> [(f32, f32); 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

struct Builder {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    glow_vertices: Vec<Vertex>,
    glow_indices: Vec<u32>,
}

impl Builder {
    fn new() -> Self {
        Self { vertices: Vec::with_capacity(28_000), indices: Vec::with_capacity(60_000), glow_vertices: Vec::new(), glow_indices: Vec::new() }
    }

    fn vertex(&mut self, pos: [f32; 3], normal: [f32; 3], color: [f32; 3], uv: [f32; 2], params: [f32; 4]) -> u32 {
        let index = self.vertices.len() as u32;
        self.vertices.push(Vertex { pos, normal, color, uv, params });
        index
    }

    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.tri(a, b, c);
        self.tri(a, c, d);
    }

    /// Extruded rounded box with a beveled shoulder and an optionally domed top.
    fn rounded_box(
        &mut self,
        cx: f32,
        cz: f32,
        hw: f32,
        hd: f32,
        radius: f32,
        y_bottom: f32,
        y_top: f32,
        bevel: f32,
        dome: f32,
        color_top: [f32; 3],
        color_side: [f32; 3],
        gloss: f32,
        emissive: f32,
        kind: f32,
        segments: usize,
    ) {
        let outer = outline(cx, cz, hw, hd, radius, segments);
        let inner = outline(cx, cz, hw - bevel, hd - bevel, radius - bevel * 0.55, segments);
        let shoulder_y = y_top - bevel;
        let ring_y = y_top - dome;

        // Sides from the ground to the shoulder.
        let side_base = self.vertices.len() as u32;
        for &(px, pz, nx, nz) in &outer {
            let normal = [nx, 0.0, nz];
            self.vertex([px, shoulder_y, pz], normal, color_side, [0.0, 0.0], [KIND_PLAIN, gloss * 0.6, 0.0, 0.72]);
            self.vertex([px, y_bottom, pz], normal, scale_color(color_side, 0.72), [0.0, 0.0], [KIND_PLAIN, gloss * 0.5, 0.0, 0.4]);
        }
        let count = outer.len() as u32;
        for k in 0..count {
            let next = (k + 1) % count;
            let a = side_base + k * 2;
            let b = side_base + next * 2;
            self.quad(a, a + 1, b + 1, b);
        }

        // Bevel from the shoulder to the top ring.
        let bevel_base = self.vertices.len() as u32;
        for (index, &(px, pz, nx, nz)) in inner.iter().enumerate() {
            let normal = norm([nx * 0.62, 0.78, nz * 0.62]);
            let uv = if kind == KIND_PANEL { panel_uv(px, pz) } else { [0.0, 0.0] };
            let color = if kind == KIND_PANEL { scale_color(color_top, 0.94) } else { color_top };
            self.vertex([px, ring_y, pz], normal, color, uv, [if kind == KIND_PANEL { KIND_PLAIN } else { kind }, gloss, emissive * 0.4, 0.95]);
            let &(ox, oz, _, _) = &outer[index];
            let outer_uv = if kind == KIND_PANEL { panel_uv(ox, oz) } else { [0.0, 0.0] };
            self.vertex([ox, shoulder_y, oz], normal, scale_color(color_side, 1.06), outer_uv, [KIND_PLAIN, gloss * 0.7, 0.0, 0.86]);
        }
        for k in 0..count {
            let next = (k + 1) % count;
            let a = bevel_base + k * 2;
            let b = bevel_base + next * 2;
            self.quad(a, b, b + 1, a + 1);
        }

        // Top face: a fan to the centre so keycaps can catch a soft dome highlight.
        let center = self.vertex(
            [cx, y_top, cz],
            [0.0, 1.0, 0.0],
            color_top,
            if kind == KIND_PANEL { panel_uv(cx, cz) } else { [0.0, 0.0] },
            [kind, gloss, emissive, 1.0],
        );
        let tilt = if dome > 0.0 { 0.22 } else { 0.0 };
        let top_base = self.vertices.len() as u32;
        for &(px, pz, nx, nz) in &inner {
            let normal = if tilt > 0.0 { norm([nx * tilt, 1.0, nz * tilt]) } else { [0.0, 1.0, 0.0] };
            let uv = if kind == KIND_PANEL { panel_uv(px, pz) } else { [0.0, 0.0] };
            self.vertex([px, ring_y, pz], normal, color_top, uv, [kind, gloss, emissive, 1.0]);
        }
        for k in 0..count {
            let next = (k + 1) % count;
            if tilt > 0.0 {
                self.tri(center, top_base + k, top_base + next);
            } else {
                self.tri(center, top_base + next, top_base + k);
            }
        }
    }

    fn flat_disc(&mut self, cx: f32, cz: f32, y: f32, radius: f32, color: [f32; 3], params: [f32; 4], segments: usize) {
        let center = self.vertex([cx, y, cz], [0.0, 1.0, 0.0], color, [0.0, 0.0], params);
        let base = self.vertices.len() as u32;
        for k in 0..segments {
            let angle = TAU * k as f32 / segments as f32;
            let (sin, cos) = angle.sin_cos();
            self.vertex([cx + cos * radius, y, cz + sin * radius], [0.0, 1.0, 0.0], color, [0.0, 0.0], params);
        }
        for k in 0..segments as u32 {
            self.tri(center, base + k, base + (k + 1) % segments as u32);
        }
    }

    fn cylinder(&mut self, cx: f32, cz: f32, y0: f32, y1: f32, radius: f32, color_side: [f32; 3], color_top: [f32; 3], gloss: f32, emissive: f32, segments: usize) {
        let base = self.vertices.len() as u32;
        for k in 0..segments {
            let angle = TAU * k as f32 / segments as f32;
            let (sin, cos) = angle.sin_cos();
            let (x, z) = (cx + cos * radius, cz + sin * radius);
            self.vertex([x, y1, z], [cos, 0.0, sin], color_side, [0.0, 0.0], [KIND_PLAIN, gloss, emissive * 0.5, 0.95]);
            self.vertex([x, y0, z], [cos, 0.0, sin], scale_color(color_side, 0.7), [0.0, 0.0], [KIND_PLAIN, gloss, 0.0, 0.65]);
        }
        for k in 0..segments as u32 {
            let next = (k + 1) % segments as u32;
            let a = base + k * 2;
            let b = base + next * 2;
            self.quad(a, a + 1, b + 1, b);
        }
        self.flat_disc(cx, cz, y1, radius, color_top, [KIND_PLAIN, gloss, emissive, 1.0], segments);
    }

    fn glow_quad(&mut self, cx: f32, cz: f32, y: f32, hw: f32, hd: f32, color: [f32; 3], strength: f32) {
        let base = self.glow_vertices.len() as u32;
        for (ux, uz, x, z) in [(0.0, 0.0, -1.0, -1.0), (1.0, 0.0, 1.0, -1.0), (1.0, 1.0, 1.0, 1.0), (0.0, 1.0, -1.0, 1.0)] {
            self.glow_vertices.push(Vertex {
                pos: [cx + x * hw, y, cz + z * hd],
                normal: [0.0, 1.0, 0.0],
                color,
                uv: [ux, uz],
                params: [KIND_GLOW, 0.0, 0.0, strength],
            });
        }
        self.glow_indices.extend_from_slice(&[base, base + 3, base + 2, base, base + 2, base + 1]);
    }

    /// Extrudes a convex outline from depth `from` to a beveled cap at depth `to`. `place` maps the outline's
    /// two coordinates and the depth to the world, and keeps axes at right angles.
    fn prism(&mut self, outline: &[(f32, f32)], from: f32, to: f32, bevel: f32, place: impl Fn(f32, f32, f32) -> [f32; 3], color: [f32; 3], gloss: f32) {
        let direction = |a: f32, b: f32, depth: f32| {
            let (origin, end) = (place(0.0, 0.0, 0.0), place(a, b, depth));
            norm(std::array::from_fn(|i| end[i] - origin[i]))
        };
        let center = centroid(outline);
        let shoulder = to - bevel;
        let cap = inset(outline, bevel);
        let params = [KIND_PLAIN, gloss, 0.0, 0.9];
        for k in 0..outline.len() {
            let next = (k + 1) % outline.len();
            let (a, b) = (outline[k], outline[next]);
            let (nx, ny) = outward(a, b, center);
            let mut face = |points: [[f32; 3]; 4], normal: [f32; 3]| {
                let corners = points.map(|point| self.vertex(point, normal, color, [0.0, 0.0], params));
                self.quad(corners[0], corners[1], corners[2], corners[3]);
            };
            face([place(a.0, a.1, from), place(b.0, b.1, from), place(b.0, b.1, shoulder), place(a.0, a.1, shoulder)], direction(nx, ny, 0.0));
            if bevel > 0.0 {
                let (c, d) = (cap[next], cap[k]);
                face([place(a.0, a.1, shoulder), place(b.0, b.1, shoulder), place(c.0, c.1, to), place(d.0, d.1, to)], direction(nx, ny, 1.0));
            }
        }
        let normal = direction(0.0, 0.0, 1.0);
        let points: Vec<u32> = cap.iter().map(|p| self.vertex(place(p.0, p.1, to), normal, color, [0.0, 0.0], params)).collect();
        for k in 1..points.len() - 1 {
            self.tri(points[0], points[k], points[k + 1]);
        }
    }

    /// A flat wall across the case between two points of its profile, printed with the ink between two texture heights.
    fn wall(&mut self, a: (f32, f32), b: (f32, f32), color: [f32; 3], v: Option<[f32; 2]>) {
        let (nz, ny) = outward(a, b, centroid(&profile()));
        let kind = if v.is_some() { KIND_PANEL } else { KIND_PLAIN };
        let [top, bottom] = v.unwrap_or_default();
        let mut corner = |x: f32, (z, y): (f32, f32), uv: [f32; 2]| self.vertex([x, y, z], [0.0, ny, nz], color, uv, [kind, 0.2, 0.0, 0.9]);
        // Seen from behind, the left of the plate is the right of the machine.
        let corners = [
            corner(PANEL_HALF_W, a, [0.0, top]),
            corner(-PANEL_HALF_W, a, [1.0, top]),
            corner(-PANEL_HALF_W, b, [1.0, bottom]),
            corner(PANEL_HALF_W, b, [0.0, bottom]),
        ];
        self.quad(corners[0], corners[1], corners[2], corners[3]);
    }

    fn case(&mut self) {
        let cream = srgb(0xe8e6e0);
        let base = srgb(0x6f7074);
        let grey = srgb(0x66676c);
        self.rounded_box(0.0, 0.0, PANEL_HALF_W, PANEL_HALF_D, 1.0, -6.0, 0.0, 3.2, 0.0, cream, scale_color(cream, 0.85), 0.2, 0.0, KIND_PANEL, 2);
        let [rear_top, front_top, front_foot, front_base, rear_base, rear_foot] = profile();
        self.wall(front_top, front_foot, cream, None);
        self.wall(front_foot, front_base, base, None);
        self.wall(front_base, rear_base, base, None);
        self.wall(rear_base, rear_foot, base, None);
        self.wall(rear_top, rear_foot, cream, Some([panel_uv(0.0, PANEL_HALF_D)[1], 1.0]));

        // Side panels, set back along the bottom of the rear.
        let mut side = profile();
        side[0].1 = SIDE_LIP;
        side[1].1 = SIDE_LIP;
        side[4] = from_base(197.0, 0.0);
        side[5].1 = -52.0 * UNITS_PER_MM;
        for sign in [-1.0_f32, 1.0] {
            let place = |z: f32, y: f32, depth: f32| [sign * depth, y, z];
            self.prism(&profile(), PANEL_HALF_W, PANEL_HALF_W + 8.0, 1.0, place, scale_color(grey, 0.7), 0.2);
            self.prism(&side, PANEL_HALF_W, DEVICE_HALF_W, 2.5, place, grey, 0.25);
            for forward in [35.0, 252.0] {
                let ((z, y0), (_, y1)) = (from_base(forward, -FEET_HEIGHT), from_base(forward, 2.0));
                self.cylinder(sign * 590.0, z, y0, y1, 40.0, srgb(0x1c1b1a), srgb(0x1c1b1a), 0.1, 0.0, 32);
            }
        }
    }

    fn connectors(&mut self) {
        let plate = |x: f32, y: f32, depth: f32| [PANEL_HALF_W - x, -y, -PANEL_HALF_D - depth];
        let black = srgb(0x1d1c1b);
        let hole = srgb(0x060606);
        let steel = srgb(0x6a665e);
        let mut stud = |x: f32, y: f32, radius: f32, depth: f32, color: [f32; 3]| self.prism(&circle(x, y, radius), 0.0, depth, 0.8, plate, color, 0.5);
        let sockets = MASTER_JACKS.iter().chain(&MULTI_JACKS).map(|&(_, x)| (x, JACK_ROW));
        for (x, y) in sockets.chain(CONTROL_JACKS.map(|x| (x, CONTROL_ROW))) {
            stud(x, y, 15.5, 3.5, black);
            stud(x, y, 9.0, 3.9, hole);
            stud(x + 1.5, y - 1.0, 2.6, 4.8, srgb(0x8a7448));
        }
        for x in DIN_SOCKETS {
            stud(x, DIN_ROW, 21.0, 3.0, black);
            stud(x, DIN_ROW, 17.0, 3.4, hole);
            for pin in 0..5 {
                let (sin, cos) = (std::f32::consts::FRAC_PI_4 * pin as f32).sin_cos();
                stud(x + 10.0 * cos, DIN_ROW + 10.0 * sin, 1.7, 4.3, srgb(0xa8a49a));
            }
            stud(x - 31.0, DIN_ROW + 1.0, 8.5, 3.5, black);
            stud(x + 31.0, DIN_ROW + 1.0, 8.5, 3.5, black);
        }
        for (x, y) in [
            (62.0, 13.0), (56.0, 201.0), (317.5, 53.0), (542.0, 53.0), (754.0, 53.0), (377.0, 131.0), (502.5, 131.0),
            (982.0, 87.0), (1189.5, 87.0),
        ] {
            stud(x, y, 7.5, 2.4, steel);
        }
        for bar in 0..5 {
            let x = 886.0 + 14.3 * bar as f32;
            self.prism(&rectangle(x - 2.4, 26.0, x + 2.4, 78.0), 0.0, 0.4, 0.0, plate, hole, 0.1);
        }
        // Cartridge slot, power switch and mains inlet.
        self.prism(&rectangle(31.0, 25.0, 87.0, 188.0), 0.0, 1.6, 1.2, plate, black, 0.4);
        self.prism(&rectangle(37.0, 31.0, 81.0, 182.0), 0.0, 1.9, 0.0, plate, hole, 0.1);
        self.prism(&rectangle(1230.0, 60.0, 1288.0, 102.0), 0.0, 3.0, 1.2, plate, black, 0.4);
        self.prism(&rectangle(1236.0, 66.0, 1259.0, 96.0), 0.0, 8.0, 2.0, plate, black, 0.6);
        self.prism(&rectangle(1259.0, 66.0, 1282.0, 96.0), 0.0, 4.5, 1.0, plate, black, 0.6);
        let inlet = [(1194.0, 163.0), (1222.0, 128.0), (1296.0, 128.0), (1324.0, 163.0), (1296.0, 198.0), (1222.0, 198.0)];
        self.prism(&inlet, 0.0, 6.0, 2.0, plate, black, 0.5);
        self.prism(&rectangle(1229.0, 142.0, 1289.0, 184.0), 0.0, 6.4, 0.0, plate, hole, 0.1);
        for (x, y) in [(1243.0, 169.0), (1259.0, 155.0), (1275.0, 169.0)] {
            self.prism(&rectangle(x - 2.0, y - 6.0, x + 2.0, y + 6.0), 0.0, 8.5, 0.6, plate, srgb(0xb5b1a6), 0.7);
        }
    }

    fn finish(mut self) -> Mesh {
        let opaque_indices = self.indices.len() as u32;
        let offset = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&self.glow_vertices);
        self.indices.extend(self.glow_indices.iter().map(|index| index + offset));
        Mesh { vertices: self.vertices, indices: self.indices, opaque_indices }
    }
}

fn knob_pointer(origin: (f32, f32), position: f32, radius: f32) -> ((f32, f32), (f32, f32), (f32, f32)) {
    let angle = (-135.0 + 270.0 * position.clamp(0.0, 1.0)).to_radians();
    let (sin, cos) = angle.sin_cos();
    let dir = (sin, -cos);
    let perp = (cos, sin);
    let from = (origin.0 + dir.0 * radius * 0.20, origin.1 + dir.1 * radius * 0.20);
    let to = (origin.0 + dir.0 * radius * 0.92, origin.1 + dir.1 * radius * 0.92);
    (from, to, perp)
}

impl Builder {
    fn knob(&mut self, center: (f32, f32), big: bool, position: f32) {
        let r = knob_radius(big);
        let body_h = knob_height(big);
        let skirt_h = if big { 4.2 } else { 3.2 };
        let skirt_r = r + if big { 2.6 } else { 1.8 };
        let faces = 72usize;
        let skirt_color = srgb(0x2a2b2e);
        let knurl_color = srgb(0x54565c);
        let face_color = srgb(0x37383c);
        let cap_color = srgb(0x43454b);

        // Skirt with a beveled outer lip.
        let side = self.vertices.len() as u32;
        for k in 0..faces {
            let angle = TAU * k as f32 / faces as f32;
            let (sin, cos) = angle.sin_cos();
            let (x, z) = (center.0 + cos * skirt_r, center.1 + sin * skirt_r);
            self.vertex([x, skirt_h - 0.7, z], [cos, 0.55, sin], scale_color(skirt_color, 1.22), [0.0, 0.0], [KIND_PLAIN, 0.52, 0.0, 0.95]);
            self.vertex([x, 0.0, z], [cos, 0.0, sin], skirt_color, [0.0, 0.0], [KIND_PLAIN, 0.35, 0.0, 0.62]);
        }
        for k in 0..faces as u32 {
            let next = (k + 1) % faces as u32;
            let a = side + k * 2;
            let b = side + next * 2;
            self.quad(a, a + 1, b + 1, b);
        }
        self.flat_disc(center.0, center.1, skirt_h - 0.1, skirt_r - 0.6, scale_color(skirt_color, 0.92), [KIND_PLAIN, 0.45, 0.0, 0.9], faces);

        // Fluted body: each tooth alternates between a root and a rounded crest.
        let teeth = if big { 84 } else { 58 };
        let columns = teeth * 2;
        let body = self.vertices.len() as u32;
        for k in 0..columns {
            let angle = TAU * k as f32 / columns as f32;
            let (sin, cos) = angle.sin_cos();
            let is_crest = k % 2 == 1;
            let radius = r * if is_crest { 1.015 } else { 0.95 };
            let twist = if is_crest { 0.055 } else { -0.035 };
            let normal = norm([cos, 0.0, sin]);
            let normal_top = norm([cos + (-sin) * twist, 0.0, sin + cos * twist]);
            let (x, z) = (center.0 + cos * radius, center.1 + sin * radius);
            self.vertex([x, body_h, z], normal_top, knurl_color, [0.0, 0.0], [KIND_PLAIN, 0.5, 0.0, 0.98]);
            self.vertex([x, skirt_h, z], normal, scale_color(knurl_color, 0.82), [0.0, 0.0], [KIND_PLAIN, 0.4, 0.0, 0.78]);
        }
        for k in 0..columns as u32 {
            let next = (k + 1) % columns as u32;
            let a = body + k * 2;
            let b = body + next * 2;
            self.quad(a, a + 1, b + 1, b);
        }

        // Bevel from the fluted rim onto the gently domed top, then the centre cap.
        let ring_base = self.vertices.len() as u32;
        for k in 0..columns {
            let angle = TAU * k as f32 / columns as f32;
            let (sin, cos) = angle.sin_cos();
            let (x, z) = (center.0 + cos * r * 0.84, center.1 + sin * r * 0.84);
            let normal = norm([cos * 0.34, 1.0, sin * 0.34]);
            self.vertex([x, body_h + 1.55, z], normal, face_color, [0.0, 0.0], [KIND_PLAIN, 0.34, 0.0, 1.0]);
        }
        for k in 0..columns as u32 {
            let next = (k + 1) % columns as u32;
            let a = body + k * 2;
            let b = body + next * 2;
            let c = ring_base + next;
            let d = ring_base + k;
            self.quad(a, b, c, d);
        }
        let top_center = self.vertex([center.0, body_h + 2.0, center.1], [0.0, 1.0, 0.0], face_color, [0.0, 0.0], [KIND_PLAIN, 0.34, 0.0, 1.0]);
        for k in 0..columns as u32 {
            self.tri(top_center, ring_base + k, ring_base + (k + 1) % columns as u32);
        }
        self.flat_disc(center.0, center.1, body_h + 2.06, r * 0.61, cap_color, [KIND_PLAIN, 0.48, 0.0, 1.0], 64);

        // Orange pointer riding on the top.
        let pointer_color = srgb(0xf08a25);
        let bar_width = if big { 4.4 } else { 2.7 };
        let (from, to, perp) = knob_pointer(center, position, r);
        let y_top = body_h + 2.78;
        let y_base = body_h + 2.0;
        let top_y = y_top;
        let corners = |(x, z): (f32, f32), sign: f32| (x + perp.0 * bar_width * 0.5 * sign, z + perp.1 * bar_width * 0.5 * sign);
        let (fl, fr) = (corners(from, -1.0), corners(from, 1.0));
        let (tl, tr) = (corners(to, -1.0), corners(to, 1.0));
        let params = [KIND_PLAIN, 0.5, 0.06, 1.0];
        let v = [
            self.vertex([fl.0, top_y, fl.1], [0.0, 1.0, 0.0], pointer_color, [0.0, 0.0], params),
            self.vertex([fr.0, top_y, fr.1], [0.0, 1.0, 0.0], pointer_color, [0.0, 0.0], params),
            self.vertex([tr.0, top_y, tr.1], [0.0, 1.0, 0.0], pointer_color, [0.0, 0.0], params),
            self.vertex([tl.0, top_y, tl.1], [0.0, 1.0, 0.0], pointer_color, [0.0, 0.0], params),
        ];
        self.quad(v[0], v[3], v[2], v[1]);
        // A thin shaded skirt around the pointer gives it height in the lighting.
        let sides = [
            (fl, fr, [perp.0, 0.0, perp.1]),
            (fr, tr, [perp.0, 0.0, perp.1]),
            (tr, tl, [-perp.0, 0.0, -perp.1]),
            (tl, fl, [-perp.0, 0.0, -perp.1]),
            (tl, tr, [(to.0 - from.0), 0.0, (to.1 - from.1)]),
        ];
        for (p0, p1, normal) in sides {
            let normal = norm(normal);
            let a = self.vertex([p0.0, y_top, p0.1], normal, scale_color(pointer_color, 0.6), [0.0, 0.0], [KIND_PLAIN, 0.4, 0.0, 0.7]);
            let b = self.vertex([p1.0, y_top, p1.1], normal, scale_color(pointer_color, 0.6), [0.0, 0.0], [KIND_PLAIN, 0.4, 0.0, 0.7]);
            let c = self.vertex([p1.0, y_base, p1.1], normal, scale_color(pointer_color, 0.4), [0.0, 0.0], [KIND_PLAIN, 0.3, 0.0, 0.55]);
            let d = self.vertex([p0.0, y_base, p0.1], normal, scale_color(pointer_color, 0.4), [0.0, 0.0], [KIND_PLAIN, 0.3, 0.0, 0.55]);
            self.quad(a, d, c, b);
        }
    }

    fn key(&mut self, spec: &KeySpec, led: Led) {
        let (base_color, side_color, radius, bevel, dome, gloss) = match spec.kind {
            KeyKind::Step => (srgb(0xebe4d2), srgb(0xb8b09b), 5.0, 1.7, 0.75, 0.3),
            KeyKind::Big => (srgb(0xf1ead2), srgb(0xc1b9a2), 6.0, 1.8, 0.8, 0.32),
            KeyKind::Small => (srgb(0xd8d5cd), srgb(0xa09c92), 4.0, 1.15, 0.45, 0.34),
        };
        self.rounded_box(
            spec.center.0,
            spec.center.1,
            spec.width * 0.5,
            spec.depth * 0.5,
            radius,
            0.0,
            spec.height,
            bevel,
            dome,
            base_color,
            side_color,
            gloss,
            0.0,
            KIND_PLAIN,
            if spec.kind == KeyKind::Small { 4 } else { 6 },
        );

        let Some(led_spec) = spec.led else { return };
        let is_orange = spec.kind == KeyKind::Small;
        let (color, emissive, glow) = match (led, is_orange) {
            (Led::On, true) => (srgb(0xff5a2a), 2.4, Some((srgb(0xff5a2a), 0.62))),
            (Led::On, false) => (srgb(0xff2a14), 2.7, Some((srgb(0xff2a14), 0.68))),
            (Led::Dim, true) => (srgb(0xb96a58), 0.5, Some((srgb(0xff5a2a), 0.16))),
            (Led::Dim, false) => (srgb(0x9a2a26), 0.65, Some((srgb(0xff2a14), 0.18))),
            (Led::Off, true) => (srgb(0x8f6f6a), 0.0, None),
            (Led::Off, false) => (srgb(0x34344e), 0.0, None),
        };
        let cx = spec.center.0 + led_spec.offset.0;
        let cz = spec.center.1 + led_spec.offset.1;
        let base_y = spec.height - 0.65;
        let top_y = spec.height + 1.25;
        self.rounded_box(
            cx,
            cz,
            led_spec.width * 0.5,
            led_spec.depth * 0.5,
            led_spec.depth * 0.48,
            base_y,
            top_y,
            0.42,
            0.28,
            color,
            scale_color(color, 0.55),
            0.62,
            emissive,
            KIND_PLAIN,
            5,
        );
        if let Some((glow_color, strength)) = glow {
            self.glow_quad(cx, cz, top_y + 1.2, led_spec.width * 1.65, led_spec.depth * 2.3, glow_color, strength);
        }
    }

}

pub fn build(state: &ViewState) -> Mesh {
    let mut b = Builder::new();

    // Studio table. The shader paints the backdrop and its contact shadow.
    let corner = |x: f32, forward: f32| {
        let (z, y) = from_base(forward, -FEET_HEIGHT);
        [x, y, z]
    };
    let far = 20_000.0;
    let table = [corner(-far, -far), corner(-far, far), corner(far, far), corner(far, -far)]
        .map(|point| b.vertex(point, [0.0, 1.0, 0.0], [1.0; 3], [0.0; 2], [KIND_STAGE, 0.0, 0.0, 1.0]));
    b.quad(table[0], table[1], table[2], table[3]);

    b.case();
    b.connectors();

    // Display bezel and glass.
    let (dx, dz) = at(223.0, 494.4);
    b.rounded_box(dx, dz, 63.0, 33.0, 4.5, 0.0, 2.9, 1.4, 0.0, srgb(0x18161a), srgb(0x0c0b0e), 0.42, 0.0, KIND_PLAIN, 5);
    let (ghw, ghd) = (57.5, 27.5);
    let gy = 3.05;
    let a = b.vertex([dx - ghw, gy, dz - ghd], [0.0, 1.0, 0.0], [1.0, 1.0, 1.0], [0.0, 0.0], [KIND_GLASS, 0.85, 1.0, 1.0]);
    let c = b.vertex([dx + ghw, gy, dz + ghd], [0.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0], [KIND_GLASS, 0.85, 1.0, 1.0]);
    let d = b.vertex([dx - ghw, gy, dz + ghd], [0.0, 1.0, 0.0], [1.0, 1.0, 1.0], [0.0, 1.0], [KIND_GLASS, 0.85, 1.0, 1.0]);
    let b_idx = b.vertex([dx + ghw, gy, dz - ghd], [0.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0], [KIND_GLASS, 0.85, 1.0, 1.0]);
    b.quad(a, d, c, b_idx);
    b.glow_quad(dx, dz, 3.6, 92.0, 54.0, srgb(0xff3524), 0.11);

    // Panel LEDs for the four scales.
    for row in 0..4 {
        let (x, z) = scale_led_center(row);
        let (color, emissive, glow) = if row == state.scale_row {
            (srgb(0xff2a14), 2.8, Some(0.72))
        } else {
            (srgb(0x2a161b), 0.0, None)
        };
        b.cylinder(x, z, 0.0, 1.9, 3.5, scale_color(color, 0.6), color, 0.55, emissive, 16);
        if let Some(strength) = glow {
            b.glow_quad(x, z, 2.7, 14.0, 14.0, srgb(0xff3b20), strength);
        }
    }

    // Keys and their LEDs.
    for (spec, &led) in KEYS.iter().zip(&state.leds) {
        b.key(spec, led);
    }

    // Knobs on top of the printed scales.
    for (spec, &position) in KNOBS.iter().zip(state.knobs.iter()) {
        b.knob(spec.center, spec.big, position);
    }

    b.finish()
}
