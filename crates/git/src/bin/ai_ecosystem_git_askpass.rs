//! Executável auxiliar para `GIT_ASKPASS`: recebe o prompt do `git`, consulta o servidor
//! efêmero em `127.0.0.1` via nonce de uso único e imprime a credencial no stdout.

fn main() {
    let codigo = ai_ecosystem_git::credencial::executar_modo_askpass();
    std::process::exit(codigo);
}
