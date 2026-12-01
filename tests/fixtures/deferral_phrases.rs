//@ rules: deferral-phrase
//@ file: src/app.rs
fn english() {
    // kept for the time being, since mpv lacks it //~ deferral-phrase
    run();
    // the loop runs for the whole time, since mpv lags
    run();
    // a retry as a stopgap, since upstream flakes //~ deferral-phrase
    run();
    // a gap between frames is skipped, since mpv lags
    run();
    // a quick fix, since upstream is slow //~ deferral-phrase
    run();
    // quick lookups are cached, since the table is small
    run();
    // a quick hack to skip the header //~ deferral-phrase
    run();
    // hacks are quick to spot in the diff, since they stand out
    run();
    // I will clean up this loop, since it is slow //~ deferral-phrase
    run();
    // the guard will clean up the files on drop, since it owns them
    run();
    // clean this up later, since the tests pass //~ deferral-phrase
    run();
    // clean up the buffer before this call, so it starts empty
    run();
    // revisit later, once mpv lands the patch //~ deferral-phrase
    run();
    // revisit the cache on each tick, since later frames differ
    run();
    // we can revisit this later, since it works //~ deferral-phrase
    run();
    // revisit this table on each tick, since it grows
    run();
    // good enough for now, since the table is small //~ deferral-phrase
    run();
    // good enough for most inputs, since the table is small
    run();
}

fn portuguese() {
    // por enquanto fica assim, porque a API não suporta //~ deferral-phrase
    run();
    // repete enquanto houver bytes, porque o buffer é pequeno
    run();
    // por ora usamos um vec, porque é simples //~ deferral-phrase
    run();
    // a hora do relógio é local, por isso é convertida
    run();
    // solução temporária, porque a API é lenta //~ deferral-phrase
    run();
    // correção temporária até a API sair //~ deferral-phrase
    run();
    // remendo provisório, porque a API falha //~ deferral-phrase
    run();
    // arquivo temporário apagado ao sair, porque é cache
    run();
    // diretório provisório criado em /tmp, porque o cache é só leitura
    run();
    // Temporário: até a API nova sair //~ deferral-phrase
    run();
    // temporário usado na troca, porque o swap pede um buffer
    run();
    // código comentado temporariamente, porque a API falha //~ deferral-phrase
    run();
    // bloqueia temporariamente a conta após três falhas
    run();
    // depois a gente troca por um vec, porque agora é simples //~ deferral-phrase
    run();
    // depois do envio, o buffer é limpo, porque é reutilizado
    run();
    // ajustar depois, porque a API muda //~ deferral-phrase
    run();
    // ajustar depois do cálculo, porque o total muda
    run();
    // implementar depois, porque a API falta //~ deferral-phrase
    run();
    // implementar depois da validação, porque a entrada muda
    run();
    // resolver depois, porque a API muda //~ deferral-phrase
    run();
    // resolver depois que o socket abre, porque o fd muda
    run();
    // ainda não implementado no servidor, porque falta a API //~ deferral-phrase
    run();
    // a busca ainda não implementada, porque falta a API //~ deferral-phrase
    run();
    // o servidor já implementa o comando, porque a API pede
    run();
    // gambiarra, porque a API falha //~ deferral-phrase
    run();
    // a lista é ordenada, porque a API falha
    run();
    // Solução rápida: pula o cabeçalho, porque a API falha //~ deferral-phrase
    run();
    // o algoritmo é uma solução rápida para ordenar
    run();
    // só pra funcionar, porque a API falha //~ deferral-phrase
    run();
    // só para funcionar, porque a API falha //~ deferral-phrase
    run();
    // só pra leitura, porque o cache é fixo
    run();
}
