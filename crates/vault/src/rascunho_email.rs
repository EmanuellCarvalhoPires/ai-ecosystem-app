//! Rascunho de e-mail com variáveis de um agrupamento (AIE-92, tool `create_email_draft`).
//!
//! O modelo (assunto, destinatários e corpo em HTML, Markdown ou texto) pode levar
//! `{{Grupo.campo}}`; a substituição acontece aqui dentro e o resultado só vai para a janela do
//! Outlook (`ai_ecosystem_documentos::email`), que nunca envia nem salva em Rascunhos. A resposta
//! da tool devolve só o método de abertura e as chaves usadas.
//!
//! Recusa a chamada, sem abrir nada, quando: uma referência é inválida ou o campo está vazio,
//! sobra algum `{{...}}`, o corpo (ou qualquer outro campo) usa um campo do tipo token ou senha,
//! um destinatário não é um endereço, ou um anexo não existe ou é um arquivo de credenciais.
//! Nenhuma mensagem de erro traz valor de variável, endereço, assunto, corpo nem caminho de anexo.

use std::fmt;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::credenciais::eh_sensivel;
use ai_ecosystem_documentos::email::{
    limpar_assunto, normalizar_enderecos, ErroEmail, MetodoAbertura, RascunhoEmail,
};
use ai_ecosystem_documentos::{gerar, html, FormatoSaida};
use zeroize::Zeroizing;

use crate::agrupamentos::{Agrupamento, Sensibilidade};
use crate::modelo::TipoValor;
use crate::sintaxe::encontrar_referencias;
use crate::substituicao::{registrar_problema_unico, resolver_texto_estrito, ProblemaSubstituicao};

/// Formato do modelo do corpo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatoCorpo {
    Html,
    Md,
    Txt,
}

impl FormatoCorpo {
    /// Nome aceito no argumento `formato_corpo`.
    pub fn de_nome(nome: &str) -> Option<Self> {
        match nome.trim().to_ascii_lowercase().as_str() {
            "html" => Some(Self::Html),
            "md" | "markdown" => Some(Self::Md),
            "txt" | "texto" => Some(Self::Txt),
            _ => None,
        }
    }
}

/// Pedido de rascunho, como a IA o descreve (ainda com as referências `{{...}}`).
pub struct PedidoRascunho {
    pub para: Vec<String>,
    pub cc: Vec<String>,
    pub cco: Vec<String>,
    pub assunto: String,
    pub corpo: Zeroizing<String>,
    pub formato: FormatoCorpo,
    pub anexos: Vec<PathBuf>,
    /// Só valida e devolve as chaves; não abre nada.
    pub dry_run: bool,
}

impl fmt::Debug for PedidoRascunho {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PedidoRascunho")
            .field("formato", &self.formato)
            .field("anexos", &self.anexos.len())
            .field("dry_run", &self.dry_run)
            .finish_non_exhaustive()
    }
}

/// Resultado seguro (sem valores).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultadoRascunho {
    pub dry_run: bool,
    /// `com` ou `eml` (vazio no `dry_run`).
    pub metodo: Option<&'static str>,
    pub chaves_usadas: Vec<String>,
    pub total_referencias: usize,
}

/// Motivos de recusa. As mensagens nunca trazem valores.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroRascunho {
    #[error(
        "O cofre de segredos está travado. Destrave os segredos no app para criar o rascunho."
    )]
    CofreTravado,

    #[error("{}", formatar_problemas(.problemas))]
    ReferenciasInvalidas {
        problemas: Vec<ProblemaSubstituicao>,
    },

    #[error("{0}")]
    Email(#[from] ErroEmail),

    #[error("O anexo nº {numero} foi recusado: {motivo}")]
    AnexoRecusado { numero: usize, motivo: &'static str },
}

fn formatar_problemas(problemas: &[ProblemaSubstituicao]) -> String {
    let detalhes: Vec<String> = problemas
        .iter()
        .map(|p| format!("- {}: {}", p.referencia, p.motivo))
        .collect();
    format!(
        "Não foi possível montar o e-mail ({} problema(s) encontrado(s)); nada foi aberto:\n{}",
        problemas.len(),
        detalhes.join("\n")
    )
}

/// Rascunho pronto e o que a resposta pode dizer sobre ele.
pub struct RascunhoPreparado {
    pub rascunho: RascunhoEmail,
    pub chaves_usadas: Vec<String>,
    pub total_referencias: usize,
}

/// Campos de variável do tipo token ou senha nunca entram em e-mail.
fn campo_proibido(
    referencia_grupo: &str,
    referencia_campo: &str,
    agrupamentos: &[Agrupamento],
) -> bool {
    agrupamentos
        .iter()
        .find(|a| a.nome.eq_ignore_ascii_case(referencia_grupo))
        .and_then(|a| {
            a.campos
                .iter()
                .find(|c| c.chave.eq_ignore_ascii_case(referencia_campo))
        })
        .is_some_and(|c| {
            c.sensibilidade == Sensibilidade::Token || c.tipo_valor == TipoValor::Senha
        })
}

#[derive(Default)]
struct Acumulado {
    problemas: Vec<ProblemaSubstituicao>,
    chaves: Vec<String>,
    total: usize,
}

/// Substitui as referências de um texto (assunto, destinatário ou corpo).
fn substituir(
    texto: &str,
    agrupamentos: &[Agrupamento],
    escapar_html: bool,
    acc: &mut Acumulado,
) -> Zeroizing<String> {
    for r in encontrar_referencias(texto) {
        if campo_proibido(&r.grupo, &r.campo, agrupamentos) {
            registrar_problema_unico(
                &mut acc.problemas,
                ProblemaSubstituicao {
                    referencia: r.bruto.clone(),
                    motivo: "campo do tipo token ou senha não pode entrar em e-mail.".to_string(),
                },
            );
        }
    }
    let res = if escapar_html {
        resolver_texto_estrito(texto, agrupamentos, html::escapar, true)
    } else {
        resolver_texto_estrito(texto, agrupamentos, str::to_string, true)
    };
    acc.total += res.total_referencias;
    for c in res.chaves_usadas {
        if !acc.chaves.contains(&c) {
            acc.chaves.push(c);
        }
    }
    for p in res.problemas {
        registrar_problema_unico(&mut acc.problemas, p);
    }
    res.texto
}

fn corpo_em_html(corpo: &str, formato: FormatoCorpo) -> Result<Zeroizing<String>, ErroRascunho> {
    Ok(match formato {
        FormatoCorpo::Html => Zeroizing::new(corpo.to_string()),
        FormatoCorpo::Md => {
            let bytes = gerar(FormatoSaida::Html, corpo, None)
                .map_err(|e| ErroEmail::Temporario(e.to_string()))?;
            Zeroizing::new(String::from_utf8_lossy(&bytes).into_owned())
        }
        FormatoCorpo::Txt => {
            let linhas: Vec<String> = corpo.lines().map(html::escapar).collect();
            Zeroizing::new(format!(
                "<div style=\"font-family:Calibri,Arial,sans-serif;font-size:11pt\">{}</div>",
                linhas.join("<br>\r\n")
            ))
        }
    })
}

/// Confere um anexo: existe, é arquivo e não é credencial (filtro `eh_sensivel` da IA local,
/// inclusive depois de resolver `..` e links).
fn conferir_anexo(numero: usize, caminho: &Path) -> Result<(), ErroRascunho> {
    if !caminho.is_absolute() {
        return Err(ErroRascunho::AnexoRecusado {
            numero,
            motivo: "o caminho precisa ser absoluto.",
        });
    }
    if eh_sensivel(caminho) {
        return Err(ErroRascunho::AnexoRecusado {
            numero,
            motivo: "arquivos de credenciais (.env, chaves, .ssh, cofre de segredos) não podem ser anexados.",
        });
    }
    if !caminho.is_file() {
        return Err(ErroRascunho::AnexoRecusado {
            numero,
            motivo: "o arquivo não existe.",
        });
    }
    if let Ok(real) = std::fs::canonicalize(caminho) {
        if eh_sensivel(&real) {
            return Err(ErroRascunho::AnexoRecusado {
                numero,
                motivo: "arquivos de credenciais (.env, chaves, .ssh, cofre de segredos) não podem ser anexados.",
            });
        }
    }
    Ok(())
}

/// Valida o pedido e monta o rascunho com os valores no lugar, sem abrir nada.
pub fn preparar_rascunho(
    pedido: &PedidoRascunho,
    agrupamentos: &[Agrupamento],
) -> Result<RascunhoPreparado, ErroRascunho> {
    let mut acc = Acumulado::default();

    let assunto = substituir(&pedido.assunto, agrupamentos, false, &mut acc);
    let corpo_resolvido = substituir(
        &pedido.corpo,
        agrupamentos,
        pedido.formato == FormatoCorpo::Html,
        &mut acc,
    );
    let mut resolver_lista = |lista: &[String]| -> Vec<Zeroizing<String>> {
        lista
            .iter()
            .map(|t| substituir(t, agrupamentos, false, &mut acc))
            .collect()
    };
    let para = resolver_lista(&pedido.para);
    let cc = resolver_lista(&pedido.cc);
    let cco = resolver_lista(&pedido.cco);

    if !acc.problemas.is_empty() {
        return Err(ErroRascunho::ReferenciasInvalidas {
            problemas: acc.problemas,
        });
    }

    let enderecos = |lista: Vec<Zeroizing<String>>, campo: &'static str| {
        let brutos: Vec<String> = lista.iter().map(|t| t.to_string()).collect();
        normalizar_enderecos(&brutos, campo)
    };
    let para = enderecos(para, "para")?;
    let cc = enderecos(cc, "cc")?;
    let cco = enderecos(cco, "cco")?;

    for (i, anexo) in pedido.anexos.iter().enumerate() {
        conferir_anexo(i + 1, anexo)?;
    }

    let corpo_html = corpo_em_html(&corpo_resolvido, pedido.formato)?;
    Ok(RascunhoPreparado {
        rascunho: RascunhoEmail {
            para,
            cc,
            cco,
            assunto: limpar_assunto(&assunto),
            corpo_html,
            anexos: pedido.anexos.clone(),
        },
        chaves_usadas: acc.chaves,
        total_referencias: acc.total,
    })
}

/// Resultado de uma chamada que abriu (ou, no `dry_run`, só validou) o rascunho.
pub fn resultado(
    metodo: Option<MetodoAbertura>,
    preparado: &RascunhoPreparado,
    dry_run: bool,
) -> ResultadoRascunho {
    ResultadoRascunho {
        dry_run,
        metodo: metodo.map(MetodoAbertura::nome),
        chaves_usadas: preparado.chaves_usadas.clone(),
        total_referencias: preparado.total_referencias,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::agrupamentos::CampoAgrupamento;
    use crate::modelo::ValorSecreto;

    fn campo(chave: &str, tipo: TipoValor, sens: Sensibilidade, valor: &str) -> CampoAgrupamento {
        CampoAgrupamento {
            chave: chave.to_string(),
            rotulo: chave.to_string(),
            tipo_valor: tipo,
            sensibilidade: sens,
            valor: ValorSecreto::novo(valor),
            descricao: String::new(),
        }
    }

    fn grupos() -> Vec<Agrupamento> {
        vec![Agrupamento {
            id: "g1".to_string(),
            nome: "Cliente".to_string(),
            tipo_id: "empresa".to_string(),
            descricao: String::new(),
            campos: vec![
                campo(
                    "razao_social",
                    TipoValor::Texto,
                    Sensibilidade::Visivel,
                    "Acme <Tec> & Cia",
                ),
                campo(
                    "email",
                    TipoValor::Email,
                    Sensibilidade::DadoPessoal,
                    "contato@acme.invalid",
                ),
                campo(
                    "token_api",
                    TipoValor::Texto,
                    Sensibilidade::Token,
                    "tok-xyz-123",
                ),
                campo(
                    "senha_acesso",
                    TipoValor::Senha,
                    Sensibilidade::DadoPessoal,
                    "s3nha!",
                ),
                campo("vazio", TipoValor::Texto, Sensibilidade::Visivel, ""),
            ],
            criado_em: String::new(),
            atualizado_em: String::new(),
        }]
    }

    fn pedido(corpo: &str) -> PedidoRascunho {
        PedidoRascunho {
            para: vec!["{{Cliente.email}}".to_string()],
            cc: vec![],
            cco: vec![],
            assunto: "Proposta {{Cliente.razao_social}}".to_string(),
            corpo: Zeroizing::new(corpo.to_string()),
            formato: FormatoCorpo::Html,
            anexos: vec![],
            dry_run: false,
        }
    }

    #[test]
    fn substitui_assunto_destinatario_e_corpo_com_escape_de_html() {
        let p = preparar_rascunho(
            &pedido("<p>Olá, {{group:Cliente:razao_social}}!</p>"),
            &grupos(),
        )
        .unwrap();
        assert_eq!(p.rascunho.para, ["contato@acme.invalid"]);
        assert_eq!(p.rascunho.assunto, "Proposta Acme <Tec> & Cia");
        assert_eq!(
            p.rascunho.corpo_html.as_str(),
            "<p>Olá, Acme &lt;Tec&gt; &amp; Cia!</p>"
        );
        assert_eq!(p.chaves_usadas, ["Cliente.razao_social", "Cliente.email"]);
        assert_eq!(p.total_referencias, 3);
    }

    #[test]
    fn markdown_vira_html_e_texto_vira_linhas() {
        let mut ped = pedido("# Título\n\nOlá, **{{Cliente.razao_social}}**.");
        ped.formato = FormatoCorpo::Md;
        let p = preparar_rascunho(&ped, &grupos()).unwrap();
        assert!(p.rascunho.corpo_html.contains("<h1"));
        assert!(p.rascunho.corpo_html.contains("Acme"));

        let mut ped = pedido("linha 1\nlinha <2> {{Cliente.razao_social}}");
        ped.formato = FormatoCorpo::Txt;
        let p = preparar_rascunho(&ped, &grupos()).unwrap();
        assert!(p.rascunho.corpo_html.contains("linha 1<br>"));
        assert!(p.rascunho.corpo_html.contains("&lt;2&gt;"));
    }

    #[test]
    fn recusa_referencia_invalida_campo_vazio_e_marcador_sobrando_sem_vazar_valor() {
        for corpo in [
            "{{Cliente.nao_existe}}",
            "{{Outro.campo}}",
            "{{Cliente.vazio}}",
            "{{secret:TOKEN}}",
            "texto {{ sem fechar",
            "{{}}",
        ] {
            let e = preparar_rascunho(&pedido(corpo), &grupos())
                .err()
                .unwrap_or_else(|| panic!("deveria recusar: {corpo}"));
            let texto = e.to_string();
            assert!(
                matches!(e, ErroRascunho::ReferenciasInvalidas { .. }),
                "{corpo}"
            );
            for valor in ["Acme", "contato@acme.invalid", "tok-xyz-123", "s3nha!"] {
                assert!(!texto.contains(valor), "{corpo}: vazou {valor}");
            }
        }
    }

    #[test]
    fn recusa_campo_token_ou_senha_em_qualquer_campo_mas_aceita_dado_pessoal() {
        for corpo in ["{{Cliente.token_api}}", "{{group:Cliente:senha_acesso}}"] {
            let e = preparar_rascunho(&pedido(corpo), &grupos()).err().unwrap();
            let texto = e.to_string();
            assert!(texto.contains("token ou senha"), "{texto}");
            assert!(!texto.contains("tok-xyz-123") && !texto.contains("s3nha!"));
        }
        let mut ped = pedido("ok");
        ped.assunto = "{{Cliente.token_api}}".to_string();
        assert!(preparar_rascunho(&ped, &grupos()).is_err());
        let mut ped = pedido("ok");
        ped.cco = vec!["{{Cliente.senha_acesso}}".to_string()];
        assert!(preparar_rascunho(&ped, &grupos()).is_err());
        // Dado pessoal (e-mail, CNPJ...) substitui normalmente.
        assert!(preparar_rascunho(&pedido("{{Cliente.email}}"), &grupos()).is_ok());
    }

    #[test]
    fn destinatario_invalido_recusa_sem_ecoar_o_valor() {
        let mut ped = pedido("ok");
        ped.para = vec!["{{Cliente.razao_social}}".to_string()];
        let e = preparar_rascunho(&ped, &grupos()).err().unwrap();
        assert_eq!(e, ErroRascunho::Email(ErroEmail::EnderecoInvalido("para")));
        assert!(!e.to_string().contains("Acme"));
    }

    #[test]
    fn anexo_credencial_ou_inexistente_e_recusado_e_o_resto_passa() {
        let dir = tempfile::tempdir().unwrap();
        let env = dir.path().join(".env");
        let chave = dir.path().join("cert.pem");
        let enc = dir.path().join("segredos.enc");
        let normal = dir.path().join("proposta.7z");
        for f in [&env, &chave, &enc, &normal] {
            std::fs::write(f, b"x").unwrap();
        }
        for ruim in [&env, &chave, &enc, &dir.path().join("nao-existe.pdf")] {
            let mut ped = pedido("ok");
            ped.anexos = vec![normal.clone(), ruim.clone()];
            let e = preparar_rascunho(&ped, &grupos()).err().unwrap();
            assert!(
                matches!(e, ErroRascunho::AnexoRecusado { numero: 2, .. }),
                "{ruim:?}"
            );
            assert!(!e.to_string().contains(&ruim.display().to_string()));
        }
        let mut ped = pedido("ok");
        ped.anexos = vec![normal.clone()];
        assert!(preparar_rascunho(&ped, &grupos()).is_ok());
        let mut ped = pedido("ok");
        ped.anexos = vec![PathBuf::from("relativo.7z")];
        assert!(preparar_rascunho(&ped, &grupos()).is_err());
    }
}
