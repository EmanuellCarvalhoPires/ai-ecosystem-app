//! Cofre de segredos cifrado em disco (segredos.enc).
//!
//! Guarda a chave de dados (DEK) cifrada duas vezes:
//! - Pela chave derivada da senha do app (`dek_senha`);
//! - Pela chave derivada do código de recuperação (`recuperacao`).
//!
//! O conteúdo dos segredos e Values (`dados`) é cifrado pela DEK usando ChaCha20-Poly1305.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::cripto::{
    bytes_aleatorios, cifrar_bytes, decifrar_bytes, derivar_chave, Chave,
};
use ai_ecosystem_core::pastas::gravar_atomico;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::agrupamentos::{
    tipos_predefinidos, validar_campo_json, validar_chaves_sem_duplicidade, validar_definicao_tipo,
    Agrupamento, AlteracaoAgrupamento, CampoAgrupamento, DefinicaoTipo, NovoAgrupamento,
    NovoTipoAgrupamento,
};
use crate::erros::{ErroSegredos, ResultadoSegredos};
use crate::modelo::{
    validar_nome, AlteracaoSegredo, AlteracaoValor, ConteudoCofre, NovoSegredo, NovoValor, Segredo,
    TipoSegredo, Valor, ValorSecreto,
};
use crate::ARQUIVO_SEGREDOS;

const FORMATO_VAULT: &str = "ai-ecosystem-segredos";
const VERSAO_VAULT: u32 = 1;

const AAD_DADOS: &[u8] = b"ai-ecosystem-segredos:1:dados";
const AAD_DEK_SENHA: &[u8] = b"ai-ecosystem-segredos:1:dek-senha";
const AAD_DEK_RECUPERACAO: &[u8] = b"ai-ecosystem-segredos:1:dek-recuperacao";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BlocoCifrado {
    nonce: String,
    cifrado: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BlocoRecuperacao {
    sal: String,
    nonce: String,
    cifrado: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Envelope {
    formato: String,
    versao: u32,
    dek_senha: BlocoCifrado,
    recuperacao: BlocoRecuperacao,
    dados: BlocoCifrado,
}

/// Gera um código de recuperação aleatório de 16 bytes em hex maiúsculo,
/// agrupado em 8 blocos de 4 caracteres separados por hífen (ex: ABCD-1234-...).
pub fn gerar_codigo() -> Zeroizing<String> {
    let bytes = bytes_aleatorios(16);
    let hex_str = hex::encode_upper(bytes);
    let chunks: Vec<&str> = (0..8).map(|i| &hex_str[i * 4..(i + 1) * 4]).collect();
    Zeroizing::new(chunks.join("-"))
}

/// Normaliza um código de recuperação digitado: mantém apenas caracteres hexadecimais,
/// converte para maiúsculas e exige exatamente 32 caracteres (16 bytes).
pub fn normalizar_codigo(codigo: &str) -> Option<Zeroizing<String>> {
    let limpo: String = codigo
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if limpo.len() == 32 {
        Some(Zeroizing::new(limpo))
    } else {
        None
    }
}

/// Gerenciador do cofre de segredos cifrado em disco.
pub struct CofreArquivo {
    caminho: PathBuf,
    dek: Chave,
    conteudo: ConteudoCofre,
    envelope: Envelope,
}

impl fmt::Debug for CofreArquivo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CofreArquivo")
            .field("caminho", &self.caminho)
            .field("segredos", &self.conteudo.segredos.len())
            .field("valores", &self.conteudo.valores.len())
            .field("agrupamentos", &self.conteudo.agrupamentos.len())
            .field("tipos_agrupamento", &self.conteudo.tipos_agrupamento.len())
            .finish()
    }
}

impl CofreArquivo {
    /// Caminho padrão do arquivo `segredos.enc` dentro da pasta de dados informada.
    pub fn caminho_padrao(pasta_dados: &Path) -> PathBuf {
        pasta_dados.join(ARQUIVO_SEGREDOS)
    }

    /// Verifica se o arquivo do cofre existe na pasta de dados informada.
    pub fn existe(pasta_dados: &Path) -> bool {
        Self::caminho_padrao(pasta_dados).is_file()
    }

    /// Cria um novo cofre de segredos vazio, retornando o cofre aberto e o código de recuperação.
    pub fn criar(
        pasta_dados: &Path,
        chave_app: &Chave,
    ) -> ResultadoSegredos<(CofreArquivo, Zeroizing<String>)> {
        let caminho = Self::caminho_padrao(pasta_dados);
        if caminho.exists() {
            return Err(ErroSegredos::Arquivo(
                "O cofre de segredos já existe.".to_string(),
            ));
        }

        let dek = Chave::aleatoria();
        let codigo = gerar_codigo();
        let codigo_norm = normalizar_codigo(&codigo).expect("código gerado válido");

        // Cifra a DEK com a chave do app
        let (nonce_senha, cifrado_senha) =
            cifrar_bytes(chave_app, dek.bytes(), AAD_DEK_SENHA).map_err(ErroSegredos::from)?;

        // Cifra a DEK com o código de recuperação e sal aleatório de 16 bytes
        let sal_rec = bytes_aleatorios(16);
        let chave_rec = derivar_chave(&codigo_norm, &sal_rec).map_err(ErroSegredos::from)?;
        let (nonce_rec, cifrado_rec) = cifrar_bytes(&chave_rec, dek.bytes(), AAD_DEK_RECUPERACAO)
            .map_err(ErroSegredos::from)?;

        let conteudo = ConteudoCofre::default();
        let dados_bytes = Zeroizing::new(
            serde_json::to_vec(&conteudo).map_err(|e| ErroSegredos::Formato(e.to_string()))?,
        );
        let (nonce_dados, cifrado_dados) =
            cifrar_bytes(&dek, &dados_bytes, AAD_DADOS).map_err(ErroSegredos::from)?;

        let envelope = Envelope {
            formato: FORMATO_VAULT.to_string(),
            versao: VERSAO_VAULT,
            dek_senha: BlocoCifrado {
                nonce: hex::encode(nonce_senha),
                cifrado: hex::encode(cifrado_senha),
            },
            recuperacao: BlocoRecuperacao {
                sal: hex::encode(sal_rec),
                nonce: hex::encode(nonce_rec),
                cifrado: hex::encode(cifrado_rec),
            },
            dados: BlocoCifrado {
                nonce: hex::encode(nonce_dados),
                cifrado: hex::encode(cifrado_dados),
            },
        };

        let json_bytes = serde_json::to_vec_pretty(&envelope)
            .map_err(|e| ErroSegredos::Formato(e.to_string()))?;
        gravar_atomico(&caminho, &json_bytes).map_err(ErroSegredos::from)?;

        Ok((
            CofreArquivo {
                caminho,
                dek,
                conteudo,
                envelope,
            },
            codigo,
        ))
    }

    /// Abre o cofre usando a chave do app.
    pub fn abrir(pasta_dados: &Path, chave_app: &Chave) -> ResultadoSegredos<CofreArquivo> {
        let caminho = Self::caminho_padrao(pasta_dados);
        if !caminho.exists() {
            return Err(ErroSegredos::Arquivo(
                "Arquivo de segredos não encontrado.".to_string(),
            ));
        }

        let bytes = fs::read(&caminho).map_err(|e| ErroSegredos::Arquivo(e.to_string()))?;
        let envelope: Envelope =
            serde_json::from_slice(&bytes).map_err(|e| ErroSegredos::Formato(e.to_string()))?;

        if envelope.formato != FORMATO_VAULT || envelope.versao != VERSAO_VAULT {
            return Err(ErroSegredos::Formato(
                "Formato ou versão do arquivo de segredos incompatível.".to_string(),
            ));
        }

        let nonce_senha = hex::decode(&envelope.dek_senha.nonce)
            .map_err(|e| ErroSegredos::Formato(e.to_string()))?;
        let cifrado_senha = hex::decode(&envelope.dek_senha.cifrado)
            .map_err(|e| ErroSegredos::Formato(e.to_string()))?;

        let dek_bytes = decifrar_bytes(chave_app, &nonce_senha, &cifrado_senha, AAD_DEK_SENHA)
            .map_err(|_| ErroSegredos::SenhaNaoAbre)?;

        if dek_bytes.len() != 32 {
            return Err(ErroSegredos::SenhaNaoAbre);
        }

        let mut dek_arr = [0u8; 32];
        dek_arr.copy_from_slice(&dek_bytes);
        let dek = Chave::de_bytes(dek_arr);
        dek_arr.zeroize();

        let conteudo = Self::decifrar_conteudo(&dek, &envelope.dados)?;

        Ok(CofreArquivo {
            caminho,
            dek,
            conteudo,
            envelope,
        })
    }

    /// Abre o cofre usando o código de recuperação.
    pub fn abrir_com_codigo(pasta_dados: &Path, codigo: &str) -> ResultadoSegredos<CofreArquivo> {
        let caminho = Self::caminho_padrao(pasta_dados);
        if !caminho.exists() {
            return Err(ErroSegredos::Arquivo(
                "Arquivo de segredos não encontrado.".to_string(),
            ));
        }

        let codigo_norm = normalizar_codigo(codigo).ok_or(ErroSegredos::CodigoInvalido)?;

        let bytes = fs::read(&caminho).map_err(|e| ErroSegredos::Arquivo(e.to_string()))?;
        let envelope: Envelope =
            serde_json::from_slice(&bytes).map_err(|e| ErroSegredos::Formato(e.to_string()))?;

        if envelope.formato != FORMATO_VAULT || envelope.versao != VERSAO_VAULT {
            return Err(ErroSegredos::Formato(
                "Formato ou versão do arquivo de segredos incompatível.".to_string(),
            ));
        }

        let sal =
            hex::decode(&envelope.recuperacao.sal).map_err(|_| ErroSegredos::CodigoInvalido)?;
        let nonce =
            hex::decode(&envelope.recuperacao.nonce).map_err(|_| ErroSegredos::CodigoInvalido)?;
        let cifrado =
            hex::decode(&envelope.recuperacao.cifrado).map_err(|_| ErroSegredos::CodigoInvalido)?;

        let chave_rec =
            derivar_chave(&codigo_norm, &sal).map_err(|_| ErroSegredos::CodigoInvalido)?;
        let dek_bytes = decifrar_bytes(&chave_rec, &nonce, &cifrado, AAD_DEK_RECUPERACAO)
            .map_err(|_| ErroSegredos::CodigoInvalido)?;

        if dek_bytes.len() != 32 {
            return Err(ErroSegredos::CodigoInvalido);
        }

        let mut dek_arr = [0u8; 32];
        dek_arr.copy_from_slice(&dek_bytes);
        let dek = Chave::de_bytes(dek_arr);
        dek_arr.zeroize();

        let conteudo = Self::decifrar_conteudo(&dek, &envelope.dados)?;

        Ok(CofreArquivo {
            caminho,
            dek,
            conteudo,
            envelope,
        })
    }

    /// Recifra a DEK para uma nova chave do app e salva o envelope no disco.
    pub fn recifrar_para(&mut self, nova_chave_app: &Chave) -> ResultadoSegredos<()> {
        let (nonce, cifrado) = cifrar_bytes(nova_chave_app, self.dek.bytes(), AAD_DEK_SENHA)
            .map_err(ErroSegredos::from)?;
        self.envelope.dek_senha = BlocoCifrado {
            nonce: hex::encode(nonce),
            cifrado: hex::encode(cifrado),
        };

        let json_bytes = serde_json::to_vec_pretty(&self.envelope)
            .map_err(|e| ErroSegredos::Formato(e.to_string()))?;
        gravar_atomico(&self.caminho, &json_bytes).map_err(ErroSegredos::from)?;
        Ok(())
    }

    /// Gera um novo código de recuperação, recifra a DEK com novo sal e salva no disco.
    pub fn novo_codigo(&mut self) -> ResultadoSegredos<Zeroizing<String>> {
        let codigo = gerar_codigo();
        let codigo_norm = normalizar_codigo(&codigo).expect("código gerado válido");

        let sal_rec = bytes_aleatorios(16);
        let chave_rec = derivar_chave(&codigo_norm, &sal_rec).map_err(ErroSegredos::from)?;
        let (nonce_rec, cifrado_rec) =
            cifrar_bytes(&chave_rec, self.dek.bytes(), AAD_DEK_RECUPERACAO)
                .map_err(ErroSegredos::from)?;

        self.envelope.recuperacao = BlocoRecuperacao {
            sal: hex::encode(sal_rec),
            nonce: hex::encode(nonce_rec),
            cifrado: hex::encode(cifrado_rec),
        };

        let json_bytes = serde_json::to_vec_pretty(&self.envelope)
            .map_err(|e| ErroSegredos::Formato(e.to_string()))?;
        gravar_atomico(&self.caminho, &json_bytes).map_err(ErroSegredos::from)?;
        Ok(codigo)
    }

    /// Cifra os dados atuais com um novo nonce e salva o envelope atomicamente.
    fn salvar(&mut self) -> ResultadoSegredos<()> {
        let dados_bytes = Zeroizing::new(
            serde_json::to_vec(&self.conteudo).map_err(|e| ErroSegredos::Formato(e.to_string()))?,
        );
        let (nonce, cifrado) =
            cifrar_bytes(&self.dek, &dados_bytes, AAD_DADOS).map_err(ErroSegredos::from)?;

        self.envelope.dados = BlocoCifrado {
            nonce: hex::encode(nonce),
            cifrado: hex::encode(cifrado),
        };

        let json_bytes = serde_json::to_vec_pretty(&self.envelope)
            .map_err(|e| ErroSegredos::Formato(e.to_string()))?;
        gravar_atomico(&self.caminho, &json_bytes).map_err(ErroSegredos::from)?;
        Ok(())
    }

    fn decifrar_conteudo(dek: &Chave, bloco: &BlocoCifrado) -> ResultadoSegredos<ConteudoCofre> {
        let nonce = hex::decode(&bloco.nonce).map_err(|e| ErroSegredos::Formato(e.to_string()))?;
        let cifrado =
            hex::decode(&bloco.cifrado).map_err(|e| ErroSegredos::Formato(e.to_string()))?;

        let aberto = decifrar_bytes(dek, &nonce, &cifrado, AAD_DADOS)
            .map_err(|e| ErroSegredos::Formato(format!("falha ao decifrar dados do cofre: {e}")))?;

        let conteudo: ConteudoCofre = serde_json::from_slice(&aberto)
            .map_err(|e| ErroSegredos::Formato(format!("dados corrompidos: {e}")))?;
        Ok(conteudo)
    }

    // ---------- CRUD / Leitura ----------

    /// Lista todos os segredos armazenados.
    pub fn segredos(&self) -> &[Segredo] {
        &self.conteudo.segredos
    }

    /// Lista todos os Values armazenados.
    pub fn valores(&self) -> &[Valor] {
        &self.conteudo.valores
    }

    /// Lista todos os agrupamentos armazenados.
    pub fn agrupamentos(&self) -> &[Agrupamento] {
        &self.conteudo.agrupamentos
    }

    /// Lista apenas os tipos personalizados de agrupamento armazenados no cofre.
    pub fn tipos_personalizados(&self) -> &[DefinicaoTipo] {
        &self.conteudo.tipos_agrupamento
    }

    /// Lista todos os tipos de agrupamento (predefinidos seguidos dos personalizados).
    pub fn listar_todos_tipos(&self) -> Vec<DefinicaoTipo> {
        let mut tipos = tipos_predefinidos();
        tipos.extend(self.conteudo.tipos_agrupamento.iter().cloned());
        tipos
    }

    /// Busca um agrupamento pelo identificador exato.
    pub fn agrupamento(&self, id: &str) -> Option<&Agrupamento> {
        self.conteudo.agrupamentos.iter().find(|a| a.id == id)
    }

    /// Busca um tipo de agrupamento (predefinido ou personalizado) pelo identificador exato.
    pub fn tipo_agrupamento(&self, id: &str) -> Option<DefinicaoTipo> {
        self.listar_todos_tipos().into_iter().find(|t| t.id == id)
    }

    /// Busca um segredo pelo nome exato.
    pub fn segredo(&self, nome: &str) -> Option<&Segredo> {
        self.conteudo.segredos.iter().find(|s| s.nome == nome)
    }

    /// Busca um Value pelo nome exato.
    pub fn valor(&self, nome: &str) -> Option<&Valor> {
        self.conteudo.valores.iter().find(|v| v.nome == nome)
    }

    /// Verifica se o nome já existe no namespace compartilhado de segredos e Values.
    pub fn nome_existe(&self, nome: &str) -> bool {
        self.conteudo.segredos.iter().any(|s| s.nome == nome)
            || self.conteudo.valores.iter().any(|v| v.nome == nome)
    }

    // ---------- CRUD / Escrita ----------

    /// Adiciona um novo segredo ao cofre.
    pub fn adicionar_segredo(&mut self, novo: NovoSegredo) -> ResultadoSegredos<Segredo> {
        validar_nome(&novo.nome)?;

        if self.nome_existe(&novo.nome) {
            return Err(ErroSegredos::NomeRepetido(novo.nome));
        }

        if novo.tipo == TipoSegredo::Basic
            && novo
                .usuario
                .as_deref()
                .map(|u| u.trim().is_empty())
                .unwrap_or(true)
        {
            return Err(ErroSegredos::UsuarioObrigatorio(novo.nome));
        }

        let id = hex::encode(bytes_aleatorios(12));
        let agora = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

        let segredo = Segredo {
            id,
            nome: novo.nome,
            tipo: novo.tipo,
            usuario: novo.usuario.map(ValorSecreto::novo),
            valor: novo.valor,
            descricao: novo.descricao,
            hosts_permitidos: novo.hosts_permitidos,
            qualquer_host: novo.qualquer_host,
            acesso_total: novo.acesso_total,
            http_localhost: novo.http_localhost,
            posicao_url: novo.posicao_url,
            posicao_corpo: novo.posicao_corpo,
            aprovacao: novo.aprovacao,
            criado_em: agora.clone(),
            atualizado_em: agora,
            usado_em: None,
        };

        self.conteudo.segredos.push(segredo.clone());
        self.salvar()?;
        Ok(segredo)
    }

    /// Atualiza campos de um segredo existente.
    ///
    /// Campos ausentes (`None`) mantêm o valor atual no cofre. Se nenhuma alteração
    /// real for aplicada, retorna o registro atual sem atualizar `atualizado_em` nem
    /// regravar o arquivo cifrado em disco.
    pub fn atualizar_segredo(
        &mut self,
        nome: &str,
        alteracao: AlteracaoSegredo,
    ) -> ResultadoSegredos<Segredo> {
        let idx = self
            .conteudo
            .segredos
            .iter()
            .position(|s| s.nome == nome)
            .ok_or_else(|| ErroSegredos::NaoEncontrado(nome.to_string()))?;

        let mut candidato = self.conteudo.segredos[idx].clone();
        let mut alterou = false;

        if let Some(tipo) = alteracao.tipo {
            if candidato.tipo != tipo {
                candidato.tipo = tipo;
                alterou = true;
            }
        }
        if let Some(usuario) = alteracao.usuario {
            let mudou = candidato
                .usuario
                .as_ref()
                .map(|u| u.expor() != usuario.expor())
                .unwrap_or(true);
            if mudou {
                candidato.usuario = Some(usuario);
                alterou = true;
            }
        }
        if let Some(valor) = alteracao.valor {
            if candidato.valor.expor() != valor.expor() {
                candidato.valor = valor;
                alterou = true;
            }
        }
        if let Some(descricao) = alteracao.descricao {
            if candidato.descricao != descricao {
                candidato.descricao = descricao;
                alterou = true;
            }
        }
        if let Some(hosts) = alteracao.hosts_permitidos {
            if candidato.hosts_permitidos != hosts {
                candidato.hosts_permitidos = hosts;
                alterou = true;
            }
        }
        if let Some(qualquer_host) = alteracao.qualquer_host {
            if candidato.qualquer_host != qualquer_host {
                candidato.qualquer_host = qualquer_host;
                alterou = true;
            }
        }
        if let Some(acesso_total) = alteracao.acesso_total {
            if candidato.acesso_total != acesso_total {
                candidato.acesso_total = acesso_total;
                alterou = true;
            }
        }
        if let Some(http_localhost) = alteracao.http_localhost {
            if candidato.http_localhost != http_localhost {
                candidato.http_localhost = http_localhost;
                alterou = true;
            }
        }
        if let Some(posicao_url) = alteracao.posicao_url {
            if candidato.posicao_url != posicao_url {
                candidato.posicao_url = posicao_url;
                alterou = true;
            }
        }
        if let Some(posicao_corpo) = alteracao.posicao_corpo {
            if candidato.posicao_corpo != posicao_corpo {
                candidato.posicao_corpo = posicao_corpo;
                alterou = true;
            }
        }
        if let Some(aprovacao) = alteracao.aprovacao {
            if candidato.aprovacao != aprovacao {
                candidato.aprovacao = aprovacao;
                alterou = true;
            }
        }

        if candidato.tipo == TipoSegredo::Basic
            && candidato
                .usuario
                .as_ref()
                .map(|u| u.expor().trim().is_empty())
                .unwrap_or(true)
        {
            return Err(ErroSegredos::UsuarioObrigatorio(candidato.nome.clone()));
        }

        if !alterou {
            return Ok(self.conteudo.segredos[idx].clone());
        }

        let agora = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        candidato.atualizado_em = agora;
        self.conteudo.segredos[idx] = candidato.clone();
        self.salvar()?;
        Ok(candidato)
    }

    /// Remove um segredo pelo nome. Retorna `true` se removeu, `false` se não encontrou.
    pub fn remover_segredo(&mut self, nome: &str) -> ResultadoSegredos<bool> {
        if let Some(pos) = self.conteudo.segredos.iter().position(|s| s.nome == nome) {
            self.conteudo.segredos.remove(pos);
            self.salvar()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Adiciona um novo Value ao cofre.
    pub fn adicionar_valor(
        &mut self,
        novo: NovoValor,
        criado_por: Option<String>,
    ) -> ResultadoSegredos<Valor> {
        validar_nome(&novo.nome)?;

        if self.nome_existe(&novo.nome) {
            return Err(ErroSegredos::NomeRepetido(novo.nome));
        }

        let id = hex::encode(bytes_aleatorios(12));
        let agora = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

        let valor = Valor {
            id,
            nome: novo.nome,
            tipo: novo.tipo,
            valor: novo.valor,
            descricao: novo.descricao,
            hosts_permitidos: novo.hosts_permitidos,
            criado_por,
            criado_em: agora.clone(),
            atualizado_em: agora,
            usado_em: None,
        };

        self.conteudo.valores.push(valor.clone());
        self.salvar()?;
        Ok(valor)
    }

    /// Atualiza campos de um Value existente.
    pub fn atualizar_valor(
        &mut self,
        nome: &str,
        alteracao: AlteracaoValor,
    ) -> ResultadoSegredos<Valor> {
        let idx = self
            .conteudo
            .valores
            .iter()
            .position(|v| v.nome == nome)
            .ok_or_else(|| ErroSegredos::NaoEncontrado(nome.to_string()))?;

        if let Some(tipo) = alteracao.tipo {
            self.conteudo.valores[idx].tipo = tipo;
        }
        if let Some(valor) = alteracao.valor {
            self.conteudo.valores[idx].valor = valor;
        }
        if let Some(descricao) = alteracao.descricao {
            self.conteudo.valores[idx].descricao = descricao;
        }
        if let Some(hosts) = alteracao.hosts_permitidos {
            self.conteudo.valores[idx].hosts_permitidos = hosts;
        }

        let agora = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        self.conteudo.valores[idx].atualizado_em = agora;
        self.salvar()?;
        Ok(self.conteudo.valores[idx].clone())
    }

    /// Remove um Value pelo nome. Retorna `true` se removeu, `false` se não encontrou.
    pub fn remover_valor(&mut self, nome: &str) -> ResultadoSegredos<bool> {
        if let Some(pos) = self.conteudo.valores.iter().position(|v| v.nome == nome) {
            self.conteudo.valores.remove(pos);
            self.salvar()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Atualiza o campo `usado_em` para todos os segredos e Values cujo nome esteja na lista.
    pub fn marcar_uso(&mut self, nomes: &[String]) -> ResultadoSegredos<()> {
        if nomes.is_empty() {
            return Ok(());
        }

        let agora = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let mut alterou = false;

        for s in &mut self.conteudo.segredos {
            if nomes.iter().any(|n| n == &s.nome) {
                s.usado_em = Some(agora.clone());
                alterou = true;
            }
        }

        for v in &mut self.conteudo.valores {
            if nomes.iter().any(|n| n == &v.nome) {
                v.usado_em = Some(agora.clone());
                alterou = true;
            }
        }

        if alterou {
            self.salvar()?;
        }
        Ok(())
    }

    /// Importa segredos e Values, ignorando aqueles cujo nome já exista no cofre.
    /// Retorna `(segredos_inseridos, valores_inseridos, nomes_ignorados)`.
    pub fn importar(
        &mut self,
        segredos: Vec<Segredo>,
        valores: Vec<Valor>,
    ) -> ResultadoSegredos<(usize, usize, Vec<String>)> {
        let mut segredos_importados = 0;
        let mut valores_importados = 0;
        let mut ignorados = Vec::new();

        for s in segredos {
            if self.nome_existe(&s.nome) {
                ignorados.push(s.nome);
            } else {
                self.conteudo.segredos.push(s);
                segredos_importados += 1;
            }
        }

        for v in valores {
            if self.nome_existe(&v.nome) {
                ignorados.push(v.nome);
            } else {
                self.conteudo.valores.push(v);
                valores_importados += 1;
            }
        }

        if segredos_importados > 0 || valores_importados > 0 {
            self.salvar()?;
        }

        Ok((segredos_importados, valores_importados, ignorados))
    }

    // ---------- Agrupamentos e Tipos ----------

    /// Cria um novo tipo personalizado de agrupamento e persiste no cofre cifrado.
    pub fn criar_tipo_agrupamento(
        &mut self,
        novo: NovoTipoAgrupamento,
    ) -> ResultadoSegredos<DefinicaoTipo> {
        validar_definicao_tipo(&novo.id, &novo.nome, &novo.campos)?;

        let nome_trim = novo.nome.trim();
        if let Some(prot) = tipos_predefinidos()
            .into_iter()
            .find(|t| t.id.eq_ignore_ascii_case(&novo.id) || t.nome.eq_ignore_ascii_case(nome_trim))
        {
            return Err(ErroSegredos::TipoPredefinidoProtegido(prot.id));
        }

        if self
            .conteudo
            .tipos_agrupamento
            .iter()
            .any(|t| t.id.eq_ignore_ascii_case(&novo.id) || t.nome.eq_ignore_ascii_case(nome_trim))
        {
            return Err(ErroSegredos::TipoRepetido(novo.id));
        }

        let definicao = DefinicaoTipo {
            id: novo.id,
            nome: nome_trim.to_string(),
            descricao: novo.descricao,
            predefinido: false,
            campos: novo.campos,
        };

        self.conteudo.tipos_agrupamento.push(definicao.clone());
        self.salvar()?;
        Ok(definicao)
    }

    /// Remove um tipo personalizado pelo identificador.
    /// Retorna erro se o identificador pertencer a um tipo predefinido ou se houver agrupamentos usando o tipo.
    pub fn remover_tipo_agrupamento(&mut self, id: &str) -> ResultadoSegredos<bool> {
        if tipos_predefinidos()
            .iter()
            .any(|t| t.id.eq_ignore_ascii_case(id))
        {
            return Err(ErroSegredos::TipoPredefinidoProtegido(id.to_string()));
        }

        let em_uso = self
            .conteudo
            .agrupamentos
            .iter()
            .filter(|a| a.tipo_id.eq_ignore_ascii_case(id))
            .count();
        if em_uso > 0 {
            return Err(ErroSegredos::TipoEmUso {
                id: id.to_string(),
                em_uso,
            });
        }

        if let Some(pos) = self
            .conteudo
            .tipos_agrupamento
            .iter()
            .position(|t| t.id == id)
        {
            self.conteudo.tipos_agrupamento.remove(pos);
            self.salvar()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Cria um novo agrupamento no cofre e persiste no arquivo cifrado.
    pub fn criar_agrupamento(&mut self, novo: NovoAgrupamento) -> ResultadoSegredos<Agrupamento> {
        validar_nome(&novo.nome)?;

        if self
            .conteudo
            .agrupamentos
            .iter()
            .any(|a| a.nome.eq_ignore_ascii_case(&novo.nome))
        {
            return Err(ErroSegredos::AgrupamentoRepetido(novo.nome));
        }

        if self.tipo_agrupamento(&novo.tipo_id).is_none() {
            return Err(ErroSegredos::TipoNaoEncontrado(novo.tipo_id));
        }

        validar_chaves_sem_duplicidade(novo.campos.iter().map(|c| c.chave.as_str()))?;
        for c in &novo.campos {
            validar_campo_json(&c.chave, c.tipo_valor, &c.valor)?;
        }

        let campos = novo
            .campos
            .into_iter()
            .map(|c| CampoAgrupamento {
                chave: c.chave,
                rotulo: c.rotulo,
                tipo_valor: c.tipo_valor,
                sensibilidade: c.sensibilidade,
                valor: c.valor,
                descricao: c.descricao,
            })
            .collect();

        let id = hex::encode(bytes_aleatorios(12));
        let agora = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

        let agrupamento = Agrupamento {
            id,
            nome: novo.nome,
            tipo_id: novo.tipo_id,
            descricao: novo.descricao,
            campos,
            criado_em: agora.clone(),
            atualizado_em: agora,
        };

        self.conteudo.agrupamentos.push(agrupamento.clone());
        self.salvar()?;
        Ok(agrupamento)
    }

    /// Edita um agrupamento existente pelo identificador (`id`), preservando o `ValorSecreto`
    /// anterior quando `valor` vier `None` para uma chave já existente.
    pub fn editar_agrupamento(
        &mut self,
        id: &str,
        alteracao: AlteracaoAgrupamento,
    ) -> ResultadoSegredos<Agrupamento> {
        let idx = self
            .conteudo
            .agrupamentos
            .iter()
            .position(|a| a.id == id)
            .ok_or_else(|| ErroSegredos::AgrupamentoNaoEncontrado(id.to_string()))?;

        if let Some(ref novo_nome) = alteracao.nome {
            validar_nome(novo_nome)?;
            if self
                .conteudo
                .agrupamentos
                .iter()
                .enumerate()
                .any(|(i, a)| i != idx && a.nome.eq_ignore_ascii_case(novo_nome))
            {
                return Err(ErroSegredos::AgrupamentoRepetido(novo_nome.clone()));
            }
        }

        if let Some(ref novo_tipo_id) = alteracao.tipo_id {
            if self.tipo_agrupamento(novo_tipo_id).is_none() {
                return Err(ErroSegredos::TipoNaoEncontrado(novo_tipo_id.clone()));
            }
        }

        let campos_atualizados = if let Some(novos_campos) = alteracao.campos {
            validar_chaves_sem_duplicidade(novos_campos.iter().map(|c| c.chave.as_str()))?;
            let mut lista = Vec::with_capacity(novos_campos.len());
            for c in novos_campos {
                let valor = match c.valor {
                    Some(v) => v,
                    None => self.conteudo.agrupamentos[idx]
                        .campos
                        .iter()
                        .find(|ant| ant.chave.eq_ignore_ascii_case(&c.chave))
                        .map(|ant| ant.valor.clone())
                        .unwrap_or_else(|| ValorSecreto::novo("")),
                };
                validar_campo_json(&c.chave, c.tipo_valor, &valor)?;
                lista.push(CampoAgrupamento {
                    chave: c.chave,
                    rotulo: c.rotulo,
                    tipo_valor: c.tipo_valor,
                    sensibilidade: c.sensibilidade,
                    valor,
                    descricao: c.descricao,
                });
            }
            Some(lista)
        } else {
            None
        };

        if let Some(novo_nome) = alteracao.nome {
            self.conteudo.agrupamentos[idx].nome = novo_nome;
        }
        if let Some(novo_tipo_id) = alteracao.tipo_id {
            self.conteudo.agrupamentos[idx].tipo_id = novo_tipo_id;
        }
        if let Some(nova_descricao) = alteracao.descricao {
            self.conteudo.agrupamentos[idx].descricao = nova_descricao;
        }
        if let Some(campos) = campos_atualizados {
            self.conteudo.agrupamentos[idx].campos = campos;
        }

        let agora = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        self.conteudo.agrupamentos[idx].atualizado_em = agora;
        self.salvar()?;
        Ok(self.conteudo.agrupamentos[idx].clone())
    }

    /// Remove um agrupamento pelo identificador (`id`). Retorna `true` se removeu, `false` se não encontrou.
    pub fn remover_agrupamento(&mut self, id: &str) -> ResultadoSegredos<bool> {
        if let Some(pos) = self.conteudo.agrupamentos.iter().position(|a| a.id == id) {
            self.conteudo.agrupamentos.remove(pos);
            self.salvar()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

/// Abre o cofre pelo código de recuperação e recifra a DEK para a nova chave do app.
pub fn recuperar_com_codigo(
    pasta_dados: &Path,
    codigo: &str,
    nova_chave: &Chave,
) -> ResultadoSegredos<()> {
    let mut cofre = CofreArquivo::abrir_com_codigo(pasta_dados, codigo)?;
    cofre.recifrar_para(nova_chave)
}

#[cfg(test)]
mod testes {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn geracao_e_normalizacao_de_codigo() {
        let codigo = gerar_codigo();
        assert_eq!(codigo.len(), 39); // 32 hex + 7 hífens
        assert_eq!(codigo.matches('-').count(), 7);

        let norm = normalizar_codigo(&codigo).expect("código gerado normaliza");
        assert_eq!(norm.len(), 32);

        // Minúsculas e com espaços
        let com_minusculas = codigo.to_lowercase();
        let norm_min = normalizar_codigo(&com_minusculas).expect("minúsculas normalizam");
        assert_eq!(norm_min.as_str(), norm.as_str());

        // Comprimento incorreto
        assert!(normalizar_codigo("ABCD-1234").is_none());
        assert!(normalizar_codigo(&format!("{}-1234", codigo.as_str())).is_none());
    }

    #[test]
    fn ciclo_de_vida_cofre_arquivo() {
        let dir = tempdir().unwrap();
        let chave = Chave::de_bytes([42u8; 32]);

        assert!(!CofreArquivo::existe(dir.path()));

        // Criar
        let (mut cofre, codigo) = CofreArquivo::criar(dir.path(), &chave).unwrap();
        assert!(CofreArquivo::existe(dir.path()));
        assert_eq!(cofre.segredos().len(), 0);
        assert_eq!(cofre.valores().len(), 0);

        // Adicionar segredo
        let segredo = cofre
            .adicionar_segredo(NovoSegredo {
                nome: "API_KEY".to_string(),
                tipo: TipoSegredo::Token,
                usuario: None,
                valor: ValorSecreto::novo("segredo-xyz"),
                descricao: "minha api key".to_string(),
                hosts_permitidos: vec!["api.exemplo.com".to_string()],
                qualquer_host: false,
                acesso_total: false,
                http_localhost: false,
                posicao_url: false,
                posicao_corpo: false,
                aprovacao: crate::modelo::Aprovacao::Never,
            })
            .unwrap();

        assert_eq!(segredo.nome, "API_KEY");
        assert!(cofre.nome_existe("API_KEY"));
        assert!(!cofre.nome_existe("OUTRA"));

        // Reabrir com a mesma chave
        let cofre_reaberto = CofreArquivo::abrir(dir.path(), &chave).unwrap();
        assert_eq!(cofre_reaberto.segredos().len(), 1);
        let s = cofre_reaberto.segredo("API_KEY").unwrap();
        assert_eq!(s.valor.expor(), "segredo-xyz");

        // Abrir com chave errada falha
        let chave_errada = Chave::de_bytes([99u8; 32]);
        let err = CofreArquivo::abrir(dir.path(), &chave_errada).unwrap_err();
        assert!(matches!(err, ErroSegredos::SenhaNaoAbre));

        // Abrir com código de recuperação
        let cofre_codigo = CofreArquivo::abrir_com_codigo(dir.path(), &codigo).unwrap();
        assert_eq!(cofre_codigo.segredos().len(), 1);
        assert_eq!(
            cofre_codigo.segredo("API_KEY").unwrap().valor.expor(),
            "segredo-xyz"
        );

        // Código errado falha
        let err_cod =
            CofreArquivo::abrir_com_codigo(dir.path(), "ABCD-0000-0000-0000-0000-0000-0000-0000")
                .unwrap_err();
        assert!(matches!(err_cod, ErroSegredos::CodigoInvalido));

        // Recifrar para nova chave
        let nova_chave = Chave::de_bytes([77u8; 32]);
        cofre.recifrar_para(&nova_chave).unwrap();

        // Agora abre com a nova chave e falha com a antiga
        assert!(CofreArquivo::abrir(dir.path(), &nova_chave).is_ok());
        assert!(matches!(
            CofreArquivo::abrir(dir.path(), &chave).unwrap_err(),
            ErroSegredos::SenhaNaoAbre
        ));

        // Novo código de recuperação
        let novo_cod = cofre.novo_codigo().unwrap();
        assert!(CofreArquivo::abrir_com_codigo(dir.path(), &novo_cod).is_ok());
        assert!(matches!(
            CofreArquivo::abrir_com_codigo(dir.path(), &codigo).unwrap_err(),
            ErroSegredos::CodigoInvalido
        ));
    }

    #[test]
    fn editar_basic_preserva_usuario_e_salvar_sem_mudancas_nao_regrava() {
        let dir = tempdir().unwrap();
        let chave = Chave::de_bytes([55u8; 32]);
        let (mut cofre, _) = CofreArquivo::criar(dir.path(), &chave).unwrap();

        let criado = cofre
            .adicionar_segredo(NovoSegredo {
                nome: "CONTA_BASIC".to_string(),
                tipo: TipoSegredo::Basic,
                usuario: Some("usuario-sintetico-a".to_string()),
                valor: ValorSecreto::novo("segredo-sintetico-0001"),
                descricao: "Descrição inicial".to_string(),
                hosts_permitidos: vec!["api.exemplo.invalid".to_string()],
                qualquer_host: false,
                acesso_total: false,
                http_localhost: false,
                posicao_url: false,
                posicao_corpo: false,
                aprovacao: crate::modelo::Aprovacao::Never,
            })
            .unwrap();

        let bytes_iniciais = fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap();

        // 1. Alteração vazia não atualiza carimbo nem regrava o arquivo no disco.
        let sem_mudanca = cofre
            .atualizar_segredo("CONTA_BASIC", AlteracaoSegredo::default())
            .unwrap();
        assert_eq!(sem_mudanca.atualizado_em, criado.atualizado_em);
        assert_eq!(
            fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap(),
            bytes_iniciais
        );

        // 2. Enviar os mesmos metadados atuais (sem novo valor/usuário) também não grava.
        let mesmos_campos = cofre
            .atualizar_segredo(
                "CONTA_BASIC",
                AlteracaoSegredo {
                    tipo: Some(TipoSegredo::Basic),
                    usuario: None,
                    valor: None,
                    descricao: Some("Descrição inicial".to_string()),
                    hosts_permitidos: Some(vec!["api.exemplo.invalid".to_string()]),
                    qualquer_host: Some(false),
                    acesso_total: Some(false),
                    http_localhost: Some(false),
                    posicao_url: Some(false),
                    posicao_corpo: Some(false),
                    aprovacao: Some(crate::modelo::Aprovacao::Never),
                },
            )
            .unwrap();
        assert_eq!(mesmos_campos.atualizado_em, criado.atualizado_em);
        assert_eq!(
            fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap(),
            bytes_iniciais
        );

        // 3. JSON com `usuario: null` (e só `valor` novo) preserva o usuário guardado.
        let alt_null: AlteracaoSegredo =
            serde_json::from_str(r#"{"usuario":null,"valor":"segredo-sintetico-0002"}"#).unwrap();
        let apos_valor = cofre.atualizar_segredo("CONTA_BASIC", alt_null).unwrap();
        assert_eq!(
            apos_valor.usuario.as_ref().map(|u| u.expor()),
            Some("usuario-sintetico-a")
        );
        assert_eq!(apos_valor.valor.expor(), "segredo-sintetico-0002");

        // 4. JSON com `usuario` ausente e edição de descrição e hosts preserva o usuário.
        let alt_ausente: AlteracaoSegredo = serde_json::from_str(
            r#"{"descricao":"Descrição atualizada","hosts_permitidos":["v2.exemplo.invalid"]}"#,
        )
        .unwrap();
        let apos_meta = cofre.atualizar_segredo("CONTA_BASIC", alt_ausente).unwrap();
        assert_eq!(
            apos_meta.usuario.as_ref().map(|u| u.expor()),
            Some("usuario-sintetico-a")
        );
        assert_eq!(apos_meta.descricao, "Descrição atualizada");
        assert_eq!(
            apos_meta.hosts_permitidos,
            vec!["v2.exemplo.invalid".to_string()]
        );

        // 5. Tentativa de gravar usuário em branco falha sem corromper o registro em memória ou disco.
        let bytes_antes_erro = fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap();
        let err_vazio = cofre
            .atualizar_segredo(
                "CONTA_BASIC",
                AlteracaoSegredo {
                    usuario: Some(ValorSecreto::novo("   ")),
                    ..AlteracaoSegredo::default()
                },
            )
            .unwrap_err();
        assert!(matches!(err_vazio, ErroSegredos::UsuarioObrigatorio(_)));
        assert_eq!(
            cofre
                .segredo("CONTA_BASIC")
                .unwrap()
                .usuario
                .as_ref()
                .map(|u| u.expor()),
            Some("usuario-sintetico-a")
        );
        assert_eq!(
            fs::read(CofreArquivo::caminho_padrao(dir.path())).unwrap(),
            bytes_antes_erro
        );

        // 6. Troca explícita de usuário atualiza corretamente.
        let apos_troca = cofre
            .atualizar_segredo(
                "CONTA_BASIC",
                AlteracaoSegredo {
                    usuario: Some(ValorSecreto::novo("usuario-sintetico-b")),
                    ..AlteracaoSegredo::default()
                },
            )
            .unwrap();
        assert_eq!(
            apos_troca.usuario.as_ref().map(|u| u.expor()),
            Some("usuario-sintetico-b")
        );

        // 7. Converter Token sem usuário para Basic sem informar usuário falha sem mutar em memória.
        cofre
            .adicionar_segredo(NovoSegredo {
                nome: "SO_TOKEN".to_string(),
                tipo: TipoSegredo::Token,
                usuario: None,
                valor: ValorSecreto::novo("token-sintetico-0003"),
                descricao: String::new(),
                hosts_permitidos: vec![],
                qualquer_host: false,
                acesso_total: false,
                http_localhost: false,
                posicao_url: false,
                posicao_corpo: false,
                aprovacao: crate::modelo::Aprovacao::Never,
            })
            .unwrap();
        let err_token = cofre
            .atualizar_segredo(
                "SO_TOKEN",
                AlteracaoSegredo {
                    tipo: Some(TipoSegredo::Basic),
                    ..AlteracaoSegredo::default()
                },
            )
            .unwrap_err();
        assert!(matches!(err_token, ErroSegredos::UsuarioObrigatorio(_)));
        assert_eq!(cofre.segredo("SO_TOKEN").unwrap().tipo, TipoSegredo::Token);
    }
}
