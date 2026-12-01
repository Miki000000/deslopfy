//@ rules: todo-marker
//@ file: src/markers.rs
fn labels() {
    // FAZER: validar o cabeçalho //~ todo-marker
    run();
    // FAZER(ana): validar o cabeçalho //~ todo-marker
    run();
    // PENDENTE: revisar o limite //~ todo-marker
    run();
    // PENDENTE(ana): revisar o limite //~ todo-marker
    run();
}

fn prose() {
    // o status PENDENTE aguarda o pagamento
    run();
    // fazer: validar o cabeçalho
    run();
    // FAZER é o verbo do item
    run();
    // FAZER: #12 validar o cabeçalho
    run();
    // PENDENTE: https://example.com/issues/12
    run();
}
