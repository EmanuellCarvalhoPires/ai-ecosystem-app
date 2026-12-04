//! Conteúdo de arquivos por tipo, com cache em memória e em disco
//! (porte de file-content.ts e content-cache.ts).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::extensoes::{tipo_do_arquivo, TipoArquivo};
use crate::leitor_docx::{analisar_docx, Paragrafo};
use crate::leitor_pdf::extrair_paginas_pdf;
use crate::leitor_xlsx::{analisar_xlsx, Aba};
use crate::persistencia::BancoIndice;
use crate::tabular::analisar_delimitado;
use crate::texto::aparar_js;

/// Limite de bytes em memória do cache (o padrão do plugin: 64 MiB).
pub const LIMITE_CACHE_BYTES: usize = 64 * 1024 * 1024;
/// Maior arquivo de texto ou código que o leitor aceita.
pub const LIMITE_TEXTO_BYTES: u64 = 5 * 1024 * 1024;
/// Maior arquivo binário (xlsx, docx, pdf) que o leitor aceita.
pub const LIMITE_BINARIO_BYTES: u64 = 50 * 1024 * 1024;

const BINARIAS: [&str; 3] = ["xlsx", "docx", "pdf"];

/// Conteúdo de um arquivo interpretado pelo tipo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conteudo {
    pub tipo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linhas: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abas: Option<Vec<Aba>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paragrafos: Option<Vec<Paragrafo>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paginas: Option<Vec<String>>,
}

/// Arquivo a carregar, com a marca (tamanho e mtime) usada para validar os caches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArquivoRef {
    pub abs: PathBuf,
    pub extensao: String,
    pub tamanho: u64,
    pub mtime_ms: i64,
}

/// Verdadeiro quando o arquivo passa do que o leitor aceita para a extensão.
pub fn excede_limite_de_tamanho(extensao: &str, tamanho: u64) -> bool {
    let ext = aparar_js(extensao).to_lowercase();
    let limite = if BINARIAS.contains(&ext.as_str()) {
        LIMITE_BINARIO_BYTES
    } else {
        LIMITE_TEXTO_BYTES
    };
    tamanho > limite
}

/// Tamanho de um texto em caracteres como o JavaScript conta (unidades UTF-16).
fn comprimento_js(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Estimativa grosseira da memória de um conteúdo carregado, usada pelo limite de bytes do cache.
pub fn estimar_bytes(c: &Conteudo) -> usize {
    let mut caracteres = 0usize;
    for linha in c.linhas.iter().flatten() {
        caracteres += comprimento_js(linha) + 1;
    }
    for aba in c.abas.iter().flatten() {
        for linha in &aba.linhas {
            for celula in linha {
                caracteres += comprimento_js(celula);
            }
        }
    }
    for paragrafo in c.paragrafos.iter().flatten() {
        caracteres += comprimento_js(&paragrafo.texto);
    }
    for pagina in c.paginas.iter().flatten() {
        caracteres += comprimento_js(pagina);
    }
    64 + 2 * caracteres
}

/// Divide o texto em linhas por `\r?\n`, como `split(/\r?\n/)` do JavaScript:
/// um `\r` solto, ou no fim do texto, fica na linha.
pub fn dividir_linhas(texto: &str) -> Vec<String> {
    let pedacos: Vec<&str> = texto.split('\n').collect();
    let ultimo = pedacos.len() - 1;
    pedacos
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i < ultimo {
                p.strip_suffix('\r').unwrap_or(p).to_string()
            } else {
                p.to_string()
            }
        })
        .collect()
}

struct EntradaCache<T> {
    mtime_ms: i64,
    tamanho: u64,
    valor: T,
    bytes: usize,
    uso: u64,
}

/// Cache LRU de conteúdo, invalidado por mtime e tamanho. Limitado pelo número de entradas e
/// pelo total de bytes (porte de ContentCache).
pub struct CacheLru<T> {
    entradas: HashMap<String, EntradaCache<T>>,
    // Ordem de uso: o menor número é o menos recente.
    ordem: BTreeMap<u64, String>,
    contador: u64,
    bytes_total: usize,
    max_entradas: usize,
    max_bytes: usize,
}

impl<T: Clone> CacheLru<T> {
    pub fn novo(max_entradas: usize, max_bytes: usize) -> CacheLru<T> {
        CacheLru {
            entradas: HashMap::new(),
            ordem: BTreeMap::new(),
            contador: 0,
            bytes_total: 0,
            max_entradas,
            max_bytes,
        }
    }

    /// Entradas ilimitadas e 64 MiB, como o `new ContentCache()` do plugin.
    pub fn padrao() -> CacheLru<T> {
        CacheLru::novo(usize::MAX, LIMITE_CACHE_BYTES)
    }

    pub fn get(&mut self, chave: &str, mtime_ms: i64, tamanho: u64) -> Option<T> {
        let entrada = self.entradas.get(chave)?;
        if entrada.mtime_ms != mtime_ms || entrada.tamanho != tamanho {
            self.remover(chave);
            return None;
        }
        // Passa para o fim da fila: o mais recentemente usado.
        self.contador += 1;
        let novo_uso = self.contador;
        let entrada = self.entradas.get_mut(chave)?;
        self.ordem.remove(&entrada.uso);
        entrada.uso = novo_uso;
        self.ordem.insert(novo_uso, chave.to_string());
        Some(entrada.valor.clone())
    }

    pub fn set(&mut self, chave: &str, mtime_ms: i64, tamanho: u64, valor: T, bytes: usize) {
        self.remover(chave);
        // Uma entrada que sozinha passa do limite de bytes nunca é guardada.
        if bytes > self.max_bytes {
            return;
        }
        self.contador += 1;
        let uso = self.contador;
        self.entradas.insert(
            chave.to_string(),
            EntradaCache {
                mtime_ms,
                tamanho,
                valor,
                bytes,
                uso,
            },
        );
        self.ordem.insert(uso, chave.to_string());
        self.bytes_total += bytes;
        while self.entradas.len() > self.max_entradas || self.bytes_total > self.max_bytes {
            let Some(menos_recente) = self.ordem.values().next().cloned() else {
                break;
            };
            self.remover(&menos_recente);
        }
    }

    pub fn limpar(&mut self) {
        self.entradas.clear();
        self.ordem.clear();
        self.bytes_total = 0;
    }

    pub fn tamanho(&self) -> usize {
        self.entradas.len()
    }

    pub fn bytes(&self) -> usize {
        self.bytes_total
    }

    fn remover(&mut self, chave: &str) {
        if let Some(entrada) = self.entradas.remove(chave) {
            self.bytes_total -= entrada.bytes;
            self.ordem.remove(&entrada.uso);
        }
    }
}

/// Carregador de conteúdo: memória, depois banco (só docx, pdf e xlsx), depois disco.
/// É `Send + Sync`: o cache fica atrás de um Mutex.
pub struct ExtratorConteudo {
    cache: Mutex<CacheLru<Arc<Conteudo>>>,
    banco: Option<Arc<Mutex<BancoIndice>>>,
}

impl ExtratorConteudo {
    pub fn novo(banco: Option<Arc<Mutex<BancoIndice>>>) -> ExtratorConteudo {
        ExtratorConteudo {
            cache: Mutex::new(CacheLru::padrao()),
            banco,
        }
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, CacheLru<Arc<Conteudo>>> {
        // Um pânico noutra thread não deixa o cache inconsistente: segue com o estado atual.
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Lê e interpreta um arquivo. Ordem: memória, banco (só docx, pdf e xlsx) e disco; o que vem
    /// do disco ou do banco é guardado na memória, e o que vem do disco (docx, pdf, xlsx) também no banco.
    /// `None` para tipo "outro", arquivo grande demais ou qualquer erro de leitura.
    pub fn carregar(&self, arq: &ArquivoRef) -> Option<Arc<Conteudo>> {
        let chave = arq.abs.to_string_lossy().to_string();
        if let Some(c) = self.cache().get(&chave, arq.mtime_ms, arq.tamanho) {
            return Some(c);
        }

        let ext = aparar_js(&arq.extensao).to_lowercase();
        let tipo = tipo_do_arquivo(&ext);
        if tipo == TipoArquivo::Outro {
            return None;
        }
        if excede_limite_de_tamanho(&ext, arq.tamanho) {
            return None;
        }

        let binario = BINARIAS.contains(&ext.as_str());
        if binario {
            if let Some(c) = self.ler_do_banco(&chave, arq) {
                let c = Arc::new(c);
                let bytes = estimar_bytes(&c);
                self.cache()
                    .set(&chave, arq.mtime_ms, arq.tamanho, Arc::clone(&c), bytes);
                return Some(c);
            }
        }

        let conteudo = Arc::new(ler_conteudo(&arq.abs, &ext, tipo)?);
        let bytes = estimar_bytes(&conteudo);
        self.cache().set(
            &chave,
            arq.mtime_ms,
            arq.tamanho,
            Arc::clone(&conteudo),
            bytes,
        );
        if binario {
            self.gravar_no_banco(&chave, arq, &conteudo);
        }
        Some(conteudo)
    }

    /// Carrega em sequência (para uma thread de aquecimento); para quando `parar` vira true.
    pub fn aquecer(&self, arquivos: &[ArquivoRef], parar: &AtomicBool) {
        for arq in arquivos {
            if parar.load(Ordering::Relaxed) {
                break;
            }
            let _ = self.carregar(arq);
        }
    }

    /// Extração gravada no banco para a mesma versão (mtime e tamanho); qualquer falha é "não achou".
    fn ler_do_banco(&self, chave: &str, arq: &ArquivoRef) -> Option<Conteudo> {
        let banco = self.banco.as_ref()?;
        let json = banco
            .lock()
            .ok()?
            .ler_extracao(chave, arq.mtime_ms, arq.tamanho)
            .ok()??;
        serde_json::from_str::<Conteudo>(&json).ok()
    }

    /// Grava a extração no banco; falha de gravação não atrapalha a leitura.
    fn gravar_no_banco(&self, chave: &str, arq: &ArquivoRef, conteudo: &Conteudo) {
        let Some(banco) = self.banco.as_ref() else {
            return;
        };
        let Ok(json) = serde_json::to_string(conteudo) else {
            return;
        };
        if let Ok(mut banco) = banco.lock() {
            let _ = banco.gravar_extracao(chave, arq.mtime_ms, arq.tamanho, &json);
        }
    }
}

/// Lê e interpreta um arquivo do disco; `None` em qualquer erro.
fn ler_conteudo(abs: &Path, ext: &str, tipo: TipoArquivo) -> Option<Conteudo> {
    let tipo_texto = tipo.como_texto().to_string();
    match ext {
        "pdf" => {
            let dados = std::fs::read(abs).ok()?;
            let paginas = extrair_paginas_pdf(&dados).ok()?;
            Some(Conteudo {
                tipo: tipo_texto,
                linhas: None,
                abas: None,
                paragrafos: None,
                paginas: Some(paginas),
            })
        }
        "docx" => {
            let dados = std::fs::read(abs).ok()?;
            let paragrafos = analisar_docx(&dados).ok()?;
            Some(Conteudo {
                tipo: tipo_texto,
                linhas: None,
                abas: None,
                paragrafos: Some(paragrafos),
                paginas: None,
            })
        }
        "xlsx" => {
            let dados = std::fs::read(abs).ok()?;
            let abas = analisar_xlsx(&dados).ok()?;
            Some(Conteudo {
                tipo: tipo_texto,
                linhas: None,
                abas: Some(abas),
                paragrafos: None,
                paginas: None,
            })
        }
        _ => {
            // UTF-8 (bytes inválidos viram U+FFFD, como no Node) sem o BOM do início.
            let dados = std::fs::read(abs).ok()?;
            let lido = String::from_utf8_lossy(&dados);
            let texto = lido.strip_prefix('\u{feff}').unwrap_or(&lido);
            let linhas = dividir_linhas(texto);
            if ext == "csv" || ext == "tsv" {
                let celulas = analisar_delimitado(texto).linhas;
                return Some(Conteudo {
                    tipo: tipo_texto,
                    linhas: Some(linhas),
                    abas: Some(vec![Aba {
                        nome: String::new(),
                        linhas: celulas,
                    }]),
                    paragrafos: None,
                    paginas: None,
                });
            }
            Some(Conteudo {
                tipo: tipo_texto,
                linhas: Some(linhas),
                abas: None,
                paragrafos: None,
                paginas: None,
            })
        }
    }
}

/// Monta o `ArquivoRef` de um caminho lendo tamanho e mtime do disco; `None` se o arquivo não existe.
pub fn arquivo_ref(abs: &Path) -> Option<ArquivoRef> {
    let meta = std::fs::metadata(abs).ok()?;
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    // Como path.extname do Node: o ponto no início do nome não separa extensão.
    let nome = abs.file_name()?.to_string_lossy().to_string();
    let extensao = match nome.rfind('.') {
        Some(i) if i > 0 => nome[i + 1..].to_string(),
        _ => String::new(),
    };
    Some(ArquivoRef {
        abs: abs.to_path_buf(),
        extensao,
        tamanho: meta.len(),
        mtime_ms,
    })
}

/// Máximo de caracteres de texto guardados por arquivo no índice FTS5 de pastas indexadas.
pub const MAX_TEXTO_FTS: usize = 100_000;

/// Extrai texto plano de um arquivo suportado (código, texto, markdown, docx, pdf, xlsx, csv)
/// limitado a `max_chars` caracteres, para indexação FTS5.
pub(crate) fn extrair_texto_fts(
    abs: &Path,
    extensao: &str,
    tamanho: u64,
    max_chars: usize,
) -> Option<String> {
    let ext = aparar_js(extensao).to_lowercase();
    let tipo = tipo_do_arquivo(&ext);
    if tipo == TipoArquivo::Outro || excede_limite_de_tamanho(&ext, tamanho) {
        return None;
    }
    let conteudo = ler_conteudo(abs, &ext, tipo)?;
    let mut saida = String::new();
    let mut chars_contados = 0usize;
    let mut adicionar = |trecho: &str, sep: &str| {
        if chars_contados >= max_chars {
            return;
        }
        if !saida.is_empty() && !sep.is_empty() {
            saida.push_str(sep);
            chars_contados += sep.chars().count();
        }
        for c in trecho.chars() {
            if chars_contados >= max_chars {
                break;
            }
            saida.push(c);
            chars_contados += 1;
        }
    };
    for linha in conteudo.linhas.iter().flatten() {
        adicionar(linha, "\n");
    }
    for p in conteudo.paragrafos.iter().flatten() {
        adicionar(&p.texto, "\n");
    }
    for pag in conteudo.paginas.iter().flatten() {
        adicionar(pag, "\n");
    }
    for aba in conteudo.abas.iter().flatten() {
        for linha in &aba.linhas {
            adicionar(&linha.join("\t"), "\n");
        }
    }
    Some(saida)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::persistencia::ARQUIVO_INDICE;
    use std::io::{Cursor, Write};
    use std::sync::atomic::AtomicBool;
    use zip::write::SimpleFileOptions;

    // ---- ContentCache ----

    fn cache_de_texto(max_entradas: usize, max_bytes: usize) -> CacheLru<String> {
        CacheLru::novo(max_entradas, max_bytes)
    }

    #[test]
    fn cache_devolve_o_valor_quando_mtime_e_tamanho_batem() {
        let mut cache = CacheLru::<String>::padrao();
        cache.set("a", 1, 10, "x".to_string(), 10);
        assert_eq!(cache.get("a", 1, 10).as_deref(), Some("x"));
    }

    #[test]
    fn cache_descarta_a_entrada_quando_o_mtime_mudou() {
        let mut cache = CacheLru::<String>::padrao();
        cache.set("a", 1, 10, "x".to_string(), 10);
        assert_eq!(cache.get("a", 2, 10), None);
        assert_eq!(cache.tamanho(), 0);
    }

    #[test]
    fn cache_descarta_a_entrada_quando_o_tamanho_mudou() {
        let mut cache = CacheLru::<String>::padrao();
        cache.set("a", 1, 10, "x".to_string(), 10);
        assert_eq!(cache.get("a", 1, 11), None);
        assert_eq!(cache.tamanho(), 0);
    }

    #[test]
    fn cache_remove_a_entrada_menos_recente_ao_passar_de_max_entradas() {
        let mut cache = cache_de_texto(2, LIMITE_CACHE_BYTES);
        cache.set("a", 1, 10, "x".to_string(), 10);
        cache.set("b", 1, 10, "y".to_string(), 10);
        assert_eq!(cache.get("a", 1, 10).as_deref(), Some("x"));
        cache.set("c", 1, 10, "z".to_string(), 10);
        assert_eq!(cache.tamanho(), 2);
        assert_eq!(cache.get("b", 1, 10), None);
        assert_eq!(cache.get("a", 1, 10).as_deref(), Some("x"));
        assert_eq!(cache.get("c", 1, 10).as_deref(), Some("z"));
    }

    #[test]
    fn cache_limpar_esvazia_o_cache() {
        let mut cache = CacheLru::<String>::padrao();
        cache.set("a", 1, 10, "x".to_string(), 10);
        cache.limpar();
        assert_eq!(cache.tamanho(), 0);
        assert_eq!(cache.bytes(), 0);
    }

    #[test]
    fn cache_remove_as_entradas_mais_antigas_ao_passar_do_limite_de_bytes() {
        let mut cache = cache_de_texto(200, 100);
        cache.set("a", 1, 10, "x".to_string(), 40);
        cache.set("b", 1, 10, "y".to_string(), 40);
        cache.set("c", 1, 10, "z".to_string(), 40);
        assert_eq!(cache.tamanho(), 2);
        assert_eq!(cache.bytes(), 80);
        assert_eq!(cache.get("a", 1, 10), None);
        assert_eq!(cache.get("b", 1, 10).as_deref(), Some("y"));
        assert_eq!(cache.get("c", 1, 10).as_deref(), Some("z"));
    }

    #[test]
    fn cache_nao_guarda_uma_entrada_maior_que_o_limite_de_bytes() {
        let mut cache = cache_de_texto(200, 100);
        cache.set("grande", 1, 10, "x".to_string(), 150);
        assert_eq!(cache.tamanho(), 0);
        assert_eq!(cache.bytes(), 0);
        assert_eq!(cache.get("grande", 1, 10), None);
    }

    #[test]
    fn cache_regravar_a_mesma_chave_ajusta_o_total_de_bytes() {
        let mut cache = cache_de_texto(200, 100);
        cache.set("a", 1, 10, "x".to_string(), 40);
        cache.set("a", 2, 10, "y".to_string(), 70);
        assert_eq!(cache.tamanho(), 1);
        assert_eq!(cache.bytes(), 70);
        assert_eq!(cache.get("a", 2, 10).as_deref(), Some("y"));
    }

    #[test]
    fn cache_desconta_os_bytes_quando_get_descarta_por_mtime() {
        let mut cache = cache_de_texto(200, 100);
        cache.set("a", 1, 10, "x".to_string(), 40);
        assert_eq!(cache.get("a", 2, 10), None);
        assert_eq!(cache.bytes(), 0);
        assert_eq!(cache.tamanho(), 0);
    }

    fn so_linhas(linhas: &[&str]) -> Conteudo {
        Conteudo {
            tipo: "texto".to_string(),
            linhas: Some(linhas.iter().map(|l| l.to_string()).collect()),
            abas: None,
            paragrafos: None,
            paginas: None,
        }
    }

    #[test]
    fn estimar_bytes_segue_a_formula_64_mais_2_vezes_caracteres_de_um_texto_de_2_linhas() {
        assert_eq!(estimar_bytes(&so_linhas(&["ab", "c"])), 64 + 2 * 5);
    }

    #[test]
    fn estimar_bytes_conta_unidades_utf16() {
        // Um emoji fora do plano básico ocupa 2 unidades UTF-16 no JavaScript.
        assert_eq!(estimar_bytes(&so_linhas(&["😀"])), 64 + 2 * 3);
    }

    // ---- carregar ----

    fn montar_zip(arquivos: &[(&str, String)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            for (nome, conteudo) in arquivos {
                zip.start_file(*nome, SimpleFileOptions::default()).unwrap();
                zip.write_all(conteudo.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    fn criar_xlsx() -> Vec<u8> {
        let ns = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;
        let ns_r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        montar_zip(&[
            (
                "xl/workbook.xml",
                format!(
                    r#"<workbook {ns} xmlns:r="{ns_r}"><sheets><sheet name="Clientes" sheetId="1" r:id="rId1"/><sheet name="Notas" sheetId="2" r:id="rId2"/></sheets></workbook>"#
                ),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="worksheet" Target="worksheets/sheet2.xml"/></Relationships>"#.to_string(),
            ),
            (
                "xl/worksheets/sheet1.xml",
                format!(
                    r#"<worksheet {ns}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Alfa</t></is></c><c r="B1"><v>7</v></c></row></sheetData></worksheet>"#
                ),
            ),
            (
                "xl/worksheets/sheet2.xml",
                format!(
                    r#"<worksheet {ns}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Outra aba</t></is></c></row></sheetData></worksheet>"#
                ),
            ),
        ])
    }

    fn criar_docx() -> Vec<u8> {
        montar_zip(&[(
            "word/document.xml",
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Titulo</w:t></w:r></w:p><w:p><w:r><w:t>Corpo do texto</w:t></w:r></w:p></w:body></w:document>"#.to_string(),
        )])
    }

    fn criar_pdf(textos: &[&str]) -> Vec<u8> {
        use lopdf::content::{Content, Operation};
        use lopdf::{dictionary, Document, Object, Stream};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Courier",
            "Encoding" => "WinAnsiEncoding",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let mut kids: Vec<Object> = Vec::new();
        for texto in textos {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 24.into()]),
                    Operation::new("Td", vec![50.into(), 700.into()]),
                    Operation::new("Tj", vec![Object::string_literal(*texto)]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Contents" => content_id,
            });
            kids.push(page_id.into());
        }
        let contagem = kids.len() as i64;
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => contagem,
                "Resources" => resources_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    /// Grava o arquivo na pasta e devolve a referência lida do disco.
    fn arquivo(pasta: &Path, nome: &str, conteudo: &[u8]) -> ArquivoRef {
        let abs = pasta.join(nome);
        std::fs::write(&abs, conteudo).unwrap();
        arquivo_ref(&abs).unwrap()
    }

    fn texto(c: &Conteudo) -> &Vec<String> {
        c.linhas.as_ref().unwrap()
    }

    #[test]
    fn le_um_ts_com_3_linhas_como_codigo() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(
            pasta.path(),
            "trecho.ts",
            b"const a = 1;\nconst b = 2;\nconst c = 3;",
        );
        let c = ext.carregar(&r).unwrap();
        assert_eq!(c.tipo, "codigo");
        assert_eq!(texto(&c).len(), 3);
    }

    #[test]
    fn interpreta_um_csv_em_abas_com_delimitador_ponto_e_virgula() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "tabela.csv", b"a;b\n1;2");
        let c = ext.carregar(&r).unwrap();
        assert_eq!(c.tipo, "tabela");
        let abas = c.abas.as_ref().unwrap();
        assert_eq!(abas[0].nome, "");
        assert_eq!(
            abas[0].linhas,
            vec![
                vec!["a".to_string(), "b".to_string()],
                vec!["1".to_string(), "2".to_string()]
            ]
        );
        assert_eq!(texto(&c), &vec!["a;b".to_string(), "1;2".to_string()]);
    }

    #[test]
    fn remove_o_bom_inicial_de_um_csv_nas_linhas_e_nas_abas() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "bom.csv", "\u{feff}a;b\n1;2".as_bytes());
        let c = ext.carregar(&r).unwrap();
        assert_eq!(texto(&c)[0], "a;b");
        assert_eq!(c.abas.as_ref().unwrap()[0].linhas[0][0], "a");
    }

    #[test]
    fn remove_o_bom_inicial_de_um_ts_nas_linhas() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(
            pasta.path(),
            "bom.ts",
            "\u{feff}const a = 1;\nconst b = 2;".as_bytes(),
        );
        let c = ext.carregar(&r).unwrap();
        assert_eq!(texto(&c)[0], "const a = 1;");
        assert!(!texto(&c)[0].starts_with('\u{feff}'));
    }

    #[test]
    fn le_as_abas_de_um_xlsx_valido() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "planilha.xlsx", &criar_xlsx());
        let c = ext.carregar(&r).unwrap();
        assert_eq!(c.tipo, "tabela");
        let abas = c.abas.as_ref().unwrap();
        let nomes: Vec<&str> = abas.iter().map(|a| a.nome.as_str()).collect();
        assert_eq!(nomes, vec!["Clientes", "Notas"]);
        assert_eq!(abas[0].linhas[0], vec!["Alfa".to_string(), "7".to_string()]);
    }

    #[test]
    fn le_os_paragrafos_de_um_docx_valido() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "doc.docx", &criar_docx());
        let c = ext.carregar(&r).unwrap();
        assert_eq!(c.tipo, "documento");
        let paragrafos = c.paragrafos.as_ref().unwrap();
        assert!(!paragrafos.is_empty());
        assert_eq!(paragrafos[0].texto, "Titulo");
        assert_eq!(paragrafos[0].nivel, Some(1));
    }

    #[test]
    fn devolve_as_paginas_de_um_pdf_de_2_paginas() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(
            pasta.path(),
            "relatorio.pdf",
            &criar_pdf(&["primeira", "segunda"]),
        );
        let c = ext.carregar(&r).unwrap();
        assert_eq!(c.tipo, "documento");
        assert_eq!(
            c.paginas,
            Some(vec!["primeira".to_string(), "segunda".to_string()])
        );
    }

    #[test]
    fn na_segunda_chamada_com_o_mesmo_mtime_e_tamanho_usa_o_cache() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "cache.pdf", &criar_pdf(&["um", "dois"]));
        let primeira = ext.carregar(&r).unwrap();
        // Sem o arquivo no disco, só o cache em memória consegue responder.
        std::fs::remove_file(&r.abs).unwrap();
        let segunda = ext.carregar(&r).unwrap();
        assert!(Arc::ptr_eq(&primeira, &segunda));
    }

    #[test]
    fn devolve_none_para_extensao_nao_suportada() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "pacote.zip", b"PK");
        assert!(ext.carregar(&r).is_none());
        assert_eq!(ext.cache().tamanho(), 0);
    }

    #[test]
    fn devolve_none_sem_ler_o_arquivo_quando_passa_do_limite_de_texto() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "grande.txt", b"conteudo");
        let acima = ArquivoRef {
            tamanho: LIMITE_TEXTO_BYTES + 1,
            ..r
        };
        assert!(ext.carregar(&acima).is_none());
        assert_eq!(ext.cache().tamanho(), 0);
    }

    #[test]
    fn devolve_none_quando_o_pdf_passa_do_limite_binario() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "enorme.pdf", &criar_pdf(&["x"]));
        let acima = ArquivoRef {
            tamanho: LIMITE_BINARIO_BYTES + 1,
            ..r
        };
        assert!(ext.carregar(&acima).is_none());
        assert_eq!(ext.cache().tamanho(), 0);
    }

    #[test]
    fn devolve_none_sem_panico_quando_o_xlsx_esta_corrompido() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "quebrado.xlsx", &[1, 2, 3, 4, 5]);
        assert!(ext.carregar(&r).is_none());
        assert_eq!(ext.cache().tamanho(), 0);
    }

    #[test]
    fn txt_de_6_mb_da_none() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let r = arquivo(pasta.path(), "seis.txt", &vec![b'a'; 6 * 1024 * 1024]);
        assert_eq!(r.tamanho, 6 * 1024 * 1024);
        assert!(ext.carregar(&r).is_none());
    }

    #[test]
    fn limites_por_extensao() {
        assert!(!excede_limite_de_tamanho("txt", LIMITE_TEXTO_BYTES));
        assert!(excede_limite_de_tamanho("txt", LIMITE_TEXTO_BYTES + 1));
        assert!(!excede_limite_de_tamanho(" PDF ", LIMITE_BINARIO_BYTES));
        assert!(excede_limite_de_tamanho("docx", LIMITE_BINARIO_BYTES + 1));
    }

    #[test]
    fn pdf_lido_por_um_extrator_novo_vem_do_banco() {
        let pasta = tempfile::tempdir().unwrap();
        let banco = BancoIndice::abrir(
            &pasta.path().join(ARQUIVO_INDICE),
            &pasta.path().join("cofre"),
        )
        .unwrap();
        let banco = Arc::new(Mutex::new(banco));
        let r = arquivo(pasta.path(), "banco.pdf", &criar_pdf(&["alfa", "beta"]));

        let primeiro = ExtratorConteudo::novo(Some(Arc::clone(&banco)));
        let do_disco = primeiro.carregar(&r).unwrap();
        assert_eq!(
            do_disco.paginas,
            Some(vec!["alfa".to_string(), "beta".to_string()])
        );

        // Sem o PDF no disco e com memória vazia, só o banco pode responder.
        std::fs::remove_file(&r.abs).unwrap();
        let segundo = ExtratorConteudo::novo(Some(Arc::clone(&banco)));
        let do_banco = segundo.carregar(&r).unwrap();
        assert_eq!(*do_banco, *do_disco);
        assert_eq!(segundo.cache().tamanho(), 1);

        // Sem banco, o mesmo pedido falha (o arquivo não existe mais).
        assert!(ExtratorConteudo::novo(None).carregar(&r).is_none());

        // Outra versão do arquivo (tamanho diferente) não reaproveita a extração gravada.
        let outra = ArquivoRef {
            tamanho: r.tamanho + 1,
            ..r.clone()
        };
        assert!(ExtratorConteudo::novo(Some(banco))
            .carregar(&outra)
            .is_none());
    }

    #[test]
    fn texto_nao_vai_para_o_banco() {
        let pasta = tempfile::tempdir().unwrap();
        let banco = BancoIndice::abrir(
            &pasta.path().join(ARQUIVO_INDICE),
            &pasta.path().join("cofre"),
        )
        .unwrap();
        let banco = Arc::new(Mutex::new(banco));
        let r = arquivo(pasta.path(), "a.txt", b"oi");
        let ext = ExtratorConteudo::novo(Some(Arc::clone(&banco)));
        assert!(ext.carregar(&r).is_some());
        let gravado = banco
            .lock()
            .unwrap()
            .ler_extracao(&r.abs.to_string_lossy(), r.mtime_ms, r.tamanho)
            .unwrap();
        assert_eq!(gravado, None);
    }

    #[test]
    fn aquecer_carrega_em_sequencia_e_respeita_parar() {
        let pasta = tempfile::tempdir().unwrap();
        let ext = ExtratorConteudo::novo(None);
        let a = arquivo(pasta.path(), "a.txt", b"a");
        let b = arquivo(pasta.path(), "b.txt", b"b");
        let parar = AtomicBool::new(false);
        ext.aquecer(&[a.clone(), b.clone()], &parar);
        assert_eq!(ext.cache().tamanho(), 2);

        let outro = ExtratorConteudo::novo(None);
        let parar = AtomicBool::new(true);
        outro.aquecer(&[a, b], &parar);
        assert_eq!(outro.cache().tamanho(), 0);
    }

    #[test]
    fn extrator_e_send_e_sync() {
        fn exige<T: Send + Sync>() {}
        exige::<ExtratorConteudo>();
    }

    #[test]
    fn dividir_linhas_segue_o_split_do_js() {
        assert_eq!(dividir_linhas("a\r\nb\nc"), vec!["a", "b", "c"]);
        assert_eq!(dividir_linhas("a\r"), vec!["a\r"]);
        assert_eq!(dividir_linhas(""), vec![""]);
        assert_eq!(dividir_linhas("a\n"), vec!["a", ""]);
    }

    #[test]
    fn arquivo_ref_le_extensao_tamanho_e_mtime() {
        let pasta = tempfile::tempdir().unwrap();
        let r = arquivo(pasta.path(), "x.CSV", b"abc");
        assert_eq!(r.extensao, "CSV");
        assert_eq!(r.tamanho, 3);
        assert!(r.mtime_ms > 0);
        let oculto = arquivo(pasta.path(), ".bashrc", b"x");
        assert_eq!(oculto.extensao, "");
        assert!(arquivo_ref(&pasta.path().join("nao-existe.txt")).is_none());
    }
}
