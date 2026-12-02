//@ rules: silenced-dead-code
//@ file: src/lib.rs
mod kinds;
#[cfg(feature = "extra")]
mod gated;

pub fn ungated() -> Vec<u8> {
    Vec::new()
}

//@ file: src/kinds.rs
pub(crate) struct ViaPath;
pub(crate) struct ViaSelf;
pub(crate) struct ViaAnchor;
pub(crate) struct ViaTurbofish<T>(Vec<T>);
pub(crate) struct ViaPointer(u8);
pub(crate) struct ViaAlias;
pub(crate) struct Sender;

impl ViaPath {
    #[allow(dead_code)]
    pub(crate) fn new() -> Self {
        Self
    }
}

impl ViaSelf {
    #[allow(dead_code)]
    pub(crate) fn new() -> Self {
        Self
    }
}

impl ViaAnchor {
    #[allow(dead_code)]
    pub(crate) fn new() -> Self {
        Self
    }
}

impl<T> ViaTurbofish<T> {
    #[allow(dead_code)]
    pub(crate) fn new() -> Self {
        Self(Vec::new())
    }
}

impl ViaPointer {
    #[allow(dead_code)]
    pub(crate) fn new(value: u8) -> Self {
        Self(value)
    }
}

impl ViaAlias {
    #[allow(dead_code)]
    pub(crate) fn new() -> Self {
        Self
    }
}

impl Sender {
    #[allow(dead_code)] //~ silenced-dead-code: used only with a feature
    pub(crate) fn send_trailers(&mut self) {}
}

//@ file: src/gated.rs
use crate::kinds::ViaAlias as Renamed;
use crate::kinds::{ViaAnchor, ViaPath, ViaPointer, ViaSelf, ViaTurbofish};

impl ViaSelf {
    pub(crate) fn build() -> Self {
        Self::new()
    }
}

pub(crate) fn build_all() -> usize {
    let path = ViaPath::new();
    let anchor = <ViaAnchor>::new();
    let turbofish = ViaTurbofish::<u8>::new();
    let pointers: Vec<ViaPointer> = vec![1].into_iter().map(ViaPointer::new).collect();
    let renamed = Renamed::new();
    drop((path, anchor, turbofish, renamed));
    pointers.len()
}

pub(crate) fn flush(stream: &mut h2::SendStream) {
    stream.send_trailers();
}
