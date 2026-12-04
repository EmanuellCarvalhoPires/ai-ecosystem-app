//! Exportação do relatório: um zip com o manifesto, o dicionário de campos, o método das
//! estimativas, as instruções para a IA que vai consolidar os zips, os dados em JSON/JSONL e os
//! prints e anexos dos bugs. Nada é enviado pela rede.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use ai_ecosystem_core::pastas::ARQUIVO_USO;
use ai_ecosystem_core::uso::{BancoUso, ErroDiario, UsoDiario, BYTES_POR_TOKEN};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Map, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::armazem::{Armazem, EventoDiario, Pedido};
use crate::bugs::{caminho_arquivo, listar_bugs, Bug};
use crate::config::{formatar, pasta_relatorio, ConfigRelatorio};
use crate::mascaramento::{mascarar, mascarar_e_cortar};
use crate::{ARQUIVO_BANCO, VERSAO_ESQUEMA};

const LEIA_ME: &str = include_str!("../recursos/LEIA-ME.md");
const INSTRUCOES_IA: &str = include_str!("../recursos/INSTRUCOES-PARA-IA.md");
const METODO: &str = include_str!("../recursos/METODO-DAS-ESTIMATIVAS.md");

/// Escolhas da exportação.
#[derive(Debug, Clone, Copy)]
pub struct OpcoesExportacao {
    /// Inclui o texto dos pedidos e o trecho das respostas (sempre mascarados).
    pub incluir_conversas: bool,
}

/// O que foi gravado.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ResultadoExportacao {
    pub caminho: String,
    pub bytes: u64,
    pub pedidos: usize,
    pub bugs: usize,
    pub dias_com_uso: usize,
}

/// Nome sugerido para o zip: `relatorio-ai-ecosystem-<pessoa>-<aaaa-mm-dd>.zip`.
pub fn nome_sugerido(nome_pessoa: &str, agora: &DateTime<Utc>) -> String {
    let mut slug = String::new();
    for c in nome_pessoa.trim().to_lowercase().chars() {
        let base = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            outro => outro,
        };
        if base.is_ascii_alphanumeric() {
            slug.push(base);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    let pessoa = if slug.is_empty() { "pessoa" } else { slug };
    format!(
        "relatorio-ai-ecosystem-{pessoa}-{}.zip",
        agora.with_timezone(&chrono::Local).format("%Y-%m-%d")
    )
}

fn linhas_jsonl<T: Serialize>(itens: &[T]) -> Result<Vec<u8>, String> {
    let mut saida = Vec::new();
    for item in itens {
        serde_json::to_writer(&mut saida, item).map_err(|e| e.to_string())?;
        saida.push(b'\n');
    }
    Ok(saida)
}

/// Linha de `uso_tools_diario.jsonl`.
#[derive(Debug, Serialize)]
struct LinhaUsoTool<'a> {
    dia: &'a str,
    agente: &'a str,
    tool: &'a str,
    destino: &'a str,
    chamadas: i64,
    erros: i64,
    duracao_media_ms: f64,
    duracao_max_ms: i64,
    bytes_resposta: i64,
    tokens_resposta_estimados: i64,
}

fn linha_uso(u: &UsoDiario) -> LinhaUsoTool<'_> {
    LinhaUsoTool {
        dia: &u.dia,
        agente: &u.agente,
        tool: &u.tool,
        destino: &u.destino,
        chamadas: u.chamadas,
        erros: u.erros,
        duracao_media_ms: if u.chamadas > 0 {
            u.duracao_total_ms as f64 / u.chamadas as f64
        } else {
            0.0
        },
        duracao_max_ms: u.duracao_max_ms,
        bytes_resposta: u.bytes_total,
        tokens_resposta_estimados: (u.bytes_total.max(0) as u64).div_ceil(BYTES_POR_TOKEN) as i64,
    }
}

fn somar_opcional(total: &mut Option<i64>, valor: Option<i64>) {
    if let Some(v) = valor {
        *total = Some(total.unwrap_or(0) + v);
    }
}

/// Totais prontos para leitura rápida.
fn montar_resumo(
    pedidos: &[Pedido],
    uso: &[UsoDiario],
    eventos: &[EventoDiario],
    bugs: &[Bug],
) -> Value {
    let mut agentes: BTreeMap<String, Vec<&Pedido>> = BTreeMap::new();
    for p in pedidos {
        agentes.entry(p.agente.clone()).or_default().push(p);
    }
    let mut por_agente = Map::new();
    for (agente, lista) in &agentes {
        let feitos: Vec<&&Pedido> = lista.iter().filter(|p| p.tipo == "pedido").collect();
        let com_tokens: Vec<&&Pedido> = lista.iter().filter(|p| p.tokens_informados).collect();
        let mut entrada = None;
        let mut saida = None;
        let mut cache_criacao = None;
        let mut cache_leitura = None;
        for p in &com_tokens {
            somar_opcional(&mut entrada, p.tokens_entrada);
            somar_opcional(&mut saida, p.tokens_saida);
            somar_opcional(&mut cache_criacao, p.tokens_cache_criacao);
            somar_opcional(&mut cache_leitura, p.tokens_cache_leitura);
        }
        let mut economia = None;
        let mut pedidos_com_economia = 0;
        for p in lista.iter() {
            if p.economia_tokens_estimada.is_some() {
                pedidos_com_economia += 1;
            }
            somar_opcional(&mut economia, p.economia_tokens_estimada);
        }
        let detalhados: Vec<&&Pedido> = lista.iter().filter(|p| p.tools_detalhadas).collect();
        let soma =
            |f: fn(&Pedido) -> Option<i64>| -> i64 { detalhados.iter().filter_map(|p| f(p)).sum() };
        let com_ai = detalhados
            .iter()
            .filter(|p| p.tools_ai_ecosystem.unwrap_or(0) > 0)
            .count();
        let duracao_media = if feitos.is_empty() {
            Value::Null
        } else {
            json!(feitos.iter().map(|p| p.duracao_s).sum::<i64>() as f64 / feitos.len() as f64)
        };
        let observacao_tokens = if com_tokens.is_empty() {
            Value::String("O agente não informou o uso de tokens nestes pedidos.".to_string())
        } else if com_tokens.len() < lista.len() {
            Value::String(format!(
                "{} de {} pedidos sem tokens informados ficaram fora das somas.",
                lista.len() - com_tokens.len(),
                lista.len()
            ))
        } else {
            Value::Null
        };
        por_agente.insert(
            agente.clone(),
            json!({
                "pedidos": feitos.len(),
                "pedidos_de_subagente": lista.len() - feitos.len(),
                "pedidos_com_tokens_informados": com_tokens.len(),
                "tokens_medidos": {
                    "entrada": entrada,
                    "saida": saida,
                    "cache_criacao": cache_criacao,
                    "cache_leitura": cache_leitura,
                    "observacao": observacao_tokens,
                },
                "economia_estimada": {
                    "tokens": economia,
                    "pedidos_com_estimativa": pedidos_com_economia,
                    "rotulo": "Estimativa; veja METODO-DAS-ESTIMATIVAS.md",
                },
                "duracao_media_s": duracao_media,
                "pedidos_com_tools_detalhadas": detalhados.len(),
                "pedidos_que_usaram_ai_ecosystem": com_ai,
                "tools_total": soma(|p| p.tools_total),
                "tools_ai_ecosystem": soma(|p| p.tools_ai_ecosystem),
                "tools_erros": soma(|p| p.tools_erros),
                "buscas": soma(|p| p.buscas),
            }),
        );
    }

    let mut tools: BTreeMap<&str, (i64, i64, i64)> = BTreeMap::new();
    for u in uso {
        let t = tools.entry(&u.tool).or_default();
        t.0 += u.chamadas;
        t.1 += u.erros;
        t.2 += u.duracao_total_ms;
    }
    let mut ranking: Vec<(&&str, &(i64, i64, i64))> = tools.iter().collect();
    ranking.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    let tools_mais_usadas: Vec<Value> = ranking
        .iter()
        .take(30)
        .map(|(tool, (chamadas, erros, duracao))| {
            json!({
                "tool": tool,
                "chamadas": chamadas,
                "erros": erros,
                "taxa_erro": if *chamadas > 0 { *erros as f64 / *chamadas as f64 } else { 0.0 },
                "duracao_media_ms": if *chamadas > 0 { *duracao as f64 / *chamadas as f64 } else { 0.0 },
            })
        })
        .collect();

    let mut modulos: BTreeMap<String, i64> = BTreeMap::new();
    let mut minutos = 0;
    let mut dias_app: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for e in eventos {
        dias_app.insert(&e.dia);
        match e.tipo.as_str() {
            "modulo" | "aba" => {
                *modulos
                    .entry(format!("{}:{}", e.tipo, e.chave))
                    .or_insert(0) += e.total
            }
            "tempo_ativo" => minutos += e.total,
            _ => {}
        }
    }

    json!({
        "versao_esquema": VERSAO_ESQUEMA,
        "por_agente": por_agente,
        "tools_mais_usadas": tools_mais_usadas,
        "chamadas_de_tools": uso.iter().map(|u| u.chamadas).sum::<i64>(),
        "erros_de_tools": uso.iter().map(|u| u.erros).sum::<i64>(),
        "app": {
            "dias_com_uso": dias_app.len(),
            "minutos_ativos": minutos,
            "aberturas": modulos,
        },
        "bugs_reportados": bugs.len(),
    })
}

/// Período (primeiro e último dia) dos dados.
fn periodo(pedidos: &[Pedido], uso: &[UsoDiario], eventos: &[EventoDiario]) -> Value {
    let mut dias: Vec<String> = pedidos
        .iter()
        .map(|p| p.inicio.get(..10).unwrap_or("").to_string())
        .collect();
    dias.extend(uso.iter().map(|u| u.dia.clone()));
    dias.extend(eventos.iter().map(|e| e.dia.clone()));
    dias.retain(|d| !d.is_empty());
    dias.sort();
    json!({ "de": dias.first(), "ate": dias.last() })
}

/// Gera o zip em `destino`. O arquivo é montado com outro nome e só ganha o nome final no fim.
pub fn exportar(
    pasta_dados: &Path,
    destino: &Path,
    opcoes: OpcoesExportacao,
    config: &ConfigRelatorio,
    versao_app: &str,
    agora: &DateTime<Utc>,
) -> Result<ResultadoExportacao, String> {
    // Dados das tools (agregados diários, que passam dos 90 dias do Inspector).
    let caminho_uso = pasta_dados.join(ARQUIVO_USO);
    let (uso, erros): (Vec<UsoDiario>, Vec<ErroDiario>) = if caminho_uso.exists() {
        let banco = BancoUso::abrir(&caminho_uso).map_err(|e| e.to_string())?;
        (
            banco.listar_uso_diario().map_err(|e| e.to_string())?,
            banco.listar_erros_diarios().map_err(|e| e.to_string())?,
        )
    } else {
        (Vec::new(), Vec::new())
    };
    // Todo texto livre passa pelo mascaramento: nomes de agente (vêm da configuração dos
    // clientes), de tool e de destino também, por precaução.
    let uso: Vec<UsoDiario> = uso
        .into_iter()
        .map(|mut u| {
            u.agente = mascarar(&u.agente);
            u.tool = mascarar(&u.tool);
            u.destino = mascarar(&u.destino);
            u
        })
        .collect();
    let erros: Vec<ErroDiario> = erros
        .into_iter()
        .map(|mut e| {
            e.agente = mascarar(&e.agente);
            e.tool = mascarar(&e.tool);
            e.mensagem = mascarar_e_cortar(&e.mensagem, 300);
            e
        })
        .collect();

    // Conversas e eventos do app.
    let caminho_banco = pasta_relatorio(pasta_dados).join(ARQUIVO_BANCO);
    let (mut pedidos, eventos) = if caminho_banco.exists() {
        let armazem = Armazem::abrir(&caminho_banco)?;
        (armazem.listar_pedidos()?, armazem.listar_eventos()?)
    } else {
        (Vec::new(), Vec::new())
    };
    for p in &mut pedidos {
        p.projeto = p.projeto.as_deref().map(mascarar);
        p.modelo = p.modelo.as_deref().map(mascarar);
        let mut nomes: BTreeMap<String, i64> = BTreeMap::new();
        for (nome, total) in std::mem::take(&mut p.tools_nomes) {
            *nomes.entry(mascarar(&nome)).or_insert(0) += total;
        }
        p.tools_nomes = nomes;
        if opcoes.incluir_conversas {
            // Mascara de novo: com o cofre de segredos destravado, os valores dele também saem.
            p.texto_pedido = p.texto_pedido.as_deref().map(mascarar);
            p.trecho_resposta = p.trecho_resposta.as_deref().map(mascarar);
        } else {
            p.texto_pedido = None;
            p.trecho_resposta = None;
        }
    }

    // Bugs: título, texto e nomes dos arquivos mascarados; o conteúdo dos prints e anexos vai
    // como está. `copias` liga o nome original (para ler o arquivo) ao nome no zip.
    let mut copias: Vec<(String, String, String)> = Vec::new();
    let bugs: Vec<Bug> = listar_bugs(pasta_dados)
        .into_iter()
        .map(|mut b| {
            b.titulo = mascarar(&b.titulo);
            b.texto = mascarar(&b.texto);
            let mut usados: Vec<String> = Vec::new();
            for arquivo in &mut b.arquivos {
                let mut nome = mascarar(&arquivo.nome).replace(['/', '\\'], "-");
                if usados.iter().any(|u| u.eq_ignore_ascii_case(&nome)) {
                    nome = format!("{}-{nome}", usados.len() + 1);
                }
                usados.push(nome.clone());
                copias.push((b.id.clone(), arquivo.nome.clone(), nome.clone()));
                arquivo.nome = nome;
            }
            b
        })
        .collect();

    let resumo = montar_resumo(&pedidos, &uso, &eventos, &bugs);
    let linhas_uso: Vec<LinhaUsoTool<'_>> = uso.iter().map(linha_uso).collect();
    let dias_com_uso = resumo["app"]["dias_com_uso"].as_u64().unwrap_or(0) as usize;
    let manifesto = json!({
        "versao_esquema": VERSAO_ESQUEMA,
        "gerado_em": formatar(agora),
        "versao_app": versao_app,
        "pessoa": config.nome_pessoa,
        "periodo": periodo(&pedidos, &uso, &eventos),
        "coleta": {
            "ligada": config.coleta_ligada,
            "desde": config.coleta_desde,
            "periodos_desligada": config.periodos_desligada,
        },
        "incluiu_conversas": opcoes.incluir_conversas,
        "contagens": {
            "pedidos": pedidos.len(),
            "uso_tools_diario": uso.len(),
            "erros_tools": erros.len(),
            "uso_app_diario": eventos.len(),
            "bugs": bugs.len(),
        },
        "aviso": "Gerado no computador da pessoa; nada foi enviado pela rede. Textos mascarados; prints e anexos dos bugs vão como foram enviados.",
    });

    let mut parcial_nome = destino.as_os_str().to_owned();
    parcial_nome.push(".parcial");
    let parcial = PathBuf::from(parcial_nome);
    if let Some(pai) = destino.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pai).map_err(|e| e.to_string())?;
    }
    let escrever = || -> Result<(), String> {
        let arquivo =
            File::create(&parcial).map_err(|e| format!("Não foi possível criar o zip: {e}"))?;
        let mut zip = ZipWriter::new(BufWriter::new(arquivo));
        let opcoes_zip =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut gravar = |nome: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(nome, opcoes_zip)
                .map_err(|e| e.to_string())?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };
        let pretty = |v: &Value| serde_json::to_vec_pretty(v).map_err(|e| e.to_string());
        gravar("manifesto.json", &pretty(&manifesto)?)?;
        gravar("LEIA-ME.md", LEIA_ME.as_bytes())?;
        gravar("INSTRUCOES-PARA-IA.md", INSTRUCOES_IA.as_bytes())?;
        gravar("METODO-DAS-ESTIMATIVAS.md", METODO.as_bytes())?;
        gravar("dados/resumo.json", &pretty(&resumo)?)?;
        gravar("dados/pedidos.jsonl", &linhas_jsonl(&pedidos)?)?;
        gravar("dados/uso_tools_diario.jsonl", &linhas_jsonl(&linhas_uso)?)?;
        gravar("dados/erros_tools.jsonl", &linhas_jsonl(&erros)?)?;
        gravar("dados/uso_app_diario.jsonl", &linhas_jsonl(&eventos)?)?;
        gravar("dados/bugs.jsonl", &linhas_jsonl(&bugs)?)?;
        for (id, original, no_zip) in &copias {
            let origem = caminho_arquivo(pasta_dados, id, original)?;
            let bytes = std::fs::read(&origem).map_err(|e| e.to_string())?;
            gravar(&format!("bugs/{id}/{no_zip}"), &bytes)?;
        }
        let mut escritor = zip.finish().map_err(|e| e.to_string())?;
        escritor.flush().map_err(|e| e.to_string())?;
        Ok(())
    };
    if let Err(erro) = escrever() {
        let _ = std::fs::remove_file(&parcial);
        return Err(erro);
    }
    if destino.exists() {
        std::fs::remove_file(destino)
            .map_err(|e| format!("Não foi possível substituir o arquivo: {e}"))?;
    }
    std::fs::rename(&parcial, destino).map_err(|e| {
        let _ = std::fs::remove_file(&parcial);
        format!("Não foi possível gravar o zip: {e}")
    })?;
    let bytes = std::fs::metadata(destino).map(|m| m.len()).unwrap_or(0);
    Ok(ResultadoExportacao {
        caminho: destino.display().to_string(),
        bytes,
        pedidos: pedidos.len(),
        bugs: bugs.len(),
        dias_com_uso,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nome_sugerido_tira_acentos_e_espacos() {
        let agora = Utc::now();
        let nome = nome_sugerido("  João da Silva ", &agora);
        assert!(
            nome.starts_with("relatorio-ai-ecosystem-joao-da-silva-"),
            "{nome}"
        );
        assert!(nome.ends_with(".zip"));
        assert!(nome_sugerido("", &agora).starts_with("relatorio-ai-ecosystem-pessoa-"));
    }
}
