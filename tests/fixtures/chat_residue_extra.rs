//@ rules: chat-residue
//@ config: options.chat-residue.extra-phrases = ["aqui está", "claro!"]
//@ file: src/pt.rs
// AQUI ESTÁ a função atualizada //~ chat-residue
fn a() {}

// Aqui está o código //~ chat-residue
fn b() {}

// Claro! Segue a correção //~ chat-residue
fn c() {}

// the answer is here, aqui está mid-sentence is not a start
fn d() {}

// o cache evita ler o disco duas vezes
fn e() {}

/// Aqui está um exemplo de uso
fn f() {}
