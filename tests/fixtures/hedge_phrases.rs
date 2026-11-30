//@ rules: hedge-comment
//@ file: src/english.rs
fn english() {
    // this works in theory //~ hedge-comment
    run();
    // in theory we could flatten this here
    run();
    // the peer might not support HTTP/2
    run();
    // slicing is safe since the index was found, so this should be fine
    run();
}

//@ file: src/portuguese.rs
fn hedges() {
    // acho que o buffer já foi limpo //~ hedge-comment
    run();
    // não sei se isso funciona no windows //~ hedge-comment
    run();
    // deve funcionar para nomes utf-8 //~ hedge-comment
    run();
    // parece funcionar com lista vazia //~ hedge-comment
    run();
    // talvez funcione no linux //~ hedge-comment
    run();
    // talvez não funcione sem rede //~ hedge-comment
    run();
    // talvez dê certo //~ hedge-comment
    run();
    // isso resolve o problema, se der certo //~ hedge-comment
    run();
    // espero que o cache esteja quente //~ hedge-comment
    run();
    // funciona teoricamente //~ hedge-comment
    run();
    // teoricamente funciona com qualquer leitor //~ hedge-comment
    run();
}

fn prose() {
    // o parser acha o fim do bloco
    run();
    // sei que o buffer é limpo antes
    run();
    // o servidor espera que o cliente envie o header
    run();
    // deve funcionar com bytes brutos
    run();
    // o módulo deve funcionar offline
    run();
    // tenta abrir; se der certo, grava o cache
    run();
    // o servidor talvez não responda
    run();
    // a teoria do cursor está no manual
    run();
    // o leitor não sabe se o arquivo existe
    run();
}

#[test]
fn expectations() {
    // acho que isso passa
    run();
}
