//@ rules: duplicate-const
//@ publish: false
//@ file: src/spell/modifier.rs
pub const TICK: f32 = 0.5;

//@ file: src/spell/surface.rs
pub const TICK: f32 = 0.5; //~ duplicate-const
