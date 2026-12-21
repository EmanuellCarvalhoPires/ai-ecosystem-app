//! Registro de mutações (ADR 0031): histórico só-adição de cada mudança feita pelo Aprendizado
//! (Memória curada hoje; Skills aprendidas, Revisor em segundo plano e Curador nos próximos
//! tickets), com o estado antes e depois guardado em blobs deduplicados por SHA-256 e desfazer
//! cirúrgico de qualquer entrada.
//!
//! Layout em `<pasta>` (no app, `<pasta_dados>\aprendizado\registro`):
//! - `mutacoes.jsonl`: uma [`EntradaMutacao`] por linha, só acrescentada (uma linha cortada por
//!   queda de energia é ignorada na leitura);
//! - `blobs\<2 primeiros dígitos>\<sha256>`: conteúdo bruto, gravado uma vez por hash.
//!
//! Desfazer: antes de qualquer gravação, o estado atual do alvo vira blob (captura de segurança);
//! depois o [`Reversor`] do tipo de alvo calcula o conteúdo novo a partir de antes, depois e atual,
//! o alvo é gravado (`gravar_atomico`) e uma entrada `rollback` é acrescentada apontando a
//! entrada desfeita e a captura.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use ai_ecosystem_core::pastas::{garantir_pasta, gravar_atomico};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::erros::{ErroAprendizado, Resultado};

/// Arquivo JSONL do registro.
pub const ARQUIVO_REGISTRO: &str = "mutacoes.jsonl";
/// Pasta dos blobs.
pub const PASTA_BLOBS: &str = "blobs";
/// Ação gravada pelas entradas de desfazer.
pub const ACAO_ROLLBACK: &str = "rollback";

/// Uma linha do Registro de mutações.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntradaMutacao {
    /// Id único (UUID v4).
    pub id: String,
    /// Momento em RFC 3339 (UTC).
    pub momento: String,
    /// Quem pediu: agente (`Claude Code`...), `revisor`, `curador`, `usuario`, `migracao`...
    pub origem: String,
    /// Tipo do alvo (`memoria`, `skill`...), que escolhe o [`Reversor`] ao desfazer.
    pub tipo_alvo: String,
    /// Alvo, em geral o caminho relativo ao cofre com `/`.
    pub alvo: String,
    /// Ação (`add`, `patch`, `remove`, `operations`, `rollback`...).
    pub acao: String,
    /// Uma linha legível do que mudou.
    pub resumo: String,
    /// Rodada que agrupa várias entradas (ex.: uma passada do Revisor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rodada: Option<String>,
    /// SHA-256 do alvo antes (`None` = não existia).
    pub hash_antes: Option<String>,
    /// SHA-256 do alvo depois (`None` = foi removido).
    pub hash_depois: Option<String>,
    /// Id da entrada que esta desfaz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desfaz: Option<String>,
    /// Hash da captura de segurança feita antes do desfazer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captura: Option<String>,
}

/// Dados de uma mutação a registrar.
#[derive(Debug, Clone, Default)]
pub struct NovaMutacao {
    pub origem: String,
    pub tipo_alvo: String,
    pub alvo: String,
    pub acao: String,
    pub resumo: String,
    pub rodada: Option<String>,
}

/// Conteúdo calculado para desfazer uma entrada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reversao {
    /// Conteúdo novo do alvo (`None` = remover o arquivo).
    pub conteudo: Option<Vec<u8>>,
    /// Partes que não puderam ser desfeitas porque mudaram depois da mutação.
    pub conflitos: Vec<String>,
}

/// Calcula como desfazer uma mutação de um tipo de alvo.
pub trait Reversor {
    /// `antes`/`depois`: estado registrado na mutação; `atual`: o alvo hoje.
    fn reverter(
        &self,
        antes: Option<&[u8]>,
        depois: Option<&[u8]>,
        atual: Option<&[u8]>,
    ) -> Result<Reversao, String>;
}

/// Reversor genérico: volta ao estado anterior só se o alvo não mudou depois da mutação.
pub struct ReversorArquivoInteiro;

impl Reversor for ReversorArquivoInteiro {
    fn reverter(
        &self,
        antes: Option<&[u8]>,
        depois: Option<&[u8]>,
        atual: Option<&[u8]>,
    ) -> Result<Reversao, String> {
        if atual != depois {
            return Err(
                "o alvo mudou depois desta mutação; desfaça antes as mutações mais novas"
                    .to_string(),
            );
        }
        Ok(Reversao {
            conteudo: antes.map(<[u8]>::to_vec),
            conflitos: Vec::new(),
        })
    }
}

/// Onde o desfazer lê e grava o alvo de uma mutação.
pub trait AlvoDesfazer {
    /// Conteúdo atual (`None` = não existe).
    fn ler(&self) -> Resultado<Option<Vec<u8>>>;
    /// Grava o conteúdo calculado pelo [`Reversor`] (`None` = remover o alvo).
    fn gravar(&self, conteudo: Option<&[u8]>) -> Resultado<()>;
}

/// Alvo que é um arquivo (o caso comum: memória e arquivos de skill).
pub struct AlvoArquivo<'a>(pub &'a Path);

impl AlvoDesfazer for AlvoArquivo<'_> {
    fn ler(&self) -> Resultado<Option<Vec<u8>>> {
        match fs::read(self.0) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(None),
            Err(erro) => Err(ErroAprendizado::arquivo(self.0)(erro)),
        }
    }

    fn gravar(&self, conteudo: Option<&[u8]>) -> Resultado<()> {
        match conteudo {
            Some(bytes) => {
                gravar_atomico(self.0, bytes).map_err(|e| ErroAprendizado::do_nucleo(self.0, e))
            }
            None => match fs::remove_file(self.0) {
                Ok(()) => Ok(()),
                Err(erro) if erro.kind() == ErrorKind::NotFound => Ok(()),
                Err(erro) => Err(ErroAprendizado::arquivo(self.0)(erro)),
            },
        }
    }
}

/// Resultado de um desfazer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResultadoDesfazer {
    /// Entrada `rollback` acrescentada ao registro.
    pub entrada: EntradaMutacao,
    /// Partes que não puderam ser desfeitas.
    pub conflitos: Vec<String>,
}

fn termina_sem_quebra(arquivo: &mut fs::File) -> std::io::Result<bool> {
    if arquivo.metadata()?.len() == 0 {
        return Ok(false);
    }
    arquivo.seek(SeekFrom::End(-1))?;
    let mut ultimo = [0u8; 1];
    arquivo.read_exact(&mut ultimo)?;
    Ok(ultimo[0] != b'\n')
}

/// SHA-256 em hexadecimal minúsculo.
pub fn hash_de(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn hash_valido(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Registro de mutações numa pasta.
pub struct RegistroMutacoes {
    pasta: PathBuf,
    trava: Mutex<()>,
}

impl RegistroMutacoes {
    /// Abre (sem criar nada ainda) o registro na pasta.
    pub fn abrir(pasta: impl Into<PathBuf>) -> Self {
        Self {
            pasta: pasta.into(),
            trava: Mutex::new(()),
        }
    }

    /// Pasta do registro.
    pub fn pasta(&self) -> &Path {
        &self.pasta
    }

    fn caminho_blob(&self, hash: &str) -> PathBuf {
        self.pasta.join(PASTA_BLOBS).join(&hash[..2]).join(hash)
    }

    /// Guarda o conteúdo e devolve o hash; conteúdo repetido não é gravado de novo.
    pub fn guardar_blob(&self, bytes: &[u8]) -> Resultado<String> {
        let hash = hash_de(bytes);
        let caminho = self.caminho_blob(&hash);
        if !caminho.is_file() {
            gravar_atomico(&caminho, bytes).map_err(|e| ErroAprendizado::do_nucleo(&caminho, e))?;
        }
        Ok(hash)
    }

    /// Lê um blob pelo hash.
    pub fn ler_blob(&self, hash: &str) -> Resultado<Vec<u8>> {
        if !hash_valido(hash) {
            return Err(ErroAprendizado::Invalido(format!("hash inválido: {hash}")));
        }
        let caminho = self.caminho_blob(hash);
        fs::read(&caminho).map_err(ErroAprendizado::arquivo(&caminho))
    }

    fn blob_opcional(&self, hash: Option<&str>) -> Resultado<Option<Vec<u8>>> {
        hash.map(|h| self.ler_blob(h)).transpose()
    }

    /// Registra uma mutação já aplicada, guardando os estados antes e depois.
    pub fn registrar(
        &self,
        nova: NovaMutacao,
        antes: Option<&[u8]>,
        depois: Option<&[u8]>,
    ) -> Resultado<EntradaMutacao> {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        self.registrar_sem_trava(nova, antes, depois, None, None)
    }

    fn registrar_sem_trava(
        &self,
        nova: NovaMutacao,
        antes: Option<&[u8]>,
        depois: Option<&[u8]>,
        desfaz: Option<String>,
        captura: Option<String>,
    ) -> Resultado<EntradaMutacao> {
        let hash_antes = antes.map(|b| self.guardar_blob(b)).transpose()?;
        let hash_depois = depois.map(|b| self.guardar_blob(b)).transpose()?;
        let entrada = EntradaMutacao {
            id: uuid::Uuid::new_v4().to_string(),
            momento: chrono::Utc::now().to_rfc3339(),
            origem: nova.origem,
            tipo_alvo: nova.tipo_alvo,
            alvo: nova.alvo,
            acao: nova.acao,
            resumo: nova.resumo,
            rodada: nova.rodada,
            hash_antes,
            hash_depois,
            desfaz,
            captura,
        };
        self.acrescentar(&entrada)?;
        Ok(entrada)
    }

    fn acrescentar(&self, entrada: &EntradaMutacao) -> Resultado<()> {
        garantir_pasta(&self.pasta).map_err(|e| ErroAprendizado::do_nucleo(&self.pasta, e))?;
        let caminho = self.pasta.join(ARQUIVO_REGISTRO);
        let mut linha = serde_json::to_string(entrada)
            .map_err(|e| ErroAprendizado::Invalido(format!("entrada inválida: {e}")))?;
        linha.push('\n');
        let mut arquivo = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(&caminho)
            .map_err(ErroAprendizado::arquivo(&caminho))?;
        // Uma linha cortada no fim (queda de energia) não pode grudar na entrada nova.
        if termina_sem_quebra(&mut arquivo).map_err(ErroAprendizado::arquivo(&caminho))? {
            linha.insert(0, '\n');
        }
        arquivo
            .write_all(linha.as_bytes())
            .and_then(|_| arquivo.sync_data())
            .map_err(ErroAprendizado::arquivo(&caminho))
    }

    /// Todas as entradas, da mais antiga para a mais nova. Linhas inválidas são puladas.
    pub fn listar(&self) -> Resultado<Vec<EntradaMutacao>> {
        let caminho = self.pasta.join(ARQUIVO_REGISTRO);
        let texto = match fs::read_to_string(&caminho) {
            Ok(texto) => texto,
            Err(erro) if erro.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(erro) => return Err(ErroAprendizado::arquivo(&caminho)(erro)),
        };
        Ok(texto
            .lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect())
    }

    /// Entrada pelo id.
    pub fn obter(&self, id: &str) -> Resultado<Option<EntradaMutacao>> {
        Ok(self.listar()?.into_iter().find(|e| e.id == id))
    }

    /// Ids das entradas que já foram desfeitas (apontadas por uma entrada `rollback`).
    pub fn desfeitas(&self) -> Resultado<std::collections::HashSet<String>> {
        Ok(self
            .listar()?
            .into_iter()
            .filter_map(|e| e.desfaz)
            .collect())
    }

    /// Entradas de uma rodada que ainda podem ser desfeitas (sem `rollback` e ainda não
    /// desfeitas), da mais nova para a mais antiga: a ordem certa do desfazer por rodada.
    pub fn pendentes_da_rodada(&self, rodada: &str) -> Resultado<Vec<EntradaMutacao>> {
        let todas = self.listar()?;
        let desfeitas: std::collections::HashSet<&str> =
            todas.iter().filter_map(|e| e.desfaz.as_deref()).collect();
        let mut lista: Vec<EntradaMutacao> = todas
            .iter()
            .filter(|e| e.rodada.as_deref() == Some(rodada))
            .filter(|e| e.acao != ACAO_ROLLBACK && !desfeitas.contains(e.id.as_str()))
            .cloned()
            .collect();
        lista.reverse();
        Ok(lista)
    }

    /// Desfaz a entrada `id` no arquivo `caminho_alvo`, com captura de segurança prévia do estado
    /// atual, e registra a entrada `rollback`. O chamador resolve o caminho a partir de
    /// `entrada.alvo` e escolhe o reversor pelo `tipo_alvo`.
    pub fn desfazer(
        &self,
        id: &str,
        caminho_alvo: &Path,
        reversor: &dyn Reversor,
        origem: &str,
    ) -> Resultado<ResultadoDesfazer> {
        self.desfazer_em(id, &AlvoArquivo(caminho_alvo), reversor, origem)
    }

    /// Como [`RegistroMutacoes::desfazer`], com a leitura e a gravação do alvo pelo
    /// [`AlvoDesfazer`] (AIE-251: o pacote inteiro de uma skill, arquivado ou restaurado).
    pub fn desfazer_em(
        &self,
        id: &str,
        alvo: &dyn AlvoDesfazer,
        reversor: &dyn Reversor,
        origem: &str,
    ) -> Resultado<ResultadoDesfazer> {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let entrada = self
            .listar()?
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| {
                ErroAprendizado::Invalido(format!("mutação {id} não está no registro"))
            })?;
        let antes = self.blob_opcional(entrada.hash_antes.as_deref())?;
        let depois = self.blob_opcional(entrada.hash_depois.as_deref())?;
        let atual = alvo.ler()?;

        // Captura de segurança antes de qualquer gravação.
        let captura = atual.as_deref().map(|b| self.guardar_blob(b)).transpose()?;

        let reversao = reversor
            .reverter(antes.as_deref(), depois.as_deref(), atual.as_deref())
            .map_err(ErroAprendizado::Invalido)?;
        if reversao.conteudo == atual {
            let motivo = if reversao.conflitos.is_empty() {
                "o alvo já não tem esta mutação".to_string()
            } else {
                reversao.conflitos.join("; ")
            };
            return Err(ErroAprendizado::Invalido(format!(
                "nada a desfazer: {motivo}"
            )));
        }
        alvo.gravar(reversao.conteudo.as_deref())?;
        let nova = NovaMutacao {
            origem: origem.to_string(),
            tipo_alvo: entrada.tipo_alvo.clone(),
            alvo: entrada.alvo.clone(),
            acao: ACAO_ROLLBACK.to_string(),
            resumo: format!("desfaz: {}", entrada.resumo),
            rodada: None,
        };
        let registrada = self.registrar_sem_trava(
            nova,
            atual.as_deref(),
            reversao.conteudo.as_deref(),
            Some(entrada.id.clone()),
            captura,
        )?;
        Ok(ResultadoDesfazer {
            entrada: registrada,
            conflitos: reversao.conflitos,
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn nova(acao: &str) -> NovaMutacao {
        NovaMutacao {
            origem: "teste".into(),
            tipo_alvo: "arquivo".into(),
            alvo: "a.md".into(),
            acao: acao.into(),
            resumo: acao.into(),
            rodada: None,
        }
    }

    #[test]
    fn blobs_sao_deduplicados_por_hash() {
        let dir = tempfile::tempdir().unwrap();
        let reg = RegistroMutacoes::abrir(dir.path());
        let a = reg.guardar_blob(b"mesmo").unwrap();
        let b = reg.guardar_blob(b"mesmo").unwrap();
        assert_eq!(a, b);
        let pasta = dir.path().join(PASTA_BLOBS).join(&a[..2]);
        assert_eq!(fs::read_dir(pasta).unwrap().count(), 1);
        assert_eq!(reg.ler_blob(&a).unwrap(), b"mesmo");
        assert!(reg.ler_blob("../fora").is_err());
    }

    #[test]
    fn registro_so_acrescenta_e_pula_linha_cortada() {
        let dir = tempfile::tempdir().unwrap();
        let reg = RegistroMutacoes::abrir(dir.path());
        reg.registrar(nova("add"), None, Some(b"x")).unwrap();
        let mut arq = OpenOptions::new()
            .append(true)
            .open(dir.path().join(ARQUIVO_REGISTRO))
            .unwrap();
        arq.write_all(b"{\"id\": \"cortad").unwrap();
        reg.registrar(nova("patch"), Some(b"x"), Some(b"y"))
            .unwrap();
        let acoes: Vec<String> = reg.listar().unwrap().into_iter().map(|e| e.acao).collect();
        assert_eq!(acoes, vec!["add", "patch"]);
    }

    #[test]
    fn desfazer_arquivo_inteiro_com_captura() {
        let dir = tempfile::tempdir().unwrap();
        let reg = RegistroMutacoes::abrir(dir.path().join("reg"));
        let alvo = dir.path().join("a.md");
        fs::write(&alvo, b"novo").unwrap();
        let entrada = reg
            .registrar(nova("patch"), Some(b"velho"), Some(b"novo"))
            .unwrap();

        let r = reg
            .desfazer(&entrada.id, &alvo, &ReversorArquivoInteiro, "usuario")
            .unwrap();
        assert_eq!(fs::read(&alvo).unwrap(), b"velho");
        assert_eq!(r.entrada.desfaz.as_deref(), Some(entrada.id.as_str()));
        assert_eq!(r.entrada.captura, Some(hash_de(b"novo")));
        assert_eq!(reg.listar().unwrap().len(), 2);

        // Desfazer de novo a mesma entrada não tem o que fazer.
        assert!(reg
            .desfazer(&entrada.id, &alvo, &ReversorArquivoInteiro, "usuario")
            .is_err());
    }

    #[test]
    fn pendentes_da_rodada_pulam_as_desfeitas_e_vem_da_mais_nova() {
        let dir = tempfile::tempdir().unwrap();
        let reg = RegistroMutacoes::abrir(dir.path().join("reg"));
        let alvo = dir.path().join("a.md");
        let na_rodada = |acao: &str| NovaMutacao {
            rodada: Some("r1".into()),
            ..nova(acao)
        };
        let a = reg.registrar(na_rodada("add"), None, Some(b"1")).unwrap();
        let b = reg
            .registrar(na_rodada("patch"), Some(b"1"), Some(b"2"))
            .unwrap();
        reg.registrar(nova("fora"), None, Some(b"3")).unwrap();
        fs::write(&alvo, b"2").unwrap();
        let ids: Vec<String> = reg
            .pendentes_da_rodada("r1")
            .unwrap()
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(ids, vec![b.id.clone(), a.id.clone()]);
        reg.desfazer(&b.id, &alvo, &ReversorArquivoInteiro, "usuario")
            .unwrap();
        let ids: Vec<String> = reg
            .pendentes_da_rodada("r1")
            .unwrap()
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(ids, vec![a.id]);
        assert!(reg.desfeitas().unwrap().contains(&b.id));
    }

    #[test]
    fn desfazer_criacao_remove_o_arquivo() {
        let dir = tempfile::tempdir().unwrap();
        let reg = RegistroMutacoes::abrir(dir.path().join("reg"));
        let alvo = dir.path().join("a.md");
        fs::write(&alvo, b"criado").unwrap();
        let entrada = reg.registrar(nova("add"), None, Some(b"criado")).unwrap();
        reg.desfazer(&entrada.id, &alvo, &ReversorArquivoInteiro, "usuario")
            .unwrap();
        assert!(!alvo.exists());
    }
}
