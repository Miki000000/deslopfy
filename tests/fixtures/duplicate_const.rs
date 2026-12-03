//@ rules: duplicate-const
//@ file: src/lib.rs
mod combat;
mod spell;

//@ file: src/combat.rs
const MS_PER_SEC: f32 = 1000.0;
const ZONE_TICK: f32 = 0.5;
const LIMIT: usize = 4;
pub const FULL: char = '█';

#[cfg(unix)]
const SEPARATOR: char = '/';

//@ file: src/spell.rs
pub(super) const MS_PER_SEC: f32 = 1000.0; //~ duplicate-const
const ZONE_TICK: f32 = 0.25;
const LIMIT: u8 = 4;
pub const FULL: char = '█';
const SURFACE_TICK: f32 = 0.5;

#[cfg(windows)]
const SEPARATOR: char = '/';

pub fn step() -> f32 {
    const MS_PER_SEC: f32 = 1000.0;
    MS_PER_SEC * SURFACE_TICK
}

struct Timer;

impl Timer {
    const MS_PER_SEC: f32 = 1000.0;
}

#[cfg(test)]
mod tests {
    const MS_PER_SEC: f32 = 1000.0;
}

//@ file: src/hud.rs
const MS_PER_SEC : f32 = 1000.0 ; //~ duplicate-const
