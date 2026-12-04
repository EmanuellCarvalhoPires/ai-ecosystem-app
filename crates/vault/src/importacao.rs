//! Importador do cofre cifrado do plugin Environment Keys (vault.enc).
//!
//! Lê arquivos nos formatos v1 e v2 do plugin, decifrando com PBKDF2-HMAC-SHA256
//! e AES-256-GCM (com autenticação de cabeçalho AAD na v2). Suporta também abertura
//! via código de recuperação quando presente no arquivo v2.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use base64::prelude::*;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::cofre::CofreArquivo;
use crate::erros::{ErroSegredos, ResultadoSegredos};
use crate::modelo::{Aprovacao, Segredo, TipoSegredo, TipoValor, Valor, ValorSecreto};
use crate::CAMINHO_VAULT_PLUGIN;

const FORMATO_VAULT_PLUGIN: &str = "environment-variables-vault";

/// Relatório com o resultado de uma importação de segredos e Values do plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RelatorioImportacao {
    pub segredos_importados: usize,
    pub valores_importados: usize,
    pub ignorados: Vec<String>,
}

/// Retorna o caminho esperado do `vault.enc` do plugin dentro da pasta do cofre Obsidian.
pub fn caminho_vault_plugin(pasta_cofre: &Path) -> PathBuf {
    pasta_cofre.join(CAMINHO_VAULT_PLUGIN)
}

/// Verifica se o arquivo do cofre do plugin existe na pasta do cofre Obsidian.
pub fn plugin_tem_cofre(pasta_cofre: &Path) -> bool {
    caminho_vault_plugin(pasta_cofre).is_file()
}

// ---------- Estruturas do Envelope do Plugin ----------

#[derive(Deserialize)]
struct EnvelopeGeral {
    format: String,
    version: u32,
    kdf: serde_json::Value,
    cipher: serde_json::Value,
    data: String,
    recovery: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct KdfV1 {
    name: String,
    hash: String,
    iterations: u32,
    salt: String,
}

#[derive(Deserialize)]
struct CipherV1 {
    name: String,
    iv: String,
}

#[derive(Deserialize)]
struct KdfV2 {
    name: String,
    salt: String,
    params: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct CipherV2 {
    name: String,
    iv: String,
}

#[derive(Deserialize)]
struct RecoveryV2 {
    kdf: KdfV2,
    cipher: CipherV2,
    data: String,
}

// ---------- Estruturas de Conteúdo Decifrado ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlacementPlugin {
    #[serde(default)]
    url: Option<bool>,
    #[serde(default)]
    body: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SecretRecordPlugin {
    id: String,
    name: String,
    #[serde(rename = "type")]
    tipo: TipoSegredo,
    #[serde(default)]
    username: Option<ValorSecreto>,
    value: ValorSecreto,
    #[serde(default)]
    description: String,
    #[serde(default)]
    allowed_hosts: Vec<String>,
    #[serde(default)]
    allow_any_host: Option<bool>,
    #[serde(default)]
    full_access: Option<bool>,
    #[serde(default)]
    allow_http_localhost: Option<bool>,
    #[serde(default)]
    placement: Option<PlacementPlugin>,
    #[serde(default = "padrao_aprovacao")]
    approval: Aprovacao,
    created_at: String,
    updated_at: String,
    #[serde(default)]
    last_used_at: Option<String>,
}

fn padrao_aprovacao() -> Aprovacao {
    Aprovacao::Never
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ValueRecordPlugin {
    id: String,
    name: String,
    #[serde(rename = "kind")]
    tipo: TipoValor,
    value: ValorSecreto,
    #[serde(default)]
    description: String,
    #[serde(default)]
    allowed_hosts: Vec<String>,
    #[serde(default)]
    created_by: Option<String>,
    created_at: String,
    updated_at: String,
    #[serde(default)]
    last_used_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PayloadPlugin {
    #[serde(default)]
    secrets: Vec<SecretRecordPlugin>,
    #[serde(default)]
    values: Option<Vec<ValueRecordPlugin>>,
}

// ---------- Funções Criptográficas Auxiliares ----------

fn normalizar_codigo_plugin(chave: &str) -> String {
    chave
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn validar_params_pbkdf2(params: &BTreeMap<String, serde_json::Value>) -> ResultadoSegredos<u32> {
    for k in params.keys() {
        if k != "iterations" {
            return Err(ErroSegredos::Formato(format!(
                "parâmetro PBKDF2 desconhecido: {k}"
            )));
        }
    }
    match params.get("iterations") {
        Some(v) => match v.as_u64() {
            Some(n) if (1..=10_000_000).contains(&n) => Ok(n as u32),
            _ => Err(ErroSegredos::Formato(
                "iterações PBKDF2 inválidas".to_string(),
            )),
        },
        None => Err(ErroSegredos::Formato(
            "parâmetro iterations ausente".to_string(),
        )),
    }
}

fn derivar_chave_pbkdf2(senha: &str, sal: &[u8], iteracoes: u32) -> Zeroizing<[u8; 32]> {
    let mut chave = Zeroizing::new([0u8; 32]);
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(senha.as_bytes(), sal, iteracoes, chave.as_mut());
    chave
}

fn construir_aad_v2(
    kdf_name: &str,
    kdf_salt: &str,
    kdf_params: &BTreeMap<String, serde_json::Value>,
    iv: &str,
) -> ResultadoSegredos<Vec<u8>> {
    let params_array: Vec<serde_json::Value> = kdf_params
        .iter()
        .map(|(k, v)| serde_json::json!([k, v]))
        .collect();

    let aad_value = serde_json::json!([
        FORMATO_VAULT_PLUGIN,
        2,
        kdf_name,
        kdf_salt,
        params_array,
        "AES-256-GCM",
        iv
    ]);

    serde_json::to_vec(&aad_value).map_err(|e| ErroSegredos::Formato(e.to_string()))
}

fn decifrar_aes_gcm(
    chave: &[u8; 32],
    iv: &[u8],
    dados: &[u8],
    aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>, ()> {
    if iv.len() != 12 || dados.len() < 16 {
        return Err(());
    }
    let cipher = Aes256Gcm::new_from_slice(chave).map_err(|_| ())?;
    let nonce = Nonce::from_slice(iv);
    let payload = Payload { msg: dados, aad };
    let aberto = cipher.decrypt(nonce, payload).map_err(|_| ())?;
    Ok(Zeroizing::new(aberto))
}

// ---------- Leitura do Cofre do Plugin ----------

/// Lê e decifra o arquivo `vault.enc` do plugin Environment Keys.
/// Suporta formato v1 e v2, além de recuperação automática caso a senha
/// seja um código de recuperação válido de 32 dígitos hexadecimais.
pub fn ler_vault_plugin(
    caminho: &Path,
    senha: &str,
) -> ResultadoSegredos<(Vec<Segredo>, Vec<Valor>)> {
    let texto = fs::read_to_string(caminho)
        .map_err(|e| ErroSegredos::Arquivo(format!("falha ao ler {}: {}", caminho.display(), e)))?;

    let envelope: EnvelopeGeral = serde_json::from_str(&texto)
        .map_err(|e| ErroSegredos::Formato(format!("envelope JSON inválido: {e}")))?;

    if envelope.format != FORMATO_VAULT_PLUGIN {
        return Err(ErroSegredos::Formato("formato desconhecido".to_string()));
    }

    let bytes_decifrados = match envelope.version {
        1 => {
            let kdf: KdfV1 = serde_json::from_value(envelope.kdf)
                .map_err(|e| ErroSegredos::Formato(format!("bloco kdf inválido na v1: {e}")))?;

            if kdf.name != "PBKDF2" {
                return Err(ErroSegredos::KdfNaoSuportado(kdf.name));
            }
            if kdf.hash != "SHA-256" {
                return Err(ErroSegredos::Formato(format!(
                    "hash KDF não suportado: {}",
                    kdf.hash
                )));
            }
            if !(1..=10_000_000).contains(&kdf.iterations) {
                return Err(ErroSegredos::Formato(
                    "iterações PBKDF2 inválidas".to_string(),
                ));
            }

            let cipher: CipherV1 = serde_json::from_value(envelope.cipher)
                .map_err(|e| ErroSegredos::Formato(format!("bloco cipher inválido na v1: {e}")))?;

            if cipher.name != "AES-GCM" && cipher.name != "AES-256-GCM" {
                return Err(ErroSegredos::Formato(format!(
                    "cifra não suportada: {}",
                    cipher.name
                )));
            }

            let sal = BASE64_STANDARD
                .decode(&kdf.salt)
                .map_err(|e| ErroSegredos::Formato(format!("sal base64 inválido: {e}")))?;
            let iv = BASE64_STANDARD
                .decode(&cipher.iv)
                .map_err(|e| ErroSegredos::Formato(format!("IV base64 inválido: {e}")))?;
            let dados = BASE64_STANDARD
                .decode(&envelope.data)
                .map_err(|e| ErroSegredos::Formato(format!("dados base64 inválidos: {e}")))?;

            let chave = derivar_chave_pbkdf2(senha, &sal, kdf.iterations);
            decifrar_aes_gcm(&chave, &iv, &dados, &[])
                .map_err(|_| ErroSegredos::SenhaPluginNaoAbre)?
        }
        2 => {
            let kdf: KdfV2 = serde_json::from_value(envelope.kdf)
                .map_err(|e| ErroSegredos::Formato(format!("bloco kdf inválido na v2: {e}")))?;

            if kdf.name != "PBKDF2-SHA256" {
                return Err(ErroSegredos::KdfNaoSuportado(kdf.name));
            }
            let iteracoes = validar_params_pbkdf2(&kdf.params)?;

            let cipher: CipherV2 = serde_json::from_value(envelope.cipher)
                .map_err(|e| ErroSegredos::Formato(format!("bloco cipher inválido na v2: {e}")))?;

            if cipher.name != "AES-256-GCM" {
                return Err(ErroSegredos::Formato(format!(
                    "cifra não suportada: {}",
                    cipher.name
                )));
            }

            let sal = BASE64_STANDARD
                .decode(&kdf.salt)
                .map_err(|e| ErroSegredos::Formato(format!("sal base64 inválido: {e}")))?;
            let iv = BASE64_STANDARD
                .decode(&cipher.iv)
                .map_err(|e| ErroSegredos::Formato(format!("IV base64 inválido: {e}")))?;
            let dados = BASE64_STANDARD
                .decode(&envelope.data)
                .map_err(|e| ErroSegredos::Formato(format!("dados base64 inválidos: {e}")))?;

            let aad = construir_aad_v2(&kdf.name, &kdf.salt, &kdf.params, &cipher.iv)?;
            let chave = derivar_chave_pbkdf2(senha, &sal, iteracoes);
            let resultado_senha = decifrar_aes_gcm(&chave, &iv, &dados, &aad);

            match resultado_senha {
                Ok(aberto) => aberto,
                Err(_) => {
                    // Tenta o bloco de recuperação, se presente
                    if let Some(recovery_val) = envelope.recovery {
                        let rec: RecoveryV2 =
                            serde_json::from_value(recovery_val).map_err(|e| {
                                ErroSegredos::Formato(format!("bloco recovery inválido: {e}"))
                            })?;

                        if rec.kdf.name != "PBKDF2-SHA256" {
                            return Err(ErroSegredos::KdfNaoSuportado(rec.kdf.name));
                        }
                        let rec_iteracoes = validar_params_pbkdf2(&rec.kdf.params)?;

                        if rec.cipher.name != "AES-256-GCM" {
                            return Err(ErroSegredos::Formato(format!(
                                "cifra recovery não suportada: {}",
                                rec.cipher.name
                            )));
                        }

                        let norm = normalizar_codigo_plugin(senha);
                        if norm.len() == 32 {
                            let rec_sal = BASE64_STANDARD.decode(&rec.kdf.salt).map_err(|e| {
                                ErroSegredos::Formato(format!("sal recovery base64 inválido: {e}"))
                            })?;
                            let rec_iv = BASE64_STANDARD.decode(&rec.cipher.iv).map_err(|e| {
                                ErroSegredos::Formato(format!("IV recovery base64 inválido: {e}"))
                            })?;
                            let rec_dados = BASE64_STANDARD.decode(&rec.data).map_err(|e| {
                                ErroSegredos::Formato(format!(
                                    "dados recovery base64 inválidos: {e}"
                                ))
                            })?;

                            let rec_aad = construir_aad_v2(
                                &rec.kdf.name,
                                &rec.kdf.salt,
                                &rec.kdf.params,
                                &rec.cipher.iv,
                            )?;
                            let rec_chave = derivar_chave_pbkdf2(&norm, &rec_sal, rec_iteracoes);

                            decifrar_aes_gcm(&rec_chave, &rec_iv, &rec_dados, &rec_aad)
                                .map_err(|_| ErroSegredos::SenhaPluginNaoAbre)?
                        } else {
                            return Err(ErroSegredos::SenhaPluginNaoAbre);
                        }
                    } else {
                        return Err(ErroSegredos::SenhaPluginNaoAbre);
                    }
                }
            }
        }
        v => {
            return Err(ErroSegredos::Formato(format!("versão não suportada: {v}")));
        }
    };

    let payload: PayloadPlugin = serde_json::from_slice(&bytes_decifrados)
        .map_err(|e| ErroSegredos::Formato(format!("conteúdo do cofre inválido: {e}")))?;

    let segredos = payload
        .secrets
        .into_iter()
        .map(|s| {
            let (posicao_url, posicao_corpo) = match s.placement {
                Some(p) => (p.url.unwrap_or(false), p.body.unwrap_or(false)),
                None => (false, false),
            };

            Segredo {
                id: s.id,
                nome: s.name,
                tipo: s.tipo,
                usuario: s.username,
                valor: s.value,
                descricao: s.description,
                hosts_permitidos: s.allowed_hosts,
                qualquer_host: s.allow_any_host.unwrap_or(false),
                acesso_total: s.full_access.unwrap_or(false),
                http_localhost: s.allow_http_localhost.unwrap_or(false),
                posicao_url,
                posicao_corpo,
                aprovacao: s.approval,
                criado_em: s.created_at,
                atualizado_em: s.updated_at,
                usado_em: s.last_used_at,
            }
        })
        .collect();

    let valores = payload
        .values
        .unwrap_or_default()
        .into_iter()
        .map(|v| Valor {
            id: v.id,
            nome: v.name,
            tipo: v.tipo,
            valor: v.value,
            descricao: v.description,
            hosts_permitidos: v.allowed_hosts,
            criado_por: v.created_by,
            criado_em: v.created_at,
            atualizado_em: v.updated_at,
            usado_em: v.last_used_at,
        })
        .collect();

    Ok((segredos, valores))
}

/// Importa segredos e Values do cofre do plugin para o cofre do app.
/// Não modifica nenhum arquivo no cofre do Obsidian.
pub fn importar_do_plugin(
    pasta_cofre: &Path,
    senha_plugin: &str,
    cofre: &mut CofreArquivo,
) -> ResultadoSegredos<RelatorioImportacao> {
    let caminho = caminho_vault_plugin(pasta_cofre);
    if !caminho.is_file() {
        return Err(ErroSegredos::PluginSemCofre(caminho.display().to_string()));
    }

    let (segredos, valores) = ler_vault_plugin(&caminho, senha_plugin)?;
    let (segredos_importados, valores_importados, ignorados) = cofre.importar(segredos, valores)?;

    Ok(RelatorioImportacao {
        segredos_importados,
        valores_importados,
        ignorados,
    })
}
