//@ rules: redundant-comment
//@ file: src/portuguese.rs
fn reads() {
    // lê o arquivo //~ redundant-comment
    let texto = fs::read_to_string(caminho_arquivo);
    // lê o arquivo inteiro de uma vez
    let texto = fs::read_to_string(caminho_arquivo);
    // ignora o erro do arquivo
    let texto = fs::read_to_string(caminho_arquivo);
}

fn accents() {
    // usuário //~ redundant-comment
    let usuario = login();
    // escreve o usuário //~ redundant-comment
    output.write(usuario);
    // escreve o usuário no banco
    output.write(usuario);
}

//@ file: src/english.rs
fn english() {
    // increment count //~ redundant-comment
    count += 1;
    // read the file //~ redundant-comment
    let file = read(path);
    // no timeout
    let timeout = None;
    // do the work
    let work = run();
}
