//! Preenchimento validado de documentos a partir de modelos em arquivo (`.md`, `.txt`, `.html`,
//! `.json`, `.xlsx`, `.docx`) ou conteúdo textual inline (`md`, `txt`, `html`, `json`), com
//! verificação estrita para zero marcadores `{{...}}` sobrando e gravação atômica em `.7z` AES-256
//! protegido por senha aleatória (obrigatório via MCP; opcional em chamadas internas da UI).

use std::fmt;
use std::path::{Path, PathBuf};

use ai_ecosystem_documentos::compactar::compactar_com_senha;
use ai_ecosystem_documentos::senha::gerar_senha_aleatoria;
use ai_ecosystem_documentos::{gerar, html, html_pdf, ErroDocumento, FormatoSaida};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use zeroize::Zeroizing;

use crate::agrupamentos::Agrupamento;
use crate::sintaxe::{encontrar_referencias, resolver_referencias};
use crate::substituicao_office::{processar_docx, processar_xlsx};

fn eh_placeholder_proibido(interno: &str) -> bool {
    let Some((prefixo, _)) = interno.split_once(':') else {
        return false;
    };
    matches!(
        prefixo.trim().to_ascii_lowercase().as_str(),
        "secret" | "basic" | "bearer" | "value"
    )
}

/// Formatos aceitos pelo motor de preenchimento de documentos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatoDocumento {
    Md,
    Txt,
    Html,
    Json,
    Xlsx,
    Docx,
    Pdf,
}

impl FormatoDocumento {
    /// Extensão canônica do formato (sem ponto).
    pub fn extensao(self) -> &'static str {
        match self {
            Self::Md => "md",
            Self::Txt => "txt",
            Self::Html => "html",
            Self::Json => "json",
            Self::Xlsx => "xlsx",
            Self::Docx => "docx",
            Self::Pdf => "pdf",
        }
    }

    /// Converte uma extensão/nome de formato para `FormatoDocumento`.
    pub fn de_nome(nome: &str) -> Option<Self> {
        match nome
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "md" => Some(Self::Md),
            "txt" => Some(Self::Txt),
            "html" | "htm" => Some(Self::Html),
            "json" => Some(Self::Json),
            "xlsx" => Some(Self::Xlsx),
            "docx" => Some(Self::Docx),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    /// Identifica o formato de um arquivo modelo de entrada pela extensão.
    pub fn de_origem(caminho: &Path) -> Result<Self, ErroSubstituicao> {
        let ext = caminho
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        match Self::de_nome(ext) {
            Some(f) if f != Self::Pdf => Ok(f),
            _ => Err(ErroSubstituicao::FormatoOrigemNaoSuportado(
                if ext.is_empty() {
                    "(sem extensão)".to_string()
                } else {
                    ext.to_string()
                },
            )),
        }
    }

    /// Resolve o formato final de saída com base no modelo de origem e no parâmetro `output_format`.
    pub fn resolver_saida(
        origem: Self,
        output_format: Option<&str>,
    ) -> Result<Self, ErroSubstituicao> {
        let solicitado = output_format.map(str::trim).filter(|s| !s.is_empty());
        let Some(bruto) = solicitado else {
            return Ok(origem);
        };
        if bruto.eq_ignore_ascii_case("same") {
            return Ok(origem);
        }
        let destino =
            Self::de_nome(bruto).ok_or_else(|| ErroSubstituicao::ConversaoNaoSuportada {
                origem: origem.extensao().to_string(),
                destino: bruto.to_string(),
            })?;
        if destino == origem {
            return Ok(destino);
        }
        let permitido = match origem {
            Self::Md => matches!(
                destino,
                Self::Pdf | Self::Docx | Self::Html | Self::Txt | Self::Md
            ),
            Self::Html => matches!(destino, Self::Pdf | Self::Html),
            Self::Txt | Self::Json | Self::Xlsx | Self::Docx | Self::Pdf => false,
        };
        if permitido {
            Ok(destino)
        } else {
            Err(ErroSubstituicao::ConversaoNaoSuportada {
                origem: origem.extensao().to_string(),
                destino: destino.extensao().to_string(),
            })
        }
    }
}

impl fmt::Display for FormatoDocumento {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.extensao())
    }
}

/// Problema encontrado na validação estrita de marcadores do modelo (sem valores reais).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProblemaSubstituicao {
    pub referencia: String,
    pub motivo: String,
}

/// Erros do preenchimento validado de documentos. As mensagens nunca incluem valores ou senhas.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroSubstituicao {
    #[error(
        "O cofre de segredos está travado. Destrave os segredos no app para preencher documentos."
    )]
    CofreTravado,

    #[error("Arquivo modelo não encontrado: {0}")]
    OrigemNaoEncontrada(String),

    #[error(
        "Formato de modelo não suportado ({0}). Formatos aceitos: md, txt, html, json, xlsx, docx."
    )]
    FormatoOrigemNaoSuportado(String),

    #[error("Conversão não suportada: de .{origem} para .{destino}.")]
    ConversaoNaoSuportada { origem: String, destino: String },

    #[error("Destino inválido: {0}")]
    DestinoInvalido(String),

    #[error("A pasta de destino não existe: {0}")]
    PastaDestinoInexistente(String),

    #[error("O arquivo de destino já existe: {0}. Use overwrite: true para substituir.")]
    DestinoExistente(String),

    #[error("O destino não pode apontar para o próprio arquivo modelo.")]
    NaoPodeSobrescreverModelo,

    #[error("{}", formatar_problemas(.problemas))]
    ReferenciasInvalidas {
        problemas: Vec<ProblemaSubstituicao>,
    },

    #[error("Conteúdo do modelo inválido: {0}")]
    FormatoArquivoInvalido(String),

    #[error("{0}")]
    Documento(#[from] ErroDocumento),

    #[error("Falha ao ler o arquivo modelo: {0}")]
    Leitura(String),

    #[error("Falha ao gravar o arquivo: {0}")]
    Gravacao(String),
}

fn formatar_problemas(problemas: &[ProblemaSubstituicao]) -> String {
    if problemas.is_empty() {
        return "O modelo contém marcadores inválidos.".to_string();
    }
    let detalhes: Vec<String> = problemas
        .iter()
        .map(|p| format!("- {}: {}", p.referencia, p.motivo))
        .collect();
    format!(
        "Não foi possível preencher o documento ({} problema(s) encontrado(s)):\n{}",
        problemas.len(),
        detalhes.join("\n")
    )
}

/// Origem do modelo a ser preenchido: um arquivo em disco ou conteúdo textual inline.
#[derive(Clone, PartialEq, Eq)]
pub enum OrigemPreenchimento {
    /// Caminho de um arquivo modelo existente (`.md`, `.txt`, `.html`, `.json`, `.xlsx`, `.docx`).
    Arquivo(PathBuf),
    /// Texto do modelo inline (`md`, `txt`, `html` ou `json`), sem gravar modelo em disco.
    Conteudo {
        conteudo: Zeroizing<String>,
        formato_origem: FormatoDocumento,
    },
}

impl fmt::Debug for OrigemPreenchimento {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arquivo(caminho) => f.debug_tuple("Arquivo").field(caminho).finish(),
            Self::Conteudo {
                conteudo: _,
                formato_origem,
            } => f
                .debug_struct("Conteudo")
                .field("conteudo", &"***")
                .field("formato_origem", formato_origem)
                .finish(),
        }
    }
}

/// Pedido de preenchimento de um modelo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoPreenchimento {
    pub origem: OrigemPreenchimento,
    pub nome_arquivo: Option<String>,
    pub destino: PathBuf,
    pub formato_saida: Option<String>,
    pub sobrescrever: bool,
    pub dry_run: bool,
    /// `true` grava em `.7z` AES-256 e registra na fila em memória (obrigatório no MCP);
    /// `false` grava o arquivo preenchido diretamente no destino (uso exclusivo da UI).
    pub proteger: bool,
}

impl PedidoPreenchimento {
    /// Atalho para preencher um modelo em arquivo com proteção `.7z` padrão.
    pub fn de_arquivo(origem: impl Into<PathBuf>, destino: impl Into<PathBuf>) -> Self {
        Self {
            origem: OrigemPreenchimento::Arquivo(origem.into()),
            nome_arquivo: None,
            destino: destino.into(),
            formato_saida: None,
            sobrescrever: false,
            dry_run: false,
            proteger: true,
        }
    }
}

/// Resultado seguro do preenchimento (nunca contém valores reais nem a senha).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultadoPreenchimento {
    pub dry_run: bool,
    pub caminho: Option<String>,
    pub formato: String,
    pub protegido: bool,
    pub trocadas: usize,
    pub chaves_usadas: Vec<String>,
    pub total_referencias: usize,
}

/// Saída de preparação do documento pronto para gravação (`.7z` protegido ou arquivo em claro).
pub struct DocumentoPreparado {
    pub bytes: Zeroizing<Vec<u8>>,
    pub formato: FormatoDocumento,
    pub caminho_destino: PathBuf,
    pub nome_arquivo: String,
    pub proteger: bool,
    pub trocadas: usize,
    pub chaves_usadas: Vec<String>,
    pub total_referencias: usize,
}

impl fmt::Debug for DocumentoPreparado {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DocumentoPreparado")
            .field("bytes_len", &self.bytes.len())
            .field("formato", &self.formato)
            .field("caminho_destino", &self.caminho_destino)
            .field("nome_arquivo", &self.nome_arquivo)
            .field("proteger", &self.proteger)
            .field("trocadas", &self.trocadas)
            .field("chaves_usadas", &self.chaves_usadas)
            .field("total_referencias", &self.total_referencias)
            .finish()
    }
}

/// Resultado de validação sem gravação (`dry_run: true`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnaliseDryRun {
    pub formato: FormatoDocumento,
    pub chaves_usadas: Vec<String>,
    pub total_referencias: usize,
}

/// Desfecho da preparação antes da gravação do `.7z`.
#[derive(Debug)]
pub enum PreparoDocumento {
    DryRun(AnaliseDryRun),
    Pronto(DocumentoPreparado),
}

#[derive(Clone)]
pub(crate) struct SubstituicaoTrecho {
    pub inicio: usize,
    pub fim: usize,
    pub valor: Zeroizing<String>,
}

impl fmt::Debug for SubstituicaoTrecho {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SubstituicaoTrecho")
            .field("inicio", &self.inicio)
            .field("fim", &self.fim)
            .field("valor", &"***")
            .finish()
    }
}

pub(crate) struct ResolucaoTexto {
    pub texto: Zeroizing<String>,
    pub substituicoes: Vec<SubstituicaoTrecho>,
    pub chaves_usadas: Vec<String>,
    pub total_referencias: usize,
    pub problemas: Vec<ProblemaSubstituicao>,
}

impl fmt::Debug for ResolucaoTexto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolucaoTexto")
            .field("texto", &"***")
            .field("substituicoes_len", &self.substituicoes.len())
            .field("chaves_usadas", &self.chaves_usadas)
            .field("total_referencias", &self.total_referencias)
            .field("problemas", &self.problemas)
            .finish()
    }
}

pub(crate) fn registrar_problema_unico(
    lista: &mut Vec<ProblemaSubstituicao>,
    problema: ProblemaSubstituicao,
) {
    if lista
        .iter()
        .any(|p| p.referencia == problema.referencia && p.motivo == problema.motivo)
    {
        return;
    }
    lista.push(problema);
}

/// Valida e substitui referências `{{group:Grupo:campo}}` e `{{Grupo.campo}}`, recusando
/// estritamente qualquer `{{...}}` sobrando (inválido, vazio, `{{secret:...}}`, `{{value:...}}`,
/// `{{basic:...}}`, `{{bearer:...}}` ou `{{` sem fechar).
pub(crate) fn resolver_texto_estrito(
    texto: &str,
    agrupamentos: &[Agrupamento],
    transformar_valor: impl Fn(&str) -> String,
    construir_texto: bool,
) -> ResolucaoTexto {
    let refs = encontrar_referencias(texto);
    let mut problemas: Vec<ProblemaSubstituicao> = Vec::new();
    let mut substituicoes: Vec<SubstituicaoTrecho> = Vec::new();
    let mut chaves_usadas: Vec<String> = Vec::new();
    let mut total_referencias = 0usize;
    let mut saida = if construir_texto {
        Zeroizing::new(String::with_capacity(texto.len()))
    } else {
        Zeroizing::new(String::new())
    };
    let mut cursor = 0usize;

    for r in &refs {
        let trecho_antes = &texto[cursor..r.inicio];
        coletar_marcadores_nao_resolvidos(trecho_antes, &mut problemas);
        if construir_texto {
            saida.push_str(trecho_antes);
        }

        total_referencias += 1;
        let resolvida = resolver_referencias(&r.bruto, agrupamentos);
        if resolvida.erros.is_empty() {
            let valor_final = Zeroizing::new(transformar_valor(&resolvida.texto));
            if construir_texto {
                saida.push_str(&valor_final);
            }
            substituicoes.push(SubstituicaoTrecho {
                inicio: r.inicio,
                fim: r.fim,
                valor: valor_final,
            });
            for c in resolvida.chaves_usadas {
                if !chaves_usadas.contains(&c) {
                    chaves_usadas.push(c);
                }
            }
        } else {
            for erro in &resolvida.erros {
                registrar_problema_unico(
                    &mut problemas,
                    ProblemaSubstituicao {
                        referencia: r.bruto.clone(),
                        motivo: erro.to_string(),
                    },
                );
            }
            if construir_texto {
                saida.push_str(&r.bruto);
            }
        }

        cursor = r.fim;
    }

    let trecho_final = &texto[cursor..];
    coletar_marcadores_nao_resolvidos(trecho_final, &mut problemas);
    if construir_texto {
        saida.push_str(trecho_final);
    }

    ResolucaoTexto {
        texto: saida,
        substituicoes,
        chaves_usadas,
        total_referencias,
        problemas,
    }
}

fn coletar_marcadores_nao_resolvidos(trecho: &str, problemas: &mut Vec<ProblemaSubstituicao>) {
    let mut pos = 0usize;
    while let Some(rel_ini) = trecho[pos..].find("{{") {
        let ini = pos + rel_ini;
        let apos = &trecho[ini + 2..];
        let prox_abre = apos.find("{{");
        let prox_fecha = apos.find("}}");

        match (prox_fecha, prox_abre) {
            (Some(fim_rel), Some(outro_ini)) if outro_ini < fim_rel => {
                let fragmento = resumir_marcador(&trecho[ini..ini + 2 + outro_ini]);
                registrar_problema_unico(
                    problemas,
                    ProblemaSubstituicao {
                        referencia: fragmento,
                        motivo: "Marcador \"{{\" sem fechamento \"}}\".".to_string(),
                    },
                );
                pos = ini + 2 + outro_ini;
            }
            (Some(fim_rel), _) => {
                let bruto = &trecho[ini..ini + 2 + fim_rel + 2];
                let interno = apos[..fim_rel].trim();
                let motivo = if interno.is_empty() {
                    "Marcador vazio não é permitido no documento.".to_string()
                } else if eh_placeholder_proibido(interno) {
                    format!(
                        "Placeholder \"{bruto}\" não é permitido em documentos; use apenas referências de agrupamentos ({{{{group:Grupo:campo}}}})."
                    )
                } else {
                    format!(
                        "Marcador \"{bruto}\" inválido ou não reconhecido. Use {{{{group:Grupo:campo}}}} ou {{{{Grupo.campo}}}}."
                    )
                };
                registrar_problema_unico(
                    problemas,
                    ProblemaSubstituicao {
                        referencia: bruto.to_string(),
                        motivo,
                    },
                );
                pos = ini + 2 + fim_rel + 2;
            }
            (None, _) => {
                let fragmento = resumir_marcador(&trecho[ini..]);
                registrar_problema_unico(
                    problemas,
                    ProblemaSubstituicao {
                        referencia: fragmento,
                        motivo: "Marcador \"{{\" sem fechamento \"}}\".".to_string(),
                    },
                );
                break;
            }
        }
    }
}

fn resumir_marcador(trecho: &str) -> String {
    let limpo: String = trecho
        .chars()
        .take(40)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if trecho.chars().count() > 40 {
        format!("{limpo}...")
    } else {
        limpo
    }
}

/// Sanitiza o nome base (sem extensão) contra path traversal e caracteres inválidos.
/// Usa `"documento"` como padrão quando vazio ou composto apenas por separadores/`.`/`..`.
pub fn sanitizar_nome_base(nome: Option<&str>) -> String {
    let Some(bruto) = nome else {
        return "documento".to_string();
    };
    let mut limpo: String = bruto
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    while limpo.contains("..") {
        limpo = limpo.replace("..", "");
    }
    limpo = limpo.trim_matches(['.', ' ', '-']).to_string();
    if limpo.is_empty() {
        return "documento".to_string();
    }
    let truncado: String = limpo.chars().take(120).collect();
    let final_limpo = truncado.trim_matches(['.', ' ', '-']);
    if final_limpo.is_empty() {
        "documento".to_string()
    } else {
        final_limpo.to_string()
    }
}

struct DestinoResolvido {
    caminho_destino: PathBuf,
    nome_arquivo: String,
}

fn pasta_pai_existente(destino: &Path) -> Result<(), ErroSubstituicao> {
    let pai = match destino.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if !pai.is_dir() {
        return Err(ErroSubstituicao::PastaDestinoInexistente(
            pai.display().to_string(),
        ));
    }
    Ok(())
}

fn resolver_destino(
    nome_base_origem: &str,
    nome_base_explicito: Option<&str>,
    destino: &Path,
    formato_saida: FormatoDocumento,
    proteger: bool,
) -> Result<DestinoResolvido, ErroSubstituicao> {
    let ext_destino = destino
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let termina_com_sep = destino.to_string_lossy().ends_with(['/', '\\']);

    if !proteger {
        if destino.is_dir() {
            let base = sanitizar_nome_base(nome_base_explicito.or(Some(nome_base_origem)));
            let nome_arquivo = format!("{base}.{}", formato_saida.extensao());
            let caminho_destino = destino.join(&nome_arquivo);
            return Ok(DestinoResolvido {
                caminho_destino,
                nome_arquivo,
            });
        }

        if termina_com_sep || ext_destino.is_empty() {
            return Err(ErroSubstituicao::PastaDestinoInexistente(
                destino.display().to_string(),
            ));
        }

        if ext_destino.eq_ignore_ascii_case("7z") {
            return Err(ErroSubstituicao::DestinoInvalido(
                "Quando a proteção por senha está desativada, o destino não pode ser um arquivo .7z."
                    .to_string(),
            ));
        }

        pasta_pai_existente(destino)?;
        let base = sanitizar_nome_base(destino.file_stem().and_then(|s| s.to_str()));
        let nome_arquivo = destino
            .file_name()
            .and_then(|s| s.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{base}.{}", formato_saida.extensao()));
        return Ok(DestinoResolvido {
            caminho_destino: destino.to_path_buf(),
            nome_arquivo,
        });
    }

    if ext_destino.eq_ignore_ascii_case("7z") && !termina_com_sep {
        if destino.is_dir() {
            return Err(ErroSubstituicao::DestinoInvalido(format!(
                "O destino {} é uma pasta com extensão .7z.",
                destino.display()
            )));
        }
        pasta_pai_existente(destino)?;
        let base = if let Some(explicito) = nome_base_explicito {
            sanitizar_nome_base(Some(explicito))
        } else {
            sanitizar_nome_base(destino.file_stem().and_then(|s| s.to_str()))
        };
        let nome_arquivo = format!("{base}.{}", formato_saida.extensao());
        return Ok(DestinoResolvido {
            caminho_destino: destino.to_path_buf(),
            nome_arquivo,
        });
    }

    if destino.is_dir() {
        let base = sanitizar_nome_base(nome_base_explicito.or(Some(nome_base_origem)));
        let nome_arquivo = format!("{base}.{}", formato_saida.extensao());
        let caminho_destino = destino.join(format!("{base}.7z"));
        return Ok(DestinoResolvido {
            caminho_destino,
            nome_arquivo,
        });
    }

    if destino.exists() {
        return Err(ErroSubstituicao::DestinoInvalido(
            "O destino deve ser uma pasta existente ou um caminho terminado em .7z (nunca arquivo em claro)."
                .to_string(),
        ));
    }

    if termina_com_sep || ext_destino.is_empty() {
        return Err(ErroSubstituicao::PastaDestinoInexistente(
            destino.display().to_string(),
        ));
    }

    Err(ErroSubstituicao::DestinoInvalido(
        "O destino deve ser uma pasta existente ou um caminho terminado em .7z (nunca arquivo em claro)."
            .to_string(),
    ))
}

fn mesmo_caminho(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

/// Valida o modelo e prepara os bytes preenchidos (ou a análise `dry_run`) sem gravar nada em disco.
pub fn preparar_documento(
    pedido: &PedidoPreenchimento,
    agrupamentos: &[Agrupamento],
) -> Result<PreparoDocumento, ErroSubstituicao> {
    let nome_base_explicito = pedido
        .nome_arquivo
        .as_deref()
        .map(|n| sanitizar_nome_base(Some(n)));

    let (caminho_origem, formato_origem, nome_base_origem, texto_inline) = match &pedido.origem {
        OrigemPreenchimento::Arquivo(origem) => {
            if !origem.is_file() {
                return Err(ErroSubstituicao::OrigemNaoEncontrada(
                    origem.display().to_string(),
                ));
            }
            let formato_origem = FormatoDocumento::de_origem(origem)?;
            let base_origem = sanitizar_nome_base(origem.file_stem().and_then(|s| s.to_str()));
            (Some(origem.as_path()), formato_origem, base_origem, None)
        }
        OrigemPreenchimento::Conteudo {
            conteudo,
            formato_origem,
        } => {
            if !matches!(
                formato_origem,
                FormatoDocumento::Md
                    | FormatoDocumento::Txt
                    | FormatoDocumento::Html
                    | FormatoDocumento::Json
            ) {
                return Err(ErroSubstituicao::FormatoOrigemNaoSuportado(
                    formato_origem.to_string(),
                ));
            }
            let base_origem = nome_base_explicito
                .clone()
                .unwrap_or_else(|| "documento".to_string());
            (None, *formato_origem, base_origem, Some(conteudo.as_str()))
        }
    };

    let formato_saida =
        FormatoDocumento::resolver_saida(formato_origem, pedido.formato_saida.as_deref())?;
    let destino = resolver_destino(
        &nome_base_origem,
        nome_base_explicito.as_deref(),
        &pedido.destino,
        formato_saida,
        pedido.proteger,
    )?;

    if let Some(origem) = caminho_origem {
        if mesmo_caminho(origem, &destino.caminho_destino) {
            return Err(ErroSubstituicao::NaoPodeSobrescreverModelo);
        }
    }
    if !pedido.dry_run && !pedido.sobrescrever && destino.caminho_destino.exists() {
        return Err(ErroSubstituicao::DestinoExistente(
            destino.caminho_destino.display().to_string(),
        ));
    }

    match formato_origem {
        FormatoDocumento::Md | FormatoDocumento::Txt | FormatoDocumento::Html => {
            let lido;
            let conteudo = match texto_inline {
                Some(t) => t,
                None => {
                    let origem = caminho_origem.ok_or_else(|| {
                        ErroSubstituicao::Leitura("caminho de modelo ausente".to_string())
                    })?;
                    lido = Zeroizing::new(
                        std::fs::read_to_string(origem)
                            .map_err(|e| ErroSubstituicao::Leitura(e.to_string()))?,
                    );
                    lido.as_str()
                }
            };
            let res = if formato_origem == FormatoDocumento::Html {
                resolver_texto_estrito(conteudo, agrupamentos, html::escapar, !pedido.dry_run)
            } else {
                resolver_texto_estrito(conteudo, agrupamentos, str::to_string, !pedido.dry_run)
            };
            if !res.problemas.is_empty() {
                return Err(ErroSubstituicao::ReferenciasInvalidas {
                    problemas: res.problemas,
                });
            }
            if pedido.dry_run {
                return Ok(PreparoDocumento::DryRun(AnaliseDryRun {
                    formato: formato_saida,
                    chaves_usadas: res.chaves_usadas,
                    total_referencias: res.total_referencias,
                }));
            }
            let bytes = converter_texto_para_saida(formato_origem, formato_saida, &res.texto)?;
            Ok(PreparoDocumento::Pronto(DocumentoPreparado {
                bytes,
                formato: formato_saida,
                caminho_destino: destino.caminho_destino,
                nome_arquivo: destino.nome_arquivo,
                proteger: pedido.proteger,
                trocadas: res.substituicoes.len(),
                chaves_usadas: res.chaves_usadas,
                total_referencias: res.total_referencias,
            }))
        }
        FormatoDocumento::Json => {
            let lido;
            let conteudo = match texto_inline {
                Some(t) => t,
                None => {
                    let origem = caminho_origem.ok_or_else(|| {
                        ErroSubstituicao::Leitura("caminho de modelo ausente".to_string())
                    })?;
                    lido = Zeroizing::new(
                        std::fs::read_to_string(origem)
                            .map_err(|e| ErroSubstituicao::Leitura(e.to_string()))?,
                    );
                    lido.as_str()
                }
            };
            preparar_json_texto(
                conteudo,
                agrupamentos,
                pedido.dry_run,
                formato_saida,
                destino,
                pedido.proteger,
            )
        }
        FormatoDocumento::Docx => {
            let origem = caminho_origem
                .ok_or_else(|| ErroSubstituicao::FormatoOrigemNaoSuportado("docx".to_string()))?;
            let bruto = Zeroizing::new(
                std::fs::read(origem).map_err(|e| ErroSubstituicao::Leitura(e.to_string()))?,
            );
            let saida = processar_docx(&bruto, agrupamentos, pedido.dry_run)?;
            if pedido.dry_run {
                return Ok(PreparoDocumento::DryRun(AnaliseDryRun {
                    formato: formato_saida,
                    chaves_usadas: saida.chaves_usadas,
                    total_referencias: saida.total_referencias,
                }));
            }
            let bytes = saida.bytes.ok_or_else(|| {
                ErroSubstituicao::Gravacao("saída DOCX vazia inesperadamente".to_string())
            })?;
            Ok(PreparoDocumento::Pronto(DocumentoPreparado {
                bytes,
                formato: formato_saida,
                caminho_destino: destino.caminho_destino,
                nome_arquivo: destino.nome_arquivo,
                proteger: pedido.proteger,
                trocadas: saida.trocadas,
                chaves_usadas: saida.chaves_usadas,
                total_referencias: saida.total_referencias,
            }))
        }
        FormatoDocumento::Xlsx => {
            let origem = caminho_origem
                .ok_or_else(|| ErroSubstituicao::FormatoOrigemNaoSuportado("xlsx".to_string()))?;
            let bruto = Zeroizing::new(
                std::fs::read(origem).map_err(|e| ErroSubstituicao::Leitura(e.to_string()))?,
            );
            let saida = processar_xlsx(&bruto, agrupamentos, pedido.dry_run)?;
            if pedido.dry_run {
                return Ok(PreparoDocumento::DryRun(AnaliseDryRun {
                    formato: formato_saida,
                    chaves_usadas: saida.chaves_usadas,
                    total_referencias: saida.total_referencias,
                }));
            }
            let bytes = saida.bytes.ok_or_else(|| {
                ErroSubstituicao::Gravacao("saída XLSX vazia inesperadamente".to_string())
            })?;
            Ok(PreparoDocumento::Pronto(DocumentoPreparado {
                bytes,
                formato: formato_saida,
                caminho_destino: destino.caminho_destino,
                nome_arquivo: destino.nome_arquivo,
                proteger: pedido.proteger,
                trocadas: saida.trocadas,
                chaves_usadas: saida.chaves_usadas,
                total_referencias: saida.total_referencias,
            }))
        }
        FormatoDocumento::Pdf => Err(ErroSubstituicao::FormatoOrigemNaoSuportado(
            "pdf".to_string(),
        )),
    }
}

fn converter_texto_para_saida(
    origem: FormatoDocumento,
    saida: FormatoDocumento,
    texto: &str,
) -> Result<Zeroizing<Vec<u8>>, ErroSubstituicao> {
    match (origem, saida) {
        (FormatoDocumento::Md, FormatoDocumento::Md)
        | (FormatoDocumento::Txt, FormatoDocumento::Txt)
        | (FormatoDocumento::Html, FormatoDocumento::Html) => {
            Ok(Zeroizing::new(texto.as_bytes().to_vec()))
        }
        (FormatoDocumento::Md, FormatoDocumento::Txt) => {
            Ok(Zeroizing::new(gerar(FormatoSaida::Txt, texto, None)?))
        }
        (FormatoDocumento::Md, FormatoDocumento::Html) => {
            Ok(Zeroizing::new(gerar(FormatoSaida::Html, texto, None)?))
        }
        (FormatoDocumento::Md, FormatoDocumento::Docx) => {
            Ok(Zeroizing::new(gerar(FormatoSaida::Docx, texto, None)?))
        }
        (FormatoDocumento::Md, FormatoDocumento::Pdf) => {
            Ok(Zeroizing::new(gerar(FormatoSaida::Pdf, texto, None)?))
        }
        (FormatoDocumento::Html, FormatoDocumento::Pdf) => Ok(html_pdf::gerar(texto)?),
        _ => Err(ErroSubstituicao::ConversaoNaoSuportada {
            origem: origem.extensao().to_string(),
            destino: saida.extensao().to_string(),
        }),
    }
}

fn preparar_json_texto(
    conteudo: &str,
    agrupamentos: &[Agrupamento],
    dry_run: bool,
    formato_saida: FormatoDocumento,
    destino: DestinoResolvido,
    proteger: bool,
) -> Result<PreparoDocumento, ErroSubstituicao> {
    if let Ok(mut valor) = serde_json::from_str::<Value>(conteudo) {
        let mut problemas = Vec::new();
        let mut chaves_usadas = Vec::new();
        let mut trocadas = 0usize;
        let mut total_referencias = 0usize;

        processar_json_valor(
            &mut valor,
            agrupamentos,
            !dry_run,
            &mut problemas,
            &mut chaves_usadas,
            &mut trocadas,
            &mut total_referencias,
        );

        if !problemas.is_empty() {
            return Err(ErroSubstituicao::ReferenciasInvalidas { problemas });
        }

        if dry_run {
            return Ok(PreparoDocumento::DryRun(AnaliseDryRun {
                formato: formato_saida,
                chaves_usadas,
                total_referencias,
            }));
        }

        let serializado = Zeroizing::new(
            serde_json::to_string_pretty(&valor)
                .map_err(|e| ErroSubstituicao::FormatoArquivoInvalido(e.to_string()))?,
        );
        return Ok(PreparoDocumento::Pronto(DocumentoPreparado {
            bytes: Zeroizing::new(serializado.as_bytes().to_vec()),
            formato: formato_saida,
            caminho_destino: destino.caminho_destino,
            nome_arquivo: destino.nome_arquivo,
            proteger,
            trocadas,
            chaves_usadas,
            total_referencias,
        }));
    }

    // Fallback para JSON cujo template contém placeholders fora de aspas (ex.: números/booleanos).
    let res = resolver_texto_estrito(conteudo, agrupamentos, str::to_string, true);
    if !res.problemas.is_empty() {
        return Err(ErroSubstituicao::ReferenciasInvalidas {
            problemas: res.problemas,
        });
    }
    serde_json::from_str::<Value>(&res.texto)
        .map_err(|e| ErroSubstituicao::FormatoArquivoInvalido(format!("JSON inválido: {e}")))?;

    if dry_run {
        return Ok(PreparoDocumento::DryRun(AnaliseDryRun {
            formato: formato_saida,
            chaves_usadas: res.chaves_usadas,
            total_referencias: res.total_referencias,
        }));
    }

    Ok(PreparoDocumento::Pronto(DocumentoPreparado {
        bytes: Zeroizing::new(res.texto.as_bytes().to_vec()),
        formato: formato_saida,
        caminho_destino: destino.caminho_destino,
        nome_arquivo: destino.nome_arquivo,
        proteger,
        trocadas: res.substituicoes.len(),
        chaves_usadas: res.chaves_usadas,
        total_referencias: res.total_referencias,
    }))
}

fn acumular_resolucao_json(
    res: ResolucaoTexto,
    substituir: bool,
    problemas: &mut Vec<ProblemaSubstituicao>,
    chaves_usadas: &mut Vec<String>,
    trocadas: &mut usize,
    total_referencias: &mut usize,
) -> Option<String> {
    *total_referencias += res.total_referencias;
    *trocadas += res.substituicoes.len();
    for c in res.chaves_usadas {
        if !chaves_usadas.contains(&c) {
            chaves_usadas.push(c);
        }
    }
    let sem_problemas = res.problemas.is_empty();
    let houve_troca = !res.substituicoes.is_empty();
    for p in res.problemas {
        registrar_problema_unico(problemas, p);
    }
    if substituir && sem_problemas && houve_troca {
        Some(res.texto.to_string())
    } else {
        None
    }
}

fn processar_json_valor(
    valor: &mut Value,
    agrupamentos: &[Agrupamento],
    substituir: bool,
    problemas: &mut Vec<ProblemaSubstituicao>,
    chaves_usadas: &mut Vec<String>,
    trocadas: &mut usize,
    total_referencias: &mut usize,
) {
    match valor {
        Value::String(s) => {
            let res = resolver_texto_estrito(s, agrupamentos, str::to_string, substituir);
            if let Some(novo) = acumular_resolucao_json(
                res,
                substituir,
                problemas,
                chaves_usadas,
                trocadas,
                total_referencias,
            ) {
                *s = novo;
            }
        }
        Value::Array(itens) => {
            for item in itens {
                processar_json_valor(
                    item,
                    agrupamentos,
                    substituir,
                    problemas,
                    chaves_usadas,
                    trocadas,
                    total_referencias,
                );
            }
        }
        Value::Object(mapa) => {
            let entries = std::mem::take(mapa);
            let mut novo_mapa = Map::with_capacity(entries.len());
            for (k, mut v) in entries {
                let res_chave =
                    resolver_texto_estrito(&k, agrupamentos, str::to_string, substituir);
                let chave_final = acumular_resolucao_json(
                    res_chave,
                    substituir,
                    problemas,
                    chaves_usadas,
                    trocadas,
                    total_referencias,
                )
                .unwrap_or(k);
                processar_json_valor(
                    &mut v,
                    agrupamentos,
                    substituir,
                    problemas,
                    chaves_usadas,
                    trocadas,
                    total_referencias,
                );
                novo_mapa.insert(chave_final, v);
            }
            *mapa = novo_mapa;
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// Empacota o documento já preparado em `.7z` AES-256 com senha aleatória gerada em memória,
/// devolvendo o resultado e a senha em `Zeroizing<String>`.
pub fn gravar_documento_protegido(
    preparado: &DocumentoPreparado,
) -> Result<(ResultadoPreenchimento, Zeroizing<String>), ErroSubstituicao> {
    let senha = Zeroizing::new(gerar_senha_aleatoria()?);
    compactar_com_senha(
        &preparado.nome_arquivo,
        &preparado.bytes,
        &preparado.caminho_destino,
        &senha,
    )?;
    Ok((
        ResultadoPreenchimento {
            dry_run: false,
            caminho: Some(preparado.caminho_destino.display().to_string()),
            formato: preparado.formato.extensao().to_string(),
            protegido: true,
            trocadas: preparado.trocadas,
            chaves_usadas: preparado.chaves_usadas.clone(),
            total_referencias: preparado.total_referencias,
        },
        senha,
    ))
}

fn caminho_parcial(destino: &Path) -> PathBuf {
    let mut os = destino.as_os_str().to_os_string();
    os.push(".parcial");
    PathBuf::from(os)
}

/// Grava o documento já preparado diretamente no destino via `.parcial` + `rename` atômico,
/// sem criptografia `.7z` nem senha (uso exclusivo da interface do app).
pub fn gravar_documento_em_claro(
    preparado: &DocumentoPreparado,
) -> Result<ResultadoPreenchimento, ErroSubstituicao> {
    let temporario = caminho_parcial(&preparado.caminho_destino);
    let gravacao = (|| -> Result<(), std::io::Error> {
        std::fs::write(&temporario, &*preparado.bytes)?;
        std::fs::rename(&temporario, &preparado.caminho_destino)?;
        Ok(())
    })();
    if let Err(e) = gravacao {
        let _ = std::fs::remove_file(&temporario);
        return Err(ErroSubstituicao::Gravacao(e.to_string()));
    }
    Ok(ResultadoPreenchimento {
        dry_run: false,
        caminho: Some(preparado.caminho_destino.display().to_string()),
        formato: preparado.formato.extensao().to_string(),
        protegido: false,
        trocadas: preparado.trocadas,
        chaves_usadas: preparado.chaves_usadas.clone(),
        total_referencias: preparado.total_referencias,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::agrupamentos::{CampoAgrupamento, Sensibilidade};
    use crate::modelo::{TipoValor, ValorSecreto};

    fn campo(chave: &str, sens: Sensibilidade, valor: &str) -> CampoAgrupamento {
        CampoAgrupamento {
            chave: chave.to_string(),
            rotulo: chave.to_string(),
            tipo_valor: TipoValor::Texto,
            sensibilidade: sens,
            valor: ValorSecreto::novo(valor),
            descricao: String::new(),
        }
    }

    fn grupos_teste() -> Vec<Agrupamento> {
        vec![Agrupamento {
            id: "1".to_string(),
            nome: "Cliente_A".to_string(),
            tipo_id: "empresa".to_string(),
            descricao: String::new(),
            campos: vec![
                campo(
                    "razao_social",
                    Sensibilidade::Visivel,
                    "Acme & Filhos <LTDA>",
                ),
                campo("cnpj", Sensibilidade::DadoPessoal, "12.345.678/0001-99"),
                campo("socios", Sensibilidade::Visivel, "Ana; Bruno"),
                campo("vazio", Sensibilidade::Visivel, ""),
            ],
            criado_em: String::new(),
            atualizado_em: String::new(),
        }]
    }

    #[test]
    fn validacao_estrita_detecta_todos_marcadores_invalidos() {
        let g = grupos_teste();
        let texto = "Ok={{Cliente_A.cnpj}} Vazio={{}} Sec={{secret:TOK}} Val={{value:CFG}} Inval={{nao_existe}} Aberto={{sem_fechar";
        let res = resolver_texto_estrito(texto, &g, str::to_string, true);
        assert_eq!(res.problemas.len(), 5);
        assert!(!format!("{res:?}").contains("12.345.678"));
    }

    #[test]
    fn conversao_de_formatos_respeita_regras() {
        assert_eq!(
            FormatoDocumento::resolver_saida(FormatoDocumento::Md, None).unwrap(),
            FormatoDocumento::Md
        );
        assert_eq!(
            FormatoDocumento::resolver_saida(FormatoDocumento::Md, Some("same")).unwrap(),
            FormatoDocumento::Md
        );
        for fmt in ["pdf", "docx", "html", "txt", "md"] {
            assert!(FormatoDocumento::resolver_saida(FormatoDocumento::Md, Some(fmt)).is_ok());
        }
        assert_eq!(
            FormatoDocumento::resolver_saida(FormatoDocumento::Html, Some("pdf")).unwrap(),
            FormatoDocumento::Pdf
        );
        assert!(FormatoDocumento::resolver_saida(FormatoDocumento::Html, Some("docx")).is_err());
        assert!(FormatoDocumento::resolver_saida(FormatoDocumento::Docx, Some("pdf")).is_err());
        assert!(FormatoDocumento::resolver_saida(FormatoDocumento::Xlsx, Some("pdf")).is_err());
        assert!(FormatoDocumento::resolver_saida(FormatoDocumento::Json, Some("txt")).is_err());
    }

    #[test]
    fn json_escapa_aspas_e_quebras_de_linha_mantendo_json_valido() {
        let dir = tempfile::tempdir().unwrap();
        let origem = dir.path().join("modelo.json");
        let destino = dir.path().join("saida.7z");
        std::fs::write(
            &origem,
            r#"{"empresa": "{{Cliente_A.razao_social}}", "socios": "{{group:Cliente_A:socios | lista_itens}}"}"#,
        )
        .unwrap();

        let prep = preparar_documento(
            &PedidoPreenchimento::de_arquivo(origem, destino),
            &grupos_teste(),
        )
        .unwrap();

        let PreparoDocumento::Pronto(doc) = prep else {
            panic!("esperava Pronto");
        };
        assert!(!format!("{doc:?}").contains("Acme"));
        let texto = std::str::from_utf8(&doc.bytes).unwrap();
        let parsed: Value = serde_json::from_str(texto).expect("json válido");
        assert_eq!(parsed["empresa"], "Acme & Filhos <LTDA>");
        assert_eq!(parsed["socios"], "- Ana\n- Bruno");
    }

    #[test]
    fn sanitizar_nome_base_bloqueia_path_traversal_e_caracteres_invalidos() {
        assert_eq!(sanitizar_nome_base(None), "documento");
        assert_eq!(sanitizar_nome_base(Some("")), "documento");
        assert_eq!(sanitizar_nome_base(Some("..")), "documento");
        assert_eq!(sanitizar_nome_base(Some("../../")), "documento");
        assert_eq!(sanitizar_nome_base(Some("../../etc/passwd")), "etc-passwd");
        assert_eq!(
            sanitizar_nome_base(Some("..\\..\\sub\\relatorio")),
            "sub-relatorio"
        );
        assert_eq!(sanitizar_nome_base(Some("ficha_v1.2")), "ficha_v1.2");
    }

    #[test]
    fn debug_de_origem_conteudo_mascara_texto_inline() {
        let pedido = PedidoPreenchimento {
            origem: OrigemPreenchimento::Conteudo {
                conteudo: Zeroizing::new("Segredo inline {{Cliente_A.cnpj}}".to_string()),
                formato_origem: FormatoDocumento::Html,
            },
            nome_arquivo: Some("ficha".to_string()),
            destino: PathBuf::from("saida.7z"),
            formato_saida: Some("pdf".to_string()),
            sobrescrever: false,
            dry_run: false,
            proteger: true,
        };
        let dbg = format!("{pedido:?}");
        assert!(!dbg.contains("Segredo inline"));
        assert!(!dbg.contains("Cliente_A.cnpj"));
        assert!(dbg.contains("***"));
    }
}
