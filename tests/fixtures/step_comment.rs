//@ rules: step-comment
//@ file: src/steps.rs
fn run(cmd: &str) {
    // 1. parse the command //~ step-comment: narrates its steps
    parse(cmd);
    // 2. validate it
    validate(cmd);
    // 3. dispatch
    dispatch(cmd);
    // 4. handle quit
    quit();
}

fn init() {
    // 1) parse from CLI //~ step-comment
    let a = 1;
    // 2) compute derived fields:
    let b = 2;
}

fn portuguese() {
    // 1. Estado atual da origem //~ step-comment
    ler();
    // 2. Estado do destino
    ler();
}

fn stepwise() {
    // Step 1: open the file //~ step-comment
    open();
    // Step 2: read it
    read();
}

fn labelled() {
    // Passo 1: ler o arquivo //~ step-comment
    ler();
    // Passo 2: validar
    validar();
}

//@ file: src/clean.rs
fn plan_block() {
    // Two passes:
    // 1. collect keys
    // 2. sort them
    work();
}

fn decimals() {
    // 1.5 s is the default
    a();
    // 2.0 drops the legacy path
    b();
}

fn different_labels() {
    // Version 2: changed the layout
    a();
    // Step 3: this is a different thing
    b();
}

fn migrations() {
    // Migration 1: introduced in 6.0.0
    a();
    // Migration 2: introduced in 7.0.0
    b();
}

fn algorithm_passes() {
    // Pass 1: count the keys
    a();
    // Pass 2: place them
    b();
}

fn lone_label() {
    // Version 2: the layout changed here
    a();
}
fn one_numbered_comment() {
    // 1. only one, so no sequence
    work();
}

fn not_consecutive() {
    // 1. first
    a();
    // 3. third
    b();
}

fn reference_to_a_spec() {
    // RFC 7231 section 1. request line
    a();
    // RFC 7231 section 2. headers
    b();
    // step 1 of the handshake (see § 4.2)
    c();
    // step 2 of the handshake
    d();
}

fn numbers_in_prose() {
    // 1 is the default retry count
    a();
    // 2 retries would hide the bug
    b();
}

fn split_across_functions_a() {
    // 1. here
    a();
}

fn split_across_functions_b() {
    // 2. there
    b();
}
