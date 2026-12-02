//@ rules: write-only-field
//@ publish: false
//@ file: src/lib.rs
mod spell;
pub use spell::{Fx, Header, Saved, compile};

//@ file: src/spell.rs
/// What a compiled phrase asks the game to draw.
#[derive(Debug, Clone, Default)]
pub struct Fx {
    pub sprout: bool, //~ write-only-field
    pub orbit: f32,
    pub label: String,
    pub trail: Vec<u8>,
    pub(crate) sequence: u8,
    pub _reserved: u8,
    #[allow(dead_code)]
    pub parked: u8,
}

pub fn compile(seed: u8) -> Fx {
    let mut fx = Fx {
        sprout: seed > 1,
        ..Fx::default()
    };
    fx.orbit = f32::from(seed);
    fx.sequence = seed;
    fx.trail.push(seed);
    fx
}

/// Saved with the scene, so serde reads every field.
#[derive(serde::Serialize)]
pub struct Saved {
    pub slot: u8,
}

#[repr(C)]
pub struct Header {
    pub magic: u32,
}

//@ file: examples/game.rs
fn main() {
    let fx = fixture::compile(3);
    let spin = fx.orbit * 2.0;
    println!("{spin} {}", fx.label);
}
