//! Exportação de uma nota com os valores dos agrupamentos no lugar das referências (AIE-70).
//!
//! O texto da nota entra com `{{Grupo.campo}}`, os valores reais entram aqui, dentro do app, e o
//! arquivo sai direto no destino escolhido pelo usuário, em DOCX, PDF, MD, TXT ou HTML, com
//! `.7z` e senha opcionais. Nada disso passa pela IA: a resposta traz só caminhos, contagens e
//! chaves, nunca valores.

use std::fmt;
use std::path::{Path, PathBuf};

use ai_ecosystem_documentos::compactar::compactar_com_senha;
use ai_ecosystem_documentos::{gerar, ErroDocumento, FormatoSaida};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::agrupamentos::{Agrupamento, Sensibilidade};
use crate::sintaxe::{encontrar_referencias, resolver_referencias, ErroReferencia};

/// Situação de uma referência da nota diante dos agrupamentos do cofre. Sem valores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenciaDaNota {
    /// Texto exato da referência na nota.
    pub referencia: String,
    /// Chave canônica `Grupo.campo`, quando a referência existe no cofre.
    pub chave: Option<String>,
    pub sensibilidade: Option<Sensibilidade>,
    /// O campo existe e tem valor cadastrado.
    pub com_valor: bool,
    /// Por que a referência não pode ser substituída (em português, sem valores).
    pub motivo: Option<String>,
    /// Quantas vezes aparece na nota.
    pub ocorrencias: usize,
}

/// Lista as referências de agrupamento da nota e a situação de cada uma.
pub fn analisar_referencias(texto: &str, agrupamentos: &[Agrupamento]) -> Vec<ReferenciaDaNota> {
    let mut lista: Vec<ReferenciaDaNota> = Vec::new();
    for r in encontrar_referencias(texto) {
        if let Some(existente) = lista.iter_mut().find(|e| e.referencia == r.bruto) {
            existente.ocorrencias += 1;
            continue;
        }
        let resolvida = resolver_referencias(&r.bruto, agrupamentos);
        let sensibilidade = agrupamentos
            .iter()
            .find(|a| a.nome.eq_ignore_ascii_case(&r.grupo))
            .and_then(|a| {
                a.campos
                    .iter()
                    .find(|c| c.chave.eq_ignore_ascii_case(&r.campo))
            })
            .map(|c| c.sensibilidade);
        let chave = resolvida.chaves_usadas.first().cloned();
        let motivo = resolvida
            .erros
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        let com_valor = chave.is_some();
        // Campo existente mas vazio: a chave canônica não vem, mas a sensibilidade sim.
        let chave = chave.or_else(|| {
            agrupamentos
                .iter()
                .find(|a| a.nome.eq_ignore_ascii_case(&r.grupo))
                .and_then(|a| {
                    a.campos
                        .iter()
                        .find(|c| c.chave.eq_ignore_ascii_case(&r.campo))
                        .map(|c| format!("{}.{}", a.nome, c.chave))
                })
        });
        lista.push(ReferenciaDaNota {
            referencia: r.bruto,
            chave,
            sensibilidade,
            com_valor,
            motivo: if motivo.is_empty() {
                None
            } else {
                Some(motivo)
            },
            ocorrencias: 1,
        });
    }
    lista
}

/// Um problema que impede a substituição: a referência e o motivo, sem valores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProblemaReferencia {
    pub referencia: String,
    pub motivo: String,
}

/// Resultado da substituição no texto da nota.
pub struct TextoSubstituido {
    pub texto: Zeroizing<String>,
    pub trocadas: usize,
    /// Referências que ficaram como estão por pertencerem a um tipo de dado não escolhido.
    pub mantidas: usize,
    pub chaves_usadas: Vec<String>,
}

impl fmt::Debug for TextoSubstituido {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TextoSubstituido")
            .field("texto", &"***")
            .field("trocadas", &self.trocadas)
            .field("mantidas", &self.mantidas)
            .field("chaves_usadas", &self.chaves_usadas)
            .finish()
    }
}

fn sensibilidade_do_campo(
    r_grupo: &str,
    r_campo: &str,
    agrupamentos: &[Agrupamento],
) -> Option<Sensibilidade> {
    agrupamentos
        .iter()
        .find(|a| a.nome.eq_ignore_ascii_case(r_grupo))
        .and_then(|a| {
            a.campos
                .iter()
                .find(|c| c.chave.eq_ignore_ascii_case(r_campo))
        })
        .map(|c| c.sensibilidade)
}

/// Troca as referências pelos valores, só dos tipos de dado escolhidos. As demais ficam como
/// referência. Qualquer referência inválida (grupo ou campo inexistente, filtro desconhecido ou
/// campo escolhido sem valor) cancela a substituição inteira.
pub fn substituir_referencias(
    texto: &str,
    agrupamentos: &[Agrupamento],
    tipos: &[Sensibilidade],
) -> Result<TextoSubstituido, Vec<ProblemaReferencia>> {
    let referencias = encontrar_referencias(texto);
    let mut problemas: Vec<ProblemaReferencia> = Vec::new();
    let mut saida = Zeroizing::new(String::with_capacity(texto.len()));
    let mut chaves: Vec<String> = Vec::new();
    let (mut trocadas, mut mantidas) = (0usize, 0usize);
    let mut cursor = 0usize;

    for r in &referencias {
        saida.push_str(&texto[cursor..r.inicio]);
        cursor = r.fim;
        let sens = sensibilidade_do_campo(&r.grupo, &r.campo, agrupamentos);
        let escolhida = sens.is_some_and(|s| tipos.contains(&s));
        if sens.is_some() && !escolhida {
            // Existe, mas é de um tipo que o usuário deixou de fora: valida só o filtro e mantém.
            let erros = resolver_referencias(&r.bruto, agrupamentos).erros;
            let graves: Vec<&ErroReferencia> = erros
                .iter()
                .filter(|e| !matches!(e, ErroReferencia::CampoVazio { .. }))
                .collect();
            if let Some(e) = graves.first() {
                registrar(&mut problemas, &r.bruto, e);
            }
            saida.push_str(&r.bruto);
            mantidas += 1;
            continue;
        }
        let resolvida = resolver_referencias(&r.bruto, agrupamentos);
        if let Some(e) = resolvida.erros.first() {
            registrar(&mut problemas, &r.bruto, e);
            saida.push_str(&r.bruto);
            continue;
        }
        saida.push_str(&resolvida.texto);
        trocadas += 1;
        for c in resolvida.chaves_usadas {
            if !chaves.contains(&c) {
                chaves.push(c);
            }
        }
    }
    saida.push_str(&texto[cursor..]);

    if problemas.is_empty() {
        Ok(TextoSubstituido {
            texto: saida,
            trocadas,
            mantidas,
            chaves_usadas: chaves,
        })
    } else {
        Err(problemas)
    }
}

fn registrar(problemas: &mut Vec<ProblemaReferencia>, referencia: &str, erro: &ErroReferencia) {
    if problemas.iter().any(|p| p.referencia == referencia) {
        return;
    }
    problemas.push(ProblemaReferencia {
        referencia: referencia.to_string(),
        motivo: erro.to_string(),
    });
}

/// Valor de uma referência para a prévia na tela. Nunca vai para a IA nem para os logs.
#[derive(Clone, Serialize)]
pub struct ItemPrevia {
    pub referencia: String,
    /// `None` quando o tipo não foi escolhido ou a referência não pode ser resolvida.
    pub valor: Option<String>,
    pub motivo: Option<String>,
}

impl fmt::Debug for ItemPrevia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ItemPrevia")
            .field("referencia", &self.referencia)
            .field("valor", &self.valor.as_ref().map(|_| "***"))
            .field("motivo", &self.motivo)
            .finish()
    }
}

/// Resolve as referências pedidas para a prévia visual (só os tipos escolhidos).
pub fn resolver_para_previa(
    referencias: &[String],
    agrupamentos: &[Agrupamento],
    tipos: &[Sensibilidade],
) -> Vec<ItemPrevia> {
    referencias
        .iter()
        .map(|bruto| {
            let r = encontrar_referencias(bruto);
            let Some(primeira) = r.first().filter(|p| p.bruto == *bruto) else {
                return ItemPrevia {
                    referencia: bruto.clone(),
                    valor: None,
                    motivo: Some("Não é uma referência de agrupamento.".to_string()),
                };
            };
            let sens = sensibilidade_do_campo(&primeira.grupo, &primeira.campo, agrupamentos);
            if sens.is_some_and(|s| !tipos.contains(&s)) {
                return ItemPrevia {
                    referencia: bruto.clone(),
                    valor: None,
                    motivo: None,
                };
            }
            let res = resolver_referencias(bruto, agrupamentos);
            match res.erros.first() {
                Some(e) => ItemPrevia {
                    referencia: bruto.clone(),
                    valor: None,
                    motivo: Some(e.to_string()),
                },
                None => ItemPrevia {
                    referencia: bruto.clone(),
                    valor: Some(res.texto.to_string()),
                    motivo: None,
                },
            }
        })
        .collect()
}

/// PDF gerado só em memória para a prévia visual da nota. Nunca grava em disco nem vai para logs.
#[derive(Clone, Serialize)]
pub struct ResultadoPreviaPdf {
    pub bytes: Vec<u8>,
    pub trocadas: usize,
    pub mantidas: usize,
}

impl fmt::Debug for ResultadoPreviaPdf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResultadoPreviaPdf")
            .field("bytes_len", &self.bytes.len())
            .field("trocadas", &self.trocadas)
            .field("mantidas", &self.mantidas)
            .finish()
    }
}

/// Gera o PDF da nota em memória para prévia visual, trocando só as referências resolvíveis
/// dos tipos escolhidos e mantendo as demais como estão.
pub fn gerar_previa_pdf(
    texto: &str,
    agrupamentos: &[Agrupamento],
    tipos: &[Sensibilidade],
) -> Result<ResultadoPreviaPdf, ErroExportacao> {
    let referencias = encontrar_referencias(texto);
    let mut saida = Zeroizing::new(String::with_capacity(texto.len()));
    let (mut trocadas, mut mantidas) = (0usize, 0usize);
    let mut cursor = 0usize;

    for r in &referencias {
        saida.push_str(&texto[cursor..r.inicio]);
        cursor = r.fim;
        let sens = sensibilidade_do_campo(&r.grupo, &r.campo, agrupamentos);
        let escolhida = sens.is_some_and(|s| tipos.contains(&s));
        if !escolhida {
            saida.push_str(&r.bruto);
            mantidas += 1;
            continue;
        }
        let resolvida = resolver_referencias(&r.bruto, agrupamentos);
        if resolvida.erros.is_empty() {
            saida.push_str(&resolvida.texto);
            trocadas += 1;
        } else {
            saida.push_str(&r.bruto);
            mantidas += 1;
        }
    }
    saida.push_str(&texto[cursor..]);

    let bytes = gerar(FormatoSaida::Pdf, &saida, None)?;
    Ok(ResultadoPreviaPdf {
        bytes,
        trocadas,
        mantidas,
    })
}

/// Pedido de exportação de uma nota.
#[derive(Clone, Deserialize)]
pub struct PedidoExportacao {
    /// Texto da nota, com as referências.
    pub texto: String,
    /// Nome do arquivo sem extensão (normalmente o título da nota).
    pub nome_base: String,
    pub formato: FormatoSaida,
    pub tipos: Vec<Sensibilidade>,
    /// Pasta em que o arquivo será criado.
    pub pasta_destino: PathBuf,
    /// Com senha, o arquivo sai dentro de um `.7z` cifrado.
    #[serde(default)]
    pub senha: Option<String>,
}

impl fmt::Debug for PedidoExportacao {
    /// O texto da nota e a senha nunca aparecem em log nem em mensagem de erro.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PedidoExportacao")
            .field("texto", &"***")
            .field("nome_base", &self.nome_base)
            .field("formato", &self.formato)
            .field("tipos", &self.tipos)
            .field("pasta_destino", &self.pasta_destino)
            .field("senha", &self.senha.as_ref().map(|_| "***"))
            .finish()
    }
}

impl PedidoExportacao {
    fn senha(&self) -> Option<&str> {
        self.senha.as_deref().filter(|s| !s.is_empty())
    }
}

/// Resultado da exportação: só caminho e contagens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultadoExportacao {
    pub caminho: String,
    pub formato: FormatoSaida,
    pub protegido: bool,
    pub trocadas: usize,
    pub mantidas: usize,
    pub chaves_usadas: Vec<String>,
}

/// Falha na exportação. As mensagens nunca trazem valores.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroExportacao {
    #[error("O cofre de segredos está travado. Destrave os segredos no app para exportar.")]
    CofreTravado,
    #[error("A nota tem referências que não podem ser substituídas.")]
    ReferenciasInvalidas { problemas: Vec<ProblemaReferencia> },
    #[error("A pasta de destino não existe: {0}")]
    PastaInexistente(String),
    #[error("{0}")]
    Documento(#[from] ErroDocumento),
    #[error("Não consegui gravar o arquivo: {0}")]
    Gravacao(String),
}

/// Troca caracteres que o Windows não aceita em nome de arquivo e limita o tamanho.
pub fn nome_de_arquivo_seguro(nome: &str) -> String {
    let mut limpo: String = nome
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    limpo = limpo.trim().trim_end_matches(['.', ' ']).to_string();
    if limpo.is_empty() {
        limpo = "Nota exportada".to_string();
    }
    limpo.chars().take(120).collect()
}

/// Primeiro caminho livre: `nome.ext`, depois `nome (2).ext` e assim por diante.
fn caminho_livre(pasta: &Path, nome: &str, extensao: &str) -> PathBuf {
    let primeiro = pasta.join(format!("{nome}.{extensao}"));
    if !primeiro.exists() {
        return primeiro;
    }
    (2..1000)
        .map(|n| pasta.join(format!("{nome} ({n}).{extensao}")))
        .find(|c| !c.exists())
        .unwrap_or(primeiro)
}

/// Exporta a nota. Valida e substitui tudo antes de gravar; em erro, nada é criado.
pub fn exportar_nota(
    pedido: &PedidoExportacao,
    agrupamentos: &[Agrupamento],
) -> Result<ResultadoExportacao, ErroExportacao> {
    if !pedido.pasta_destino.is_dir() {
        return Err(ErroExportacao::PastaInexistente(
            pedido.pasta_destino.display().to_string(),
        ));
    }
    let substituido = substituir_referencias(&pedido.texto, agrupamentos, &pedido.tipos)
        .map_err(|problemas| ErroExportacao::ReferenciasInvalidas { problemas })?;
    let bytes = Zeroizing::new(gerar(pedido.formato, &substituido.texto, None)?);
    let nome = nome_de_arquivo_seguro(&pedido.nome_base);
    let nome_arquivo = format!("{nome}.{}", pedido.formato.extensao());

    let (destino, protegido) = if let Some(senha) = pedido.senha() {
        let destino = caminho_livre(&pedido.pasta_destino, &nome, "7z");
        compactar_com_senha(&nome_arquivo, &bytes, &destino, senha)?;
        (destino, true)
    } else {
        let destino = caminho_livre(&pedido.pasta_destino, &nome, pedido.formato.extensao());
        let temporario = destino.with_extension(format!("{}.parcial", pedido.formato.extensao()));
        std::fs::write(&temporario, &*bytes)
            .map_err(|e| ErroExportacao::Gravacao(e.to_string()))?;
        if let Err(e) = std::fs::rename(&temporario, &destino) {
            let _ = std::fs::remove_file(&temporario);
            return Err(ErroExportacao::Gravacao(e.to_string()));
        }
        (destino, false)
    };

    Ok(ResultadoExportacao {
        caminho: destino.display().to_string(),
        formato: pedido.formato,
        protegido,
        trocadas: substituido.trocadas,
        mantidas: substituido.mantidas,
        chaves_usadas: substituido.chaves_usadas,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::agrupamentos::CampoAgrupamento;
    use crate::modelo::{TipoValor, ValorSecreto};

    fn campo(chave: &str, sens: Sensibilidade, valor: &str) -> CampoAgrupamento {
        CampoAgrupamento {
            chave: chave.into(),
            rotulo: chave.into(),
            tipo_valor: TipoValor::Texto,
            sensibilidade: sens,
            valor: ValorSecreto::novo(valor),
            descricao: String::new(),
        }
    }

    fn grupos() -> Vec<Agrupamento> {
        vec![Agrupamento {
            id: "1".into(),
            nome: "Cliente_A".into(),
            tipo_id: "empresa".into(),
            descricao: String::new(),
            campos: vec![
                campo(
                    "razao_social",
                    Sensibilidade::Visivel,
                    "Empresa Exemplo Ltda.",
                ),
                campo("cnpj", Sensibilidade::DadoPessoal, "12.345.678/0001-90"),
                campo("api_token", Sensibilidade::Token, "tok_segredo_123456"),
                campo("vazio", Sensibilidade::Visivel, ""),
            ],
            criado_em: String::new(),
            atualizado_em: String::new(),
        }]
    }

    const TIPOS_PADRAO: [Sensibilidade; 2] = [Sensibilidade::Visivel, Sensibilidade::DadoPessoal];

    #[test]
    fn analisa_referencias_sem_valores() {
        let a = analisar_referencias(
            "{{Cliente_A.cnpj}} e {{Cliente_A.cnpj}} {{Cliente_A.vazio}} {{Nada.x}} {{secret:T}}",
            &grupos(),
        );
        assert_eq!(a.len(), 3);
        assert_eq!(a[0].ocorrencias, 2);
        assert!(a[0].com_valor);
        assert_eq!(a[0].sensibilidade, Some(Sensibilidade::DadoPessoal));
        assert!(!a[1].com_valor);
        assert_eq!(a[1].chave.as_deref(), Some("Cliente_A.vazio"));
        assert!(a[1].motivo.is_some());
        assert!(a[2].chave.is_none());
        assert!(!format!("{a:?}").contains("12.345.678"));
    }

    #[test]
    fn substitui_so_os_tipos_escolhidos() {
        let texto = "Razão: {{Cliente_A.razao_social}}\nCNPJ: {{Cliente_A.cnpj | sem_pontuacao}}\nToken: {{Cliente_A.api_token}}";
        let r = substituir_referencias(texto, &grupos(), &TIPOS_PADRAO).expect("ok");
        assert_eq!(
            r.texto.as_str(),
            "Razão: Empresa Exemplo Ltda.\nCNPJ: 12345678000190\nToken: {{Cliente_A.api_token}}"
        );
        assert_eq!((r.trocadas, r.mantidas), (2, 1));
        assert_eq!(
            r.chaves_usadas,
            ["Cliente_A.razao_social", "Cliente_A.cnpj"]
        );
        assert!(!format!("{r:?}").contains("Empresa Exemplo"));

        let todos = [
            Sensibilidade::Visivel,
            Sensibilidade::DadoPessoal,
            Sensibilidade::Token,
        ];
        let r = substituir_referencias(texto, &grupos(), &todos).expect("ok");
        assert!(r.texto.contains("tok_segredo_123456"));
        assert_eq!(r.mantidas, 0);
    }

    #[test]
    fn referencia_invalida_cancela_tudo() {
        let erro = substituir_referencias(
            "{{Cliente_A.nada}} {{Cliente_A.vazio}} {{Cliente_A.cnpj | foo}}",
            &grupos(),
            &TIPOS_PADRAO,
        )
        .expect_err("deve falhar");
        assert_eq!(erro.len(), 3);
        assert!(erro.iter().all(|p| !p.motivo.contains("12.345")));
    }

    #[test]
    fn campo_vazio_de_tipo_nao_escolhido_nao_bloqueia() {
        let mut g = grupos();
        g[0].campos[2].valor = ValorSecreto::novo("");
        let r = substituir_referencias("{{Cliente_A.api_token}}", &g, &TIPOS_PADRAO).expect("ok");
        assert_eq!(r.mantidas, 1);
    }

    #[test]
    fn previa_devolve_valor_so_dos_tipos_escolhidos() {
        let itens = resolver_para_previa(
            &[
                "{{Cliente_A.razao_social}}".into(),
                "{{Cliente_A.api_token}}".into(),
                "{{Nada.x}}".into(),
            ],
            &grupos(),
            &TIPOS_PADRAO,
        );
        assert_eq!(itens[0].valor.as_deref(), Some("Empresa Exemplo Ltda."));
        assert!(itens[1].valor.is_none() && itens[1].motivo.is_none());
        assert!(itens[2].motivo.is_some());
        assert!(!format!("{itens:?}").contains("Empresa Exemplo"));
    }

    #[test]
    fn exporta_md_txt_html_e_protegido() {
        let pasta = tempfile::tempdir().expect("pasta");
        let base = PedidoExportacao {
            texto: "# Proposta\n\nRazão: {{Cliente_A.razao_social}}\n\nToken: {{Cliente_A.api_token}}\n".into(),
            nome_base: "Proposta: teste?".into(),
            formato: FormatoSaida::Md,
            tipos: TIPOS_PADRAO.to_vec(),
            pasta_destino: pasta.path().to_path_buf(),
            senha: None,
        };
        let r = exportar_nota(&base, &grupos()).expect("md");
        assert!(r.caminho.ends_with("Proposta- teste-.md"));
        let conteudo = std::fs::read_to_string(&r.caminho).expect("lê");
        assert!(conteudo.contains("Empresa Exemplo Ltda."));
        assert!(conteudo.contains("{{Cliente_A.api_token}}"));
        assert!(!r.protegido);

        // Segunda exportação não sobrescreve.
        let r2 = exportar_nota(&base, &grupos()).expect("md 2");
        assert!(r2.caminho.ends_with("(2).md"));

        let protegido = PedidoExportacao {
            formato: FormatoSaida::Html,
            senha: Some("uma-senha-bem-forte-1".into()),
            ..base.clone()
        };
        let r3 = exportar_nota(&protegido, &grupos()).expect("7z");
        assert!(r3.caminho.ends_with(".7z") && r3.protegido);
        let bruto = std::fs::read(&r3.caminho).expect("lê");
        assert!(!String::from_utf8_lossy(&bruto).contains("Empresa Exemplo"));
        assert!(!format!("{r3:?}").contains("Empresa Exemplo"));
    }

    #[test]
    fn referencia_invalida_nao_cria_arquivo() {
        let pasta = tempfile::tempdir().expect("pasta");
        let pedido = PedidoExportacao {
            texto: "{{Nada.x}}".into(),
            nome_base: "n".into(),
            formato: FormatoSaida::Txt,
            tipos: TIPOS_PADRAO.to_vec(),
            pasta_destino: pasta.path().to_path_buf(),
            senha: None,
        };
        let e = exportar_nota(&pedido, &grupos()).expect_err("erro");
        assert!(matches!(e, ErroExportacao::ReferenciasInvalidas { .. }));
        assert_eq!(std::fs::read_dir(pasta.path()).expect("dir").count(), 0);
    }

    #[test]
    fn debug_do_pedido_esconde_texto_e_senha() {
        let pedido = PedidoExportacao {
            texto: "segredo no texto".into(),
            nome_base: "n".into(),
            formato: FormatoSaida::Md,
            tipos: vec![],
            pasta_destino: PathBuf::from("x"),
            senha: Some("senha-secreta-123".into()),
        };
        let d = format!("{pedido:?}");
        assert!(!d.contains("segredo no texto") && !d.contains("senha-secreta"));
    }

    #[test]
    fn nome_seguro() {
        assert_eq!(nome_de_arquivo_seguro("a/b:c"), "a-b-c");
        assert_eq!(nome_de_arquivo_seguro("  .. "), "Nota exportada");
    }

    #[test]
    fn previa_pdf_gera_em_memoria_e_mascara_debug() {
        let texto = "# Proposta\n\nCliente: {{Cliente_A.razao_social}} ({{Cliente_A.cnpj}}), token {{Cliente_A.api_token}} e vazio {{Cliente_A.vazio}}.";
        let res = gerar_previa_pdf(texto, &grupos(), &TIPOS_PADRAO).expect("pdf");
        assert!(res.bytes.starts_with(b"%PDF-"));
        assert_eq!(res.trocadas, 2);
        assert_eq!(res.mantidas, 2);
        let d = format!("{res:?}");
        assert!(d.contains("bytes_len"));
        assert!(!d.contains("Empresa Exemplo"));
    }
}
