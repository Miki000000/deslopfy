//@ rules: narrative-comment
//@ file: src/app.rs
fn english() {
    // This was changed to a vec, because order matters //~ narrative-comment
    run();
    // if this was changed by the caller, the cache reloads
    run();
    // Used to be a vec, since order matters //~ narrative-comment
    run();
    // This used to be the case, but the parser grew //~ narrative-comment
    run();
    // the position of what used to be the last element is reused
    run();
    // Was previously a vec, since the map is faster //~ narrative-comment
    run();
    // the write was previously pending, so poll again
    run();
    // Refactored to share the buffer //~ narrative-comment
    run();
    // a refactored parser is faster, since it skips the copy
    run();
    // Replaced with a vec, because order matters //~ narrative-comment
    run();
    // This was replaced with the map, since reads are hot //~ narrative-comment
    run();
    // invalid bytes are replaced with U+FFFD
    run();
    // Replaced with atuin's path at install, since a harness has no shell
    run();
    // Switched to a vec, because order matters //~ narrative-comment
    run();
    // Switched to using the map, since reads are hot //~ narrative-comment
    run();
    // Switched to the branch off u1, which is shorter
    run();
    // No longer uses the cache, since reads are cheap //~ narrative-comment
    run();
    // the socket no longer uses TLS, since it is local
    run();
    // Old version: looped over all keys //~ narrative-comment
    run();
    // New version: binary search, since keys are sorted //~ narrative-comment
    run();
    // Let's assume the old version 1.2.3 is installed
    run();
    // install the new version, then restart
    run();
}

fn portuguese() {
    // Alterado para usar vec, porque a ordem importa //~ narrative-comment
    run();
    // o estado é alterado para Ativo
    run();
    // mudei para vec porque a ordem importa //~ narrative-comment
    run();
    // para mudar o estado, chame set
    run();
    // antes era i32, agora é i64 //~ narrative-comment
    run();
    // o valor chega antes de ser lido
    run();
    // Agora usa o cache, porque a leitura era lenta //~ narrative-comment
    run();
    // o servidor agora usa TLS
    run();
    // Não usa mais o cache, pois a leitura é barata //~ narrative-comment
    run();
    // o cliente não usa mais de uma conexão
    run();
    // Adicionado para corrigir o alinhamento //~ narrative-comment
    run();
    // valor adicionado para cada linha
    run();
    // Corrigido o bug da fila vazia //~ narrative-comment
    run();
    // o parser trata o bug corrigido pelo upstream
    run();
    // Refatorado em duas passadas //~ narrative-comment
    run();
    // o módulo refatorado fica em src/io
    run();
    // Movido de player.rs para a fila //~ narrative-comment
    run();
    // o arquivo é movido de A para B
    run();
    // Substituído por um vec, porque a ordem importa //~ narrative-comment
    run();
    // o caractere inválido é substituído por '?'
    run();
    // Versão antiga: percorria todas as chaves //~ narrative-comment
    run();
    // Versão nova: busca binária, porque as chaves são ordenadas //~ narrative-comment
    run();
    // compara a versão antiga com a versão nova
    run();
}
