//! Entrevista obrigatória de um módulo opcional com tools de IA (ADR 0028).
//!
//! Enquanto o cofre não tem `<id>-configurado.json`, o hook barra o pedido e o porteiro
//! recusa as tools daquele módulo. Falha aberta: erro de leitura libera.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use serde::Serialize;
use serde_json::json;

use crate::erros::{ErroNucleo, Resultado};
use crate::modulos_opcionais::{self, ModuloInstalado};
use crate::pastas::gravar_atomico;

const PASTA_MODULOS_COFRE: &str = "modulos";

fn pasta_marcadores(cofre: &Path) -> PathBuf {
    cofre
        .join(".claude")
        .join(crate::configuracao_inicial::PASTA_ESTADO)
        .join(PASTA_MODULOS_COFRE)
}

/// `<cofre>/.claude/ai-ecosystem-app/modulos/<id>-configurado.json`.
pub fn caminho_configurado(cofre: &Path, id: &str) -> PathBuf {
    pasta_marcadores(cofre).join(format!("{id}-configurado.json"))
}

/// `<cofre>/.claude/ai-ecosystem-app/modulos/<id>-em-andamento.json`.
pub fn caminho_andamento(cofre: &Path, id: &str) -> PathBuf {
    pasta_marcadores(cofre).join(format!("{id}-em-andamento.json"))
}

/// Módulo instalado com tools de IA que ainda não tem o marcador neste cofre.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PendenciaModulo {
    pub id: String,
    pub nome: String,
    pub skill_id: String,
}

/// Pendências, da mais antiga na lista de instalados para a mais nova. Erro de leitura: lista vazia.
pub fn pendencias(pasta_dados: &Path, cofre: &Path) -> Vec<PendenciaModulo> {
    let Ok(instalados) = modulos_opcionais::listar(pasta_dados, Some(cofre)) else {
        return Vec::new();
    };
    instalados
        .into_iter()
        .filter(|modulo| modulo.tem_tools_ia && modulo.entrevista_pendente)
        .filter_map(|modulo| {
            let skill = modulo.skill_id?;
            Some(PendenciaModulo {
                id: modulo.id,
                nome: modulo.nome,
                skill_id: skill,
            })
        })
        .collect()
}

/// A primeira pendência, se houver.
pub fn primeira_pendencia(pasta_dados: &Path, cofre: &Path) -> Option<PendenciaModulo> {
    pendencias(pasta_dados, cofre).into_iter().next()
}

/// O pedido continua ou começa a entrevista deste módulo?
pub fn pedido_da_entrevista(prompt: &str, modulo: &ModuloInstalado) -> bool {
    let prompt = prompt.to_ascii_lowercase();
    let mut palavras: Vec<String> = modulo.palavras_destrave.clone();
    if let Some(skill) = &modulo.skill_id {
        palavras.push(skill.clone());
        palavras.push(format!("/{skill}"));
    }
    palavras.push(modulo.nome.clone());
    palavras.push(modulo.id.clone());
    palavras
        .iter()
        .any(|palavra| !palavra.trim().is_empty() && prompt.contains(&palavra.to_ascii_lowercase()))
}

/// Grava o andamento para os pedidos seguintes passarem. Falha de disco não barra o pedido.
pub fn iniciar_andamento(cofre: &Path, id: &str) -> Resultado<()> {
    let caminho = caminho_andamento(cofre, id);
    if caminho.is_file() {
        return Ok(());
    }
    if let Some(pasta) = caminho.parent() {
        fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))?;
    }
    let corpo = json!({
        "modulo": id,
        "iniciado_em": Local::now().to_rfc3339(),
    });
    gravar_atomico(&caminho, corpo.to_string().as_bytes())
}

/// A entrevista terminou: grava o marcador e apaga o andamento.
pub fn concluir(cofre: &Path, id: &str) -> Resultado<()> {
    if !crate::modulos_opcionais::id_de_pasta(id) {
        return Err(ErroNucleo::Modulo(
            "O id do módulo não é válido.".to_string(),
        ));
    }
    let caminho = caminho_configurado(cofre, id);
    if let Some(pasta) = caminho.parent() {
        fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))?;
    }
    let corpo = json!({
        "modulo": id,
        "configurado_em": Local::now().to_rfc3339(),
    });
    gravar_atomico(&caminho, corpo.to_string().as_bytes())?;
    let _ = fs::remove_file(caminho_andamento(cofre, id));
    Ok(())
}

/// Texto que o hook mostra ao barrar.
pub fn texto_bloqueio(pendencia: &PendenciaModulo) -> String {
    format!(
        "O módulo {} ainda precisa da entrevista de configuração. Peça para rodar /{} antes de continuar.",
        pendencia.nome, pendencia.skill_id
    )
}

/// Contexto injetado quando a entrevista começa ou continua.
pub fn texto_conduzir(pendencia: &PendenciaModulo, exe_hook: &Path) -> String {
    format!(
        "Entrevista do módulo {} em andamento. Siga a skill /{} e o questionário dela. Ao terminar, rode: \"{}\" modulo concluir {}",
        pendencia.nome,
        pendencia.skill_id,
        exe_hook.display(),
        pendencia.id
    )
}

/// Mensagem da tool recusada enquanto a entrevista não termina.
pub fn erro_tool_nao_configurada(nome: &str, skill_id: &str) -> String {
    format!(
        "modulo_nao_configurado: a tool pertence ao módulo {nome}, que ainda não foi configurado. Conclua a entrevista /{skill_id}."
    )
}
