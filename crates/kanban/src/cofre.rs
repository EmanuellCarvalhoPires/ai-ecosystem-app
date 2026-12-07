//! Acesso às notas do cofre no disco, resolução de links no padrão do Obsidian e gravação com releitura.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use ai_ecosystem_core::erros::{ErroNucleo, Resultado};
use ai_ecosystem_core::escrita::{self, SaidaAtualizacao, TENTATIVAS_PADRAO};
use ai_ecosystem_core::pastas::{garantir_pasta, gravar_atomico};
use ai_ecosystem_index::cofre::varrer;
use ai_ecosystem_index::links::ResolvedorLinks;

/// Quanto tempo o índice de arquivos do cofre vale antes de ser refeito (AIE-208).
const VALIDADE_INDICE: Duration = Duration::from_secs(15);

/// Índice dos arquivos visíveis do cofre, montado por uma varredura do disco.
struct IndiceArquivos {
    montado_em: Instant,
    caminhos: Arc<Vec<String>>,
    resolvedor: Arc<ResolvedorLinks>,
}

/// Porta de acesso às notas do cofre do Obsidian a partir da pasta raiz em disco.
#[derive(Clone)]
pub struct CofreNotas {
    raiz: PathBuf,
    gancho_teste: Option<Arc<dyn Fn() + Send + Sync>>,
    /// AIE-208: a varredura do cofre inteiro custa dezenas de milissegundos (milhares de arquivos) e
    /// rodava várias vezes por ação (mover card, editar campo). O índice é guardado por alguns segundos,
    /// refeito quando este processo cria, move ou remove arquivos e quando uma resolução não acha o arquivo.
    indice: Arc<Mutex<Option<IndiceArquivos>>>,
}

impl fmt::Debug for CofreNotas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CofreNotas")
            .field("raiz", &self.raiz)
            .field("gancho_teste", &self.gancho_teste.is_some())
            .finish()
    }
}

impl CofreNotas {
    /// Abre o cofre apontando para a pasta raiz `raiz`.
    pub fn abrir(raiz: PathBuf) -> Self {
        Self {
            raiz,
            gancho_teste: None,
            indice: Arc::new(Mutex::new(None)),
        }
    }

    /// Descarta o índice guardado; a próxima resolução varre o cofre de novo.
    pub fn invalidar_indice(&self) {
        *self.indice.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Índice dos arquivos do cofre: o guardado, se ainda válido, ou um novo (`forcar` refaz sempre).
    fn indice_arquivos(&self, forcar: bool) -> (Arc<Vec<String>>, Arc<ResolvedorLinks>) {
        let mut guarda = self.indice.lock().unwrap_or_else(PoisonError::into_inner);
        if !forcar {
            if let Some(indice) = guarda.as_ref() {
                if indice.montado_em.elapsed() < VALIDADE_INDICE {
                    return (Arc::clone(&indice.caminhos), Arc::clone(&indice.resolvedor));
                }
            }
        }
        let caminhos: Vec<String> = varrer(&self.raiz).arquivos.into_keys().collect();
        let resolvedor = Arc::new(ResolvedorLinks::novo(caminhos.iter().cloned()));
        let caminhos = Arc::new(caminhos);
        *guarda = Some(IndiceArquivos {
            montado_em: Instant::now(),
            caminhos: Arc::clone(&caminhos),
            resolvedor: Arc::clone(&resolvedor),
        });
        (caminhos, resolvedor)
    }

    /// Caminho da raiz do cofre em disco.
    pub fn raiz(&self) -> &Path {
        &self.raiz
    }

    /// Hook apenas para testes: é executado dentro de `atualizar` logo após a primeira leitura de cada chamada.
    #[doc(hidden)]
    pub fn com_gancho_de_teste(mut self, gancho: Arc<dyn Fn() + Send + Sync>) -> Self {
        self.gancho_teste = Some(gancho);
        self
    }

    /// Valida que `caminho` é relativo ao cofre e não escapa da raiz (`/` inicial, prefixo Windows ou `..` acima da raiz).
    pub(crate) fn resolver_no_cofre(
        &self,
        caminho: &str,
        permitir_vazio: bool,
    ) -> Resultado<(String, PathBuf)> {
        if caminho.starts_with('/') || caminho.starts_with('\\') || Path::new(caminho).is_absolute()
        {
            return Err(ErroNucleo::Modulo(format!(
                "Caminho inválido fora da raiz do cofre: {caminho}"
            )));
        }

        for comp in Path::new(caminho).components() {
            if matches!(comp, Component::Prefix(_) | Component::RootDir) {
                return Err(ErroNucleo::Modulo(format!(
                    "Caminho inválido fora da raiz do cofre: {caminho}"
                )));
            }
        }

        let mut segmentos: Vec<&str> = Vec::new();
        for seg in caminho.split(['/', '\\']) {
            match seg {
                "" | "." => {}
                ".." => {
                    if segmentos.pop().is_none() {
                        return Err(ErroNucleo::Modulo(format!(
                            "Caminho inválido fora da raiz do cofre: {caminho}"
                        )));
                    }
                }
                normal => segmentos.push(normal),
            }
        }

        if segmentos.is_empty() && !permitir_vazio {
            return Err(ErroNucleo::Modulo(
                "Caminho relativo do cofre vazio.".to_string(),
            ));
        }

        let mut abs = self.raiz.clone();
        for seg in &segmentos {
            abs.push(seg);
        }
        Ok((segmentos.join("/"), abs))
    }

    /// Lista os caminhos relativos (com `/`, em ordem alfabética) de todas as notas `.md`,
    /// ignorando qualquer pasta ou arquivo cujo nome comece com `.`.
    pub fn listar_markdown(&self) -> Vec<String> {
        varrer(&self.raiz)
            .arquivos
            .into_iter()
            .filter(|(_, arq)| arq.extensao == "md")
            .map(|(caminho, _)| caminho)
            .collect()
    }

    /// Lista os caminhos relativos (com `/`, em ordem alfabética) das notas `.md` dentro de uma pasta
    /// do cofre (e de suas subpastas), lendo só essa pasta do disco em vez de varrer o cofre inteiro.
    /// Pastas e arquivos cujo nome começa com `.` são ignorados; pasta inexistente devolve lista vazia.
    pub fn listar_markdown_na_pasta(&self, pasta: &str) -> Vec<String> {
        let Ok((relativa, abs)) = self.resolver_no_cofre(pasta, true) else {
            return Vec::new();
        };
        let mut encontrados = Vec::new();
        coletar_markdown(&abs, &relativa, &mut encontrados);
        encontrados.sort();
        encontrados
    }

    /// Informa se o caminho relativo (arquivo ou pasta, inclusive em pastas ocultas) existe no cofre.
    pub fn existe(&self, caminho: &str) -> bool {
        let Ok((_, abs)) = self.resolver_no_cofre(caminho, false) else {
            return false;
        };
        abs.exists()
    }

    /// Lê o conteúdo UTF-8 de um arquivo do cofre (inclusive em pastas ocultas).
    pub fn ler(&self, caminho: &str) -> Resultado<String> {
        let (_, abs) = self.resolver_no_cofre(caminho, false)?;
        if !abs.is_file() {
            return Err(ErroNucleo::Modulo(format!(
                "Arquivo não encontrado: {caminho}"
            )));
        }
        fs::read_to_string(&abs).map_err(|erro| {
            if erro.kind() == io::ErrorKind::NotFound {
                ErroNucleo::Modulo(format!("Arquivo não encontrado: {caminho}"))
            } else {
                ErroNucleo::arquivo(&abs)(erro)
            }
        })
    }

    /// Monta um `ResolvedorLinks` com todos os arquivos visíveis do cofre (não apenas `.md`), como o `metadataCache`.
    ///
    /// O índice pode vir do guardado (AIE-208); quem precisa do estado exato do disco usa [`Self::resolvedor_novo`].
    pub fn resolvedor(&self) -> Arc<ResolvedorLinks> {
        self.indice_arquivos(false).1
    }

    /// Como [`Self::resolvedor`], mas refazendo o índice se ele tem mais de `idade_minima`. Serve para
    /// o caso "não achei a nota": um índice recém-montado já é a resposta, e varrer de novo a cada
    /// leitura de um quadro com um card quebrado anularia o ganho do índice guardado.
    pub fn resolvedor_renovado(&self, idade_minima: Duration) -> Arc<ResolvedorLinks> {
        let velho = self
            .indice
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_none_or(|i| i.montado_em.elapsed() >= idade_minima);
        self.indice_arquivos(velho).1
    }

    /// Resolve `nome_ou_caminho` usando um índice já montado (`ObsidianVaultPort.resolvePath`).
    pub fn resolver_com_indice(
        resolvedor: &ResolvedorLinks,
        nome_ou_caminho: &str,
        origem: &str,
    ) -> String {
        let origem_norm = origem.replace('\\', "/");
        let bruto_norm = nome_ou_caminho.replace('\\', "/");
        // Primeiro tenta como veio (cobre notas cujo título já termina em ".md", salvas como "....md.md").
        if !bruto_norm.trim().is_empty() {
            if let Some(destino) = resolvedor.resolver(&bruto_norm, &origem_norm) {
                return destino;
            }
        }
        let limpo = nome_ou_caminho
            .strip_suffix(".md")
            .unwrap_or(nome_ou_caminho);
        if !limpo.trim().is_empty() && limpo != nome_ou_caminho {
            let limpo_norm = limpo.replace('\\', "/");
            if let Some(destino) = resolvedor.resolver(&limpo_norm, &origem_norm) {
                return destino;
            }
        }
        if nome_ou_caminho.ends_with(".md") {
            nome_ou_caminho.to_string()
        } else {
            format!("{nome_ou_caminho}.md")
        }
    }

    /// Resolve um nome ou caminho parcial para o caminho completo no cofre (`ObsidianVaultPort.resolvePath`).
    ///
    /// Se nada casar e o texto for só a chave de um ticket (ex.: `AIE-60`), procura a nota cujo nome
    /// começa com a chave (`AIE-60 Título do ticket.md`), preferindo a que está na pasta mais próxima
    /// da origem. Com mais de uma candidata empatada, não adivinha e mantém o resultado padrão.
    pub fn resolver(&self, nome_ou_caminho: &str, origem: &str) -> String {
        let (_, resolvedor) = self.indice_arquivos(false);
        let padrao = Self::resolver_com_indice(&resolvedor, nome_ou_caminho, origem);
        if self.existe(&padrao) {
            return padrao;
        }
        // Não achou: o índice guardado pode estar velho (arquivo criado por outro programa). Refaz uma vez.
        let (caminhos, resolvedor) = self.indice_arquivos(true);
        let padrao = Self::resolver_com_indice(&resolvedor, nome_ou_caminho, origem);
        if self.existe(&padrao) {
            return padrao;
        }
        achar_nota_pela_chave(&caminhos, nome_ou_caminho, origem).unwrap_or(padrao)
    }

    /// Cria a pasta (e eventuais pastas-pai) no caminho relativo informado.
    pub fn criar_pasta(&self, caminho: &str) -> Resultado<()> {
        if caminho.is_empty() || caminho == "." {
            return Ok(());
        }
        let (rel, abs) = self.resolver_no_cofre(caminho, true)?;
        if rel.is_empty() {
            return Ok(());
        }
        garantir_pasta(&abs)
    }

    /// Lê os bytes de um arquivo binário do cofre (inclusive em pastas ocultas como `.ai-kanban`).
    pub fn ler_binario(&self, caminho: &str) -> Resultado<Vec<u8>> {
        let (_, abs) = self.resolver_no_cofre(caminho, false)?;
        if !abs.is_file() {
            return Err(ErroNucleo::Modulo(format!(
                "Arquivo não encontrado: {caminho}"
            )));
        }
        fs::read(&abs).map_err(|erro| {
            if erro.kind() == io::ErrorKind::NotFound {
                ErroNucleo::Modulo(format!("Arquivo não encontrado: {caminho}"))
            } else {
                ErroNucleo::arquivo(&abs)(erro)
            }
        })
    }

    /// Grava bytes atomicamente no cofre (criando pastas-pai, inclusive em pastas ocultas).
    pub fn gravar_binario(&self, caminho: &str, dados: &[u8]) -> Resultado<()> {
        let (_, abs) = self.resolver_no_cofre(caminho, false)?;
        let novo = !abs.exists();
        gravar_atomico(&abs, dados)?;
        if novo {
            self.invalidar_indice();
        }
        Ok(())
    }

    /// Remove um arquivo do cofre (inclusive em pastas ocultas). Não erra se o caminho já não existir.
    pub fn remover(&self, caminho: &str) -> Resultado<()> {
        let (_, abs) = self.resolver_no_cofre(caminho, false)?;
        self.invalidar_indice();
        let meta = match fs::symlink_metadata(&abs) {
            Ok(m) => m,
            Err(erro) if erro.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(erro) => return Err(ErroNucleo::arquivo(&abs)(erro)),
        };
        let resultado = if meta.is_dir() {
            fs::remove_dir_all(&abs)
        } else {
            fs::remove_file(&abs)
        };
        match resultado {
            Ok(()) => Ok(()),
            Err(erro) if erro.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(erro) => Err(ErroNucleo::arquivo(&abs)(erro)),
        }
    }

    /// Move arquivo ou pasta (visível ou em pasta oculta). Retorna `false` se `de` não existir.
    pub fn mover(&self, de: &str, para: &str) -> Resultado<bool> {
        let (rel_de, abs_de) = self.resolver_no_cofre(de, false)?;
        let (rel_para, abs_para) = self.resolver_no_cofre(para, false)?;
        if !abs_de.exists() {
            return Ok(false);
        }
        if rel_de == rel_para {
            return Ok(true);
        }
        if let Some(pai) = abs_para.parent() {
            garantir_pasta(pai)?;
        }
        fs::rename(&abs_de, &abs_para).map_err(ErroNucleo::arquivo(&abs_para))?;
        self.invalidar_indice();
        Ok(true)
    }

    /// Lê, aplica `f` sobre o conteúdo atual e grava atomicamente somente se o arquivo não tiver mudado;
    /// em caso de alteração concorrente, relê e reaplica `f` automaticamente (`atualizar_com_releitura`).
    pub fn atualizar<F>(&self, caminho: &str, mut f: F) -> Resultado<SaidaAtualizacao>
    where
        F: FnMut(Option<&str>) -> Resultado<Option<String>>,
    {
        let (_, abs) = self.resolver_no_cofre(caminho, false)?;
        let mut primeira_leitura = true;
        let mut arquivo_novo = false;

        let saida = escrita::atualizar_com_releitura(&abs, TENTATIVAS_PADRAO, |atual| {
            if primeira_leitura {
                primeira_leitura = false;
                arquivo_novo = atual.is_none();
                if let Some(ref gancho) = self.gancho_teste {
                    gancho();
                }
            }
            f(atual)
        })?;
        if arquivo_novo {
            self.invalidar_indice();
        }
        Ok(saida)
    }
}

/// Percorre `dir` acumulando em `saida` os `.md` visíveis, com o caminho relativo `prefixo/nome`.
fn coletar_markdown(dir: &Path, prefixo: &str, saida: &mut Vec<String>) {
    let Ok(entradas) = fs::read_dir(dir) else {
        return;
    };
    for entrada in entradas.flatten() {
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if nome.starts_with('.') {
            continue;
        }
        let relativo = if prefixo.is_empty() {
            nome.clone()
        } else {
            format!("{prefixo}/{nome}")
        };
        let Ok(tipo) = entrada.file_type() else {
            continue;
        };
        if tipo.is_dir() {
            coletar_markdown(&entrada.path(), &relativo, saida);
        } else if tipo.is_file() && nome.to_lowercase().ends_with(".md") {
            saida.push(relativo);
        }
    }
}

/// Diz se o texto é só a chave de um ticket (`AIE-60`), com ou sem `.md`.
fn eh_chave_de_ticket(texto: &str) -> bool {
    let texto = texto.trim();
    let texto = texto.strip_suffix(".md").unwrap_or(texto);
    let Some((prefixo, numero)) = texto.split_once('-') else {
        return false;
    };
    let mut letras = prefixo.chars();
    letras.next().is_some_and(|c| c.is_ascii_alphabetic())
        && letras.all(|c| c.is_ascii_alphanumeric())
        && !numero.is_empty()
        && numero.chars().all(|c| c.is_ascii_digit())
}

/// Pasta de um caminho do cofre, em segmentos ("" na raiz).
fn segmentos_da_pasta(caminho: &str) -> Vec<String> {
    let norm = caminho.replace('\\', "/");
    let mut partes: Vec<String> = norm.split('/').map(str::to_lowercase).collect();
    partes.pop();
    partes
}

/// Acha a nota de um ticket a partir só da chave: o nome do arquivo começa com a chave e o próximo
/// caractere não é letra nem número (`AIE-6` não casa com `AIE-60 ...`). Entre várias, fica a mais
/// próxima da origem; se ainda empatar, devolve `None` para não editar o ticket errado.
fn achar_nota_pela_chave(caminhos: &[String], texto: &str, origem: &str) -> Option<String> {
    if !eh_chave_de_ticket(texto) {
        return None;
    }
    let chave = texto.trim();
    let chave = chave.strip_suffix(".md").unwrap_or(chave).to_lowercase();

    let candidatos: Vec<&String> = caminhos
        .iter()
        .filter(|caminho| {
            let nome = caminho.rsplit('/').next().unwrap_or(caminho).to_lowercase();
            nome.ends_with(".md")
                && nome
                    .strip_prefix(&chave)
                    .is_some_and(|resto| !resto.chars().next().is_some_and(char::is_alphanumeric))
        })
        .collect();

    match candidatos.as_slice() {
        [] => None,
        [unico] => Some((*unico).clone()),
        varios => {
            let pasta_origem = segmentos_da_pasta(origem);
            let proximidade = |caminho: &str| {
                segmentos_da_pasta(caminho)
                    .iter()
                    .zip(&pasta_origem)
                    .take_while(|(a, b)| a == b)
                    .count()
            };
            let melhor = varios.iter().map(|c| proximidade(c)).max()?;
            let mut empatados = varios.iter().filter(|c| proximidade(c) == melhor);
            let primeiro = empatados.next()?;
            if empatados.next().is_some() {
                None
            } else {
                Some((*primeiro).clone())
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn lista(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reconhece_chave_de_ticket() {
        assert!(eh_chave_de_ticket("AIE-60"));
        assert!(eh_chave_de_ticket("aie-60.md"));
        assert!(eh_chave_de_ticket("Q5Z-12"));
        assert!(!eh_chave_de_ticket("AIE-60 Título"));
        assert!(!eh_chave_de_ticket("Projetos/AIE-60"));
        assert!(!eh_chave_de_ticket("AIE-"));
        assert!(!eh_chave_de_ticket("Nota qualquer"));
    }

    #[test]
    fn chave_acha_a_nota_pelo_inicio_do_nome() {
        let caminhos = lista(&[
            "P/Q - Cards/AIE-6 Outro.md",
            "P/Q - Cards/AIE-60 Ao clicar.md",
            "P/Q - Cards/AIE-600 Mais um.md",
        ]);
        assert_eq!(
            achar_nota_pela_chave(&caminhos, "AIE-60", "P/Q.md").as_deref(),
            Some("P/Q - Cards/AIE-60 Ao clicar.md")
        );
        assert_eq!(
            achar_nota_pela_chave(&caminhos, "aie-6", "P/Q.md").as_deref(),
            Some("P/Q - Cards/AIE-6 Outro.md")
        );
        assert_eq!(achar_nota_pela_chave(&caminhos, "AIE-7", "P/Q.md"), None);
    }

    #[test]
    fn chave_repetida_prefere_a_pasta_da_origem_e_nao_adivinha_empate() {
        let caminhos = lista(&["A/Q - Cards/AIE-1 X.md", "B/Q - Cards/AIE-1 Y.md"]);
        assert_eq!(
            achar_nota_pela_chave(&caminhos, "AIE-1", "B/Q.md").as_deref(),
            Some("B/Q - Cards/AIE-1 Y.md")
        );
        assert_eq!(achar_nota_pela_chave(&caminhos, "AIE-1", ""), None);
    }
}
