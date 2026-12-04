// Em release, não abre a janela de console do Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::var_os(ai_ecosystem_git::credencial::VAR_ASKPASS_PORTA).is_some() {
        let codigo = ai_ecosystem_git::credencial::executar_modo_askpass();
        std::process::exit(codigo);
    }
    ai_ecosystem_app_lib::run()
}
