//@ rules: write-only-field
//@ file: src/lib.rs
/// Handed to callers outside the workspace, who read what the crate itself never does.
pub struct Output {
    pub status: u8,
}

pub fn run() -> Output {
    Output { status: 0 }
}
