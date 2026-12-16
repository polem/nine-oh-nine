pub mod bass_drum;
pub mod hand_clap;
mod linear;
pub mod midi;
pub mod machine;
pub mod memory;
pub mod noise;
pub mod rim_shot;
pub mod rom_voice;
pub mod snare;
pub mod tom;
pub mod voice;
pub mod wav;

pub use bass_drum::{BassDrum, Knobs};
pub use noise::NoiseGenerator;
pub use voice::Voice;
