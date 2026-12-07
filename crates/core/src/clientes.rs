//! Clientes do app: tokens próprios por agente.
//!
//! Cada agente tem um token próprio do app (guardado só como hash SHA-256).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cripto::bytes_aleatorios;
pub use crate::cripto::{derivar_chave, Chave};
use crate::erros::{ErroNucleo, Resultado};
use crate::pastas::{gravar_atomico, ARQUIVO_CLIENTES};

/// Prefixo dos tokens emitidos pelo app.
pub const PREFIXO_TOKEN: &str = "aie2_";

/// SHA-256 do token, em hexadecimal minúsculo.
pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Gera um token novo: prefixo mais 64 caracteres hexadecimais.
pub fn gerar_token() -> String {
    format!("{PREFIXO_TOKEN}{}", hex::encode(bytes_aleatorios(32)))
}

/// Um cliente do app (um agente).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cliente {
    pub id: String,
    pub nome: String,
    pub agente: String,
    pub token_hash: String,
    pub dica: String,
    pub criado_em: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArquivoClientes {
    versao: u32,
    sal: String,
    clientes: Vec<Cliente>,
}

/// Visão de um cliente sem nenhum segredo, para a interface.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ClienteResumo {
    pub nome: String,
    pub agente: String,
    pub dica: String,
    pub criado_em: String,
}

/// Quem fez a chamada, depois de autenticado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClienteContexto {
    pub id: String,
    pub nome: String,
    pub agente: String,
}

/// Conjunto de clientes, persistido em clientes.json.
#[derive(Clone)]
pub struct Clientes {
    arquivo: ArquivoClientes,
    pasta_dados: PathBuf,
}

impl Clientes {
    /// Lê clientes.json da pasta de dados. Se não existir, começa vazio com um sal novo (sem gravar).
    pub fn carregar(pasta_dados: &Path) -> Resultado<Clientes> {
        let caminho = pasta_dados.join(ARQUIVO_CLIENTES);
        let arquivo = if caminho.exists() {
            let texto = fs::read_to_string(&caminho).map_err(ErroNucleo::arquivo(&caminho))?;
            serde_json::from_str::<ArquivoClientes>(&texto).map_err(|e| {
                ErroNucleo::ConfigInvalida {
                    caminho: caminho.clone(),
                    detalhe: e.to_string(),
                }
            })?
        } else {
            ArquivoClientes {
                versao: 1,
                sal: hex::encode(bytes_aleatorios(16)),
                clientes: Vec::new(),
            }
        };
        Ok(Clientes {
            arquivo,
            pasta_dados: pasta_dados.to_path_buf(),
        })
    }

    /// Grava clientes.json de forma atômica.
    pub fn salvar(&self) -> Resultado<()> {
        let caminho = self.pasta_dados.join(ARQUIVO_CLIENTES);
        let conteudo =
            serde_json::to_vec_pretty(&self.arquivo).map_err(|e| ErroNucleo::ConfigInvalida {
                caminho: caminho.clone(),
                detalhe: e.to_string(),
            })?;
        gravar_atomico(&caminho, &conteudo)
    }

    /// Sal usado para derivar a chave da senha.
    pub fn sal(&self) -> Vec<u8> {
        hex::decode(&self.arquivo.sal).unwrap_or_default()
    }

    /// Emite um token novo para o agente.
    /// Devolve o token em texto: esta é a única vez em que ele existe.
    pub fn emitir(&mut self, nome: &str, agente: &str) -> Resultado<String> {
        let token = gerar_token();
        let token_hash = hash_token(&token);
        let dica: String = token.chars().take(10).collect();
        let criado_em = chrono::Utc::now().to_rfc3339();

        if let Some(existente) = self
            .arquivo
            .clientes
            .iter_mut()
            .find(|c| c.agente == agente)
        {
            existente.token_hash = token_hash;
            existente.dica = dica;
            existente.criado_em = criado_em;
        } else {
            self.arquivo.clientes.push(Cliente {
                id: hex::encode(bytes_aleatorios(8)),
                nome: nome.to_string(),
                agente: agente.to_string(),
                token_hash,
                dica,
                criado_em,
            });
        }
        self.salvar()?;
        Ok(token)
    }

    /// Remove o cliente do agente e salva. Devolve se algo foi removido.
    pub fn remover_agente(&mut self, agente: &str) -> Resultado<bool> {
        let antes = self.arquivo.clientes.len();
        self.arquivo.clientes.retain(|c| c.agente != agente);
        let removeu = self.arquivo.clientes.len() != antes;
        if removeu {
            self.salvar()?;
        }
        Ok(removeu)
    }

    /// Resumos sem segredos, para a interface.
    pub fn resumos(&self) -> Vec<ClienteResumo> {
        self.arquivo
            .clientes
            .iter()
            .map(|c| ClienteResumo {
                nome: c.nome.clone(),
                agente: c.agente.clone(),
                dica: c.dica.clone(),
                criado_em: c.criado_em.clone(),
            })
            .collect()
    }

    /// Cliente do agente, se existir.
    pub fn cliente_do_agente(&self, agente: &str) -> Option<&Cliente> {
        self.arquivo.clientes.iter().find(|c| c.agente == agente)
    }

    /// Autentica o cabeçalho "Authorization: Bearer <token>".
    pub fn autenticar(&self, authorization: Option<&str>) -> Option<ClienteContexto> {
        let valor = authorization?.trim();
        let (esquema, resto) = valor.split_once(char::is_whitespace)?;
        if !esquema.eq_ignore_ascii_case("bearer") {
            return None;
        }
        let token = resto.trim();
        if token.is_empty() {
            return None;
        }
        let hash = hash_token(token);
        // Percorre todos os clientes sem parar no primeiro acerto, comparando em tempo constante.
        let mut achado: Option<&Cliente> = None;
        for cliente in &self.arquivo.clientes {
            if igual_em_tempo_constante(hash.as_bytes(), cliente.token_hash.as_bytes())
                && achado.is_none()
            {
                achado = Some(cliente);
            }
        }
        achado.map(|c| ClienteContexto {
            id: c.id.clone(),
            nome: c.nome.clone(),
            agente: c.agente.clone(),
        })
    }
}

/// Compara dois textos acumulando XOR byte a byte, sem sair no primeiro byte diferente.
fn igual_em_tempo_constante(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diferenca = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diferenca |= x ^ y;
    }
    diferenca == 0
}

/// Quem sabe autenticar o cabeçalho Authorization de uma chamada.
pub trait Autenticador: Send + Sync {
    fn autenticar(&self, authorization: Option<&str>) -> Option<ClienteContexto>;
}

impl Autenticador for RwLock<Clientes> {
    fn autenticar(&self, authorization: Option<&str>) -> Option<ClienteContexto> {
        self.read().ok()?.autenticar(authorization)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn emite_e_autentica() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();

        let token = clientes.emitir("Claude Code", "claude-code").unwrap();

        assert!(token.starts_with(PREFIXO_TOKEN));
        assert_eq!(token.len(), PREFIXO_TOKEN.len() + 64);
        let contexto = clientes
            .autenticar(Some(&format!("Bearer {token}")))
            .unwrap();
        assert_eq!(contexto.nome, "Claude Code");
        assert_eq!(contexto.agente, "claude-code");
        assert_eq!(
            clientes.cliente_do_agente("claude-code").unwrap().dica,
            token[..10]
        );
    }

    #[test]
    fn token_errado_e_cabecalho_ausente_falham() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        clientes.emitir("Claude Code", "claude-code").unwrap();

        let errado = format!("Bearer {PREFIXO_TOKEN}{}", "1".repeat(64));
        assert!(clientes.autenticar(Some(&errado)).is_none());
        assert!(clientes.autenticar(None).is_none());
        assert!(clientes.autenticar(Some("Bearer")).is_none());
        assert!(clientes.autenticar(Some("Basic abc")).is_none());
    }

    #[test]
    fn bearer_com_maiusculas_e_espacos_autentica() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let token = clientes.emitir("Claude Code", "claude-code").unwrap();

        let cabecalho = format!("bearer   {token}  ");
        assert!(clientes.autenticar(Some(&cabecalho)).is_some());
        let lock = RwLock::new(clientes);
        assert!(Autenticador::autenticar(&lock, Some(&cabecalho)).is_some());
    }

    #[test]
    fn arquivo_salvo_nao_contem_tokens() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let token = clientes.emitir("Claude Code", "claude-code").unwrap();

        let texto = fs::read_to_string(pasta.path().join(ARQUIVO_CLIENTES)).unwrap();
        assert!(!texto.contains(&token));
        assert!(texto.contains(&hash_token(&token)));
    }

    #[test]
    fn emitir_de_novo_invalida_o_anterior() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let primeiro = clientes.emitir("Claude Code", "claude-code").unwrap();

        let segundo = clientes.emitir("Claude Code", "claude-code").unwrap();

        assert_ne!(primeiro, segundo);
        assert!(clientes
            .autenticar(Some(&format!("Bearer {primeiro}")))
            .is_none());
        assert!(clientes
            .autenticar(Some(&format!("Bearer {segundo}")))
            .is_some());
        assert_eq!(clientes.resumos().len(), 1);
    }

    #[test]
    fn carregar_de_novo_mantem_o_sal_e_os_clientes() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let token = clientes.emitir("Claude Code", "claude-code").unwrap();
        let sal = clientes.sal();
        assert_eq!(sal.len(), 16);

        let recarregado = Clientes::carregar(pasta.path()).unwrap();

        assert_eq!(recarregado.sal(), sal);
        assert!(recarregado
            .autenticar(Some(&format!("Bearer {token}")))
            .is_some());
    }

    #[test]
    fn clientes_antigo_com_tokens_plugin_carrega_ignorando_o_campo() {
        let pasta = tempfile::tempdir().unwrap();
        let antigo = serde_json::json!({
            "versao": 1,
            "sal": hex::encode(b"sal-de-16-bytes!"),
            "clientes": [{
                "id": "c1",
                "nome": "Claude Code",
                "agente": "claude-code",
                "token_hash": hash_token("tok_legado"),
                "dica": "tok_legado",
                "criado_em": "2026-01-01T00:00:00Z",
                "tokens_plugin": {
                    "AI-Ecosystem": { "nonce": "00", "cifrado": "11" }
                }
            }]
        });
        fs::write(
            pasta.path().join(ARQUIVO_CLIENTES),
            serde_json::to_vec(&antigo).unwrap(),
        )
        .unwrap();

        let carregado = Clientes::carregar(pasta.path()).unwrap();
        assert_eq!(carregado.resumos().len(), 1);
        assert!(carregado.autenticar(Some("Bearer tok_legado")).is_some());
    }

    #[test]
    fn remover_agente_remove_e_salva() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        clientes.emitir("Claude Code", "claude-code").unwrap();

        assert!(clientes.remover_agente("claude-code").unwrap());
        assert!(!clientes.remover_agente("claude-code").unwrap());
        assert!(Clientes::carregar(pasta.path())
            .unwrap()
            .resumos()
            .is_empty());
    }

    #[test]
    fn arquivo_invalido_vira_config_invalida() {
        let pasta = tempfile::tempdir().unwrap();
        fs::write(pasta.path().join(ARQUIVO_CLIENTES), "isto não é json").unwrap();
        assert!(matches!(
            Clientes::carregar(pasta.path()),
            Err(ErroNucleo::ConfigInvalida { .. })
        ));
    }

    #[test]
    fn debug_da_chave_nao_mostra_bytes() {
        let chave = derivar_chave("senha-de-teste", b"sal-de-16-bytes!").unwrap();
        let texto = format!("{chave:?}");
        assert_eq!(texto, "Chave(...)");
        assert!(!texto.chars().any(|c| c.is_ascii_digit()));
    }
}
