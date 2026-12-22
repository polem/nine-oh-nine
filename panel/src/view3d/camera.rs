//! The camera orbiting the machine, and the rays it casts through the image.

use super::gpu::dot;
use super::layout::{DEVICE_HALF_W, IMAGE_HEIGHT, IMAGE_WIDTH, PANEL_SLOPE, WORLD_WIDTH, profile};

pub const FOV_Y: f32 = std::f32::consts::FRAC_PI_6;
/// Lower, the horizon would come into the frame.
const MAX_TILT: f32 = 1.25;
const RADIANS_PER_PIXEL: f32 = 0.006;
const FRAME_MARGIN: f32 = 0.96;

/// Zero tilt looks straight down at the table; turning goes around the machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    turn: f32,
    tilt: f32,
}

/// Square to the sloping top panel.
impl Default for Camera {
    fn default() -> Self {
        Self { turn: 0.0, tilt: PANEL_SLOPE }
    }
}

pub struct Ray {
    pub origin: [f32; 3],
    pub direction: [f32; 3],
}

fn half_extent() -> (f32, f32) {
    let y = (FOV_Y * 0.5).tan();
    (y * IMAGE_WIDTH as f32 / IMAGE_HEIGHT as f32, y)
}

impl Camera {
    /// Follows a pointer drag, in image pixels, as if it held the machine.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.turn -= dx * RADIANS_PER_PIXEL;
        self.tilt = (self.tilt - dy * RADIANS_PER_PIXEL).clamp(0.0, MAX_TILT);
    }

    /// Unit vectors to the right and top of the image, and back towards the eye.
    fn axes(&self) -> [[f32; 3]; 3] {
        let (turn_sin, turn_cos) = self.turn.sin_cos();
        let (tilt_sin, tilt_cos) = self.tilt.sin_cos();
        let (slope_sin, slope_cos) = PANEL_SLOPE.sin_cos();
        // From the table's frame to the top panel's.
        let level = |[x, up, front]: [f32; 3]| [x, up * slope_cos + front * slope_sin, front * slope_cos - up * slope_sin];
        [
            level([turn_cos, 0.0, -turn_sin]),
            level([-tilt_cos * turn_sin, tilt_sin, -tilt_cos * turn_cos]),
            level([tilt_sin * turn_sin, tilt_cos, tilt_sin * turn_cos]),
        ]
    }

    pub fn up(&self) -> [f32; 3] {
        self.axes()[1]
    }

    /// As close as the overhead view, or as far as it takes to keep the whole machine in the frame.
    pub fn eye(&self) -> [f32; 3] {
        let [right, up, back] = self.axes();
        let (half_x, half_y) = half_extent();
        let mut distance = WORLD_WIDTH * 0.5 / half_x;
        for x in [-DEVICE_HALF_W, DEVICE_HALF_W] {
            for (z, y) in profile() {
                let corner = [x, y, z];
                let spread = (dot(corner, right).abs() / half_x).max(dot(corner, up).abs() / half_y);
                distance = distance.max(spread / FRAME_MARGIN + dot(corner, back));
            }
        }
        back.map(|axis| axis * distance)
    }

    /// The ray through a point of the image.
    pub fn ray(&self, x: f32, y: f32) -> Ray {
        let [right, up, back] = self.axes();
        let (half_x, half_y) = half_extent();
        let across = (x / IMAGE_WIDTH as f32 * 2.0 - 1.0) * half_x;
        let upward = (1.0 - y / IMAGE_HEIGHT as f32 * 2.0) * half_y;
        Ray { origin: self.eye(), direction: std::array::from_fn(|i| right[i] * across + up[i] * upward - back[i]) }
    }

    /// Where a world point lands in the image.
    pub fn project(&self, point: [f32; 3]) -> (f32, f32) {
        let [right, up, back] = self.axes();
        let (half_x, half_y) = half_extent();
        let depth = dot(self.eye(), back) - dot(point, back);
        (
            (dot(point, right) / (depth * half_x) + 1.0) * 0.5 * IMAGE_WIDTH as f32,
            (1.0 - dot(point, up) / (depth * half_y)) * 0.5 * IMAGE_HEIGHT as f32,
        )
    }
}
