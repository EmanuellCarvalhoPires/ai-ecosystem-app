//! Testes com dados reais (somente leitura) para o módulo `ai-ecosystem-logs`.
//!
//! Todos os testes ficam ignorados por padrão e nunca alteram o cofre, `~/.claude` nem `~/.gemini`.
//! Gravam apenas em pastas temporárias e imprimem só contagens, hashes e booleanos.
//! Execute com: `cargo test -p ai-ecosystem-logs --test reais -- --ignored --nocapture`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use ai_ecosystem_core::config::ModoLogs;
use ai_ecosystem_core::integracao::{
    caminho_settings_pessoal, pasta_pessoal, situacao_hooks_logs_claude, NOME_EXE_HOOK,
};
use ai_ecosystem_logs::antigravity_banco::{ler_resumos, ler_workspace_do_blob, ResumoConversa};
use ai_ecosystem_logs::antigravity_sync::homes_antigravity;
use ai_ecosystem_logs::antigravity_transcript::ler_transcript_full;
use ai_ecosystem_logs::checkpoints::Checkpoints;
use ai_ecosystem_logs::classificar::{eh_nao_interativa, pai_do_fork};
use ai_ecosystem_logs::localizador::Localizador;
use ai_ecosystem_logs::motor::{ConfigMotor, Motor, OpcoesSync};
use ai_ecosystem_logs::projetos::RastreadorProjetos;
use ai_ecosystem_logs::transcript::{analisar_texto, OpcoesTranscript};
use ai_ecosystem_logs::CAMINHO_CHECKPOINTS_PLUGIN;
use regex::Regex;
use tempfile::TempDir;

static COFRE_REAL: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    std::env::var("AIE_COFRE_REAL").expect("defina a variável de ambiente AIE_COFRE_REAL")
});

fn normalizar_texto(texto: &str) -> String {
    let sem_bom = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    sem_bom.replace("\r\n", "\n").replace('\r', "\n")
}

fn sha256_hex(dados: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (dados.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(dados.len() + 64);
    msg.extend_from_slice(dados);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for bloco in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, parte) in bloco.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*parte);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for palavra in h {
        hex.push_str(&format!("{palavra:08x}"));
    }
    hex
}

#[derive(Default)]
struct FrontmatterNota {
    tags: Vec<String>,
    jsonl_caminho: Option<String>,
}

fn limpar_valor_yaml(valor: &str) -> String {
    valor
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string()
}

fn extrair_frontmatter(conteudo: &str) -> Option<FrontmatterNota> {
    let mut linhas = conteudo.lines();
    if linhas.next()?.trim() != "---" {
        return None;
    }

    let mut fm = FrontmatterNota::default();
    let mut em_tags = false;

    for linha in linhas {
        let aparada = linha.trim();
        if aparada == "---" {
            return Some(fm);
        }

        if em_tags {
            if let Some(item) = aparada.strip_prefix('-') {
                let tag = limpar_valor_yaml(item);
                if !tag.is_empty() {
                    fm.tags.push(tag);
                }
                continue;
            }
            if !aparada.is_empty() && !linha.starts_with(' ') && !linha.starts_with('\t') {
                em_tags = false;
            }
        }

        if let Some(resto) = aparada.strip_prefix("tags:") {
            let valor = resto.trim();
            if valor.starts_with('[') && valor.ends_with(']') {
                for item in valor[1..valor.len() - 1].split(',') {
                    let tag = limpar_valor_yaml(item);
                    if !tag.is_empty() {
                        fm.tags.push(tag);
                    }
                }
                em_tags = false;
            } else if valor.is_empty() {
                em_tags = true;
            } else {
                fm.tags.push(limpar_valor_yaml(valor));
                em_tags = false;
            }
            continue;
        }

        if let Some(resto) = aparada.strip_prefix("jsonl_caminho:") {
            let caminho = limpar_valor_yaml(resto);
            if !caminho.is_empty() {
                fm.jsonl_caminho = Some(caminho);
            }
        }
    }

    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EntradaComparacao {
    carimbo: String,
    titulo: String,
    solicitacao: String,
    resposta: String,
}

fn normalizar_carimbo(carimbo: &str) -> String {
    let partes: Vec<&str> = carimbo.split('-').map(str::trim).collect();
    if partes.len() == 2 {
        format!("{} - {}", partes[0], partes[1])
    } else {
        carimbo.trim().to_string()
    }
}

fn extrair_campos_entrada(corpo: &str) -> (String, String) {
    let marcador_sol = "**Solicitação:**";
    let marcador_resp = "**Resposta:**";
    let marcador_cont = "\n\n**Resposta (continuação):**";

    let Some(idx_sol) = corpo.find(marcador_sol) else {
        return (String::new(), String::new());
    };
    let apos_sol = &corpo[idx_sol + marcador_sol.len()..];

    let Some(idx_resp) = apos_sol.find(marcador_resp) else {
        return (apos_sol.trim().to_string(), String::new());
    };

    let solicitacao = apos_sol[..idx_resp].trim().to_string();
    let resposta_bruta = apos_sol[idx_resp + marcador_resp.len()..].trim();
    let resposta = if resposta_bruta.contains(marcador_cont) {
        resposta_bruta
            .split(marcador_cont)
            .map(str::trim)
            .filter(|parte| !parte.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    } else {
        resposta_bruta.to_string()
    };

    (solicitacao, resposta)
}

fn extrair_entradas(conteudo: &str) -> Vec<EntradaComparacao> {
    let re = Regex::new(r"(?m)^##\s+.*?(\d{2}/\d{2}/\d{4}\s*-\s*\d{2}:\d{2})\s*-\s*(.*)$")
        .expect("regex de cabeçalho válida");

    let mut cabecalhos = Vec::new();
    for cap in re.captures_iter(conteudo) {
        let Some(total) = cap.get(0) else {
            continue;
        };
        let carimbo = cap
            .get(1)
            .map(|m| normalizar_carimbo(m.as_str()))
            .unwrap_or_default();
        let titulo = cap
            .get(2)
            .map(|m| m.as_str().trim().to_string())
            .unwrap_or_default();
        cabecalhos.push((total.start(), total.end(), carimbo, titulo));
    }

    let mut saida = Vec::with_capacity(cabecalhos.len());
    for i in 0..cabecalhos.len() {
        let (_, fim_cabecalho, ref carimbo, ref titulo) = cabecalhos[i];
        let fim_secao = cabecalhos
            .get(i + 1)
            .map(|(inicio, _, _, _)| *inicio)
            .unwrap_or(conteudo.len());
        let corpo = conteudo[fim_cabecalho..fim_secao].trim();
        let (solicitacao, resposta) = extrair_campos_entrada(corpo);
        saida.push(EntradaComparacao {
            carimbo: carimbo.clone(),
            titulo: titulo.clone(),
            solicitacao,
            resposta,
        });
    }

    saida
}

fn chavear_entradas(
    entradas: &[EntradaComparacao],
) -> HashMap<(String, usize), &EntradaComparacao> {
    let mut contadores: HashMap<String, usize> = HashMap::new();
    let mut mapa = HashMap::with_capacity(entradas.len());

    for entrada in entradas {
        let ordinal = {
            let entry = contadores.entry(entrada.carimbo.clone()).or_insert(0);
            let atual = *entry;
            *entry += 1;
            atual
        };
        mapa.insert((entrada.carimbo.clone(), ordinal), entrada);
    }

    mapa
}

#[test]
#[ignore]
fn real_claude_le_transcripts_sem_erro() {
    let pasta_claude = pasta_pessoal().join(".claude");
    assert!(
        pasta_claude.join("projects").is_dir(),
        "pasta projects do Claude não encontrada"
    );

    let localizador = Localizador::novo(pasta_claude);
    let transcripts: Vec<_> = localizador
        .listar_transcripts()
        .into_iter()
        .take(200)
        .collect();

    let mut total_turnos = 0usize;
    let mut nao_interativas = 0usize;
    let mut forks = 0usize;
    let mut por_entrypoint: BTreeMap<String, usize> = BTreeMap::new();
    let mut erros_leitura = 0usize;

    for info in &transcripts {
        let Ok(bytes) = fs::read(&info.caminho) else {
            erros_leitura += 1;
            continue;
        };
        let texto = String::from_utf8_lossy(&bytes);
        let estado = analisar_texto(&texto, &OpcoesTranscript::default());
        let sessao_json = localizador.ler_sessao_json(&info.id);

        total_turnos += estado.turnos.len();
        if eh_nao_interativa(&estado, sessao_json.as_ref()) {
            nao_interativas += 1;
        }
        if pai_do_fork(&estado.ids_sessao, &info.id).is_some() {
            forks += 1;
        }
        let ep = estado
            .entrypoint
            .clone()
            .unwrap_or_else(|| "<ausente>".to_string());
        *por_entrypoint.entry(ep).or_insert(0) += 1;
    }

    println!(
        "[real_claude] transcripts_lidos={} erros_leitura={} total_turnos={} nao_interativas={} forks={} por_entrypoint={:?}",
        transcripts.len(),
        erros_leitura,
        total_turnos,
        nao_interativas,
        forks,
        por_entrypoint
    );
    assert!(
        !transcripts.is_empty(),
        "esperado ao menos 1 transcript em ~/.claude/projects"
    );
}

#[test]
#[ignore]
fn real_paridade_com_notas_do_plugin() {
    let cofre = PathBuf::from(COFRE_REAL.as_str());
    let pasta_logs = cofre.join("Knowledge").join("Logs");
    assert!(
        pasta_logs.is_dir(),
        "Knowledge/Logs não encontrada no cofre"
    );

    let mut candidatos_arquivos: Vec<PathBuf> = fs::read_dir(&pasta_logs)
        .expect("falha ao listar Knowledge/Logs")
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        })
        .collect();
    // Ordem determinística do mais recente para o mais antigo pelo nome de arquivo.
    candidatos_arquivos.sort();
    candidatos_arquivos.reverse();

    struct Candidato {
        conteudo_plugin: String,
        jsonl: PathBuf,
    }

    let mut escolhidos: Vec<Candidato> = Vec::new();
    for caminho in candidatos_arquivos {
        if escolhidos.len() >= 5 {
            break;
        }
        let Ok(bytes) = fs::read(&caminho) else {
            continue;
        };
        let conteudo = normalizar_texto(&String::from_utf8_lossy(&bytes));
        let Some(fm) = extrair_frontmatter(&conteudo) else {
            continue;
        };
        let tem_claude = fm.tags.iter().any(|t| t == "claude");
        let eh_fork_ou_sub = fm.tags.iter().any(|t| t == "fork" || t == "subagente");
        if !tem_claude || eh_fork_ou_sub {
            continue;
        }
        let Some(jsonl_str) = fm.jsonl_caminho else {
            continue;
        };
        let jsonl = PathBuf::from(&jsonl_str);
        if !jsonl.is_file() {
            continue;
        }
        if extrair_entradas(&conteudo).is_empty() {
            continue;
        }
        let Some(sessao_id) = jsonl.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(bytes_jsonl) = fs::read(&jsonl) else {
            continue;
        };
        let texto_jsonl = String::from_utf8_lossy(&bytes_jsonl);
        let estado = analisar_texto(&texto_jsonl, &OpcoesTranscript::default());
        if pai_do_fork(&estado.ids_sessao, sessao_id).is_some() {
            continue;
        }
        escolhidos.push(Candidato {
            conteudo_plugin: conteudo,
            jsonl,
        });
    }

    assert!(
        !escolhidos.is_empty(),
        "nenhuma nota elegível do plugin encontrada em Knowledge/Logs"
    );

    let pasta_claude = pasta_pessoal().join(".claude");
    let temp_saida = TempDir::new().expect("tempdir de saída");
    let temp_cp = TempDir::new().expect("tempdir de checkpoints");

    let cfg = ConfigMotor {
        cofre: cofre.clone(),
        saida: temp_saida.path().to_path_buf(),
        pasta_claude,
        modo: ModoLogs::Ativo,
        ..ConfigMotor::default()
    };
    let checkpoints = Checkpoints::vazio(temp_cp.path().join("checkpoints.json"));
    let rastreador = RastreadorProjetos::novo(cofre, Vec::new());
    let motor = Motor::novo(cfg, checkpoints, rastreador);

    let mut total_comuns = 0usize;
    let mut total_iguais = 0usize;
    let mut total_diferentes = 0usize;

    for (indice, item) in escolhidos.iter().enumerate() {
        let res = motor.sincronizar_transcript(
            &item.jsonl,
            OpcoesSync {
                forcar: true,
                descarregar: false,
            },
        );

        let nota_rel = match res.nota {
            Some(ref rel) => rel.clone(),
            None => {
                println!(
                    "[real_paridade] nota[{indice}] sem saída gerada: status={:?} detalhe={:?}",
                    res.status, res.detalhe
                );
                continue;
            }
        };

        let caminho_gerado = temp_saida.path().join(&nota_rel);
        let bytes_gerado =
            fs::read(&caminho_gerado).expect("nota gerada deve existir na saída temporária");
        let conteudo_motor = normalizar_texto(&String::from_utf8_lossy(&bytes_gerado));

        let entradas_plugin = extrair_entradas(&item.conteudo_plugin);
        let entradas_motor = extrair_entradas(&conteudo_motor);

        let mapa_plugin = chavear_entradas(&entradas_plugin);
        let mapa_motor = chavear_entradas(&entradas_motor);

        let mut comuns = 0usize;
        let mut iguais = 0usize;
        let mut diferentes = 0usize;
        let mut dif_titulo = 0usize;
        let mut dif_solicitacao = 0usize;
        let mut dif_resposta = 0usize;

        for (chave, entrada_motor) in &mapa_motor {
            if let Some(entrada_plugin) = mapa_plugin.get(chave) {
                comuns += 1;
                if *entrada_plugin == *entrada_motor {
                    iguais += 1;
                } else {
                    diferentes += 1;
                    if entrada_plugin.titulo != entrada_motor.titulo {
                        dif_titulo += 1;
                    }
                    if entrada_plugin.solicitacao != entrada_motor.solicitacao {
                        dif_solicitacao += 1;
                    }
                    if entrada_plugin.resposta != entrada_motor.resposta {
                        dif_resposta += 1;
                    }
                }
            }
        }

        total_comuns += comuns;
        total_iguais += iguais;
        total_diferentes += diferentes;

        println!(
            "[real_paridade] nota[{indice}] entradas_plugin={} entradas_motor={} comuns={} iguais={} diferentes={} (titulo={}, solicitacao={}, resposta={})",
            entradas_plugin.len(),
            entradas_motor.len(),
            comuns,
            iguais,
            diferentes,
            dif_titulo,
            dif_solicitacao,
            dif_resposta
        );
    }

    assert!(
        total_comuns > 0,
        "esperado ao menos 1 entrada em comum nas notas comparadas"
    );
    let percentual = (total_iguais as f64) * 100.0 / (total_comuns as f64);
    println!(
        "[real_paridade] total_notas={} total_comuns={} total_iguais={} total_diferentes={} coincidencia={:.2}%",
        escolhidos.len(),
        total_comuns,
        total_iguais,
        total_diferentes,
        percentual
    );

    assert!(
        total_iguais * 10 >= total_comuns * 9,
        "paridade abaixo de 90%: {total_iguais}/{total_comuns} ({percentual:.2}%)"
    );
}

#[test]
#[ignore]
fn real_antigravity_le_transcript_full() {
    let pessoal = pasta_pessoal();
    let homes = homes_antigravity(&pessoal);

    struct ItemAntigravity {
        home: PathBuf,
        id: String,
        transcript: PathBuf,
        mtime_ms: u64,
    }

    let mut itens: Vec<ItemAntigravity> = Vec::new();
    for home in &homes {
        let brain = home.join("brain");
        let Ok(entradas) = fs::read_dir(&brain) else {
            continue;
        };
        for entrada in entradas.flatten() {
            let dir = entrada.path();
            if !dir.is_dir() {
                continue;
            }
            let Some(id) = dir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let t = dir
                .join(".system_generated")
                .join("logs")
                .join("transcript_full.jsonl");
            if !t.is_file() {
                continue;
            }
            let mtime_ms = fs::metadata(&t)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|st| st.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
            itens.push(ItemAntigravity {
                home: home.clone(),
                id: id.to_string(),
                transcript: t,
                mtime_ms,
            });
        }
    }

    itens.sort_by(|a, b| b.mtime_ms.cmp(&a.mtime_ms).then_with(|| a.id.cmp(&b.id)));
    itens.truncate(50);

    let mut resumos_por_home: HashMap<PathBuf, HashMap<String, ResumoConversa>> = HashMap::new();
    for item in &itens {
        resumos_por_home
            .entry(item.home.clone())
            .or_insert_with(|| {
                ler_resumos(&item.home.join("conversation_summaries.db"))
                    .into_iter()
                    .map(|r| (r.id.clone(), r))
                    .collect()
            });
    }

    let mut total_turnos = 0usize;
    let mut sem_workspace = 0usize;
    let mut aninhadas = 0usize;

    for item in &itens {
        let Ok(bytes) = fs::read(&item.transcript) else {
            continue;
        };
        let texto = String::from_utf8_lossy(&bytes);
        let turnos = ler_transcript_full(&texto);
        total_turnos += turnos.len();

        let resumo = resumos_por_home
            .get(&item.home)
            .and_then(|mapa| mapa.get(&item.id));
        if resumo.is_some_and(|r| r.aninhada) {
            aninhadas += 1;
        }
        let db = item
            .home
            .join("conversations")
            .join(format!("{}.db", item.id));
        let workspace = resumo
            .and_then(|r| r.workspaces.first().cloned())
            .or_else(|| {
                if db.is_file() {
                    ler_workspace_do_blob(&db)
                } else {
                    None
                }
            });
        if workspace.is_none() {
            sem_workspace += 1;
        }
    }

    println!(
        "[real_antigravity] arquivos_lidos={} total_turnos={} sem_workspace={} aninhadas={}",
        itens.len(),
        total_turnos,
        sem_workspace,
        aninhadas
    );
}

#[test]
#[ignore]
fn real_importa_checkpoints_do_plugin() {
    let cofre = Path::new(COFRE_REAL.as_str());
    let origem = cofre.join(CAMINHO_CHECKPOINTS_PLUGIN);
    assert!(
        origem.is_file(),
        "checkpoints.json do plugin não encontrado"
    );

    let bytes_antes = fs::read(&origem).expect("leitura inicial do checkpoints.json");
    let hash_antes = sha256_hex(&bytes_antes);

    let temp = TempDir::new().expect("tempdir");
    let destino = temp.path().join("checkpoints.json");
    let mut cp = Checkpoints::vazio(destino);
    let importados = cp
        .importar_do_plugin(&origem)
        .expect("importação do plugin deve ter sucesso");

    let bytes_depois = fs::read(&origem).expect("leitura final do checkpoints.json");
    let hash_depois = sha256_hex(&bytes_depois);

    assert_eq!(hash_antes, hash_depois, "hash do arquivo de origem mudou");
    assert_eq!(
        bytes_antes, bytes_depois,
        "conteúdo do arquivo de origem foi alterado"
    );

    let total_sessoes = cp.quantidade();
    let mut sessoes_com_nota_log = 0usize;
    let mut amostra_existe_direto = 0usize;
    let mut amostra_existe_com_md = 0usize;
    let mut amostra_termina_md = 0usize;
    let mut amostra_barra_normal = 0usize;
    let mut amostra_backslash = 0usize;
    let mut amostra_comeca_barra = 0usize;
    let mut amostra_contagem = 0usize;

    for (_, item) in cp.todos() {
        let Some(ref rel) = item.nota_log else {
            continue;
        };
        let aparado = rel.trim();
        if aparado.is_empty() {
            continue;
        }
        sessoes_com_nota_log += 1;

        if amostra_contagem < 20 {
            amostra_contagem += 1;
            let existe_direto = cofre.join(aparado).is_file();
            let termina_md = aparado.ends_with(".md");
            let existe_com_md = !termina_md && cofre.join(format!("{aparado}.md")).is_file();
            let barra_normal = aparado.contains('/');
            let backslash = aparado.contains('\\');
            let comeca_barra = aparado.starts_with('/') || aparado.starts_with('\\');

            if existe_direto {
                amostra_existe_direto += 1;
            }
            if existe_com_md {
                amostra_existe_com_md += 1;
            }
            if termina_md {
                amostra_termina_md += 1;
            }
            if barra_normal {
                amostra_barra_normal += 1;
            }
            if backslash {
                amostra_backslash += 1;
            }
            if comeca_barra {
                amostra_comeca_barra += 1;
            }

            println!(
                "[real_checkpoints] amostra[{amostra_contagem}] existe_direto={existe_direto} existe_com_md={existe_com_md} termina_md={termina_md} barra_normal={barra_normal} backslash={backslash} comeca_barra={comeca_barra}"
            );
        }
    }

    println!(
        "[real_checkpoints] sha256={hash_antes} importados={importados} total_sessoes={total_sessoes} com_nota_log={sessoes_com_nota_log} amostra={amostra_contagem} existe_direto={amostra_existe_direto} existe_com_md={amostra_existe_com_md} termina_md={amostra_termina_md} barra_normal={amostra_barra_normal} backslash={amostra_backslash} comeca_barra={amostra_comeca_barra}"
    );
    assert!(
        total_sessoes > 0,
        "esperado ao menos 1 checkpoint importado"
    );
}

#[test]
#[ignore]
fn real_situacao_hooks_logs() {
    let pessoal = pasta_pessoal();
    let settings = caminho_settings_pessoal(&pessoal);
    let exe = std::env::current_exe()
        .ok()
        .and_then(|atual| {
            atual
                .parent()
                .and_then(|deps| deps.parent())
                .map(|target| target.join(NOME_EXE_HOOK))
        })
        .unwrap_or_else(|| PathBuf::from(NOME_EXE_HOOK));

    let situacao = situacao_hooks_logs_claude(&settings, &exe);
    println!(
        "[real_hooks] settings_existe={} instalado={} exe_existe={} plugin_antigo={}",
        settings.is_file(),
        situacao.instalado,
        situacao.exe_existe,
        situacao.plugin_antigo
    );
}

/// Lê as conversas reais do Grok Build (`~/.cursor/projects`) e gera as notas numa pasta
/// temporária. Só lê `~/.cursor`; não grava no cofre nem nas pastas dos agentes.
#[test]
#[ignore]
fn real_grok_le_e_gera_notas_em_pasta_temporaria() {
    use ai_ecosystem_logs::grok::{pasta_projetos_grok, sincronizar_grok};

    let projetos = pasta_projetos_grok(&pasta_pessoal());
    if !projetos.is_dir() {
        println!("[real_grok] sem ~/.cursor/projects; nada a conferir");
        return;
    }
    let temp_saida = TempDir::new().expect("tempdir de saída");
    let temp_cp = TempDir::new().expect("tempdir de checkpoints");
    let cofre = PathBuf::from(COFRE_REAL.as_str());
    let cfg = ConfigMotor {
        cofre: cofre.clone(),
        saida: temp_saida.path().to_path_buf(),
        pasta_claude: temp_cp.path().join("claude-vazio"),
        modo: ModoLogs::Ativo,
        ..ConfigMotor::default()
    };
    let checkpoints = Checkpoints::vazio(temp_cp.path().join("checkpoints.json"));
    let motor = Motor::novo(
        cfg,
        checkpoints,
        RastreadorProjetos::novo(cofre, Vec::new()),
    );
    let resultados = sincronizar_grok(
        &motor,
        &projetos,
        OpcoesSync {
            forcar: true,
            descarregar: true,
        },
        None,
    );
    let mut por_status: BTreeMap<String, usize> = BTreeMap::new();
    for r in &resultados {
        *por_status
            .entry(format!("{:?} {:?}", r.status, r.detalhe))
            .or_default() += 1;
    }
    println!(
        "[real_grok] conversas={} status={por_status:?}",
        resultados.len()
    );
    let notas: Vec<PathBuf> = resultados
        .iter()
        .filter_map(|r| r.nota.as_ref())
        .map(|n| temp_saida.path().join(n))
        .filter(|p| p.is_file())
        .collect();
    println!("[real_grok] notas geradas={}", notas.len());
    for nota in &notas {
        let conteudo = fs::read_to_string(nota).expect("nota legível");
        assert!(conteudo.contains("  - grok"), "nota sem a tag grok");
        assert!(
            !conteudo.contains("  - claude\n"),
            "nota do Grok com a tag claude"
        );
    }
    assert!(resultados
        .iter()
        .all(|r| r.status != ai_ecosystem_logs::motor::StatusSync::Erro));
}
