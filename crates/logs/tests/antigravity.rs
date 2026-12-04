//! Testes de unidade e integração para o leitor e sincronizador do Antigravity (Gemini).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ai_ecosystem_core::config::{ConfigLogs, ModoLogs};
use ai_ecosystem_logs::antigravity::{
    decodificar_passos, workspace_da_uri, workspace_do_metadado, PASSO_MODELO, PASSO_USUARIO,
};
use ai_ecosystem_logs::antigravity_banco::{
    abrir_somente_leitura, ler_passos, ler_resumos, ler_workspace_do_blob,
};
use ai_ecosystem_logs::antigravity_sync::{homes_antigravity, sincronizar_antigravity};
use ai_ecosystem_logs::antigravity_transcript::ler_transcript_full;
use ai_ecosystem_logs::checkpoints::Checkpoints;
use ai_ecosystem_logs::motor::{ConfigMotor, Motor, OpcoesSync, StatusSync};
use ai_ecosystem_logs::projetos::RastreadorProjetos;
use ai_ecosystem_logs::protobuf::{campos_pb, obter_pb, texto_pb, todos_pb, ValorPb};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde_json::json;
use tempfile::TempDir;

const T1: &str = "2026-10-21T15:00:00.000Z";
const T2: &str = "2026-10-21T15:01:00.000Z";
const T3: &str = "2026-10-21T15:05:00.000Z";
const T4: &str = "2026-10-21T15:06:00.000Z";

fn varint(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while n >= 128 {
        out.push(((n & 0x7f) as u8) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

fn tag(campo: u64, wire: u8) -> Vec<u8> {
    varint((campo << 3) | u64::from(wire))
}

fn concat(partes: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in partes {
        out.extend_from_slice(p);
    }
    out
}

fn pb_varint(campo: u64, n: u64) -> Vec<u8> {
    concat(&[&tag(campo, 0), &varint(n)])
}

fn pb_bytes(campo: u64, bytes: &[u8]) -> Vec<u8> {
    concat(&[&tag(campo, 2), &varint(bytes.len() as u64), bytes])
}

fn pb_text(campo: u64, texto: &str) -> Vec<u8> {
    pb_bytes(campo, texto.as_bytes())
}

fn pb_message(campo: u64, partes: &[&[u8]]) -> Vec<u8> {
    let corpo = concat(partes);
    pb_bytes(campo, &corpo)
}

fn stamp(iso: &str) -> Vec<u8> {
    let dt = DateTime::parse_from_rfc3339(iso).expect("timestamp valido");
    let segs = u64::try_from(dt.timestamp()).expect("epoch positivo");
    let ts = pb_message(1, &[&pb_varint(1, segs), &pb_varint(2, 123)]);
    pb_message(5, &[&ts])
}

fn passo_usuario(texto: &str, iso: &str, imagens: usize) -> (i64, Vec<u8>) {
    let t2 = pb_text(2, texto);
    let item1 = pb_text(1, texto);
    let item3 = pb_message(3, &[&item1]);
    let mut partes_msg: Vec<Vec<u8>> = vec![t2, item3];
    for _ in 0..imagens {
        partes_msg.push(pb_message(9, &[&pb_text(1, "image.png")]));
    }
    let refs: Vec<&[u8]> = partes_msg.iter().map(Vec::as_slice).collect();
    let payload = concat(&[
        &pb_varint(1, PASSO_USUARIO as u64),
        &pb_varint(4, 3),
        &stamp(iso),
        &pb_message(19, &refs),
    ]);
    (PASSO_USUARIO, payload)
}

fn passo_usuario_itens(itens: &[&str], iso: &str) -> (i64, Vec<u8>) {
    let mut partes_msg: Vec<Vec<u8>> = Vec::new();
    for item in itens {
        let interno = pb_text(1, item);
        partes_msg.push(pb_message(3, &[&interno]));
    }
    let refs: Vec<&[u8]> = partes_msg.iter().map(Vec::as_slice).collect();
    let payload = concat(&[
        &pb_varint(1, PASSO_USUARIO as u64),
        &pb_varint(4, 3),
        &stamp(iso),
        &pb_message(19, &refs),
    ]);
    (PASSO_USUARIO, payload)
}

fn passo_modelo(texto: &str, iso: &str, calls: &[(&str, serde_json::Value)]) -> (i64, Vec<u8>) {
    let mut partes: Vec<Vec<u8>> = Vec::new();
    if !texto.is_empty() {
        partes.push(pb_text(1, texto));
        partes.push(pb_text(3, "thinking secreto que nao deve ir para o log"));
    }
    for (nome, args) in calls {
        partes.push(pb_message(
            7,
            &[
                &pb_text(1, "call-1"),
                &pb_text(2, nome),
                &pb_text(3, &args.to_string()),
            ],
        ));
    }
    partes.push(pb_varint(12, 2));
    let refs: Vec<&[u8]> = partes.iter().map(Vec::as_slice).collect();
    let payload = concat(&[
        &pb_varint(1, PASSO_MODELO as u64),
        &pb_varint(4, 3),
        &stamp(iso),
        &pb_message(20, &refs),
    ]);
    (PASSO_MODELO, payload)
}

fn parse_utc(iso: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(iso)
        .expect("data valida")
        .with_timezone(&Utc)
}

fn caminho_para_uri(p: &Path) -> String {
    let bruto = p.to_string_lossy().replace('\\', "/");
    let sem_unc = bruto.strip_prefix("//?/").unwrap_or(&bruto);
    let com_espaco = sem_unc.replace(' ', "%20");
    if com_espaco.starts_with('/') {
        format!("file://{com_espaco}")
    } else if com_espaco.as_bytes().get(1) == Some(&b':') {
        format!("file:///{}%3A{}", &com_espaco[..1], &com_espaco[2..])
    } else {
        format!("file:///{com_espaco}")
    }
}

struct LinhaResumo<'a> {
    id: &'a str,
    titulo: &'a str,
    uris: Vec<String>,
    modificada: &'a str,
    profundidade: i64,
    pai: &'a str,
}

struct Cenario {
    _dir: TempDir,
    cofre: PathBuf,
    saida: PathBuf,
    pasta_claude: PathBuf,
    pasta_pessoal: PathBuf,
    home_antigravity: PathBuf,
    caminho_cp: PathBuf,
}

impl Cenario {
    fn novo() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let base = dir.path().to_path_buf();
        let cofre = base.join("cofre");
        let pasta_claude = base.join("claude");
        let pasta_pessoal = base.join("usuario");
        let home_antigravity = pasta_pessoal.join(".gemini/antigravity");

        fs::create_dir_all(cofre.join("Knowledge/Logs")).expect("criar memoria");
        fs::create_dir_all(&pasta_claude).expect("criar claude");
        fs::create_dir_all(home_antigravity.join("conversations")).expect("criar conversations");
        fs::create_dir_all(home_antigravity.join("brain")).expect("criar brain");

        fs::write(
            cofre.join("Knowledge/Logs/Memória Claude.md"),
            "---\ntags:\n  - mapa\n---\n# Memória Claude\n",
        )
        .expect("escrever Memoria Claude");

        Self {
            _dir: dir,
            saida: cofre.clone(),
            cofre,
            pasta_claude,
            pasta_pessoal,
            home_antigravity,
            caminho_cp: base.join("checkpoints.json"),
        }
    }

    fn motor(&self) -> Motor {
        let (checkpoints, _) = Checkpoints::carregar(&self.caminho_cp);
        let cfg = ConfigMotor {
            cofre: self.cofre.clone(),
            saida: self.saida.clone(),
            pasta_claude: self.pasta_claude.clone(),
            modo: ModoLogs::Ativo,
            config: ConfigLogs::default(),
            deslocamento_min: Some(-180),
            tempo_turno_parado: Duration::from_secs(5 * 60),
        };
        let rastreador = RastreadorProjetos::novo(self.cofre.clone(), Vec::new());
        Motor::novo(cfg, checkpoints, rastreador)
    }

    fn criar_projeto(&self, nome: &str, pasta: &str, clone: &Path) {
        let dir_proj = self.cofre.join(pasta);
        fs::create_dir_all(&dir_proj).expect("criar pasta projeto");
        let conteudo = format!(
            "---\ntags:\n  - dev/projeto\n---\n# {nome}\n\n**Clone local:** `{}`\n",
            clone.to_string_lossy()
        );
        fs::write(dir_proj.join(format!("{nome}.md")), conteudo).expect("escrever nota projeto");
    }

    fn criar_db_conversa(
        &self,
        id: &str,
        passos: &[(i64, Vec<u8>)],
        workspace_uri: Option<&str>,
    ) -> PathBuf {
        let caminho = self
            .home_antigravity
            .join("conversations")
            .join(format!("{id}.db"));
        let conn = Connection::open(&caminho).expect("abrir db conversa");
        conn.execute_batch(
            "CREATE TABLE steps (idx integer, step_type integer NOT NULL DEFAULT 0, step_payload blob, PRIMARY KEY (idx));
             CREATE TABLE trajectory_metadata_blob (id text DEFAULT 'main', data blob, PRIMARY KEY (id));",
        )
        .expect("criar tabelas db");

        {
            let mut stmt = conn
                .prepare("INSERT INTO steps (idx, step_type, step_payload) VALUES (?1, ?2, ?3)")
                .expect("prepare insert step");
            for (idx, (tipo, payload)) in passos.iter().enumerate() {
                stmt.execute(params![idx as i64, tipo, payload])
                    .expect("insert step");
            }
        }

        if let Some(uri) = workspace_uri {
            conn.execute(
                "INSERT INTO trajectory_metadata_blob (id, data) VALUES ('main', ?1)",
                params![pb_text(7, uri)],
            )
            .expect("insert metadata");
        }
        caminho
    }

    fn criar_resumos(&self, linhas: &[LinhaResumo<'_>]) -> PathBuf {
        let caminho = self.home_antigravity.join("conversation_summaries.db");
        let conn = Connection::open(&caminho).expect("abrir resumos");
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS conversation_summaries (
                conversation_id text,
                title text,
                workspace_uris text,
                last_modified_time text,
                nesting_depth integer,
                parent_conversation_id text
            );",
        )
        .expect("criar tabela resumos");

        let mut stmt = conn
            .prepare("INSERT INTO conversation_summaries VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
            .expect("prepare insert resumo");
        for l in linhas {
            let uris_json = serde_json::to_string(&l.uris).expect("json uris");
            stmt.execute(params![
                l.id,
                l.titulo,
                uris_json,
                l.modificada,
                l.profundidade,
                l.pai
            ])
            .expect("insert resumo");
        }
        caminho
    }

    fn escrever_transcript_full(&self, id: &str, linhas: &[serde_json::Value]) -> PathBuf {
        let caminho = self
            .home_antigravity
            .join("brain")
            .join(id)
            .join(".system_generated/logs/transcript_full.jsonl");
        fs::create_dir_all(caminho.parent().expect("pai")).expect("criar pasta logs");
        let conteudo = linhas.iter().map(|v| format!("{v}\n")).collect::<String>();
        fs::write(&caminho, conteudo).expect("escrever transcript_full.jsonl");
        caminho
    }

    fn notas_logs_saida(&self) -> Vec<String> {
        let mut out = Vec::new();
        coletar_md(&self.saida, &self.saida, &mut out);
        out.sort();
        out.into_iter()
            .filter(|rel| !rel.ends_with("/Memória Claude.md") && rel != "Memória Claude.md")
            .filter(|rel| {
                fs::read_to_string(self.saida.join(rel))
                    .unwrap_or_default()
                    .contains("  - log")
            })
            .collect()
    }

    fn ler_nota(&self, rel: &str) -> String {
        fs::read_to_string(self.saida.join(rel)).expect("ler nota")
    }
}

fn coletar_md(raiz: &Path, atual: &Path, out: &mut Vec<String>) {
    let Ok(entradas) = fs::read_dir(atual) else {
        return;
    };
    for ent in entradas.flatten() {
        let p = ent.path();
        if p.is_dir() {
            coletar_md(raiz, &p, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            if let Ok(rel) = p.strip_prefix(raiz) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

#[test]
fn protobuf_varints_grandes() {
    let grande = 1_794_343_560u64;
    assert_eq!(varint(grande).len(), 5);
    assert_eq!(
        obter_pb(&pb_varint(1, grande), &[1]),
        Some(ValorPb::Varint(grande))
    );

    // Garante precisão completa em 64 bits (acima de 2^53).
    let max_u64 = u64::MAX;
    assert_eq!(
        obter_pb(&pb_varint(2, max_u64), &[2]),
        Some(ValorPb::Varint(max_u64))
    );

    let acima_53 = (1u64 << 58) + 123_456_789;
    assert_eq!(
        obter_pb(&pb_varint(3, acima_53), &[3]),
        Some(ValorPb::Varint(acima_53))
    );
}

#[test]
fn protobuf_campos_repetidos() {
    let interno = concat(&[&pb_text(1, "interno"), &pb_varint(2, 7)]);
    let bytes = concat(&[
        &pb_varint(1, 300),
        &pb_text(2, "olá"),
        &pb_bytes(3, &interno),
        &pb_text(5, "a"),
        &pb_text(5, "b"),
        &pb_text(5, "c"),
    ]);

    assert_eq!(obter_pb(&bytes, &[1]), Some(ValorPb::Varint(300)));
    assert_eq!(texto_pb(obter_pb(&bytes, &[2]).as_ref()), "olá");
    assert_eq!(texto_pb(obter_pb(&bytes, &[3, 1]).as_ref()), "interno");
    assert_eq!(obter_pb(&bytes, &[3, 2]), Some(ValorPb::Varint(7)));
    assert_eq!(obter_pb(&bytes, &[9]), None);

    let repetidos: Vec<String> = todos_pb(&bytes, 5)
        .iter()
        .map(ValorPb::como_texto)
        .collect();
    assert_eq!(repetidos, vec!["a", "b", "c"]);
}

#[test]
fn protobuf_lixo_devolve_vazio() {
    assert!(campos_pb(&[0xff, 0xff, 0xff]).is_empty());
    assert!(campos_pb(&[0x12, 0x09, 0x01]).is_empty()); // tamanho ultrapassa o fim
    assert!(campos_pb(&[0x00]).is_empty()); // campo número 0 inválido
    assert_eq!(obter_pb(&[0x00], &[1]), None);
    assert!(campos_pb(&[0x0b, 0x01]).is_empty()); // wire type 3 inválido
    assert!(campos_pb(&[0x0d, 0x01, 0x02]).is_empty()); // wire 5 truncado (< 4 bytes)
    assert!(campos_pb(&[0x09, 0x01, 0x02, 0x03]).is_empty()); // wire 1 truncado (< 8 bytes)
                                                              // Varint com 11 bytes (estoura 64 bits).
    let varint_gigante = vec![0x81; 11];
    assert!(campos_pb(&concat(&[&[0x08], &varint_gigante])).is_empty());
}

#[test]
fn passos_usuario_e_modelo() {
    let passos = vec![
        passo_usuario("Cria o arquivo de exemplo", T1, 0),
        passo_modelo(
            "",
            T1,
            &[(
                "write_to_file",
                json!({ "TargetFile": "C:\\proj\\src\\exemplo.ts" }),
            )],
        ),
        passo_modelo(
            "",
            T1,
            &[(
                "run_command",
                json!({ "CommandLine": "npm test\nsegunda linha" }),
            )],
        ),
        passo_modelo("Arquivo criado.", T2, &[]),
        passo_usuario("Obrigado", T3, 0),
        passo_modelo("De nada.", T4, &[]),
    ];

    let turnos = decodificar_passos(&passos);
    assert_eq!(turnos.len(), 2);
    assert_eq!(turnos[0].inicio, parse_utc(T1));
    assert_eq!(turnos[0].texto_usuario, "Cria o arquivo de exemplo");
    assert_eq!(turnos[0].textos_assistente, vec!["Arquivo criado."]);
    assert_eq!(turnos[0].arquivos_modificados, vec!["exemplo.ts"]);
    assert_eq!(turnos[0].comandos, vec!["npm test"]);
    assert!(turnos[0].completo);
    assert_eq!(turnos[1].texto_usuario, "Obrigado");
    assert!(turnos[1].completo);

    // Nunca loga thinking (campo 20.3).
    assert!(!turnos[0]
        .textos_assistente
        .iter()
        .any(|t| t.contains("thinking")));

    // Último turno fica incompleto se a última resposta ainda pede tool.
    let incompleto = decodificar_passos(&[
        passo_usuario("Faz algo", T1, 0),
        passo_modelo("", T2, &[("run_command", json!({ "CommandLine": "ls" }))]),
    ]);
    assert_eq!(incompleto.len(), 1);
    assert!(!incompleto[0].completo);

    // Fallback para itens 19.3[].1 unidos por "\n", imagens e remoção de system-reminder.
    let mut com_itens = vec![
        passo_usuario_itens(&["Primeira linha", "Segunda linha"], T1),
        passo_modelo("Recebido.", T2, &[]),
        passo_usuario(
            "Veja a tela<system-reminder>interno</system-reminder>",
            T3,
            2,
        ),
        passo_modelo(
            "",
            T4,
            &[
                ("edit_file", json!({ "Path": "/home/x/a.md" })),
                (
                    "multi_replace_file_content",
                    json!({ "TargetFile": "/home/x/b.md" }),
                ),
                ("write_file", json!({ "file_path": "/home/x/c.md" })),
                (
                    "view_file",
                    json!({ "AbsolutePath": "/home/x/ignorado.md" }),
                ),
            ],
        ),
        passo_modelo("Feito.", T4, &[]),
    ];
    // Passo desconhecido (132) e passo de modelo órfão devem ser ignorados.
    com_itens.insert(0, (132, vec![0x08, 0x84, 0x01]));
    com_itens.insert(1, passo_modelo("Órfão", T1, &[]));

    let t_itens = decodificar_passos(&com_itens);
    assert_eq!(t_itens.len(), 2);
    assert_eq!(t_itens[0].texto_usuario, "Primeira linha\nSegunda linha");
    assert_eq!(t_itens[1].texto_usuario, "Veja a tela");
    assert_eq!(t_itens[1].imagens, 2);
    assert_eq!(
        t_itens[1].arquivos_modificados,
        vec!["a.md", "b.md", "c.md"]
    );
}

#[test]
fn transcript_full_turnos() {
    let jsonl = [
        json!({
            "step_index": 0,
            "source": "USER_EXPLICIT",
            "type": "USER_INPUT",
            "status": "DONE",
            "created_at": T1,
            "content": "<USER_REQUEST>\nExplica o índice de busca\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\n{\"os\":\"windows\"}\n</ADDITIONAL_METADATA>"
        }),
        json!({
            "step_index": 1,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": T2,
            "thinking": "Raciocínio interno confidencial que não pode aparecer.",
            "content": "O índice varre as notas em Markdown.",
            "tool_calls": [],
            "input_tokens": 120,
            "output_tokens": 35
        }),
        json!({
            "step_index": 2,
            "source": "SYSTEM",
            "type": "GENERIC",
            "status": "DONE",
            "created_at": T2,
            "content": "Resultado genérico ignorado"
        }),
        json!({
            "step_index": 3,
            "source": "SYSTEM",
            "type": "CHECKPOINT",
            "status": "DONE",
            "created_at": T2
        }),
    ]
    .iter()
    .map(|v| format!("{v}\n"))
    .collect::<String>();

    let turnos = ler_transcript_full(&jsonl);
    assert_eq!(turnos.len(), 1);
    assert_eq!(turnos[0].inicio, parse_utc(T1));
    assert_eq!(turnos[0].texto_usuario, "Explica o índice de busca");
    assert_eq!(
        turnos[0].textos_assistente,
        vec!["O índice varre as notas em Markdown."]
    );
    assert!(turnos[0].completo);
    assert!(!turnos[0]
        .textos_assistente
        .iter()
        .any(|t| t.contains("Raciocínio interno")));
}

#[test]
fn transcript_full_extrai_user_request() {
    let jsonl = format!(
        "{}\n{}\n",
        json!({
            "step_index": 0,
            "source": "USER_EXPLICIT",
            "type": "USER_INPUT",
            "status": "DONE",
            "created_at": T1,
            "content": "<USER_REQUEST>\n  Corrigir parser\ncom duas linhas  \n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nworkspace=c:/Cofre\n</ADDITIONAL_METADATA>\n<USER_SETTINGS_CHANGE>\ntheme=dark\n</USER_SETTINGS_CHANGE>"
        }),
        json!({
            "step_index": 1,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": T2,
            "content": "Corrigido."
        }),
    );

    let turnos = ler_transcript_full(&jsonl);
    assert_eq!(turnos.len(), 1);
    assert_eq!(turnos[0].texto_usuario, "Corrigir parser\ncom duas linhas");
    assert!(!turnos[0].texto_usuario.contains("ADDITIONAL_METADATA"));
    assert!(!turnos[0].texto_usuario.contains("USER_SETTINGS_CHANGE"));
    assert!(!turnos[0].texto_usuario.contains("USER_REQUEST"));
}

#[test]
fn transcript_full_turno_incompleto() {
    let jsonl = [
        json!({
            "step_index": 0,
            "source": "USER_EXPLICIT",
            "type": "USER_INPUT",
            "status": "DONE",
            "created_at": T1,
            "content": "<USER_REQUEST>Primeiro pedido</USER_REQUEST>"
        }),
        json!({
            "step_index": 1,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": T2,
            "content": "Primeiro concluído.",
            "tool_calls": []
        }),
        json!({
            "step_index": 2,
            "source": "USER_EXPLICIT",
            "type": "USER_INPUT",
            "status": "DONE",
            "created_at": T3,
            "content": "<USER_REQUEST>Segundo pedido ainda rodando</USER_REQUEST>"
        }),
        json!({
            "step_index": 3,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "RUNNING",
            "created_at": T4,
            "content": "Executando comando...",
            "tool_calls": [
                { "name": "run_command", "args": { "CommandLine": "cargo test" } }
            ]
        }),
    ]
    .iter()
    .map(|v| format!("{v}\n"))
    .collect::<String>();

    let turnos = ler_transcript_full(&jsonl);
    assert_eq!(turnos.len(), 2);
    assert!(turnos[0].completo);
    assert!(!turnos[1].completo);
    assert_eq!(turnos[1].comandos, vec!["cargo test"]);
}

#[test]
fn transcript_full_arquivos_modificados() {
    let comando_longo = format!("{}\nsegunda linha", "a".repeat(100));
    let esperado_curto = "a".repeat(80);
    let jsonl = [
        json!({
            "step_index": 0,
            "source": "USER_EXPLICIT",
            "type": "USER_INPUT",
            "status": "DONE",
            "created_at": T1,
            "content": "<USER_REQUEST>Edita os arquivos e roda testes</USER_REQUEST>"
        }),
        json!({
            "step_index": 1,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": T2,
            "content": "",
            "tool_calls": [
                { "name": "write_to_file", "args": { "TargetFile": "C:\\proj\\src\\novo.rs" } },
                { "name": "replace_file_content", "args": { "TargetFile": "C:\\proj\\src\\lib.rs" } },
                { "name": "multi_replace_file_content", "args": { "TargetFile": "C:\\proj\\src\\motor.rs" } },
                { "name": "edit_file", "args": { "Path": "/proj/src/edita.rs" } },
                { "name": "write_file", "args": { "file_path": "/proj/src/outro.rs" } },
                { "name": "run_command", "args": { "CommandLine": comando_longo } },
                { "name": "view_file", "args": { "AbsolutePath": "C:\\proj\\src\\nao_entra.rs" } }
            ]
        }),
        json!({
            "step_index": 2,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": T3,
            "content": "Tudo editado.",
            "tool_calls": []
        }),
    ]
    .iter()
    .map(|v| format!("{v}\n"))
    .collect::<String>();

    let turnos = ler_transcript_full(&jsonl);
    assert_eq!(turnos.len(), 1);
    assert!(turnos[0].completo);
    assert_eq!(
        turnos[0].arquivos_modificados,
        vec!["novo.rs", "lib.rs", "motor.rs", "edita.rs", "outro.rs"]
    );
    assert_eq!(turnos[0].comandos, vec![esperado_curto]);
}

#[test]
fn banco_somente_leitura_sem_criar_wal() {
    let dir = TempDir::new().expect("tempdir");
    let db_path = dir.path().join("wal-idle.db");

    {
        let writer = Connection::open(&db_path).expect("criar db");
        writer
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 CREATE TABLE steps (idx integer PRIMARY KEY, step_type integer NOT NULL, step_payload blob);
                 CREATE TABLE trajectory_metadata_blob (id text PRIMARY KEY, data blob);",
            )
            .expect("criar schema");
        let (_, payload_u) = passo_usuario("Pergunta em WAL", T1, 0);
        let (_, payload_m) = passo_modelo("Resposta em WAL.", T2, &[]);
        writer
            .execute(
                "INSERT INTO steps (idx, step_type, step_payload) VALUES (0, 14, ?1)",
                params![payload_u],
            )
            .expect("insert u");
        writer
            .execute(
                "INSERT INTO steps (idx, step_type, step_payload) VALUES (1, 132, ?1)",
                params![vec![0x08u8, 0x84, 0x01]],
            )
            .expect("insert ignorado");
        writer
            .execute(
                "INSERT INTO steps (idx, step_type, step_payload) VALUES (2, 15, ?1)",
                params![payload_m],
            )
            .expect("insert m");
        writer
            .execute(
                "INSERT INTO trajectory_metadata_blob (id, data) VALUES ('main', ?1)",
                params![pb_text(7, "file:///c%3A/Cofre")],
            )
            .expect("insert meta");
    }

    let sidecars_antes: Vec<String> = fs::read_dir(dir.path())
        .expect("read_dir")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("wal-idle.db-"))
        .collect();
    assert!(
        sidecars_antes.is_empty(),
        "fechamento limpo não deve deixar sidecars: {sidecars_antes:?}"
    );

    let bytes_antes = fs::read(&db_path).expect("bytes antes");

    let _conn = abrir_somente_leitura(&db_path).expect("abrir somente leitura");
    let passos = ler_passos(&db_path).expect("ler passos");
    assert_eq!(passos.len(), 2);
    assert_eq!(passos[0].0, PASSO_USUARIO);
    assert_eq!(passos[1].0, PASSO_MODELO);

    let ws = ler_workspace_do_blob(&db_path);
    assert_eq!(ws.as_deref(), Some("c:/Cofre"));

    let sidecars_depois: Vec<String> = fs::read_dir(dir.path())
        .expect("read_dir")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("wal-idle.db-"))
        .collect();
    assert!(
        sidecars_depois.is_empty(),
        "leitura não pode criar -wal nem -shm: {sidecars_depois:?}"
    );
    assert_eq!(fs::read(&db_path).expect("bytes depois"), bytes_antes);

    // Também valida leitura quando existe -wal ativo com dados ainda não checkpointados.
    let wal_ativo = dir.path().join("wal-active.db");
    let writer_ativo = Connection::open(&wal_ativo).expect("abrir wal ativo");
    writer_ativo
        .execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA wal_autocheckpoint = 0;
             CREATE TABLE steps (idx integer PRIMARY KEY, step_type integer NOT NULL, step_payload blob);",
        )
        .expect("schema wal ativo");
    let (_, p_ativo) = passo_usuario("Passo pendente no WAL", T3, 0);
    writer_ativo
        .execute(
            "INSERT INTO steps (idx, step_type, step_payload) VALUES (0, 14, ?1)",
            params![p_ativo],
        )
        .expect("insert wal ativo");
    assert!(
        fs::metadata(dir.path().join("wal-active.db-wal"))
            .expect("meta wal")
            .len()
            > 0
    );
    let passos_ativos = ler_passos(&wal_ativo).expect("ler passos com wal ativo");
    assert_eq!(passos_ativos.len(), 1);
    drop(writer_ativo);
}

#[test]
fn resumo_conversa_aninhada_ignorada() {
    let c = Cenario::novo();
    let ws_uri = caminho_para_uri(&c.cofre);

    let resumos_path = c.criar_resumos(&[
        LinhaResumo {
            id: "conv-sub",
            titulo: "Subagente",
            uris: vec![ws_uri.clone()],
            modificada: "2026-11-10 20:57:00.0000000+00:00",
            profundidade: 1,
            pai: "conv-pai",
        },
        LinhaResumo {
            id: "conv-filha",
            titulo: "Filha",
            uris: vec![ws_uri.clone()],
            modificada: "not a date",
            profundidade: 0,
            pai: "conv-pai",
        },
    ]);

    let resumos = ler_resumos(&resumos_path);
    assert_eq!(resumos.len(), 2);
    assert!(resumos[0].aninhada);
    assert!(resumos[0].modificada.is_some());
    assert!(resumos[1].aninhada);
    assert!(resumos[1].modificada.is_none());

    // Cria transcript_full e .db para as conversas aninhadas.
    c.escrever_transcript_full(
        "conv-sub",
        &[
            json!({ "type": "USER_INPUT", "created_at": T1, "content": "<USER_REQUEST>Tarefa interna</USER_REQUEST>" }),
            json!({ "type": "PLANNER_RESPONSE", "created_at": T2, "content": "Concluído." }),
        ],
    );
    c.criar_db_conversa(
        "conv-filha",
        &[
            passo_usuario("Filha interna", T1, 0),
            passo_modelo("Ok.", T2, &[]),
        ],
        Some(&ws_uri),
    );

    let motor = c.motor();
    let homes = homes_antigravity(&c.pasta_pessoal);
    let res_all = sincronizar_antigravity(&motor, &homes, OpcoesSync::default(), None);
    assert!(res_all.is_empty());
    assert!(c.notas_logs_saida().is_empty());

    let res_so_id =
        sincronizar_antigravity(&motor, &homes, OpcoesSync::default(), Some("conv-sub"));
    assert_eq!(res_so_id.len(), 1);
    assert_eq!(res_so_id[0].status, StatusSync::Ignorada);
    assert!(c.notas_logs_saida().is_empty());
}

#[test]
fn workspace_da_uri_file() {
    assert_eq!(
        workspace_da_uri("file:///c%3A/Cofre").as_deref(),
        Some("c:/Cofre")
    );
    assert_eq!(
        workspace_da_uri("file:///c%3A/Users/x/proj").as_deref(),
        Some("c:/Users/x/proj")
    );
    assert_eq!(
        workspace_da_uri("file:///home/x/proj").as_deref(),
        Some("/home/x/proj")
    );
    assert_eq!(workspace_da_uri(""), None);

    assert_eq!(
        workspace_do_metadado(&pb_text(7, "file:///c%3A/Cofre")).as_deref(),
        Some("c:/Cofre")
    );
    assert_eq!(workspace_do_metadado(&pb_text(1, "sem workspace")), None);
    assert_eq!(workspace_do_metadado(&[]), None);
}

#[test]
fn sync_cria_log_gemini() {
    let c = Cenario::novo();
    let clone_proj = c._dir.path().join("clones/meu-projeto");
    fs::create_dir_all(&clone_proj).expect("criar clone");
    c.criar_projeto("Meu Projeto", "Projetos/Meu Projeto", &clone_proj);

    // Também cria outra pasta de home (antigravity-ide) para testar homes_antigravity.
    let home_ide = c.pasta_pessoal.join(".gemini/antigravity-ide");
    fs::create_dir_all(&home_ide).expect("criar ide");
    let homes = homes_antigravity(&c.pasta_pessoal);
    assert_eq!(homes.len(), 2);

    let ws_uri = caminho_para_uri(&clone_proj);
    c.criar_resumos(&[LinhaResumo {
        id: "conv-1",
        titulo: "Logs do Gemini",
        uris: vec![ws_uri.clone()],
        modificada: "2026-11-10 20:56:22.5738541+00:00",
        profundidade: 0,
        pai: "",
    }]);
    c.criar_db_conversa(
        "conv-1",
        &[
            passo_usuario("Quero ver os logs do Gemini", T1, 0),
            passo_modelo("Vou ler o banco.", T2, &[]),
        ],
        None,
    );

    let motor = c.motor();
    let res1 = sincronizar_antigravity(&motor, &homes, OpcoesSync::default(), None);
    assert_eq!(res1.len(), 1);
    assert_eq!(res1[0].status, StatusSync::Criada);
    assert_eq!(res1[0].entradas_adicionadas, 1);

    let nota_rel = res1[0].nota.as_deref().expect("nota criada");
    assert_eq!(
        nota_rel,
        "Projetos/Meu Projeto/Logs/21-10-2026 - 12h00 - Logs do Gemini.md"
    );
    let conteudo = c.ler_nota(nota_rel);
    assert!(conteudo.contains("  - log\n  - gemini\n  - sessao/ativo"));
    assert!(conteudo.contains("sessao: conv-1"));
    assert!(conteudo.contains("projeto: \"[[Meu Projeto]]\""));
    assert!(conteudo.contains("jsonl: \"conv-1.db\""));
    assert!(conteudo.contains("**Solicitação:** Quero ver os logs do Gemini"));
    assert!(conteudo.contains("**Resposta:** Vou ler o banco."));

    // Sincronizar de novo não duplica a nota nem as entradas.
    let res2 = sincronizar_antigravity(&motor, &homes, OpcoesSync::default(), None);
    assert_eq!(res2.len(), 1);
    assert_eq!(res2[0].status, StatusSync::SemMudanca);
    assert_eq!(c.notas_logs_saida().len(), 1);

    // Sem entrada nos resumos, o workspace vem do blob do .db.
    c.criar_db_conversa(
        "conv-blob",
        &[
            passo_usuario("Conversa via blob", T3, 0),
            passo_modelo("Lido pelo blob.", T4, &[]),
        ],
        Some(&ws_uri),
    );
    let res_blob =
        sincronizar_antigravity(&motor, &homes, OpcoesSync::default(), Some("conv-blob"));
    assert_eq!(res_blob.len(), 1);
    assert_eq!(res_blob[0].status, StatusSync::Criada);
    assert_eq!(c.notas_logs_saida().len(), 2);
}

#[test]
fn sync_sem_workspace_ignora() {
    let c = Cenario::novo();
    c.criar_resumos(&[LinhaResumo {
        id: "conv-sem-ws",
        titulo: "Sem Workspace",
        uris: vec![],
        modificada: "2026-11-10 20:56:22.5738541+00:00",
        profundidade: 0,
        pai: "",
    }]);
    c.escrever_transcript_full(
        "conv-sem-ws",
        &[
            json!({
                "type": "USER_INPUT",
                "created_at": T1,
                "content": "<USER_REQUEST>Conversa sem workspace</USER_REQUEST>"
            }),
            json!({
                "type": "PLANNER_RESPONSE",
                "created_at": T2,
                "content": "Resposta."
            }),
        ],
    );
    c.criar_db_conversa(
        "conv-sem-ws",
        &[
            passo_usuario("Conversa sem workspace", T1, 0),
            passo_modelo("Resposta.", T2, &[]),
        ],
        None,
    );

    let motor = c.motor();
    let homes = homes_antigravity(&c.pasta_pessoal);
    let res = sincronizar_antigravity(&motor, &homes, OpcoesSync::default(), None);
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].status, StatusSync::Ignorada);
    assert_eq!(res[0].detalhe.as_deref(), Some("sem_workspace"));
    assert!(c.notas_logs_saida().is_empty());
}

#[test]
fn prefere_transcript_full_ao_db() {
    let c = Cenario::novo();
    let ws_uri = caminho_para_uri(&c.cofre);

    c.criar_resumos(&[LinhaResumo {
        id: "conv-ambos",
        titulo: "Preferência Transcript",
        uris: vec![ws_uri.clone()],
        modificada: "2026-11-10 20:56:22.5738541+00:00",
        profundidade: 0,
        pai: "",
    }]);
    c.escrever_transcript_full(
        "conv-ambos",
        &[
            json!({
                "type": "USER_INPUT",
                "created_at": T1,
                "content": "<USER_REQUEST>Pedido vindo do transcript_full</USER_REQUEST>"
            }),
            json!({
                "type": "PLANNER_RESPONSE",
                "created_at": T2,
                "thinking": "pensamento oculto",
                "content": "Resposta vinda do transcript_full."
            }),
        ],
    );
    c.criar_db_conversa(
        "conv-ambos",
        &[
            passo_usuario("Pedido vindo do banco antigo", T1, 0),
            passo_modelo("Resposta vinda do banco antigo.", T2, &[]),
        ],
        Some(&ws_uri),
    );

    let motor = c.motor();
    let homes = homes_antigravity(&c.pasta_pessoal);
    let res = sincronizar_antigravity(&motor, &homes, OpcoesSync::default(), Some("conv-ambos"));
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].status, StatusSync::Criada);

    let nota_rel = res[0].nota.as_deref().expect("nota criada");
    let conteudo = c.ler_nota(nota_rel);
    assert!(conteudo.contains("jsonl: \"transcript_full.jsonl\""));
    assert!(conteudo.contains("Pedido vindo do transcript_full"));
    assert!(conteudo.contains("Resposta vinda do transcript_full."));
    assert!(!conteudo.contains("Pedido vindo do banco antigo"));
    assert!(!conteudo.contains("pensamento oculto"));
}
