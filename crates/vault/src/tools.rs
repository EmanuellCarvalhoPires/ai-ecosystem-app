//! Definições e despacho das tools nativas do módulo `environment-variables`:
//! `list_secrets`, `http_request`, `get_tool_authoring_guide`, `env_criar_secret`, `list_groups`,
//! `fill_document` e `create_email_draft` (AIE-92).

use std::path::PathBuf;
use std::sync::OnceLock;

use ai_ecosystem_core::catalogo::ToolCatalogo;
use ai_ecosystem_documentos::email::ErroEmail;
use regex::Regex;
use serde_json::{json, Map, Value};
use zeroize::Zeroizing;

use crate::agrupamentos::Agrupamento;
use crate::hosts::validar_padrao;
use crate::http::resultado_mcp;
use crate::modelo::{validar_nome, Segredo, Valor};
use crate::rascunho_email::{ErroRascunho, FormatoCorpo, PedidoRascunho, ResultadoRascunho};
use crate::sintaxe::{metadados_para_ia, todos_filtros};
use crate::substituicao::{
    ErroSubstituicao, FormatoDocumento, OrigemPreenchimento, PedidoPreenchimento,
    ResultadoPreenchimento,
};
use crate::MODULO;

const GUIA_EN: &str = include_str!("guia/guide.en.md");
const GUIA_PT: &str = include_str!("guia/guide.pt.md");
const SETUP_EN: &str = include_str!("guia/setup.en.md");
const SETUP_PT: &str = include_str!("guia/setup.pt.md");

const TIPOS_SUGERIDOS: &[&str] = &["token", "basic", "bearer", "header", "env"];
const ARGUMENTOS_CRIACAO: &[&str] = &[
    "nome_sugerido",
    "tipo_sugerido",
    "dominios_sugeridos",
    "descricao",
];
const ARGUMENTOS_LISTAR_AGRUPAMENTOS: &[&str] = &["group", "filters"];
const ARGUMENTOS_PREENCHER_DOCUMENTO: &[&str] = &[
    "source",
    "content",
    "source_format",
    "file_name",
    "destination",
    "output_format",
    "overwrite",
    "dry_run",
];
const ARGUMENTOS_RASCUNHO_EMAIL: &[&str] = &[
    "para",
    "cc",
    "cco",
    "assunto",
    "corpo",
    "formato_corpo",
    "anexos",
    "dry_run",
];
const FORMATOS_CORPO_EMAIL: &[&str] = &["html", "md", "txt"];
const FORMATOS_ORIGEM_INLINE: &[&str] = &["html", "md", "txt", "json"];
const FORMATOS_SAIDA_DOCUMENTO: &[&str] = &["same", "pdf", "docx", "html", "txt", "md", "json"];
const MAX_DOMINIOS_SUGERIDOS: usize = 10;
const MAX_COMPRIMENTO_DESCRICAO: usize = 300;
const EXPOSICAO_PADRAO: &str = "indice";
const KIND_TOOL: &str = "tool";

/// Idioma usado ao montar o guia de autoria de tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdiomaGuia {
    Pt,
    En,
}

/// Sugestões já validadas e higienizadas recebidas por `env_criar_secret` (sem `id`, `agente` ou `criado_em`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SugestaoCriacaoSegredo {
    pub nome_sugerido: Option<String>,
    pub tipo_sugerido: Option<String>,
    pub dominios_sugeridos: Vec<String>,
    pub descricao: Option<String>,
}

struct TopicoGuia {
    slug: String,
    titulo: String,
    conteudo: String,
}

/// Definições das seis tools nativas do módulo, alinhadas ao plugin Environment Keys para o catálogo.
pub fn definicoes_nativas() -> Vec<ToolCatalogo> {
    vec![
        ToolCatalogo {
            id: "list_secrets".to_string(),
            modulo: MODULO.to_string(),
            titulo: Some("List environment variables".to_string()),
            resumo: "Lista os nomes e hosts das variáveis de ambiente, nunca os valores"
                .to_string(),
            descricao: "Lists the environment variables stored in Obsidian (name, type, description, allowed hosts, placement rules, approval policy). Never returns values. Use the returned names in http_request placeholders such as {{secret:NAME}}, {{basic:NAME}}, {{bearer:NAME}} or {{value:NAME}} (values only)."
                .to_string(),
            categoria: "Segredos".to_string(),
            efeito: "leitura".to_string(),
            exposicao: EXPOSICAO_PADRAO.to_string(),
            kind: KIND_TOOL.to_string(),
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "detail": {
                        "type": "boolean",
                        "description": "Include the full metadata (description, placement rules, approval policy)."
                    }
                },
                "additionalProperties": false
            })),
            substituta: None,
        },
        ToolCatalogo {
            id: "http_request".to_string(),
            modulo: MODULO.to_string(),
            titulo: Some("HTTP request with environment variables".to_string()),
            resumo: "Envia uma requisição HTTP resolvendo {{secret:NOME}} dentro do Obsidian"
                .to_string(),
            descricao: "Sends an HTTP/HTTPS request after replacing {{secret:NAME}}, {{basic:NAME}}, {{bearer:NAME}} and {{value:NAME}} placeholders inside Obsidian. Placeholders are only sent to hosts listed in the variable's allowedHosts, and any secret values are masked in the response. Use save_to: true for large responses."
                .to_string(),
            categoria: "API".to_string(),
            efeito: "externo".to_string(),
            exposicao: EXPOSICAO_PADRAO.to_string(),
            kind: KIND_TOOL.to_string(),
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "method": {
                        "type": "string",
                        "description": "HTTP method (GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS). Default: GET."
                    },
                    "url": {
                        "type": "string",
                        "description": "Full https:// URL. Placeholders are not allowed in the host."
                    },
                    "headers": {
                        "type": "boolean",
                        "description": "Include HTTP response headers in the result. Default: false."
                    },
                    "body": {
                        "type": "string",
                        "description": "Optional request body as a string (e.g. JSON.stringify(...))."
                    },
                    "fields": {
                        "type": "string",
                        "description": "Comma-separated field paths to project from JSON response (e.g. 'key,fields.summary')."
                    },
                    "max_chars": {
                        "type": "integer",
                        "description": "Maximum characters in response body (1 to 1000000). Truncates if exceeded."
                    },
                    "save_to": {
                        "type": "boolean",
                        "description": "Save the response body (masked) to a file in the vault and return its path, size and top-level keys instead of the body."
                    }
                },
                "required": ["url"],
                "additionalProperties": false
            })),
            substituta: None,
        },
        ToolCatalogo {
            id: "get_tool_authoring_guide".to_string(),
            modulo: MODULO.to_string(),
            titulo: Some("Guide: how to create vault tools".to_string()),
            resumo: "Guia para criar, alterar ou explicar tools definidas por notas do cofre"
                .to_string(),
            descricao: "Read this before creating, changing or explaining vault tools (MCP tools defined by notes in the user's Obsidian vault, e.g. a set of tools for Google Drive or Jira). Explains the note formats, the rules, and the mandatory workflow: ask the user for missing information, then write an implementation plan and wait for approval."
                .to_string(),
            categoria: "Tools do cofre".to_string(),
            efeito: "leitura".to_string(),
            exposicao: EXPOSICAO_PADRAO.to_string(),
            kind: KIND_TOOL.to_string(),
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "topic": {
                        "type": "string",
                        "description": "Topic slug to read a single section of the guide (e.g. 'security', 'note-formats'). Omit to get the index."
                    }
                },
                "additionalProperties": false
            })),
            substituta: None,
        },
        ToolCatalogo {
            id: "env_criar_secret".to_string(),
            modulo: MODULO.to_string(),
            titulo: Some("Ask the user to create a secret".to_string()),
            resumo: "Abre a tela onde o usuário digita e cria uma variável de ambiente".to_string(),
            descricao: "Opens, in Obsidian, the screen where the USER creates a secret (the same form as New variable). You only suggest the name, the type, the hosts and a description: the user types the value, and you never receive it. This tool only creates: it never changes or overwrites an existing secret or value, and the suggestions never turn on Full access or Any host. It waits up to 5 minutes and returns only 'Secret NAME criada', 'cancelado' or 'expirado'. Then use the name in {{secret:NAME}} placeholders. Call list_secrets first: if the name already exists, pick another one."
                .to_string(),
            categoria: "Segredos".to_string(),
            efeito: "cofre".to_string(),
            exposicao: EXPOSICAO_PADRAO.to_string(),
            kind: KIND_TOOL.to_string(),
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "nome_sugerido": {
                        "type": "string",
                        "description": "Suggested name, e.g. JIRA_ACME. Letters, digits and underscore."
                    },
                    "tipo_sugerido": {
                        "type": "string",
                        "enum": TIPOS_SUGERIDOS,
                        "description": "Suggested type of the secret. Default: token."
                    },
                    "dominios_sugeridos": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Hosts where the secret may be sent, e.g. [\"acme.atlassian.net\"]. Use the exact API host, never a wildcard on a public suffix."
                    },
                    "descricao": {
                        "type": "string",
                        "description": "What the secret is for, shown to the user."
                    }
                },
                "additionalProperties": false
            })),
            substituta: None,
        },
        ToolCatalogo {
            id: "list_groups".to_string(),
            modulo: MODULO.to_string(),
            titulo: Some("Listar agrupamentos do cofre".to_string()),
            resumo: "Lista os agrupamentos, chaves de campos, formatos e filtros disponíveis, sem expor tokens ou dados pessoais"
                .to_string(),
            descricao: "Lista os agrupamentos armazenados no cofre (nome, tipo, descrição e metadados dos campos com referência {{group:Grupo:campo}}; a forma antiga {{Grupo.campo}} continua aceita). Campos Token e DadoPessoal nunca expõem valores; apenas campos Visivel exibem valor_visivel. Opcionalmente filtra por group (erro se não existir); inclui a lista de filtros disponíveis, exceto com filters: false."
                .to_string(),
            categoria: "Segredos".to_string(),
            efeito: "leitura".to_string(),
            exposicao: EXPOSICAO_PADRAO.to_string(),
            kind: KIND_TOOL.to_string(),
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "group": {
                        "type": "string",
                        "description": "Nome exato do agrupamento para filtrar o retorno."
                    },
                    "filters": {
                        "type": "boolean",
                        "description": "Inclui os filtros disponíveis na sintaxe {{group:Grupo:campo | filtro}} (padrão: true; envie false para omitir)."
                    }
                },
                "additionalProperties": false
            })),
            substituta: None,
        },
        ToolCatalogo {
            id: "fill_document".to_string(),
            modulo: MODULO.to_string(),
            titulo: Some("Preencher documento com dados do cofre".to_string()),
            resumo: "Preenche um modelo (arquivo ou conteúdo inline: md, txt, html, json, xlsx, docx) e grava em .7z protegido por senha"
                .to_string(),
            descricao: "Fills a document template locally from a file ('source') or inline text ('content' + 'source_format') using {{group:Grupo:campo}} or {{Grupo.campo}} references from the vault, validates strictly that zero {{...}} placeholders remain (rejecting {{secret:...}}, {{value:...}}, invalid or unclosed markers), optionally converts the output format, and writes an AES-256 password-protected .7z archive without ever returning content, values or the generated password."
                .to_string(),
            categoria: "Segredos".to_string(),
            efeito: "cofre".to_string(),
            exposicao: EXPOSICAO_PADRAO.to_string(),
            kind: KIND_TOOL.to_string(),
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "source": {
                        "type": "string",
                        "description": "Path to an existing template file (.md, .txt, .html, .json, .xlsx, .docx). Mutually exclusive with 'content'."
                    },
                    "content": {
                        "type": "string",
                        "description": "Inline template text (HTML, Markdown, plain text or JSON) using {{group:Grupo:campo}} or {{Grupo.campo}} references. Mutually exclusive with 'source'; requires 'source_format'."
                    },
                    "source_format": {
                        "type": "string",
                        "enum": FORMATOS_ORIGEM_INLINE,
                        "description": "Format of the inline 'content' ('html', 'md', 'txt' or 'json'). Required when 'content' is used; not allowed with 'source'."
                    },
                    "file_name": {
                        "type": "string",
                        "description": "Optional base file name without extension for the generated file inside the .7z archive (sanitized against path traversal; defaults to 'documento' when using 'content')."
                    },
                    "destination": {
                        "type": "string",
                        "description": "Destination folder or .7z file path. Never writes plaintext to disk."
                    },
                    "output_format": {
                        "type": "string",
                        "enum": FORMATOS_SAIDA_DOCUMENTO,
                        "description": "Output format: 'same' (default), 'pdf' (from html or md), or 'docx'|'html'|'txt'|'md' (from md)."
                    },
                    "overwrite": {
                        "type": "boolean",
                        "description": "Allow replacing an existing .7z archive at destination (default: false). Never overwrites the template."
                    },
                    "dry_run": {
                        "type": "boolean",
                        "description": "Validate references and return keys/counts without writing files or generating a password (default: false)."
                    }
                },
                "required": ["destination"],
                "additionalProperties": false
            })),
            substituta: None,
        },
        ToolCatalogo {
            id: "create_email_draft".to_string(),
            modulo: MODULO.to_string(),
            titulo: Some("Criar rascunho de e-mail no Outlook com dados do cofre".to_string()),
            resumo: "Abre no Outlook um rascunho de e-mail com as variáveis do cofre já substituídas (assunto, destinatários e corpo) e anexos; nunca envia"
                .to_string(),
            descricao: "Cria um RASCUNHO de e-mail e o abre no Outlook, pronto para a pessoa revisar e enviar. Assunto, destinatários e corpo (HTML, Markdown ou texto) aceitam referências {{group:Grupo:campo}} ou {{Grupo.campo}} (veja list_groups); o app troca os valores localmente e NUNCA devolve valores nem a senha de .7z. Para anexar um arquivo gerado por fill_document, passe o caminho do .7z em 'anexos' (a senha só aparece no app; avise a pessoa). A tool nunca envia o e-mail e não salva em Rascunhos: só abre a janela (Outlook clássico por COM; no Outlook novo, por um .eml temporário). Recusa sem abrir nada quando há referência inválida, campo vazio, '{{...}}' sobrando, campo do tipo token ou senha, endereço inválido ou anexo que seja arquivo de credenciais. A resposta traz só ok, o método (com ou eml) e as chaves usadas."
                .to_string(),
            categoria: "Segredos".to_string(),
            efeito: "cofre".to_string(),
            exposicao: EXPOSICAO_PADRAO.to_string(),
            kind: KIND_TOOL.to_string(),
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "para": {
                        "description": "Destinatários (Para): um endereço, vários separados por ';' ou ',' ou uma lista. Aceita referências, ex.: {{group:Cliente:email}}.",
                        "anyOf": [
                            { "type": "string" },
                            { "type": "array", "items": { "type": "string" } }
                        ]
                    },
                    "cc": {
                        "description": "Com cópia (Cc). Mesmo formato de 'para'.",
                        "anyOf": [
                            { "type": "string" },
                            { "type": "array", "items": { "type": "string" } }
                        ]
                    },
                    "cco": {
                        "description": "Com cópia oculta (Cco). Mesmo formato de 'para'.",
                        "anyOf": [
                            { "type": "string" },
                            { "type": "array", "items": { "type": "string" } }
                        ]
                    },
                    "assunto": {
                        "type": "string",
                        "description": "Assunto do e-mail, em uma linha. Aceita referências."
                    },
                    "corpo": {
                        "type": "string",
                        "description": "Modelo do corpo do e-mail (HTML, Markdown ou texto) com {{group:Grupo:campo}} ou {{Grupo.campo}} onde entram os dados."
                    },
                    "formato_corpo": {
                        "type": "string",
                        "enum": FORMATOS_CORPO_EMAIL,
                        "description": "Formato do 'corpo': 'html' (padrão), 'md' ou 'txt'."
                    },
                    "anexos": {
                        "description": "Caminhos absolutos dos arquivos a anexar (um ou uma lista), por exemplo o .7z gerado por fill_document. Arquivos de credenciais (.env, chaves, .ssh, cofre de segredos) são recusados.",
                        "anyOf": [
                            { "type": "string" },
                            { "type": "array", "items": { "type": "string" } }
                        ]
                    },
                    "dry_run": {
                        "type": "boolean",
                        "description": "Só valida as referências, os endereços e os anexos e devolve as chaves; não abre o Outlook (padrão: false)."
                    }
                },
                "required": ["assunto", "corpo"],
                "additionalProperties": false
            })),
            substituta: None,
        },
    ]
}

/// Formata `list_secrets` no padrão do `mcp.ts` + `broker.ts`: compacto (`{name, type, hosts,
/// fullAccess}`) ou detalhado (`SecretMetadata` sem `value`, `id` nem `username`). Entries de
/// `Values` não entram em `list_secrets` no plugin e não são listados aqui.
pub fn listar_segredos(segredos: &[Segredo], _valores: &[Valor], detalhe: bool) -> Value {
    let lista: Vec<Value> = if detalhe {
        segredos.iter().map(segredo_detalhado).collect()
    } else {
        segredos.iter().map(segredo_compacto).collect()
    };
    resultado_mcp(json!({ "ok": true, "secrets": lista }), false)
}

/// Valida os argumentos de `list_secrets` e devolve o resultado MCP correspondente.
pub fn chamar_listar_segredos(segredos: &[Segredo], valores: &[Valor], args: &Value) -> Value {
    let detalhe = match extrair_detail(args) {
        Ok(b) => b,
        Err(erro) => return erro,
    };
    listar_segredos(segredos, valores, detalhe)
}

/// Valida os argumentos de `list_groups` (`{ group?: string, filters?: boolean }`) e devolve
/// os metadados seguros dos agrupamentos no formato MCP (nunca expõe valores `Token` nem `DadoPessoal`).
pub fn chamar_listar_agrupamentos(agrupamentos: &[Agrupamento], args: &Value) -> Value {
    let mapa_vazio = Map::new();
    let obj = match args {
        Value::Object(m) => m,
        Value::Null => &mapa_vazio,
        _ => {
            return erro_argumento_invalido("Os argumentos de list_groups devem ser um objeto.");
        }
    };

    if let Some(desconhecido) = obj
        .keys()
        .find(|k| !ARGUMENTOS_LISTAR_AGRUPAMENTOS.contains(&k.as_str()))
    {
        return erro_argumento_invalido(&format!(
            "Argumento desconhecido: \"{desconhecido}\". Aceitos: group, filters."
        ));
    }

    let filtro_grupo = match obj.get("group") {
        None => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => {
            return erro_argumento_invalido("O argumento \"group\" deve ser uma string.");
        }
    };

    let incluir_filtros = match obj.get("filters") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return erro_argumento_invalido("O argumento \"filters\" deve ser um booleano.");
        }
    };

    let grupos = metadados_para_ia(agrupamentos, filtro_grupo);
    if let Some(nome) = filtro_grupo.map(str::trim).filter(|s| !s.is_empty()) {
        if grupos.is_empty() {
            return resultado_mcp(
                json!({
                    "ok": false,
                    "error": {
                        "code": "group_not_found",
                        "message": format!(
                            "Agrupamento \"{nome}\" não encontrado. Chame list_groups sem \"group\" para ver os agrupamentos disponíveis."
                        ),
                    }
                }),
                true,
            );
        }
    }
    let mut corpo = Map::new();
    corpo.insert("ok".to_string(), json!(true));
    corpo.insert("groups".to_string(), Value::Array(grupos));
    if incluir_filtros {
        corpo.insert("filters".to_string(), json!(todos_filtros()));
    }
    resultado_mcp(Value::Object(corpo), false)
}

fn erro_argumento_invalido(mensagem: &str) -> Value {
    resultado_mcp(
        json!({
            "ok": false,
            "error": {
                "code": "invalid_argument",
                "message": mensagem,
            }
        }),
        true,
    )
}

fn extrair_string_nao_vazia(
    obj: &Map<String, Value>,
    campo: &str,
) -> Result<Option<String>, Value> {
    match obj.get(campo) {
        None => Ok(None),
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.to_string())),
        Some(Value::String(_)) => Err(erro_argumento_invalido(&format!(
            "O argumento \"{campo}\" não pode ser vazio."
        ))),
        Some(_) => Err(erro_argumento_invalido(&format!(
            "O argumento \"{campo}\" deve ser uma string."
        ))),
    }
}

fn parsear_formato_origem_inline(bruto: &str) -> Option<FormatoDocumento> {
    match bruto.trim().to_ascii_lowercase().as_str() {
        "html" => Some(FormatoDocumento::Html),
        "md" => Some(FormatoDocumento::Md),
        "txt" => Some(FormatoDocumento::Txt),
        "json" => Some(FormatoDocumento::Json),
        _ => None,
    }
}

/// Valida os argumentos da tool MCP `fill_document` e devolve o [`PedidoPreenchimento`].
pub fn validar_pedido_preenchimento(args: &Value) -> Result<PedidoPreenchimento, Value> {
    let Some(obj) = args.as_object() else {
        return Err(erro_argumento_invalido(
            "Os argumentos de fill_document devem ser um objeto.",
        ));
    };

    if let Some(desconhecido) = obj
        .keys()
        .find(|k| !ARGUMENTOS_PREENCHER_DOCUMENTO.contains(&k.as_str()))
    {
        return Err(erro_argumento_invalido(&format!(
            "Argumento desconhecido: \"{desconhecido}\". Aceitos: {}.",
            ARGUMENTOS_PREENCHER_DOCUMENTO.join(", ")
        )));
    }

    let source = extrair_string_nao_vazia(obj, "source")?;
    let content = extrair_string_nao_vazia(obj, "content")?;
    let source_format_raw = extrair_string_nao_vazia(obj, "source_format")?;

    let origem = match (source, content) {
        (Some(_), Some(_)) => {
            return Err(erro_argumento_invalido(
                "Informe \"source\" ou \"content\", nunca ambos.",
            ));
        }
        (None, None) => {
            return Err(erro_argumento_invalido(
                "Informe \"source\" (caminho do arquivo modelo) ou \"content\" (texto do modelo inline).",
            ));
        }
        (Some(caminho), None) => {
            if source_format_raw.is_some() {
                return Err(erro_argumento_invalido(
                    "O argumento \"source_format\" só pode ser usado junto com \"content\".",
                ));
            }
            OrigemPreenchimento::Arquivo(PathBuf::from(caminho.trim()))
        }
        (None, Some(texto)) => {
            let Some(fmt_raw) = source_format_raw else {
                return Err(erro_argumento_invalido(
                    "O argumento \"source_format\" (html, md, txt ou json) é obrigatório quando \"content\" é usado.",
                ));
            };
            let Some(formato_origem) = parsear_formato_origem_inline(&fmt_raw) else {
                return Err(erro_argumento_invalido(&format!(
                    "O argumento \"source_format\" (\"{}\") é inválido. Aceitos: html, md, txt, json.",
                    fmt_raw.trim()
                )));
            };
            OrigemPreenchimento::Conteudo {
                conteudo: Zeroizing::new(texto),
                formato_origem,
            }
        }
    };

    let nome_arquivo = match obj.get("file_name") {
        None => None,
        Some(Value::String(s)) => {
            let limpo = s.trim();
            if limpo.is_empty() {
                None
            } else {
                Some(limpo.to_string())
            }
        }
        Some(_) => {
            return Err(erro_argumento_invalido(
                "O argumento \"file_name\" deve ser uma string.",
            ));
        }
    };

    let destino = match obj.get("destination") {
        Some(Value::String(s)) if !s.trim().is_empty() => PathBuf::from(s.trim()),
        Some(Value::String(_)) => {
            return Err(erro_argumento_invalido(
                "O argumento \"destination\" não pode ser vazio.",
            ));
        }
        _ => {
            return Err(erro_argumento_invalido(
                "O argumento \"destination\" é obrigatório e deve ser uma string.",
            ));
        }
    };

    let formato_saida = match obj.get("output_format") {
        None => None,
        Some(Value::String(s)) => {
            let limpo = s.trim();
            if limpo.is_empty() {
                None
            } else {
                Some(limpo.to_string())
            }
        }
        Some(_) => {
            return Err(erro_argumento_invalido(
                "O argumento \"output_format\" deve ser uma string.",
            ));
        }
    };

    let sobrescrever = match obj.get("overwrite") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(erro_argumento_invalido(
                "O argumento \"overwrite\" deve ser um booleano.",
            ));
        }
    };

    let dry_run = match obj.get("dry_run") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(erro_argumento_invalido(
                "O argumento \"dry_run\" deve ser um booleano.",
            ));
        }
    };

    Ok(PedidoPreenchimento {
        origem,
        nome_arquivo,
        destino,
        formato_saida,
        sobrescrever,
        dry_run,
        proteger: true,
    })
}

fn extrair_lista_texto(obj: &Map<String, Value>, campo: &str) -> Result<Vec<String>, Value> {
    let invalido = || {
        erro_argumento_invalido(&format!(
            "O argumento \"{campo}\" deve ser uma string ou uma lista de strings."
        ))
    };
    match obj.get(campo) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::String(s)) => Ok(vec![s.clone()]),
        Some(Value::Array(itens)) => itens
            .iter()
            .map(|i| match i {
                Value::String(s) => Ok(s.clone()),
                _ => Err(invalido()),
            })
            .collect(),
        Some(_) => Err(invalido()),
    }
}

/// Valida os argumentos da tool `create_email_draft` e devolve o [`PedidoRascunho`].
pub fn validar_pedido_rascunho(args: &Value) -> Result<PedidoRascunho, Value> {
    let Some(obj) = args.as_object() else {
        return Err(erro_argumento_invalido(
            "Os argumentos de create_email_draft devem ser um objeto.",
        ));
    };
    if let Some(desconhecido) = obj
        .keys()
        .find(|k| !ARGUMENTOS_RASCUNHO_EMAIL.contains(&k.as_str()))
    {
        return Err(erro_argumento_invalido(&format!(
            "Argumento desconhecido: \"{desconhecido}\". Aceitos: {}.",
            ARGUMENTOS_RASCUNHO_EMAIL.join(", ")
        )));
    }
    let assunto = extrair_string_nao_vazia(obj, "assunto")?
        .ok_or_else(|| erro_argumento_invalido("O argumento \"assunto\" é obrigatório."))?;
    let corpo = extrair_string_nao_vazia(obj, "corpo")?
        .ok_or_else(|| erro_argumento_invalido("O argumento \"corpo\" é obrigatório."))?;
    let formato = match extrair_string_nao_vazia(obj, "formato_corpo")? {
        None => FormatoCorpo::Html,
        Some(bruto) => FormatoCorpo::de_nome(&bruto).ok_or_else(|| {
            erro_argumento_invalido(&format!(
                "O argumento \"formato_corpo\" (\"{}\") é inválido. Aceitos: {}.",
                bruto.trim(),
                FORMATOS_CORPO_EMAIL.join(", ")
            ))
        })?,
    };
    let dry_run = match obj.get("dry_run") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(erro_argumento_invalido(
                "O argumento \"dry_run\" deve ser um booleano.",
            ));
        }
    };
    let anexos: Vec<PathBuf> = extrair_lista_texto(obj, "anexos")?
        .into_iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .map(PathBuf::from)
        .collect();
    Ok(PedidoRascunho {
        para: extrair_lista_texto(obj, "para")?,
        cc: extrair_lista_texto(obj, "cc")?,
        cco: extrair_lista_texto(obj, "cco")?,
        assunto,
        corpo: Zeroizing::new(corpo),
        formato,
        anexos,
        dry_run,
    })
}

/// Formata o desfecho de `create_email_draft` no padrão MCP: só `ok`, o método e as chaves usadas
/// (nunca valores, endereços, assunto, corpo nem a senha de um `.7z`).
pub fn resultado_rascunho_mcp(res: Result<ResultadoRascunho, ErroRascunho>) -> Value {
    match res {
        Ok(r) if r.dry_run => resultado_mcp(
            json!({
                "ok": true,
                "dry_run": true,
                "chaves_usadas": r.chaves_usadas,
                "total_referencias": r.total_referencias,
            }),
            false,
        ),
        Ok(r) => resultado_mcp(
            json!({
                "ok": true,
                "metodo": r.metodo.unwrap_or_default(),
                "chaves_usadas": r.chaves_usadas,
            }),
            false,
        ),
        Err(erro) => {
            let codigo = match &erro {
                ErroRascunho::CofreTravado => "vault_locked",
                ErroRascunho::ReferenciasInvalidas { .. } => "invalid_references",
                ErroRascunho::AnexoRecusado { .. } => "attachment_rejected",
                ErroRascunho::Email(ErroEmail::EnderecoInvalido(_)) => "invalid_recipient",
                ErroRascunho::Email(
                    ErroEmail::AnexoInexistente(_) | ErroEmail::AnexoIlegivel(_),
                ) => "attachment_rejected",
                ErroRascunho::Email(_) => "outlook_error",
            };
            let mut err_obj = Map::new();
            err_obj.insert("code".to_string(), json!(codigo));
            err_obj.insert("message".to_string(), json!(erro.to_string()));
            if let ErroRascunho::ReferenciasInvalidas { problemas } = &erro {
                err_obj.insert("problems".to_string(), json!(problemas));
            }
            resultado_mcp(
                json!({
                    "ok": false,
                    "error": Value::Object(err_obj),
                }),
                true,
            )
        }
    }
}

/// Formata o desfecho de `fill_document` no padrão MCP, nunca expondo valores nem a senha.
pub fn resultado_preenchimento_mcp(res: Result<ResultadoPreenchimento, ErroSubstituicao>) -> Value {
    match res {
        Ok(r) if r.dry_run => resultado_mcp(
            json!({
                "ok": true,
                "dry_run": true,
                "formato": r.formato,
                "chaves_usadas": r.chaves_usadas,
                "total_referencias": r.total_referencias,
            }),
            false,
        ),
        Ok(r) => resultado_mcp(
            json!({
                "ok": true,
                "caminho": r.caminho.unwrap_or_default(),
                "formato": r.formato,
                "protegido": r.protegido,
                "trocadas": r.trocadas,
                "chaves_usadas": r.chaves_usadas,
            }),
            false,
        ),
        Err(erro) => {
            let codigo = match &erro {
                ErroSubstituicao::CofreTravado => "vault_locked",
                ErroSubstituicao::OrigemNaoEncontrada(_) => "source_not_found",
                ErroSubstituicao::FormatoOrigemNaoSuportado(_) => "unsupported_format",
                ErroSubstituicao::ConversaoNaoSuportada { .. } => "unsupported_conversion",
                ErroSubstituicao::DestinoInvalido(_) => "invalid_destination",
                ErroSubstituicao::PastaDestinoInexistente(_) => "destination_not_found",
                ErroSubstituicao::DestinoExistente(_) => "destination_exists",
                ErroSubstituicao::NaoPodeSobrescreverModelo => "cannot_overwrite_source",
                ErroSubstituicao::ReferenciasInvalidas { .. } => "invalid_references",
                ErroSubstituicao::FormatoArquivoInvalido(_) => "invalid_file",
                ErroSubstituicao::Documento(_) => "document_error",
                ErroSubstituicao::Leitura(_) => "read_error",
                ErroSubstituicao::Gravacao(_) => "write_error",
            };
            let mut err_obj = Map::new();
            err_obj.insert("code".to_string(), json!(codigo));
            err_obj.insert("message".to_string(), json!(erro.to_string()));
            if let ErroSubstituicao::ReferenciasInvalidas { problemas } = &erro {
                err_obj.insert("problems".to_string(), json!(problemas));
            }
            resultado_mcp(
                json!({
                    "ok": false,
                    "error": Value::Object(err_obj),
                }),
                true,
            )
        }
    }
}

fn extrair_detail(args: &Value) -> Result<bool, Value> {
    let Some(obj) = args.as_object() else {
        if args.is_null() {
            return Ok(false);
        }
        return Err(resultado_mcp(
            json!({
                "ok": false,
                "error": {
                    "code": "invalid_argument",
                    "message": "Argument \"detail\" must be a boolean."
                }
            }),
            true,
        ));
    };
    match obj.get("detail") {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(resultado_mcp(
            json!({
                "ok": false,
                "error": {
                    "code": "invalid_argument",
                    "message": "Argument \"detail\" must be a boolean."
                }
            }),
            true,
        )),
    }
}

fn segredo_compacto(s: &Segredo) -> Value {
    json!({
        "name": s.nome,
        "type": s.tipo,
        "hosts": s.hosts_permitidos,
        "fullAccess": s.acesso_total,
    })
}

fn segredo_detalhado(s: &Segredo) -> Value {
    let mut obj = Map::new();
    obj.insert("name".into(), json!(s.nome));
    obj.insert("type".into(), json!(s.tipo));
    obj.insert("description".into(), json!(s.descricao));
    obj.insert("allowedHosts".into(), json!(s.hosts_permitidos));
    obj.insert("allowAnyHost".into(), json!(s.qualquer_host));
    obj.insert("fullAccess".into(), json!(s.acesso_total));
    obj.insert("allowHttpLocalhost".into(), json!(s.http_localhost));
    obj.insert(
        "placement".into(),
        json!({
            "headers": true,
            "url": s.posicao_url,
            "body": s.posicao_corpo,
        }),
    );
    obj.insert("approval".into(), json!(s.aprovacao));
    obj.insert("createdAt".into(), json!(s.criado_em));
    obj.insert("updatedAt".into(), json!(s.atualizado_em));
    if let Some(usado_em) = &s.usado_em {
        obj.insert("lastUsedAt".into(), json!(usado_em));
    }
    Value::Object(obj)
}

/// Devolve o índice ou uma seção do guia de autoria (`get_tool_authoring_guide`), escolhendo o
/// idioma do ambiente (`pt` por padrão no app ou `en` se `LC_ALL`/`LANG`/`LANGUAGE` indicar inglês).
pub fn guia(topic: Option<&str>) -> Value {
    guia_no_idioma(idioma_do_ambiente(), topic)
}

/// Despacha `get_tool_authoring_guide` a partir dos argumentos JSON recebidos pelo MCP.
pub fn chamar_guia(args: &Value) -> Value {
    let topic = args
        .as_object()
        .and_then(|o| o.get("topic"))
        .and_then(Value::as_str);
    guia(topic)
}

/// Versão explícita por idioma de [`guia`], útil para testes em português e em inglês.
pub fn guia_no_idioma(idioma: IdiomaGuia, topic: Option<&str>) -> Value {
    let markdown = montar_guia(idioma);
    let topicos = analisar_topicos(&markdown);
    let slug = topic.map(str::trim).filter(|s| !s.is_empty());

    match slug {
        Some(bruto) => {
            let normalizado = bruto.to_lowercase();
            if let Some(achado) = topicos.iter().find(|t| t.slug == normalizado) {
                json!({
                    "content": [{ "type": "text", "text": achado.conteudo }],
                    "isError": false,
                })
            } else {
                let validos: Vec<&str> = topicos.iter().map(|t| t.slug.as_str()).collect();
                let mensagem = format!(
                    "Unknown guide topic \"{bruto}\". Valid topics: {}",
                    validos.join(", ")
                );
                resultado_mcp(
                    json!({
                        "ok": false,
                        "error": {
                            "code": "invalid_argument",
                            "message": mensagem,
                        }
                    }),
                    true,
                )
            }
        }
        None => {
            let cabecalho = match idioma {
                IdiomaGuia::Pt => "# Guia de Autoria de Ferramentas",
                IdiomaGuia::En => "# Tool Authoring Guide",
            };
            let mut linhas = vec![
                cabecalho.to_string(),
                String::new(),
                "Pass topic: <slug> to read a section.".to_string(),
                String::new(),
            ];
            for t in &topicos {
                linhas.push(format!("- **{}** (`{}`)", t.titulo, t.slug));
            }
            let texto = format!("{}\n", linhas.join("\n"));
            json!({
                "content": [{ "type": "text", "text": texto }],
                "isError": false,
            })
        }
    }
}

fn idioma_do_ambiente() -> IdiomaGuia {
    for chave in ["LC_ALL", "LANG", "LANGUAGE"] {
        if let Ok(valor) = std::env::var(chave) {
            let limpo = valor.trim().to_ascii_lowercase();
            if limpo.is_empty() {
                continue;
            }
            if limpo.starts_with("en") {
                return IdiomaGuia::En;
            }
            if limpo.starts_with("pt") {
                return IdiomaGuia::Pt;
            }
        }
    }
    IdiomaGuia::Pt
}

fn normalizar_quebras(texto: &str) -> String {
    texto.replace("\r\n", "\n").replace('\r', "\n")
}

fn montar_guia(idioma: IdiomaGuia) -> String {
    let (setup, guia_md) = match idioma {
        IdiomaGuia::Pt => (SETUP_PT, GUIA_PT),
        IdiomaGuia::En => (SETUP_EN, GUIA_EN),
    };
    let guia_limpo = normalizar_quebras(guia_md);
    let combinado = normalizar_quebras(setup)
        .replace("%GUIDE%\n", &format!("{}\n\n", guia_limpo.trim_end()))
        .replace("%REQUEST%\n", "");
    format!("{}\n", combinado.trim_end())
}

fn regex_ancora_chave() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\{#([a-z0-9-]+)\}").expect("regex válida"))
}

fn regex_ancora_html() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)<!--\s*slug:\s*([a-z0-9-]+)\s*-->").expect("regex válida"))
}

fn regex_prefixo_numerico() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d+\.\s*").expect("regex válida"))
}

/// Equivale ao `slugify` do `guide.ts` (`/[^\w\s-]/g` em JS mantém apenas ASCII `[A-Za-z0-9_]`,
/// espaços e `-`).
fn gerar_slug(texto: &str) -> String {
    let filtrado: String = texto
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || c.is_whitespace() || *c == '-')
        .collect();
    let aparado = filtrado.trim();
    let mut out = String::with_capacity(aparado.len());
    let mut em_espaco = false;
    for c in aparado.chars() {
        if c.is_whitespace() {
            if !em_espaco {
                out.push('-');
                em_espaco = true;
            }
        } else {
            out.push(c);
            em_espaco = false;
        }
    }
    out
}

fn analisar_topicos(markdown: &str) -> Vec<TopicoGuia> {
    let mut topicos = Vec::new();
    let mut slug_atual = String::new();
    let mut titulo_atual = String::new();
    let mut linhas_atuais: Vec<&str> = Vec::new();
    let mut em_bloco_codigo = false;

    let encerrar =
        |slug: &str, titulo: &str, linhas: &mut Vec<&str>, saida: &mut Vec<TopicoGuia>| {
            if !slug.is_empty() {
                let texto = linhas.join("\n");
                saida.push(TopicoGuia {
                    slug: slug.to_string(),
                    titulo: titulo.to_string(),
                    conteudo: format!("{}\n", texto.trim_end()),
                });
            }
            linhas.clear();
        };

    for linha in markdown.split('\n') {
        if linha.trim_start().starts_with("```") {
            em_bloco_codigo = !em_bloco_codigo;
            if !slug_atual.is_empty() {
                linhas_atuais.push(linha);
            }
            continue;
        }

        if !em_bloco_codigo && linha.starts_with("## ") {
            encerrar(&slug_atual, &titulo_atual, &mut linhas_atuais, &mut topicos);
            let bruto = linha["## ".len()..].trim();
            let ancora = regex_ancora_chave()
                .captures(bruto)
                .or_else(|| regex_ancora_html().captures(bruto));
            let (sem_ancora, slug_ancora) = match ancora {
                Some(cap) => {
                    let completo = cap.get(0).map(|m| m.as_str()).unwrap_or("");
                    let slug = cap
                        .get(1)
                        .map(|m| m.as_str().to_ascii_lowercase())
                        .unwrap_or_default();
                    (bruto.replace(completo, "").trim().to_string(), Some(slug))
                }
                None => (bruto.to_string(), None),
            };
            let titulo = regex_prefixo_numerico()
                .replace(&sem_ancora, "")
                .trim()
                .to_string();
            slug_atual = slug_ancora.unwrap_or_else(|| gerar_slug(&titulo));
            titulo_atual = titulo;
            linhas_atuais.push(linha);
            continue;
        }

        if !slug_atual.is_empty() {
            linhas_atuais.push(linha);
        }
    }

    encerrar(&slug_atual, &titulo_atual, &mut linhas_atuais, &mut topicos);
    topicos
}

fn erro_texto_mcp(mensagem: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": mensagem }],
        "isError": true,
    })
}

/// Monta resposta textual de sucesso (sem `isError: true`), no formato de `createSecretTool.ts`.
pub fn texto_mcp(mensagem: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": mensagem }],
        "isError": false,
    })
}

fn regex_campo_proibido() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(valor|value|secret|token|senha|password)$").expect("regex válida")
    })
}

/// Valida e normaliza os argumentos de `env_criar_secret` segundo `createSecretTool.ts`.
pub fn validar_pedido_criacao(args: &Value) -> Result<SugestaoCriacaoSegredo, Value> {
    let mapa_vazio = Map::new();
    let mapa = match args {
        Value::Object(m) => m,
        Value::Null => &mapa_vazio,
        _ => return Err(erro_texto_mcp("Arguments must be an object.")),
    };

    let desconhecidos: Vec<&str> = mapa
        .keys()
        .map(String::as_str)
        .filter(|k| !ARGUMENTOS_CRIACAO.contains(k))
        .collect();
    if !desconhecidos.is_empty() {
        if desconhecidos
            .iter()
            .any(|k| regex_campo_proibido().is_match(k))
        {
            return Err(erro_texto_mcp(
                "This tool never receives the value: the user types it in the screen. Call it again without it, with only nome_sugerido, tipo_sugerido, dominios_sugeridos and descricao.",
            ));
        }
        return Err(erro_texto_mcp(&format!(
            "Unknown argument: {}. Accepted: nome_sugerido, tipo_sugerido, dominios_sugeridos, descricao.",
            desconhecidos.join(", ")
        )));
    }

    let nome_bruto = match mapa.get("nome_sugerido") {
        None => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => return Err(erro_texto_mcp("nome_sugerido must be a string.")),
    };

    let tipo_sugerido = match mapa.get("tipo_sugerido") {
        None => None,
        Some(Value::String(s)) if TIPOS_SUGERIDOS.contains(&s.as_str()) => Some(s.clone()),
        Some(_) => {
            return Err(erro_texto_mcp(&format!(
                "tipo_sugerido must be one of: {}.",
                TIPOS_SUGERIDOS.join(", ")
            )));
        }
    };

    let dominios_brutos = match mapa.get("dominios_sugeridos") {
        None => Vec::new(),
        Some(Value::Array(itens)) => {
            let mut lista = Vec::with_capacity(itens.len());
            for item in itens {
                let Some(texto) = item.as_str() else {
                    return Err(erro_texto_mcp(
                        "dominios_sugeridos must be a list of strings.",
                    ));
                };
                lista.push(texto);
            }
            lista
        }
        Some(_) => {
            return Err(erro_texto_mcp(
                "dominios_sugeridos must be a list of strings.",
            ));
        }
    };

    let descricao = match mapa.get("descricao") {
        None => None,
        Some(Value::String(s)) => {
            let limpa: String = s.trim().chars().take(MAX_COMPRIMENTO_DESCRICAO).collect();
            if limpa.is_empty() {
                None
            } else {
                Some(limpa)
            }
        }
        Some(_) => return Err(erro_texto_mcp("descricao must be a string.")),
    };

    Ok(SugestaoCriacaoSegredo {
        nome_sugerido: nome_bruto.and_then(limpar_nome_sugerido),
        tipo_sugerido,
        dominios_sugeridos: limpar_hosts_sugeridos(&dominios_brutos),
        descricao,
    })
}

fn limpar_nome_sugerido(bruto: &str) -> Option<String> {
    let maiusculo = bruto.trim().to_ascii_uppercase();
    let mut normalizado = String::with_capacity(maiusculo.len());
    let mut ultimo_foi_sublinhado = false;
    for c in maiusculo.chars() {
        if c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' {
            normalizado.push(c);
            ultimo_foi_sublinhado = false;
        } else if !ultimo_foi_sublinhado {
            normalizado.push('_');
            ultimo_foi_sublinhado = true;
        }
    }
    let limpo = normalizado.trim_matches('_');
    if limpo.is_empty() {
        return None;
    }
    let com_prefixo = if limpo
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_uppercase() || c == '_')
    {
        limpo.to_string()
    } else {
        format!("SECRET_{limpo}")
    };
    let candidato: String = com_prefixo.chars().take(64).collect();
    if validar_nome(&candidato).is_ok() {
        Some(candidato)
    } else {
        None
    }
}

fn limpar_hosts_sugeridos(hosts: &[&str]) -> Vec<String> {
    let mut saida = Vec::new();
    for bruto in hosts {
        let host = bruto.trim();
        if !host.is_empty() && validar_padrao(host).is_ok() && !saida.iter().any(|h| h == host) {
            saida.push(host.to_string());
        }
        if saida.len() >= MAX_DOMINIOS_SUGERIDOS {
            break;
        }
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::modelo::{Aprovacao, TipoSegredo, TipoValor, ValorSecreto};

    fn segredo_teste(nome: &str, usado_em: Option<&str>) -> Segredo {
        Segredo {
            id: "id-secreto-nao-deve-sair".to_string(),
            nome: nome.to_string(),
            tipo: TipoSegredo::Basic,
            usuario: Some(ValorSecreto::novo("usuario-nao-deve-sair")),
            valor: ValorSecreto::novo("valor-ultra-secreto-teste-123"),
            descricao: "Conta Jira de testes".to_string(),
            hosts_permitidos: vec!["acme.atlassian.net".to_string()],
            qualquer_host: false,
            acesso_total: false,
            http_localhost: false,
            posicao_url: true,
            posicao_corpo: false,
            aprovacao: Aprovacao::Writes,
            criado_em: "2026-11-13T10:00:00.000Z".to_string(),
            atualizado_em: "2026-11-13T10:00:00.000Z".to_string(),
            usado_em: usado_em.map(str::to_string),
        }
    }

    fn valor_teste(nome: &str) -> Valor {
        Valor {
            id: "val-id".to_string(),
            nome: nome.to_string(),
            tipo: TipoValor::Texto,
            valor: ValorSecreto::novo("valor-de-config-123"),
            descricao: "Configuração".to_string(),
            hosts_permitidos: vec![],
            criado_por: None,
            criado_em: "2026-11-13T10:00:00.000Z".to_string(),
            atualizado_em: "2026-11-13T10:00:00.000Z".to_string(),
            usado_em: None,
        }
    }

    #[test]
    fn definicoes_nativas_trazem_as_sete_tools_com_metadados_do_plugin() {
        let defs = definicoes_nativas();
        let ids: Vec<&str> = defs.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "list_secrets",
                "http_request",
                "get_tool_authoring_guide",
                "env_criar_secret",
                "list_groups",
                "fill_document",
                "create_email_draft"
            ]
        );
        for d in &defs {
            assert_eq!(d.modulo, "environment-variables");
            assert_eq!(d.kind, "tool");
            assert_eq!(d.exposicao, "indice");
            assert!(d.schema.is_some());
            assert!(d.substituta.is_none());
        }
        assert_eq!(defs[0].categoria, "Segredos");
        assert_eq!(defs[0].efeito, "leitura");
        assert_eq!(defs[1].categoria, "API");
        assert_eq!(defs[1].efeito, "externo");
        assert_eq!(defs[2].categoria, "Tools do cofre");
        assert_eq!(defs[2].efeito, "leitura");
        assert_eq!(defs[3].categoria, "Segredos");
        assert_eq!(defs[3].efeito, "cofre");
        assert_eq!(defs[4].categoria, "Segredos");
        assert_eq!(defs[4].efeito, "leitura");
        assert_eq!(defs[5].categoria, "Segredos");
        assert_eq!(defs[5].efeito, "cofre");
    }

    #[test]
    fn validar_pedido_preenchimento_exige_obrigatorios_e_rejeita_extras() {
        assert!(validar_pedido_preenchimento(&json!({})).is_err());
        assert!(validar_pedido_preenchimento(&json!({ "source": "a.md" })).is_err());
        assert!(validar_pedido_preenchimento(&json!({ "destination": "b" })).is_err());
        assert!(
            validar_pedido_preenchimento(&json!({ "source": "", "destination": "b" })).is_err()
        );
        assert!(validar_pedido_preenchimento(&json!({
            "source": "a.md",
            "content": "oi",
            "source_format": "md",
            "destination": "b"
        }))
        .is_err());
        assert!(validar_pedido_preenchimento(&json!({
            "content": "oi",
            "destination": "b"
        }))
        .is_err());
        assert!(validar_pedido_preenchimento(&json!({
            "content": "oi",
            "source_format": "pdf",
            "destination": "b"
        }))
        .is_err());
        assert!(validar_pedido_preenchimento(&json!({
            "source": "a.md",
            "source_format": "md",
            "destination": "b"
        }))
        .is_err());
        assert!(validar_pedido_preenchimento(&json!({
            "source": "a.md",
            "destination": "b",
            "proteger": false
        }))
        .is_err());
        assert!(validar_pedido_preenchimento(&json!({
            "source": "a.md",
            "destination": "b",
            "extra": true
        }))
        .is_err());
        assert!(validar_pedido_preenchimento(&json!({
            "source": "a.md",
            "destination": "b",
            "overwrite": "sim"
        }))
        .is_err());

        let pedido = validar_pedido_preenchimento(&json!({
            "source": "  a.html ",
            "destination": " saida.7z ",
            "output_format": "pdf",
            "overwrite": true,
            "dry_run": true
        }))
        .expect("pedido válido");
        assert_eq!(
            pedido.origem,
            OrigemPreenchimento::Arquivo(PathBuf::from("a.html"))
        );
        assert_eq!(pedido.destino, PathBuf::from("saida.7z"));
        assert_eq!(pedido.formato_saida.as_deref(), Some("pdf"));
        assert!(pedido.sobrescrever);
        assert!(pedido.dry_run);
        assert!(pedido.proteger);

        let pedido_inline = validar_pedido_preenchimento(&json!({
            "content": "<h1>{{Cliente.nome}}</h1>",
            "source_format": "html",
            "file_name": " contrato ",
            "destination": "pasta_saida",
            "output_format": "pdf"
        }))
        .expect("pedido inline válido");
        assert_eq!(
            pedido_inline.origem,
            OrigemPreenchimento::Conteudo {
                conteudo: Zeroizing::new("<h1>{{Cliente.nome}}</h1>".to_string()),
                formato_origem: FormatoDocumento::Html,
            }
        );
        assert_eq!(pedido_inline.nome_arquivo.as_deref(), Some("contrato"));
        assert!(pedido_inline.proteger);

        let def_fill = definicoes_nativas()
            .into_iter()
            .find(|d| d.id == "fill_document")
            .expect("fill_document");
        let schema = def_fill.schema.expect("schema");
        assert_eq!(schema["required"], json!(["destination"]));
        assert_eq!(schema["additionalProperties"], json!(false));
        assert!(schema["properties"].get("proteger").is_none());
    }

    #[test]
    fn listar_segredos_compacto_e_detalhado_nao_vazam_valor_id_ou_usuario_e_ignoram_values() {
        let segredos = vec![
            segredo_teste("JIRA_ACME", None),
            segredo_teste("GITHUB_TEST", Some("2026-11-13T11:00:00.000Z")),
        ];
        let valores = vec![valor_teste("MEU_VALOR_CONFIG")];

        let compacto = listar_segredos(&segredos, &valores, false);
        assert_eq!(compacto["isError"], false);
        let texto_compacto = compacto["content"][0]["text"].as_str().unwrap();
        assert!(!texto_compacto.contains("valor-ultra-secreto"));
        assert!(!texto_compacto.contains("id-secreto"));
        assert!(!texto_compacto.contains("usuario-nao-deve-sair"));
        assert!(!texto_compacto.contains("MEU_VALOR_CONFIG"));
        assert_eq!(compacto["structuredContent"]["ok"], true);
        assert_eq!(
            compacto["structuredContent"]["secrets"][0],
            json!({
                "name": "JIRA_ACME",
                "type": "basic",
                "hosts": ["acme.atlassian.net"],
                "fullAccess": false,
            })
        );

        let detalhado = listar_segredos(&segredos, &valores, true);
        let texto_detalhado = detalhado["content"][0]["text"].as_str().unwrap();
        assert!(!texto_detalhado.contains("valor-ultra-secreto"));
        assert!(!texto_detalhado.contains("id-secreto"));
        assert!(!texto_detalhado.contains("usuario-nao-deve-sair"));
        assert!(!texto_detalhado.contains("MEU_VALOR_CONFIG"));
        let primeiro = detalhado["structuredContent"]["secrets"][0]
            .as_object()
            .unwrap();
        assert!(!primeiro.contains_key("value"));
        assert!(!primeiro.contains_key("id"));
        assert!(!primeiro.contains_key("username"));
        assert!(!primeiro.contains_key("lastUsedAt"));
        assert_eq!(
            primeiro["placement"],
            json!({ "headers": true, "url": true, "body": false })
        );
        assert_eq!(primeiro["approval"], "writes");

        let segundo = detalhado["structuredContent"]["secrets"][1]
            .as_object()
            .unwrap();
        assert_eq!(segundo["lastUsedAt"], "2026-11-13T11:00:00.000Z");
    }

    #[test]
    fn listar_segredos_rejeita_detail_nao_booleano() {
        let resp = chamar_listar_segredos(&[], &[], &json!({ "detail": "sim" }));
        assert_eq!(resp["isError"], true);
        assert_eq!(
            resp["structuredContent"]["error"]["code"],
            "invalid_argument"
        );
    }

    #[test]
    fn guia_devolve_indice_secao_valida_e_erro_para_topico_desconhecido() {
        let indice_pt = guia_no_idioma(IdiomaGuia::Pt, None);
        assert_eq!(indice_pt["isError"], false);
        let texto_pt = indice_pt["content"][0]["text"].as_str().unwrap();
        assert!(texto_pt.starts_with("# Guia de Autoria de Ferramentas"));
        assert!(texto_pt.contains("(`security`)"));
        assert!(texto_pt.contains("(`setup`)"));
        assert!(texto_pt.contains("(`plan`)"));
        assert!(texto_pt.contains("(`after-approval`)"));
        assert!(texto_pt.contains("(`questions`)"));
        assert!(!texto_pt.contains("(`objetivo`)"));

        let indice_en = guia_no_idioma(IdiomaGuia::En, None);
        let texto_en = indice_en["content"][0]["text"].as_str().unwrap();
        assert!(texto_en.starts_with("# Tool Authoring Guide"));
        assert!(texto_en.contains("(`plan`)"));
        assert!(!texto_en.contains("(`goal`)"));

        let plano = guia_no_idioma(IdiomaGuia::Pt, Some("plan"));
        assert_eq!(plano["isError"], false);
        assert!(plano["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("## 2. Informações confirmadas"));

        let secao = guia_no_idioma(IdiomaGuia::Pt, Some("  SECURITY "));
        assert_eq!(secao["isError"], false);
        let texto_secao = secao["content"][0]["text"].as_str().unwrap();
        assert!(texto_secao.starts_with("## Regras obrigatórias de segurança {#security}"));

        let erro = guia_no_idioma(IdiomaGuia::Pt, Some("inexistente"));
        assert_eq!(erro["isError"], true);
        assert_eq!(
            erro["structuredContent"]["error"]["code"],
            "invalid_argument"
        );
        let msg = erro["structuredContent"]["error"]["message"]
            .as_str()
            .unwrap();
        assert!(msg.contains("Unknown guide topic \"inexistente\". Valid topics:"));
        assert!(msg.contains("security"));
    }

    #[test]
    fn validar_pedido_criacao_recusa_campos_de_valor_e_desconhecidos() {
        for chave in [
            "value", "valor", "secret", "token", "senha", "password", "VALUE",
        ] {
            let resp = validar_pedido_criacao(&json!({
                "nome_sugerido": "TESTE",
                chave: "segredo-nao-pode"
            }))
            .unwrap_err();
            assert_eq!(resp["isError"], true);
            let texto = resp["content"][0]["text"].as_str().unwrap();
            assert!(
                texto.contains("never receives the value"),
                "chave={chave}: {texto}"
            );
        }

        let desc = validar_pedido_criacao(&json!({ "extra": 123 })).unwrap_err();
        assert_eq!(desc["isError"], true);
        assert!(desc["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Unknown argument: extra."));
    }

    #[test]
    fn validar_pedido_criacao_higieniza_nome_hosts_e_descricao() {
        let host_longo_valido = "api.acme.atlassian.net";
        let sugerido = validar_pedido_criacao(&json!({
            "nome_sugerido": "  123-jira.acme/token! ",
            "tipo_sugerido": "basic",
            "dominios_sugeridos": [
                "  api.acme.atlassian.net ",
                "*.com",
                "api.acme.atlassian.net",
                "h1.exemplo.com",
                "h2.exemplo.com",
                "h3.exemplo.com",
                "h4.exemplo.com",
                "h5.exemplo.com",
                "h6.exemplo.com",
                "h7.exemplo.com",
                "h8.exemplo.com",
                "h9.exemplo.com",
                "h10.exemplo.com"
            ],
            "descricao": format!("  {}  ", "x".repeat(350)),
        }))
        .unwrap();

        assert_eq!(
            sugerido.nome_sugerido.as_deref(),
            Some("SECRET_123_JIRA_ACME_TOKEN")
        );
        assert_eq!(sugerido.tipo_sugerido.as_deref(), Some("basic"));
        assert_eq!(sugerido.dominios_sugeridos.len(), 10);
        assert_eq!(sugerido.dominios_sugeridos[0], host_longo_valido);
        assert!(!sugerido.dominios_sugeridos.contains(&"*.com".to_string()));
        assert_eq!(sugerido.descricao.as_ref().unwrap().len(), 300);
    }

    #[test]
    fn validar_pedido_criacao_valida_tipos_dos_campos() {
        assert!(validar_pedido_criacao(&json!({ "tipo_sugerido": "oauth" })).is_err());
        assert!(validar_pedido_criacao(&json!({ "nome_sugerido": 42 })).is_err());
        assert!(validar_pedido_criacao(&json!({ "dominios_sugeridos": ["ok", 1] })).is_err());
        assert!(validar_pedido_criacao(&json!({ "descricao": true })).is_err());

        let vazio = validar_pedido_criacao(&json!({})).unwrap();
        assert_eq!(
            vazio,
            SugestaoCriacaoSegredo {
                nome_sugerido: None,
                tipo_sugerido: None,
                dominios_sugeridos: vec![],
                descricao: None,
            }
        );
    }
}
