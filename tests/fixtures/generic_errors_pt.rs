//@ rules: generic-error-message
//@ file: src/portuguese.rs
fn generic() -> Result<(), String> {
    let a = fetch().context("algo deu errado"); //~ generic-error-message
    let b = fetch().expect("Falha"); //~ generic-error-message
    let c = fetch().expect("erro"); //~ generic-error-message
    let d: Result<(), String> = Err("Erro desconhecido".to_string()); //~ generic-error-message
    let e = fetch().context("deu ruim"); //~ generic-error-message
    let f = fetch().context("ocorreu um erro"); //~ generic-error-message
    panic!("Ocorreu um erro desconhecido"); //~ generic-error-message
}

fn specific() -> Result<(), String> {
    let a = fetch().context("erro ao abrir o arquivo");
    let b = fetch().context("falha na conexão com o banco");
    let c = fetch().context("algo deu errado ao salvar");
    let d = fetch().context("unknown algo");
    let e: Result<(), String> = Err("unknown algo".to_string());
    panic!("erro {id}");
}

//@ file: src/english.rs
fn english() -> Result<(), String> {
    let a = fetch().context("Unexpected error"); //~ generic-error-message
    let b = fetch().context("An error occurred"); //~ generic-error-message
    let c = fetch().context("no error");
    let d = fetch().context("error opening the file");
}
