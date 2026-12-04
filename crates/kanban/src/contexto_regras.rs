//! Contexto e Regras (AIE-56): registro, por quadro, do campo "Contexto e Regras" dos tickets concluídos.
//!
//! A nota `Contexto e Regras do projeto.md` fica na pasta do quadro, com uma seção `## <CHAVE> <Título>`
//! por ticket. O texto só é gravado quando o ticket entra numa coluna marcada como concluída; se o ticket
//! for reaberto e concluído de novo com o campo alterado, a seção ganha um adendo datado (`### Adendo`).

use crate::quadro::analisar_quadro;
use crate::servico::ServicoKanban;
use crate::ticket::Agora;
use crate::tipos::Ticket;

/// Nome (sem extensão) da nota de registro, uma por quadro, na pasta do quadro.
pub const NOME_NOTA_CONTEXTO: &str = "Contexto e Regras do projeto";

/// Prefixo do título dos adendos acrescentados quando o campo muda depois de um novo fechamento.
const PREFIXO_ADENDO: &str = "### Adendo";

/// Legenda gravada no início da nota de registro.
const LEGENDA_NOTA: &str = "Decisões, restrições e regras registradas ao concluir cada ticket deste quadro, uma seção por ticket. Se um ticket for reaberto e concluído de novo com o texto alterado, o novo texto entra como adendo datado.";

/// Instrução curta devolvida pelas tools de leitura quando o quadro já tem a nota de registro.
pub fn instrucao_nota_contexto(caminho_nota: &str) -> String {
    format!(
        "Há decisões e regras de tickets já concluídos deste quadro em \"{caminho_nota}\" (uma seção por ticket, com adendos datados). Quando forem relevantes para a demanda, leia a nota (ou só a seção do ticket relacionado) com get_section; não é preciso lê-la inteira."
    )
}

/// Caminho da nota de registro de um quadro: na mesma pasta do arquivo do quadro.
pub fn caminho_nota_contexto(caminho_quadro: &str) -> String {
    let normalizado = caminho_quadro.replace('\\', "/");
    match normalizado.rsplit_once('/') {
        Some((pasta, _)) if !pasta.is_empty() => format!("{pasta}/{NOME_NOTA_CONTEXTO}.md"),
        _ => format!("{NOME_NOTA_CONTEXTO}.md"),
    }
}

/// Dados de um ticket concluído a registrar na nota.
pub struct EntradaContexto<'a> {
    /// Nome do arquivo do quadro, sem extensão (alvo do `up:` do frontmatter).
    pub nome_quadro: &'a str,
    /// Chave do ticket (`AIE-56`), quando existe.
    pub chave: Option<&'a str>,
    /// Título de exibição do ticket, sem a chave.
    pub titulo: &'a str,
    /// Texto do campo Contexto e Regras.
    pub texto: &'a str,
    /// Data do registro (`dd/MM/yyyy`), usada no título do adendo.
    pub data: &'a str,
}

impl EntradaContexto<'_> {
    fn rotulo(&self) -> String {
        let titulo = self.titulo.replace(['\r', '\n'], " ");
        let titulo = titulo.trim();
        match self.chave.map(str::trim).filter(|c| !c.is_empty()) {
            Some(chave) if titulo.is_empty() => chave.to_string(),
            Some(chave) => format!("{chave} {titulo}"),
            None => titulo.to_string(),
        }
    }

    fn cabecalho_corresponde(&self, texto_cabecalho: &str) -> bool {
        let texto = texto_cabecalho.trim();
        match self.chave.map(str::trim).filter(|c| !c.is_empty()) {
            Some(chave) => {
                texto == chave
                    || texto
                        .strip_prefix(chave)
                        .is_some_and(|resto| resto.starts_with(' '))
            }
            None => texto == self.rotulo(),
        }
    }
}

struct Secao {
    cabecalho: String,
    corpo: Vec<String>,
}

fn abre_ou_fecha_cerca(linha: &str) -> bool {
    let t = linha.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

/// Texto de um título Markdown (`# a` a `###### a`), se a linha for um.
fn texto_de_titulo(linha: &str) -> Option<&str> {
    let sem_recuo = linha.trim_start();
    let hashes = sem_recuo.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let resto = sem_recuo[hashes..].strip_prefix(' ')?.trim();
    (!resto.is_empty()).then_some(resto)
}

/// Normaliza o texto do campo para a nota: quebras `\n`, sem espaços no fim das linhas e títulos
/// Markdown (fora de blocos de código) viram negrito, para não criarem seções na nota de registro.
pub fn sanear_texto(texto: &str) -> String {
    let mut em_cerca = false;
    let mut saida: Vec<String> = Vec::new();
    for linha in texto.replace("\r\n", "\n").lines() {
        if abre_ou_fecha_cerca(linha) {
            em_cerca = !em_cerca;
            saida.push(linha.trim_end().to_string());
        } else if let Some(titulo) = texto_de_titulo(linha).filter(|_| !em_cerca) {
            saida.push(format!("**{titulo}**"));
        } else {
            saida.push(linha.trim_end().to_string());
        }
    }
    saida.join("\n").trim().to_string()
}

fn dividir_nota(conteudo: &str) -> (String, Vec<Secao>) {
    let texto = conteudo.replace("\r\n", "\n");
    let mut preambulo: Vec<&str> = Vec::new();
    let mut secoes: Vec<Secao> = Vec::new();
    let mut em_cerca = false;
    for linha in texto.lines() {
        if abre_ou_fecha_cerca(linha) {
            em_cerca = !em_cerca;
        }
        let eh_secao = !em_cerca && linha.starts_with("## ");
        if eh_secao {
            secoes.push(Secao {
                cabecalho: linha.to_string(),
                corpo: Vec::new(),
            });
        } else if let Some(atual) = secoes.last_mut() {
            atual.corpo.push(linha.to_string());
        } else {
            preambulo.push(linha);
        }
    }
    (preambulo.join("\n").trim_end().to_string(), secoes)
}

fn montar_nota(preambulo: &str, secoes: &[Secao]) -> String {
    let mut saida = preambulo.trim_end().to_string();
    for secao in secoes {
        saida.push_str("\n\n");
        saida.push_str(&secao.cabecalho);
        let corpo = secao.corpo.join("\n");
        let corpo = corpo.trim();
        if !corpo.is_empty() {
            saida.push_str("\n\n");
            saida.push_str(corpo);
        }
    }
    saida.push('\n');
    saida
}

fn preambulo_novo(nome_quadro: &str) -> String {
    let alvo = nome_quadro.replace('"', "'");
    format!(
        "---\ntags:\n  - contexto-regras\n  - kanban\nup: \"[[{alvo}]]\"\n---\n\n# {NOME_NOTA_CONTEXTO}\n\n> {LEGENDA_NOTA}"
    )
}

/// Texto do último registro da seção: o do último adendo ou, sem adendos, o corpo inicial.
fn ultimo_registro(corpo: &[String]) -> String {
    let mut em_cerca = false;
    let mut inicio = 0usize;
    for (i, linha) in corpo.iter().enumerate() {
        if abre_ou_fecha_cerca(linha) {
            em_cerca = !em_cerca;
        }
        if !em_cerca && linha.starts_with(PREFIXO_ADENDO) {
            inicio = i + 1;
        }
    }
    corpo[inicio..].join("\n").trim().to_string()
}

/// Aplica o registro de um ticket concluído sobre o conteúdo atual da nota (`None` = nota inexistente).
/// Devolve o novo conteúdo, ou `None` quando não há nada a gravar (campo vazio ou sem alteração).
pub fn registrar_na_nota(atual: Option<&str>, entrada: &EntradaContexto<'_>) -> Option<String> {
    let texto = sanear_texto(entrada.texto);
    if texto.is_empty() {
        return None;
    }

    let (preambulo, mut secoes) = match atual {
        Some(conteudo) => dividir_nota(conteudo),
        None => (preambulo_novo(entrada.nome_quadro), Vec::new()),
    };

    let posicao = secoes.iter().position(|s| {
        s.cabecalho
            .strip_prefix("## ")
            .is_some_and(|c| entrada.cabecalho_corresponde(c))
    });

    match posicao {
        None => secoes.push(Secao {
            cabecalho: format!("## {}", entrada.rotulo()),
            corpo: texto.lines().map(str::to_string).collect(),
        }),
        Some(indice) => {
            if ultimo_registro(&secoes[indice].corpo) == texto {
                return None;
            }
            let corpo = &mut secoes[indice].corpo;
            while corpo.last().is_some_and(|l| l.trim().is_empty()) {
                corpo.pop();
            }
            corpo.push(String::new());
            corpo.push(format!("{PREFIXO_ADENDO} {}", entrada.data));
            corpo.push(String::new());
            corpo.extend(texto.lines().map(str::to_string));
        }
    }

    Some(montar_nota(&preambulo, &secoes))
}

/// Parte `dd/MM/yyyy` do carimbo `dd/MM/yyyy, HH:mm:ss`.
fn data_do_registro(agora: &Agora) -> String {
    agora
        .pt_br
        .split(',')
        .next()
        .unwrap_or(&agora.pt_br)
        .trim()
        .to_string()
}

impl ServicoKanban {
    /// Nota de Contexto e Regras do quadro, se já existir.
    pub fn nota_contexto_do_quadro(&self, caminho_quadro: &str) -> Option<String> {
        if caminho_quadro.trim().is_empty() {
            return None;
        }
        let caminho = caminho_nota_contexto(caminho_quadro);
        self.cofre().existe(&caminho).then_some(caminho)
    }

    /// Nota de Contexto e Regras do quadro de um ticket: pelo quadro informado ou, sem ele, pela pasta
    /// do ticket e as pastas acima dela (a nota fica na pasta do quadro, ao lado da pasta dos cards).
    pub fn nota_contexto_do_ticket(
        &self,
        caminho_ticket: &str,
        caminho_quadro: &str,
    ) -> Option<String> {
        if let Some(nota) = self.nota_contexto_do_quadro(caminho_quadro) {
            return Some(nota);
        }
        let normalizado = caminho_ticket.replace('\\', "/");
        let mut pasta = normalizado.rsplit_once('/').map(|(p, _)| p.to_string());
        while let Some(atual) = pasta {
            let candidato = if atual.is_empty() {
                format!("{NOME_NOTA_CONTEXTO}.md")
            } else {
                format!("{atual}/{NOME_NOTA_CONTEXTO}.md")
            };
            if self.cofre().existe(&candidato) {
                return Some(candidato);
            }
            pasta = atual.rsplit_once('/').map(|(p, _)| p.to_string());
        }
        None
    }

    /// Registra o Contexto e Regras do ticket na nota do quadro quando `coluna_destino` é uma coluna
    /// de conclusão. Não grava com o campo vazio nem quando o texto é igual ao último registro.
    /// Best effort: uma falha aqui não desfaz a movimentação do ticket.
    pub(crate) fn registrar_contexto_ao_concluir(
        &self,
        caminho_quadro: &str,
        ticket: &Ticket,
        coluna_destino: &str,
        agora: &Agora,
    ) {
        if caminho_quadro.trim().is_empty() || ticket.context_rules.trim().is_empty() {
            return;
        }
        let Ok(conteudo) = self.cofre().ler(caminho_quadro) else {
            return;
        };
        let quadro = analisar_quadro(&conteudo, caminho_quadro);
        let destino = coluna_destino.trim().to_lowercase();
        let concluida = quadro
            .columns
            .iter()
            .any(|c| c.name.trim().to_lowercase() == destino && c.done == Some(true));
        if !concluida {
            return;
        }

        let nome_quadro = caminho_quadro
            .replace('\\', "/")
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_end_matches(".md")
            .to_string();
        let titulo = ticket
            .title
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or(&ticket.file_title);
        let data = data_do_registro(agora);
        let entrada = EntradaContexto {
            nome_quadro: &nome_quadro,
            chave: ticket.key.as_deref(),
            titulo,
            texto: &ticket.context_rules,
            data: &data,
        };
        let caminho_nota = caminho_nota_contexto(caminho_quadro);
        let _ = self.cofre().atualizar(&caminho_nota, |atual| {
            Ok(registrar_na_nota(atual, &entrada))
        });
    }
}
