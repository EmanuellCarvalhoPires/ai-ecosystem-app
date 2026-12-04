//! Clientes do app: tokens próprios por agente e tokens do plugin cifrados.
//!
//! Cada agente tem um token próprio do app (guardado só como hash SHA-256). O token do plugin que o
//! agente usava antes fica cifrado com uma chave derivada da senha de abertura do app, para poder
//! voltar o agente ao plugin. O app só conhece a senha quando o usuário destrava.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cripto::{bytes_aleatorios, cifrar_bytes, decifrar_bytes};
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

/// Texto cifrado (ChaCha20-Poly1305) e o nonce usado, ambos em hexadecimal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCifrado {
    pub nonce: String,
    pub cifrado: String,
}

fn cifrar(chave: &Chave, texto: &str) -> Resultado<TokenCifrado> {
    let (nonce, cifrado) = cifrar_bytes(chave, texto.as_bytes(), b"")?;
    Ok(TokenCifrado {
        nonce: hex::encode(nonce),
        cifrado: hex::encode(cifrado),
    })
}

fn decifrar(chave: &Chave, token: &TokenCifrado) -> Resultado<String> {
    let erro = || ErroNucleo::Cifra("a senha não confere com a dos tokens guardados".to_string());
    let nonce = hex::decode(&token.nonce).map_err(|_| erro())?;
    let cifrado = hex::decode(&token.cifrado).map_err(|_| erro())?;
    let aberto = decifrar_bytes(chave, &nonce, &cifrado, b"").map_err(|_| erro())?;
    String::from_utf8(aberto.to_vec()).map_err(|_| erro())
}

/// Um cliente do app (um agente) e os tokens do plugin que ele usava.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cliente {
    pub id: String,
    pub nome: String,
    pub agente: String,
    pub token_hash: String,
    pub dica: String,
    pub criado_em: String,
    /// Chave = nome da entrada de registro do MCP no agente (ex.: "AI-Ecosystem").
    #[serde(default)]
    pub tokens_plugin: BTreeMap<String, TokenCifrado>,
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
    pub tem_token_plugin: bool,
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

    /// Emite um token novo para o agente e guarda os tokens do plugin cifrados.
    /// Devolve o token em texto: esta é a única vez em que ele existe.
    pub fn emitir(
        &mut self,
        nome: &str,
        agente: &str,
        tokens_plugin: &BTreeMap<String, String>,
        chave: &Chave,
    ) -> Resultado<String> {
        let token = gerar_token();
        let token_hash = hash_token(&token);
        let dica: String = token.chars().take(10).collect();
        let criado_em = chrono::Utc::now().to_rfc3339();

        let mut cifrados = BTreeMap::new();
        for (entrada, texto) in tokens_plugin {
            cifrados.insert(entrada.clone(), cifrar(chave, texto)?);
        }

        if let Some(existente) = self
            .arquivo
            .clientes
            .iter_mut()
            .find(|c| c.agente == agente)
        {
            existente.token_hash = token_hash;
            existente.dica = dica;
            existente.criado_em = criado_em;
            existente.tokens_plugin.extend(cifrados);
        } else {
            self.arquivo.clientes.push(Cliente {
                id: hex::encode(bytes_aleatorios(8)),
                nome: nome.to_string(),
                agente: agente.to_string(),
                token_hash,
                dica,
                criado_em,
                tokens_plugin: cifrados,
            });
        }
        self.salvar()?;
        Ok(token)
    }

    /// Tokens do plugin do agente, decifrados (agente ausente: mapa vazio).
    pub fn tokens_plugin_do_agente(
        &self,
        agente: &str,
        chave: &Chave,
    ) -> Resultado<BTreeMap<String, String>> {
        let mut saida = BTreeMap::new();
        if let Some(cliente) = self.cliente_do_agente(agente) {
            for (entrada, cifrado) in &cliente.tokens_plugin {
                saida.insert(entrada.clone(), decifrar(chave, cifrado)?);
            }
        }
        Ok(saida)
    }

    /// Primeiro token do plugin (ordem do mapa) do cliente, decifrado.
    pub fn token_plugin(&self, cliente_id: &str, chave: &Chave) -> Resultado<Option<String>> {
        let Some(cliente) = self.arquivo.clientes.iter().find(|c| c.id == cliente_id) else {
            return Ok(None);
        };
        match cliente.tokens_plugin.values().next() {
            Some(cifrado) => decifrar(chave, cifrado).map(Some),
            None => Ok(None),
        }
    }

    /// Recifra, com a chave nova, todos os tokens do plugin guardados (decifra com a antiga).
    /// Não salva o arquivo: se algum token falhar, nada muda.
    pub fn recifrar_tokens(&mut self, antiga: &Chave, nova: &Chave) -> Resultado<()> {
        let mut novos: Vec<(usize, String, TokenCifrado)> = Vec::new();
        for (i, cliente) in self.arquivo.clientes.iter().enumerate() {
            for (entrada, cifrado) in &cliente.tokens_plugin {
                let texto = decifrar(antiga, cifrado)?;
                novos.push((i, entrada.clone(), cifrar(nova, &texto)?));
            }
        }
        for (i, entrada, token) in novos {
            self.arquivo.clientes[i]
                .tokens_plugin
                .insert(entrada, token);
        }
        Ok(())
    }

    /// Apaga os tokens do plugin guardados de todos os clientes e devolve quantos eram.
    /// Não salva o arquivo.
    pub fn descartar_tokens_plugin(&mut self) -> usize {
        let mut total = 0;
        for cliente in &mut self.arquivo.clientes {
            total += cliente.tokens_plugin.len();
            cliente.tokens_plugin.clear();
        }
        total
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
                tem_token_plugin: !c.tokens_plugin.is_empty(),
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

    const TOKEN_PLUGIN: &str =
        "aie_0000000000000000000000000000000000000000000000000000000000000000";

    fn mapa_plugin() -> BTreeMap<String, String> {
        let mut mapa = BTreeMap::new();
        mapa.insert("AI-Ecosystem".to_string(), TOKEN_PLUGIN.to_string());
        mapa
    }

    fn chave_de_teste(clientes: &Clientes) -> Chave {
        derivar_chave("senha-de-teste", &clientes.sal()).unwrap()
    }

    #[test]
    fn emite_e_autentica() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let chave = chave_de_teste(&clientes);

        let token = clientes
            .emitir("Claude Code", "claude-code", &mapa_plugin(), &chave)
            .unwrap();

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
        assert!(clientes.resumos()[0].tem_token_plugin);
    }

    #[test]
    fn token_errado_e_cabecalho_ausente_falham() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let chave = chave_de_teste(&clientes);
        clientes
            .emitir("Claude Code", "claude-code", &mapa_plugin(), &chave)
            .unwrap();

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
        let chave = chave_de_teste(&clientes);
        let token = clientes
            .emitir("Claude Code", "claude-code", &BTreeMap::new(), &chave)
            .unwrap();

        let cabecalho = format!("bearer   {token}  ");
        assert!(clientes.autenticar(Some(&cabecalho)).is_some());
        let lock = RwLock::new(clientes);
        assert!(Autenticador::autenticar(&lock, Some(&cabecalho)).is_some());
    }

    #[test]
    fn arquivo_salvo_nao_contem_tokens() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let chave = chave_de_teste(&clientes);
        let token = clientes
            .emitir("Claude Code", "claude-code", &mapa_plugin(), &chave)
            .unwrap();

        let texto = fs::read_to_string(pasta.path().join(ARQUIVO_CLIENTES)).unwrap();
        assert!(!texto.contains(&token));
        assert!(!texto.contains(TOKEN_PLUGIN));
        assert!(texto.contains(&hash_token(&token)));
    }

    #[test]
    fn emitir_de_novo_invalida_o_anterior_e_mantem_tokens_plugin() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let chave = chave_de_teste(&clientes);
        let primeiro = clientes
            .emitir("Claude Code", "claude-code", &mapa_plugin(), &chave)
            .unwrap();

        let segundo = clientes
            .emitir("Claude Code", "claude-code", &BTreeMap::new(), &chave)
            .unwrap();

        assert_ne!(primeiro, segundo);
        assert!(clientes
            .autenticar(Some(&format!("Bearer {primeiro}")))
            .is_none());
        assert!(clientes
            .autenticar(Some(&format!("Bearer {segundo}")))
            .is_some());
        assert_eq!(clientes.resumos().len(), 1);
        let tokens = clientes
            .tokens_plugin_do_agente("claude-code", &chave)
            .unwrap();
        assert_eq!(tokens, mapa_plugin());
        let id = clientes
            .cliente_do_agente("claude-code")
            .unwrap()
            .id
            .clone();
        assert_eq!(
            clientes.token_plugin(&id, &chave).unwrap().as_deref(),
            Some(TOKEN_PLUGIN)
        );
    }

    #[test]
    fn chave_de_outra_senha_nao_decifra() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let chave = chave_de_teste(&clientes);
        clientes
            .emitir("Claude Code", "claude-code", &mapa_plugin(), &chave)
            .unwrap();

        let outra = derivar_chave("outra-senha", &clientes.sal()).unwrap();
        let resultado = clientes.tokens_plugin_do_agente("claude-code", &outra);
        assert!(matches!(resultado, Err(ErroNucleo::Cifra(_))));
    }

    #[test]
    fn carregar_de_novo_mantem_o_sal_e_os_clientes() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let chave = chave_de_teste(&clientes);
        let token = clientes
            .emitir("Claude Code", "claude-code", &mapa_plugin(), &chave)
            .unwrap();
        let sal = clientes.sal();
        assert_eq!(sal.len(), 16);

        let recarregado = Clientes::carregar(pasta.path()).unwrap();

        assert_eq!(recarregado.sal(), sal);
        assert!(recarregado
            .autenticar(Some(&format!("Bearer {token}")))
            .is_some());
    }

    #[test]
    fn remover_agente_remove_e_salva() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let chave = chave_de_teste(&clientes);
        clientes
            .emitir("Claude Code", "claude-code", &BTreeMap::new(), &chave)
            .unwrap();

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
    fn token_cifrado_antes_sem_aad_continua_decifrando() {
        use chacha20poly1305::aead::{Aead, KeyInit};
        use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};

        let chave = Chave::de_bytes([9u8; 32]);
        let nonce = [3u8; 12];
        let cifrado = ChaCha20Poly1305::new(Key::from_slice(chave.bytes()))
            .encrypt(Nonce::from_slice(&nonce), TOKEN_PLUGIN.as_bytes())
            .unwrap();
        let token = TokenCifrado {
            nonce: hex::encode(nonce),
            cifrado: hex::encode(cifrado),
        };
        assert_eq!(decifrar(&chave, &token).unwrap(), TOKEN_PLUGIN);
    }

    #[test]
    fn recifrar_tokens_abre_so_com_a_chave_nova() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let antiga = chave_de_teste(&clientes);
        let nova = derivar_chave("outra-senha", &clientes.sal()).unwrap();
        clientes
            .emitir("Claude Code", "claude-code", &mapa_plugin(), &antiga)
            .unwrap();

        clientes.recifrar_tokens(&antiga, &nova).unwrap();

        assert_eq!(
            clientes
                .tokens_plugin_do_agente("claude-code", &nova)
                .unwrap(),
            mapa_plugin()
        );
        assert!(matches!(
            clientes.tokens_plugin_do_agente("claude-code", &antiga),
            Err(ErroNucleo::Cifra(_))
        ));
    }

    #[test]
    fn descartar_tokens_plugin_devolve_a_contagem() {
        let pasta = tempfile::tempdir().unwrap();
        let mut clientes = Clientes::carregar(pasta.path()).unwrap();
        let chave = chave_de_teste(&clientes);
        let mut dois = mapa_plugin();
        dois.insert("Outra".to_string(), "aie_x".to_string());
        clientes
            .emitir("Claude Code", "claude-code", &dois, &chave)
            .unwrap();
        clientes
            .emitir("Gemini", "gemini", &mapa_plugin(), &chave)
            .unwrap();

        assert_eq!(clientes.descartar_tokens_plugin(), 3);
        assert_eq!(clientes.descartar_tokens_plugin(), 0);
        assert!(!clientes.resumos()[0].tem_token_plugin);
    }

    #[test]
    fn debug_da_chave_nao_mostra_bytes() {
        let chave = derivar_chave("senha-de-teste", b"sal-de-16-bytes!").unwrap();
        let texto = format!("{chave:?}");
        assert_eq!(texto, "Chave(...)");
        assert!(!texto.chars().any(|c| c.is_ascii_digit()));
    }
}
