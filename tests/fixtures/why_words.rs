//@ rules: comment-without-why
//@ file: src/english.rs
fn english() {
    // a second open of the file //~ comment-without-why
    run();
    // avoid a second open of the file
    run();
    // avoids a second open of the file
    run();
    // prevent a second open of the file
    run();
    // prevents a second open of the file
    run();
}

//@ file: src/portuguese.rs
fn words() {
    // garante a ordem das chaves
    run();
    // as duas chaves garantem a ordem
    run();
    // a ordem das chaves //~ comment-without-why
    run();
    // precisa abrir o arquivo duas vezes
    run();
    // os dois precisam abrir o arquivo
    run();
    // abre o arquivo duas vezes //~ comment-without-why
    run();
    // campo obrigatório no cabeçalho
    run();
    // chave obrigatória no cabeçalho
    run();
    // campo no cabeçalho //~ comment-without-why
    run();
    // evita abrir o arquivo duas vezes
    run();
    // invariante do cursor
    run();
    // limites do cursor //~ comment-without-why
    run();
}

fn phrases() {
    // fecha duas vezes para que o arquivo exista
    run();
    // fecha duas vezes pra que o arquivo exista
    run();
    // fecha duas vezes por causa do arquivo
    run();
    // fecha o arquivo, caso contrário vaza
    run();
    // o arquivo não pode ser fechado duas vezes
    run();
    // fecha duas vezes o arquivo //~ comment-without-why
    run();
    // compara que o arquivo existe //~ comment-without-why
    run();
    // fecha duas vezes para quem pede o arquivo //~ comment-without-why
    run();
}
