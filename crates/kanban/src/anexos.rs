//! Anexos de tickets armazenados na pasta oculta `.ai-kanban/anexos/<Quadro>/<Chave>/`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use ai_ecosystem_core::erros::ErroNucleo;

use crate::servico::{ErroKanban, ResultadoKanban, ServicoKanban};
use crate::ticket::{registrar_atividade, Agora};
use crate::tipos::{Anexo, Ticket};
use crate::PASTA_ANEXOS;

/// Limite máximo de bytes por anexo lido ou enviado pela interface (50 MB).
pub const LIMITE_ANEXO_BYTES: usize = 50 * 1024 * 1024;

/// Valida que o caminho relativo fica estritamente dentro de `.ai-kanban/anexos/`.
pub fn validar_caminho_anexo(caminho: &str) -> Result<String, String> {
    let bruto = caminho.trim();
    if bruto.is_empty() || bruto.starts_with('/') || bruto.starts_with('\\') {
        return Err("Caminho de anexo fora da pasta de anexos.".to_string());
    }
    let bytes = bruto.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err("Caminho de anexo fora da pasta de anexos.".to_string());
    }

    let mut segmentos: Vec<&str> = Vec::new();
    for seg in bruto.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => return Err("Caminho de anexo fora da pasta de anexos.".to_string()),
            s => segmentos.push(s),
        }
    }

    let mut esperado = PASTA_ANEXOS.split('/');
    let p0 = esperado.next().unwrap_or(".ai-kanban");
    let p1 = esperado.next().unwrap_or("anexos");
    if segmentos.len() > 2 && segmentos[0] == p0 && segmentos[1] == p1 {
        Ok(segmentos.join("/"))
    } else {
        Err("Caminho de anexo fora da pasta de anexos.".to_string())
    }
}

/// Resolve um anexo já existente no disco e confirma por caminho canônico que está dentro de `.ai-kanban/anexos`.
pub fn resolver_anexo_no_disco(raiz_cofre: &Path, caminho: &str) -> Result<PathBuf, String> {
    let rel = validar_caminho_anexo(caminho)?;
    let pasta_anexos = raiz_cofre.join(".ai-kanban").join("anexos");
    let raiz_canonica =
        fs::canonicalize(&pasta_anexos).map_err(|_| format!("Anexo não encontrado: {caminho}"))?;
    let mut candidato = raiz_cofre.to_path_buf();
    for seg in rel.split('/') {
        candidato.push(seg);
    }
    let real =
        fs::canonicalize(&candidato).map_err(|_| format!("Anexo não encontrado: {caminho}"))?;
    if !real.starts_with(&raiz_canonica) || !real.is_file() {
        return Err("Caminho de anexo fora da pasta de anexos.".to_string());
    }
    Ok(real)
}

/// Lê os bytes de um anexo dentro de `.ai-kanban/anexos`, respeitando o limite de 50 MB.
pub fn ler_anexo_no_disco(raiz_cofre: &Path, caminho: &str) -> Result<Vec<u8>, String> {
    let real = resolver_anexo_no_disco(raiz_cofre, caminho)?;
    let metadados = fs::metadata(&real).map_err(|e| e.to_string())?;
    if metadados.len() > LIMITE_ANEXO_BYTES as u64 {
        return Err("O arquivo tem mais de 50 MB e não pode ser lido.".to_string());
    }
    fs::read(&real).map_err(|e| e.to_string())
}

fn nome_base(caminho: &str) -> &str {
    caminho.rsplit(['/', '\\']).next().unwrap_or(caminho)
}

fn eh_caminho_sistema(caminho: &str) -> bool {
    let bytes = caminho.as_bytes();
    (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'/' || bytes[2] == b'\\'))
        || caminho.starts_with('/')
        || caminho.starts_with("\\\\")
}

impl ServicoKanban {
    /// Lê um arquivo (do sistema operacional, quando caminho absoluto/UNC, ou do cofre) e anexa ao ticket (`kanban_attach_file`).
    pub fn anexar_arquivo(
        &self,
        caminho_ticket: &str,
        caminho_quadro: &str,
        caminho_origem: &str,
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let nome_arquivo = nome_base(caminho_origem);
        let nome_efetivo = if nome_arquivo.is_empty() {
            "arquivo"
        } else {
            nome_arquivo
        };

        let dados = if eh_caminho_sistema(caminho_origem) {
            std::fs::read(caminho_origem).map_err(|erro| {
                ErroKanban::Nucleo(ErroNucleo::arquivo(Path::new(caminho_origem))(erro))
            })?
        } else {
            self.cofre().ler_binario(caminho_origem)?
        };

        self.anexar_bytes(
            caminho_ticket,
            caminho_quadro,
            nome_efetivo,
            &dados,
            autor,
            agora,
        )
    }

    /// Grava os bytes em `.ai-kanban/anexos/<Quadro>/<Chave>/<nome>` evitando colisões e registra o anexo na nota (`attachFile`).
    pub fn anexar_bytes(
        &self,
        caminho_ticket: &str,
        caminho_quadro: &str,
        nome_arquivo: &str,
        dados: &[u8],
        autor: &str,
        agora: &Agora,
    ) -> ResultadoKanban<Ticket> {
        let autor_efetivo = self.autor_atual(autor);
        let mut caminho_gravado: Option<String> = None;

        self.atualizar_nota_ticket(caminho_ticket, agora, |ticket| {
            let quadro_limpo = self.sanitizar_titulo(
                nome_base(caminho_quadro)
                    .strip_suffix(".md")
                    .unwrap_or(nome_base(caminho_quadro)),
            );
            let pasta_quadro = if quadro_limpo.is_empty() {
                "Board"
            } else {
                &quadro_limpo
            };

            let chave_ou_titulo = ticket
                .key
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&ticket.file_title);
            let ticket_limpo = self.sanitizar_titulo(chave_ou_titulo);
            let pasta_ticket = if ticket_limpo.is_empty() {
                "Ticket"
            } else {
                &ticket_limpo
            };

            let pasta = format!("{PASTA_ANEXOS}/{pasta_quadro}/{pasta_ticket}");
            self.cofre().criar_pasta(&pasta)?;

            let nome_sanitizado = self
                .sanitizar_titulo(nome_base(nome_arquivo))
                .trim_end_matches('.')
                .to_string();
            let nome_seguro = if nome_sanitizado.is_empty() {
                "arquivo".to_string()
            } else {
                nome_sanitizado
            };

            let (base, ext) = match nome_seguro.rfind('.') {
                Some(ponto) if ponto > 0 => (&nome_seguro[..ponto], &nome_seguro[ponto..]),
                _ => (nome_seguro.as_str(), ""),
            };

            let ocupados: HashSet<String> =
                ticket.attachments.iter().map(|a| a.path.clone()).collect();
            let mut nome_final = nome_seguro.clone();
            let mut contador = 2usize;

            loop {
                let candidato = format!("{pasta}/{nome_final}");
                let em_anexos = ocupados.contains(&candidato);
                let em_disco_de_outro = self.cofre().existe(&candidato)
                    && caminho_gravado.as_deref() != Some(candidato.as_str());
                if !em_anexos && !em_disco_de_outro {
                    break;
                }
                nome_final = format!("{base} ({contador}){ext}");
                contador += 1;
            }

            let caminho_anexo = format!("{pasta}/{nome_final}");
            if caminho_gravado.as_deref() != Some(caminho_anexo.as_str()) {
                if let Some(antigo) = caminho_gravado.take() {
                    let _ = self.cofre().remover(&antigo);
                }
                self.cofre().gravar_binario(&caminho_anexo, dados)?;
                caminho_gravado = Some(caminho_anexo.clone());
            }

            ticket.attachments.push(Anexo {
                name: nome_final.clone(),
                path: caminho_anexo,
            });
            registrar_atividade(
                ticket,
                &autor_efetivo,
                &format!("anexou \"{nome_final}\""),
                agora,
            );
            Ok(true)
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn anexo_recusa_caminho_fora_da_pasta_de_anexos() {
        assert!(validar_caminho_anexo("").is_err());
        assert!(validar_caminho_anexo("Notas/nota.md").is_err());
        assert!(validar_caminho_anexo(".ai-kanban/anexos").is_err());
        assert!(validar_caminho_anexo(".ai-kanban/anexos/").is_err());
        assert!(validar_caminho_anexo("../.ai-kanban/anexos/a.png").is_err());
        assert!(validar_caminho_anexo(".ai-kanban/anexos/../segredo.txt").is_err());
        assert!(validar_caminho_anexo("/etc/passwd").is_err());
        assert!(validar_caminho_anexo(r"\Windows\win.ini").is_err());
        assert!(validar_caminho_anexo(r"C:\temp\a.png").is_err());
        assert!(validar_caminho_anexo(".ai-kanban/arquivados/ticket.md").is_err());

        assert_eq!(
            validar_caminho_anexo(r".ai-kanban\anexos\Quadro\PRJ-1\foto.png"),
            Ok(".ai-kanban/anexos/Quadro/PRJ-1/foto.png".to_string())
        );
    }

    #[test]
    fn resolver_e_ler_anexo_no_disco_funcionam_dentro_da_pasta() {
        let dir = tempfile::tempdir().unwrap();
        let pasta = dir.path().join(".ai-kanban/anexos/Quadro/PRJ-1");
        fs::create_dir_all(&pasta).unwrap();
        fs::write(pasta.join("foto.png"), b"png-bytes").unwrap();

        let lido =
            ler_anexo_no_disco(dir.path(), r".ai-kanban\anexos\Quadro\PRJ-1\foto.png").unwrap();
        assert_eq!(lido, b"png-bytes");
        assert!(
            ler_anexo_no_disco(dir.path(), ".ai-kanban/anexos/Quadro/PRJ-1/missing.png").is_err()
        );
    }
}
