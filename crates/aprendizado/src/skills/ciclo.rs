//! Ciclo de vida das Skills aprendidas (AIE-251), usado pelo Curador e pela aba Skills & Curador:
//! fixar/travar, adotar uma skill manual, arquivar e restaurar (pacote inteiro, recuperável),
//! transição de estado (`ativa` / `obsoleta`) e a consolidação *umbrella-building* da Fase 2.
//!
//! Toda mudança entra no Registro de mutações: o pacote inteiro como snapshot
//! ([`pacote::TIPO_ALVO_PACOTE`]), a telemetria campo a campo
//! ([`pacote::TIPO_ALVO_TELEMETRIA`]) e os arquivos da consolidação um a um (`skill`).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use ai_ecosystem_core::pastas::gravar_atomico;
use serde_json::{json, Value};

use super::espelho::{self, SituacaoEspelho};
use super::pacote::{self, AlvoPacote, ReversorPacote, ReversorTelemetria};
use super::telemetria::{
    self, Telemetria, ESTADO_ATIVA, ESTADO_OBSOLETA, PROVENIENCIA_AGENTE, PROVENIENCIA_MANUAL,
};
use super::{
    caminho_texto, linter, validar_arquivo, validar_nome, EscopoSkill, Skills, StatusSkill,
    ARQUIVO_SKILL, PASTA_ARQUIVADAS, PASTA_BIBLIOTECA, SUBPASTAS,
};
use crate::erros::{ErroAprendizado, Resultado};
use crate::registro::{EntradaMutacao, NovaMutacao, ResultadoDesfazer};

/// Origem das ações feitas pelo usuário na interface.
pub const ORIGEM_USUARIO: &str = "usuario";

/// Um grupo de consolidação já validado (Fase 2 do Curador).
#[derive(Debug, Clone)]
pub struct Consolidacao<'a> {
    /// Skill guarda-chuva (nova ou uma das curadas do escopo).
    pub guarda_chuva: &'a str,
    pub descricao: &'a str,
    /// Corpo do `SKILL.md` (sem frontmatter).
    pub corpo: &'a str,
    /// Skills absorvidas (arquivadas com `absorbed_into`).
    pub absorvidas: &'a [String],
}

/// Cópia de um arquivo de uma skill absorvida para dentro da guarda-chuva.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CopiaPacote {
    pub absorvida: String,
    pub origem: String,
    pub destino: String,
}

/// Destino, dentro da guarda-chuva, de um arquivo de uma skill absorvida (integridade do
/// pacote: nada se perde e nada colide).
pub fn destino_da_copia(absorvida: &str, relativo: &str) -> String {
    if relativo == ARQUIVO_SKILL {
        return format!("references/{absorvida}.md");
    }
    let mut partes = relativo.splitn(2, '/');
    let primeira = partes.next().unwrap_or("");
    match partes.next() {
        Some(resto) if SUBPASTAS.contains(&primeira) => format!("{primeira}/{absorvida}/{resto}"),
        _ => format!("references/{absorvida}/{relativo}"),
    }
}

fn nome_de_pasta_valido(nome: &str) -> bool {
    !nome.is_empty()
        && nome.len() <= 96
        && !nome.starts_with('.')
        && !nome.starts_with('-')
        && nome
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Skills {
    /// Arquivo morto do escopo (`<canônica>/.archive`).
    pub fn pasta_arquivo(&self, escopo: &EscopoSkill) -> PathBuf {
        self.pasta_canonica(escopo).join(PASTA_ARQUIVADAS)
    }

    fn alvo_pacote(&self, escopo: &EscopoSkill, nome: &str) -> String {
        match escopo {
            EscopoSkill::Global => format!("{PASTA_BIBLIOTECA}/{nome}"),
            EscopoSkill::Repositorio(_) => caminho_texto(&self.pasta_canonica(escopo).join(nome)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn registrar_pacote(
        &self,
        origem: &str,
        escopo: &EscopoSkill,
        nome: &str,
        acao: &str,
        resumo: String,
        rodada: Option<&str>,
        antes: Option<&[u8]>,
        depois: Option<&[u8]>,
    ) -> Result<String, String> {
        self.registro
            .registrar(
                NovaMutacao {
                    origem: origem.to_string(),
                    tipo_alvo: pacote::TIPO_ALVO_PACOTE.to_string(),
                    alvo: self.alvo_pacote(escopo, nome),
                    acao: acao.to_string(),
                    resumo,
                    rodada: rodada.map(str::to_string),
                },
                antes,
                depois,
            )
            .map(|e| e.id)
            .map_err(|e| e.to_string())
    }

    /// Muda a telemetria e registra a mudança (só se algo mudou). Chame com a trava tomada.
    #[allow(clippy::too_many_arguments)]
    fn mudar_telemetria(
        &self,
        origem: &str,
        escopo: &EscopoSkill,
        nome: &str,
        pasta: &Path,
        acao: &str,
        resumo: String,
        rodada: Option<&str>,
        mudar: impl FnOnce(&mut Telemetria),
    ) -> Result<(Telemetria, Option<String>), String> {
        let antes_bytes = telemetria::bytes(pasta);
        let antes = telemetria::ler(pasta);
        let mut tel = antes.clone();
        mudar(&mut tel);
        if tel == antes {
            return Ok((tel, None));
        }
        telemetria::gravar(pasta, &tel).map_err(|e| e.to_string())?;
        let depois = telemetria::bytes(pasta);
        let entrada = self
            .registro
            .registrar(
                NovaMutacao {
                    origem: origem.to_string(),
                    tipo_alvo: pacote::TIPO_ALVO_TELEMETRIA.to_string(),
                    alvo: self.alvo(escopo, nome, telemetria::ARQUIVO_USO),
                    acao: acao.to_string(),
                    resumo,
                    rodada: rodada.map(str::to_string),
                },
                antes_bytes.as_deref(),
                depois.as_deref(),
            )
            .map_err(|e| e.to_string())?;
        Ok((tel, Some(entrada.id)))
    }

    fn exigir_do_app(&self, escopo: &EscopoSkill, nome: &str) -> Result<PathBuf, String> {
        validar_nome(nome)?;
        let pasta = self.pasta_canonica(escopo).join(nome);
        if !pasta.join(ARQUIVO_SKILL).is_file() || !self.eh_aprendida(escopo, &pasta) {
            return Err(format!(
                "a Skill aprendida \"{nome}\" não existe no escopo {} (skills manuais só mudam depois de adotadas)",
                escopo.id()
            ));
        }
        Ok(pasta)
    }

    /// Fixa/destrava etc. (ação do usuário), com entrada no Registro de mutações.
    pub fn definir_marcacoes(
        &self,
        escopo: &EscopoSkill,
        nome: &str,
        fixada: Option<bool>,
        travada: Option<bool>,
    ) -> Result<Telemetria, String> {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let pasta = self.exigir_do_app(escopo, nome)?;
        let mut partes = Vec::new();
        if let Some(f) = fixada {
            partes.push(if f { "fixar" } else { "desafixar" });
        }
        if let Some(t) = travada {
            partes.push(if t { "travar" } else { "destravar" });
        }
        let acao = match (fixada, travada) {
            (Some(true), None) => "pin",
            (Some(false), None) => "unpin",
            (None, Some(true)) => "lock",
            (None, Some(false)) => "unlock",
            _ => "mark",
        };
        let (tel, _) = self.mudar_telemetria(
            ORIGEM_USUARIO,
            escopo,
            nome,
            &pasta,
            acao,
            format!("skill {nome} ({}): {}", escopo.id(), partes.join(" e ")),
            None,
            |t| {
                if let Some(f) = fixada {
                    t.pinned = f;
                }
                if let Some(v) = travada {
                    t.locked = v;
                }
            },
        )?;
        Ok(tel)
    }

    /// Transição de estado da Fase 1 (`ativa` <-> `obsoleta`), registrada na rodada.
    pub fn transicionar(
        &self,
        origem: &str,
        escopo: &EscopoSkill,
        nome: &str,
        estado: &str,
        rodada: &str,
    ) -> Result<Option<String>, String> {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let pasta = self.exigir_do_app(escopo, nome)?;
        let obsoleta = estado == ESTADO_OBSOLETA;
        let (acao, verbo) = if obsoleta {
            ("stale", "marcada como obsoleta")
        } else {
            ("reactivate", "reativada")
        };
        let (_, id) = self.mudar_telemetria(
            origem,
            escopo,
            nome,
            &pasta,
            acao,
            format!("skill {nome} ({}): {verbo}", escopo.id()),
            Some(rodada),
            |t| {
                t.state = if obsoleta {
                    ESTADO_OBSOLETA
                } else {
                    ESTADO_ATIVA
                }
                .to_string();
                t.stale_since = obsoleta.then(telemetria::agora);
            },
        )?;
        Ok(id)
    }

    /// Arquiva o pacote inteiro em `.archive/` (recuperável) e registra o snapshot. Chame com a
    /// trava tomada.
    pub(crate) fn arquivar_sem_trava(
        &self,
        origem: &str,
        escopo: &EscopoSkill,
        nome: &str,
        rodada: &str,
        absorvida_em: Option<&str>,
    ) -> Result<(String, PathBuf, Vec<SituacaoEspelho>), String> {
        let pasta = self.pasta_canonica(escopo).join(nome);
        let antes =
            pacote::capturar(&pasta)?.ok_or_else(|| format!("a skill \"{nome}\" não existe"))?;
        let destino =
            pacote::mover_para_arquivo(&pasta, &self.pasta_arquivo(escopo), nome, absorvida_em)?;
        let resumo = match absorvida_em {
            Some(g) => format!(
                "skill {nome} ({}): arquivada, absorvida em {g}",
                escopo.id()
            ),
            None => format!("skill {nome} ({}): arquivada", escopo.id()),
        };
        let id = self.registrar_pacote(
            origem,
            escopo,
            nome,
            "archive",
            resumo,
            Some(rodada),
            Some(&antes),
            None,
        )?;
        let espelhos = self.remover_espelhos(escopo, nome);
        Ok((id, destino, espelhos))
    }

    /// Arquiva uma skill do app (ação do usuário ou do Curador). Skill travada é recusada.
    pub fn arquivar_skill(
        &self,
        origem: &str,
        escopo: &EscopoSkill,
        nome: &str,
        rodada: Option<&str>,
    ) -> Result<Value, String> {
        let _guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let pasta = self.exigir_do_app(escopo, nome)?;
        if telemetria::ler(&pasta).locked {
            return Err(format!(
                "a skill \"{nome}\" está travada (locked): destrave antes de arquivar"
            ));
        }
        let rodada = rodada
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let (id, destino, espelhos) =
            self.arquivar_sem_trava(origem, escopo, nome, &rodada, None)?;
        Ok(json!({
            "ok": true,
            "action": "archive",
            "skill": nome,
            "scope": escopo.id(),
            "archived_to": caminho_texto(&destino),
            "mutations": [id],
            "mirrors": espelhos,
        }))
    }

    /// Restaura uma skill do arquivo morto (`pasta` = nome da pasta em `.archive/`).
    pub fn restaurar(
        &self,
        origem: &str,
        escopo: &EscopoSkill,
        pasta: &str,
    ) -> Result<Value, String> {
        let pasta = pasta.trim();
        if !nome_de_pasta_valido(pasta) {
            return Err(format!("pasta arquivada inválida \"{pasta}\""));
        }
        let guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let origem_pasta = self.pasta_arquivo(escopo).join(pasta);
        let skill_md = fs::read_to_string(origem_pasta.join(ARQUIVO_SKILL))
            .map_err(|_| format!("não há skill arquivada em \"{pasta}\""))?;
        let nome = linter::campo_frontmatter(&skill_md, "name")
            .filter(|n| validar_nome(n).is_ok())
            .unwrap_or_else(|| pasta.to_string());
        validar_nome(&nome)?;
        let destino = self.pasta_canonica(escopo).join(&nome);
        if destino.exists() {
            return Err(format!(
                "já existe uma skill ativa \"{nome}\": arquive-a ou renomeie antes de restaurar"
            ));
        }
        if let EscopoSkill::Repositorio(_) = escopo {
            if !espelho::eh_do_app(&origem_pasta) {
                return Err("a pasta arquivada não tem a marca do app".to_string());
            }
        }
        fs::rename(&origem_pasta, &destino).map_err(|e| format!("falha ao restaurar: {e}"))?;
        let mut tel = telemetria::ler(&destino);
        tel.state = ESTADO_ATIVA.to_string();
        tel.archived_at = None;
        tel.stale_since = None;
        tel.absorbed_into = None;
        tel.restored_at = Some(telemetria::agora());
        tel.tocar();
        let _ = telemetria::gravar(&destino, &tel);
        let depois = pacote::capturar(&destino)?;
        let id = self.registrar_pacote(
            origem,
            escopo,
            &nome,
            "restore",
            format!(
                "skill {nome} ({}): restaurada de .archive/{pasta}",
                escopo.id()
            ),
            None,
            None,
            depois.as_deref(),
        )?;
        drop(guarda);
        let espelhos = self.espelhar_skill(escopo, &nome);
        Ok(json!({
            "ok": true,
            "action": "restore",
            "skill": nome,
            "scope": escopo.id(),
            "path": caminho_texto(&destino),
            "mutations": [id],
            "mirrors": espelhos,
        }))
    }

    /// Adota uma skill para a curadoria (ação explícita do usuário). Três casos:
    /// - skill do app ainda fora da curadoria (`learn` ou sem telemetria): marca `adopted_at`;
    /// - skill manual na pasta canônica do Repositório (sem a marca): grava a marca no lugar;
    /// - skill manual numa pasta de agente: copia o pacote para a fonte canônica (a pasta manual
    ///   original nunca é tocada; o espelho naquele agente fica como conflito manual).
    pub fn adotar(&self, origem: &str, escopo: &EscopoSkill, nome: &str) -> Result<Value, String> {
        validar_nome(nome)?;
        let guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let canonica = self.pasta_canonica(escopo).join(nome);
        let rodada = uuid::Uuid::new_v4().to_string();
        let agora = telemetria::agora();
        let id = if canonica.join(ARQUIVO_SKILL).is_file() && self.eh_aprendida(escopo, &canonica) {
            if telemetria::ler(&canonica).curada() {
                return Err(format!("a skill \"{nome}\" já está sob a curadoria"));
            }
            let (_, registrado) = self.mudar_telemetria(
                origem,
                escopo,
                nome,
                &canonica,
                "adopt",
                format!("skill {nome} ({}): adotada para a curadoria", escopo.id()),
                Some(&rodada),
                |t| {
                    if t.provenance.is_none() {
                        t.provenance = Some(t.proveniencia().to_string());
                    }
                    t.adopted_at = Some(agora.clone());
                    if t.created_at.is_none() {
                        t.created_at = Some(agora.clone());
                    }
                },
            )?;
            registrado.unwrap_or_default()
        } else {
            let antes = if canonica.join(ARQUIVO_SKILL).is_file() {
                // Skill manual na pasta canônica do Repositório: adota no lugar.
                pacote::capturar(&canonica)?
            } else {
                let (agente, fonte) = self
                    .destinos(escopo)
                    .into_iter()
                    .map(|(agente, pasta)| (agente, pasta.join(nome)))
                    .find(|(_, p)| p.join(ARQUIVO_SKILL).is_file() && !espelho::eh_do_app(p))
                    .ok_or_else(|| {
                        format!(
                            "não há skill manual \"{nome}\" para adotar no escopo {}",
                            escopo.id()
                        )
                    })?;
                if canonica.exists() {
                    return Err(format!(
                        "já existe uma pasta \"{nome}\" na fonte das Skills aprendidas"
                    ));
                }
                let arquivos = espelho::arquivos_da_skill(&fonte);
                if arquivos.len() > pacote::LIMITE_ARQUIVOS {
                    return Err(format!(
                        "a skill tem arquivos demais para adotar (máximo {})",
                        pacote::LIMITE_ARQUIVOS
                    ));
                }
                let mut total = 0usize;
                let mut lidos = Vec::new();
                for (relativo, caminho) in arquivos {
                    let bytes = fs::read(&caminho).map_err(|e| format!("{relativo}: {e}"))?;
                    total += bytes.len();
                    if total > pacote::LIMITE_PACOTE {
                        return Err("a skill é grande demais para adotar".to_string());
                    }
                    lidos.push((relativo, bytes));
                }
                for (relativo, bytes) in &lidos {
                    gravar_atomico(&canonica.join(relativo), bytes).map_err(|e| e.to_string())?;
                }
                let mut tel = Telemetria {
                    adopted_from: Some(format!("{agente}: {}", caminho_texto(&fonte))),
                    ..Telemetria::default()
                };
                tel.created_by = Some(ORIGEM_USUARIO.to_string());
                let _ = telemetria::gravar(&canonica, &tel);
                None
            };
            if let EscopoSkill::Repositorio(_) = escopo {
                espelho::gravar_marca(
                    &canonica,
                    &espelho::Marca {
                        origem: espelho::ORIGEM_MARCA.to_string(),
                        escopo: "repo".to_string(),
                        skill: nome.to_string(),
                        papel: "canonica".to_string(),
                        hash: None,
                    },
                )?;
            }
            let mut tel = telemetria::ler(&canonica);
            tel.provenance = Some(PROVENIENCIA_MANUAL.to_string());
            tel.adopted_at = Some(agora.clone());
            if tel.created_at.is_none() {
                tel.created_at = Some(agora.clone());
            }
            if tel.created_by.is_none() {
                tel.created_by = Some(ORIGEM_USUARIO.to_string());
            }
            tel.tocar();
            telemetria::gravar(&canonica, &tel).map_err(|e| e.to_string())?;
            let depois = pacote::capturar(&canonica)?;
            self.registrar_pacote(
                origem,
                escopo,
                nome,
                "adopt",
                format!(
                    "skill manual {nome} ({}): adotada para a curadoria",
                    escopo.id()
                ),
                Some(&rodada),
                antes.as_deref(),
                depois.as_deref(),
            )?
        };
        drop(guarda);
        let espelhos = self.espelhar_skill(escopo, nome);
        Ok(json!({
            "ok": true,
            "action": "adopt",
            "skill": nome,
            "scope": escopo.id(),
            "mutations": [id],
            "mirrors": espelhos,
        }))
    }

    /// Skills manuais que podem ser adotadas: pastas sem a marca do app nas pastas de skills dos
    /// agentes (e, no Repositório, também na pasta canônica), sem as que já são Skills aprendidas.
    pub fn listar_manuais(&self, escopo: &EscopoSkill) -> Vec<StatusSkill> {
        let ativas = self.nomes_ativos(escopo);
        let mut fontes: Vec<(String, PathBuf)> = Vec::new();
        if let EscopoSkill::Repositorio(_) = escopo {
            fontes.push(("Repositório".to_string(), self.pasta_canonica(escopo)));
        }
        fontes.extend(self.destinos(escopo));
        let mut vistos = std::collections::HashSet::new();
        let mut saida = Vec::new();
        for (agente, base) in fontes {
            let Ok(entradas) = fs::read_dir(&base) else {
                continue;
            };
            let mut nomes: Vec<String> = entradas
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            nomes.sort();
            for nome in nomes {
                let pasta = base.join(&nome);
                if nome.starts_with('.')
                    || validar_nome(&nome).is_err()
                    || ativas.contains(&nome)
                    || !pasta.join(ARQUIVO_SKILL).is_file()
                    || espelho::eh_do_app(&pasta)
                    || !vistos.insert(nome.clone())
                {
                    continue;
                }
                let skill_md = fs::read_to_string(pasta.join(ARQUIVO_SKILL)).unwrap_or_default();
                let tel = Telemetria {
                    provenance: Some(PROVENIENCIA_MANUAL.to_string()),
                    ..Telemetria::default()
                };
                saida.push(StatusSkill {
                    description: linter::campo_frontmatter(&skill_md, "description"),
                    warnings: Vec::new(),
                    files: espelho::arquivos_da_skill(&pasta).len(),
                    path: caminho_texto(&pasta),
                    repo: match escopo {
                        EscopoSkill::Repositorio(r) => Some(caminho_texto(r)),
                        EscopoSkill::Global => None,
                    },
                    scope: escopo.id().to_string(),
                    folder: nome.clone(),
                    name: nome,
                    provenance: PROVENIENCIA_MANUAL.to_string(),
                    curated: false,
                    archived: false,
                    manual: true,
                    origin_agent: Some(agente.clone()),
                    telemetry: tel,
                    mirrors: Vec::new(),
                });
            }
        }
        saida
    }

    /// Arquivos que a consolidação vai copiar das absorvidas para a guarda-chuva (prévia e
    /// conferência de colisão).
    pub fn plano_de_copia(
        &self,
        escopo: &EscopoSkill,
        guarda_chuva: &str,
        absorvidas: &[String],
    ) -> Result<Vec<CopiaPacote>, String> {
        let base = self.pasta_canonica(escopo);
        let existentes: std::collections::HashSet<String> =
            espelho::arquivos_da_skill(&base.join(guarda_chuva))
                .into_iter()
                .map(|(r, _)| r)
                .collect();
        let mut destinos = std::collections::HashSet::new();
        let mut saida = Vec::new();
        for a in absorvidas {
            if a == guarda_chuva {
                continue;
            }
            for (relativo, _) in espelho::arquivos_da_skill(&base.join(a)) {
                let destino = destino_da_copia(a, &relativo);
                validar_arquivo(&destino)
                    .map_err(|e| format!("{a}: {relativo} não cabe na guarda-chuva ({e})"))?;
                if existentes.contains(&destino) || !destinos.insert(destino.clone()) {
                    return Err(format!(
                        "o arquivo {destino} já existe na guarda-chuva {guarda_chuva}"
                    ));
                }
                saida.push(CopiaPacote {
                    absorvida: a.clone(),
                    origem: relativo,
                    destino,
                });
            }
        }
        Ok(saida)
    }

    /// Aplica um grupo da Fase 2: grava a guarda-chuva (nova ou existente), copia o pacote das
    /// absorvidas para dentro dela e arquiva cada absorvida com `absorbed_into`. Tudo na rodada.
    pub fn consolidar(
        &self,
        origem: &str,
        escopo: &EscopoSkill,
        grupo: &Consolidacao<'_>,
        rodada: &str,
    ) -> Result<Vec<String>, String> {
        let u = grupo.guarda_chuva;
        validar_nome(u)?;
        linter::validar_descricao(grupo.descricao)?;
        let guarda = self.trava.lock().unwrap_or_else(PoisonError::into_inner);
        let base = self.pasta_canonica(escopo);
        let pasta_u = base.join(u);
        let existente = pasta_u.join(ARQUIVO_SKILL).is_file();
        if existente && !self.eh_aprendida(escopo, &pasta_u) {
            return Err(format!("\"{u}\" é uma skill manual: não vira guarda-chuva"));
        }
        if !existente && pasta_u.exists() {
            return Err(format!(
                "já existe uma pasta \"{u}\" que não é uma Skill aprendida"
            ));
        }
        if !existente {
            for (agente, destino) in self.destinos(escopo) {
                let alvo = destino.join(u);
                if alvo.exists() && !espelho::eh_do_app(&alvo) {
                    return Err(format!(
                        "já existe uma skill manual \"{u}\" em {} ({agente})",
                        caminho_texto(&destino)
                    ));
                }
            }
        }
        if existente && telemetria::ler(&pasta_u).locked {
            return Err(format!("a guarda-chuva \"{u}\" está travada"));
        }
        let absorvidas: Vec<&String> = grupo.absorvidas.iter().filter(|a| *a != u).collect();
        if absorvidas.is_empty() {
            return Err("o grupo não absorve nenhuma skill".to_string());
        }
        for a in &absorvidas {
            let pasta = self.exigir_do_app(escopo, a)?;
            let tel = telemetria::ler(&pasta);
            if tel.pinned || tel.locked || !tel.curada() {
                return Err(format!(
                    "a skill \"{a}\" não pode ser absorvida (fixada, travada ou fora da curadoria)"
                ));
            }
        }
        let copias = self.plano_de_copia(escopo, u, grupo.absorvidas)?;
        let (_, corpo) = linter::separar_frontmatter(grupo.corpo.trim());
        let mut linhas = Vec::new();
        for a in &absorvidas {
            let extras = copias
                .iter()
                .filter(|c| c.absorvida == **a && c.origem != ARQUIVO_SKILL)
                .count();
            if extras > 0 {
                linhas.push(format!(
                    "- `{a}`: `references/{a}.md` e mais {extras} arquivo(s) em `<subpasta>/{a}/`"
                ));
            } else {
                linhas.push(format!("- `{a}`: `references/{a}.md`"));
            }
        }
        let texto = format!(
            "---\nname: {u}\ndescription: {}\n---\n\n{}\n\n## Skills absorvidas\n\n{}\n",
            serde_json::to_string(grupo.descricao.trim()).unwrap_or_default(),
            corpo.trim(),
            linhas.join("\n")
        );
        let texto = self.varrer_texto(&texto)?;
        if texto.len() > super::LIMITE_ARQUIVO {
            return Err("o SKILL.md da guarda-chuva ficou grande demais".to_string());
        }
        let mut ids = Vec::new();
        let caminho_md = pasta_u.join(ARQUIVO_SKILL);
        let antes_md = fs::read(&caminho_md).ok();
        ids.push(self.gravar_registrado(
            origem,
            escopo,
            u,
            ARQUIVO_SKILL,
            "consolidate",
            rodada,
            antes_md.as_deref(),
            Some(texto.as_bytes()),
            &caminho_md,
        )?);
        if let EscopoSkill::Repositorio(_) = escopo {
            if !espelho::eh_do_app(&pasta_u) {
                espelho::gravar_marca(
                    &pasta_u,
                    &espelho::Marca {
                        origem: espelho::ORIGEM_MARCA.to_string(),
                        escopo: "repo".to_string(),
                        skill: u.to_string(),
                        papel: "canonica".to_string(),
                        hash: None,
                    },
                )?;
            }
        }
        for c in &copias {
            let bytes = fs::read(base.join(&c.absorvida).join(&c.origem))
                .map_err(|e| format!("{}: {e}", c.origem))?;
            ids.push(self.gravar_registrado(
                origem,
                escopo,
                u,
                &c.destino,
                "consolidate",
                rodada,
                None,
                Some(&bytes),
                &pasta_u.join(&c.destino),
            )?);
        }
        let mut tel = telemetria::ler(&pasta_u);
        if existente {
            tel.patch_count += 1;
        } else {
            tel.created_by = Some("curador".to_string());
            tel.provenance = Some(PROVENIENCIA_AGENTE.to_string());
            tel.created_at = Some(telemetria::agora());
        }
        tel.state = ESTADO_ATIVA.to_string();
        tel.stale_since = None;
        tel.tocar();
        telemetria::gravar(&pasta_u, &tel).map_err(|e| e.to_string())?;
        for a in &absorvidas {
            let (id, _, _) = self.arquivar_sem_trava(origem, escopo, a, rodada, Some(u))?;
            ids.push(id);
        }
        drop(guarda);
        let _ = self.espelhar_skill(escopo, u);
        Ok(ids)
    }

    /// Desfaz uma entrada de pacote ou de telemetria (chamado por [`Skills::desfazer`]).
    pub(crate) fn desfazer_ciclo(
        &self,
        entrada: &EntradaMutacao,
        origem: &str,
        escopo: &EscopoSkill,
        nome: &str,
        caminho: &Path,
    ) -> Resultado<ResultadoDesfazer> {
        if entrada.tipo_alvo == pacote::TIPO_ALVO_TELEMETRIA {
            return self
                .registro
                .desfazer(&entrada.id, caminho, &ReversorTelemetria, origem);
        }
        let alvo = AlvoPacote {
            ativa: self.pasta_canonica(escopo).join(nome),
            arquivo: self.pasta_arquivo(escopo),
            nome: nome.to_string(),
        };
        let existia = alvo.ativa.join(ARQUIVO_SKILL).is_file();
        let resultado = self
            .registro
            .desfazer_em(&entrada.id, &alvo, &ReversorPacote, origem)?;
        // Desfazer um arquivamento devolve a skill ativa, com o relógio da Fase 1 zerado.
        if !existia && alvo.ativa.join(ARQUIVO_SKILL).is_file() {
            let mut tel = telemetria::ler(&alvo.ativa);
            tel.state = ESTADO_ATIVA.to_string();
            tel.archived_at = None;
            tel.stale_since = None;
            tel.absorbed_into = None;
            tel.restored_at = Some(telemetria::agora());
            tel.tocar();
            telemetria::gravar(&alvo.ativa, &tel)
                .map_err(|e| ErroAprendizado::Invalido(e.to_string()))?;
        }
        Ok(resultado)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn destinos_da_copia_preservam_as_subpastas() {
        assert_eq!(destino_da_copia("a", "SKILL.md"), "references/a.md");
        assert_eq!(
            destino_da_copia("a", "references/api.md"),
            "references/a/api.md"
        );
        assert_eq!(destino_da_copia("a", "scripts/x.sh"), "scripts/a/x.sh");
        assert_eq!(destino_da_copia("a", "assets/i/p.png"), "assets/a/i/p.png");
        assert_eq!(
            destino_da_copia("a", "outra/x.md"),
            "references/a/outra/x.md"
        );
        assert!(nome_de_pasta_valido("x-20261221101010"));
        assert!(!nome_de_pasta_valido("../x"));
    }
}
