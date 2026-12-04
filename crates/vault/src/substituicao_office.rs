//! Leitura, validação estrita e substituição em documentos Office OpenXML (`.docx` e `.xlsx`).
//!
//! - `.docx`: processa `word/document.xml`, cabeçalhos (`word/header*.xml`), rodapés
//!   (`word/footer*.xml`), notas de rodapé (`word/footnotes.xml`) e notas de fim
//!   (`word/endnotes.xml`), unindo placeholders que o Word dividiu em múltiplos `<w:r><w:t>`.
//! - `.xlsx`: processa `xl/sharedStrings.xml` (textos simples e rich text com `<r><t>`) e células
//!   inline `<is>` em `xl/worksheets/*.xml`.

use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Read, Write};

use zeroize::Zeroizing;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::agrupamentos::Agrupamento;
use crate::substituicao::{
    registrar_problema_unico, resolver_texto_estrito, ErroSubstituicao, ProblemaSubstituicao,
    SubstituicaoTrecho,
};

#[derive(Clone)]
struct NoTextoXml {
    tag_inicio: usize,
    tag_fim: usize,
    conteudo_decodificado: String,
}

impl std::fmt::Debug for NoTextoXml {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoTextoXml")
            .field("tag_inicio", &self.tag_inicio)
            .field("tag_fim", &self.tag_fim)
            .field("conteudo_len", &self.conteudo_decodificado.len())
            .finish()
    }
}

#[derive(Clone)]
struct EdicaoXml {
    inicio: usize,
    fim: usize,
    substituto: Zeroizing<String>,
}

impl std::fmt::Debug for EdicaoXml {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EdicaoXml")
            .field("inicio", &self.inicio)
            .field("fim", &self.fim)
            .field("substituto", &"***")
            .finish()
    }
}

/// Resultado da análise ou substituição de um pacote `.docx` ou `.xlsx`.
pub(crate) struct SaidaOffice {
    pub bytes: Option<Zeroizing<Vec<u8>>>,
    pub trocadas: usize,
    pub chaves_usadas: Vec<String>,
    pub total_referencias: usize,
}

pub(crate) fn processar_docx(
    bytes_origem: &[u8],
    agrupamentos: &[Agrupamento],
    dry_run: bool,
) -> Result<SaidaOffice, ErroSubstituicao> {
    processar_pacote_office(bytes_origem, agrupamentos, dry_run, TipoOffice::Docx)
}

pub(crate) fn processar_xlsx(
    bytes_origem: &[u8],
    agrupamentos: &[Agrupamento],
    dry_run: bool,
) -> Result<SaidaOffice, ErroSubstituicao> {
    processar_pacote_office(bytes_origem, agrupamentos, dry_run, TipoOffice::Xlsx)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TipoOffice {
    Docx,
    Xlsx,
}

fn deve_processar_entrada(tipo: TipoOffice, nome: &str) -> bool {
    match tipo {
        TipoOffice::Docx => {
            nome == "word/document.xml"
                || nome == "word/footnotes.xml"
                || nome == "word/endnotes.xml"
                || (nome.starts_with("word/header") && nome.ends_with(".xml"))
                || (nome.starts_with("word/footer") && nome.ends_with(".xml"))
        }
        TipoOffice::Xlsx => {
            nome == "xl/sharedStrings.xml"
                || (nome.starts_with("xl/worksheets/") && nome.ends_with(".xml"))
        }
    }
}

fn validar_estrutura_pacote(tipo: TipoOffice, nomes: &[String]) -> Result<(), ErroSubstituicao> {
    match tipo {
        TipoOffice::Docx => {
            if !nomes.iter().any(|n| n == "word/document.xml") {
                return Err(ErroSubstituicao::FormatoArquivoInvalido(
                    "Arquivo .docx inválido: word/document.xml não encontrado.".to_string(),
                ));
            }
        }
        TipoOffice::Xlsx => {
            let tem_planilha = nomes
                .iter()
                .any(|n| n.starts_with("xl/worksheets/") && n.ends_with(".xml"));
            let tem_workbook = nomes.iter().any(|n| n == "xl/workbook.xml");
            if !tem_planilha && !tem_workbook {
                return Err(ErroSubstituicao::FormatoArquivoInvalido(
                    "Arquivo .xlsx inválido: estrutura xl/ não encontrada.".to_string(),
                ));
            }
        }
    }
    Ok(())
}

fn processar_pacote_office(
    bytes_origem: &[u8],
    agrupamentos: &[Agrupamento],
    dry_run: bool,
    tipo: TipoOffice,
) -> Result<SaidaOffice, ErroSubstituicao> {
    let mut arquivo = ZipArchive::new(Cursor::new(bytes_origem)).map_err(|e| {
        ErroSubstituicao::FormatoArquivoInvalido(format!("Pacote ZIP inválido: {e}"))
    })?;

    let mut nomes = Vec::with_capacity(arquivo.len());
    for i in 0..arquivo.len() {
        let entrada = arquivo.by_index(i).map_err(|e| {
            ErroSubstituicao::FormatoArquivoInvalido(format!("Entrada ZIP inválida: {e}"))
        })?;
        nomes.push(entrada.name().to_string());
    }
    validar_estrutura_pacote(tipo, &nomes)?;

    let mut problemas: Vec<ProblemaSubstituicao> = Vec::new();
    let mut chaves_usadas: Vec<String> = Vec::new();
    let mut trocadas = 0usize;
    let mut total_referencias = 0usize;
    let mut partes_modificadas: BTreeMap<String, Zeroizing<Vec<u8>>> = BTreeMap::new();

    for nome in &nomes {
        if !deve_processar_entrada(tipo, nome) {
            continue;
        }
        let mut entrada = arquivo.by_name(nome).map_err(|e| {
            ErroSubstituicao::FormatoArquivoInvalido(format!("Falha ao ler {nome}: {e}"))
        })?;
        let mut conteudo = Zeroizing::new(String::new());
        entrada.read_to_string(&mut conteudo).map_err(|e| {
            ErroSubstituicao::FormatoArquivoInvalido(format!("{nome} não é UTF-8 válido: {e}"))
        })?;

        let blocos = match tipo {
            TipoOffice::Docx => coletar_blocos_docx(&conteudo)?,
            TipoOffice::Xlsx => {
                if nome == "xl/sharedStrings.xml" {
                    coletar_blocos_xlsx(&conteudo, "si")?
                } else {
                    coletar_blocos_xlsx(&conteudo, "is")?
                }
            }
        };

        let mut edicoes: Vec<EdicaoXml> = Vec::new();
        let modo_docx = tipo == TipoOffice::Docx;

        for nos in blocos {
            if nos.is_empty() {
                continue;
            }
            let res_bloco = processar_bloco_runs(&nos, agrupamentos, !dry_run, modo_docx);
            trocadas += res_bloco.trocadas;
            total_referencias += res_bloco.total_referencias;
            for c in res_bloco.chaves_usadas {
                if !chaves_usadas.contains(&c) {
                    chaves_usadas.push(c);
                }
            }
            for p in res_bloco.problemas {
                registrar_problema_unico(&mut problemas, p);
            }
            if !dry_run {
                edicoes.extend(res_bloco.edicoes);
            }
        }

        if !dry_run && !edicoes.is_empty() {
            let xml_novo = aplicar_edicoes_xml(&conteudo, edicoes);
            partes_modificadas.insert(nome.clone(), Zeroizing::new(xml_novo.as_bytes().to_vec()));
        }
    }

    if !problemas.is_empty() {
        return Err(ErroSubstituicao::ReferenciasInvalidas { problemas });
    }

    if dry_run {
        return Ok(SaidaOffice {
            bytes: None,
            trocadas,
            chaves_usadas,
            total_referencias,
        });
    }

    let saida = reempacotar_zip(&mut arquivo, &nomes, &partes_modificadas)?;
    Ok(SaidaOffice {
        bytes: Some(saida),
        trocadas,
        chaves_usadas,
        total_referencias,
    })
}

fn reempacotar_zip(
    arquivo: &mut ZipArchive<Cursor<&[u8]>>,
    nomes: &[String],
    partes_modificadas: &BTreeMap<String, Zeroizing<Vec<u8>>>,
) -> Result<Zeroizing<Vec<u8>>, ErroSubstituicao> {
    let mut escritor = ZipWriter::new(Cursor::new(Vec::new()));
    let opcoes = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut vistas = HashSet::with_capacity(nomes.len());

    for nome in nomes {
        if !vistas.insert(nome.as_str()) {
            continue;
        }
        if let Some(novos_bytes) = partes_modificadas.get(nome) {
            escritor
                .start_file(nome, opcoes)
                .map_err(|e| ErroSubstituicao::Gravacao(format!("ZIP {nome}: {e}")))?;
            escritor
                .write_all(novos_bytes)
                .map_err(|e| ErroSubstituicao::Gravacao(format!("ZIP {nome}: {e}")))?;
        } else {
            let entrada = arquivo
                .by_name(nome)
                .map_err(|e| ErroSubstituicao::Gravacao(format!("ZIP {nome}: {e}")))?;
            escritor
                .raw_copy_file(entrada)
                .map_err(|e| ErroSubstituicao::Gravacao(format!("ZIP {nome}: {e}")))?;
        }
    }

    let cursor = escritor
        .finish()
        .map_err(|e| ErroSubstituicao::Gravacao(format!("finalização do ZIP: {e}")))?;
    Ok(Zeroizing::new(cursor.into_inner()))
}

struct ResultadoBloco {
    edicoes: Vec<EdicaoXml>,
    trocadas: usize,
    chaves_usadas: Vec<String>,
    total_referencias: usize,
    problemas: Vec<ProblemaSubstituicao>,
}

fn processar_bloco_runs(
    nos: &[NoTextoXml],
    agrupamentos: &[Agrupamento],
    gerar_edicoes: bool,
    modo_docx: bool,
) -> ResultadoBloco {
    let mut combinado = Zeroizing::new(String::new());
    let mut limites: Vec<(usize, usize)> = Vec::with_capacity(nos.len());
    for no in nos {
        let inicio = combinado.len();
        combinado.push_str(&no.conteudo_decodificado);
        let fim = combinado.len();
        limites.push((inicio, fim));
    }

    let res = resolver_texto_estrito(&combinado, agrupamentos, str::to_string, false);
    if !res.problemas.is_empty() || !gerar_edicoes || res.substituicoes.is_empty() {
        return ResultadoBloco {
            edicoes: Vec::new(),
            trocadas: res.substituicoes.len(),
            chaves_usadas: res.chaves_usadas,
            total_referencias: res.total_referencias,
            problemas: res.problemas,
        };
    }

    let mut edicoes = Vec::new();
    for (no, (seg_ini, seg_fim)) in nos.iter().zip(limites.iter().copied()) {
        if seg_ini == seg_fim {
            continue;
        }
        let toca = res
            .substituicoes
            .iter()
            .any(|s| s.inicio < seg_fim && s.fim > seg_ini);
        if !toca {
            continue;
        }
        let novo_texto = reconstruir_segmento(&combinado, seg_ini, seg_fim, &res.substituicoes);
        let xml_no = formatar_no_texto(&novo_texto, modo_docx);
        edicoes.push(EdicaoXml {
            inicio: no.tag_inicio,
            fim: no.tag_fim,
            substituto: xml_no,
        });
    }

    ResultadoBloco {
        edicoes,
        trocadas: res.substituicoes.len(),
        chaves_usadas: res.chaves_usadas,
        total_referencias: res.total_referencias,
        problemas: Vec::new(),
    }
}

fn reconstruir_segmento(
    combinado: &str,
    seg_ini: usize,
    seg_fim: usize,
    substituicoes: &[SubstituicaoTrecho],
) -> Zeroizing<String> {
    let mut saida = Zeroizing::new(String::new());
    let mut cursor = seg_ini;

    for s in substituicoes {
        if s.fim <= seg_ini {
            continue;
        }
        if s.inicio >= seg_fim {
            break;
        }
        if s.inicio > cursor {
            saida.push_str(&combinado[cursor..s.inicio]);
        }
        if s.inicio >= seg_ini && s.inicio < seg_fim {
            saida.push_str(&s.valor);
        }
        cursor = s.fim.min(seg_fim);
    }

    if cursor < seg_fim {
        saida.push_str(&combinado[cursor..seg_fim]);
    }
    saida
}

fn formatar_no_texto(texto: &str, modo_docx: bool) -> Zeroizing<String> {
    let mut saida = Zeroizing::new(String::new());
    if !modo_docx {
        let precisa_preserve = texto.starts_with(' ')
            || texto.ends_with(' ')
            || texto.contains("  ")
            || texto.contains('\n');
        if precisa_preserve {
            saida.push_str("<t xml:space=\"preserve\">");
        } else {
            saida.push_str("<t>");
        }
        escapar_xml_para(texto, &mut saida);
        saida.push_str("</t>");
        return saida;
    }

    let normalizado = texto.replace("\r\n", "\n").replace('\r', "\n");
    if !normalizado.contains('\n') {
        let precisa_preserve = normalizado.starts_with(' ')
            || normalizado.ends_with(' ')
            || normalizado.contains("  ");
        if precisa_preserve {
            saida.push_str("<w:t xml:space=\"preserve\">");
        } else {
            saida.push_str("<w:t>");
        }
        escapar_xml_para(&normalizado, &mut saida);
        saida.push_str("</w:t>");
        return saida;
    }

    for (idx, parte) in normalizado.split('\n').enumerate() {
        if idx > 0 {
            saida.push_str("<w:br/>");
        }
        saida.push_str("<w:t xml:space=\"preserve\">");
        escapar_xml_para(parte, &mut saida);
        saida.push_str("</w:t>");
    }
    saida
}

fn aplicar_edicoes_xml(xml: &str, mut edicoes: Vec<EdicaoXml>) -> Zeroizing<String> {
    edicoes.sort_by_key(|e| e.inicio);
    let mut saida = Zeroizing::new(String::with_capacity(xml.len()));
    let mut cursor = 0usize;
    for ed in edicoes {
        if ed.inicio < cursor {
            continue;
        }
        saida.push_str(&xml[cursor..ed.inicio]);
        saida.push_str(&ed.substituto);
        cursor = ed.fim;
    }
    saida.push_str(&xml[cursor..]);
    saida
}

/// Coleta os nós `<w:t>` agrupados pelo `<w:p>` mais interno que os contém.
fn coletar_blocos_docx(xml: &str) -> Result<Vec<Vec<NoTextoXml>>, ErroSubstituicao> {
    let mut blocos: Vec<Vec<NoTextoXml>> = Vec::new();
    let mut pilha: Vec<Vec<NoTextoXml>> = Vec::new();
    let mut soltos: Vec<NoTextoXml> = Vec::new();

    let mut pos = 0usize;
    while let Some(rel_lt) = xml[pos..].find('<') {
        let tag_ini = pos + rel_lt;
        let resto = &xml[tag_ini..];
        if resto.starts_with("<!--") {
            pos = avancar_delimitador(xml, tag_ini + 4, "-->")?;
            continue;
        }
        if resto.starts_with("<?") {
            pos = avancar_delimitador(xml, tag_ini + 2, "?>")?;
            continue;
        }
        if resto.starts_with("<![CDATA[") {
            pos = avancar_delimitador(xml, tag_ini + 9, "]]>")?;
            continue;
        }

        let tag_fim = encontrar_fim_tag(xml, tag_ini)?;
        let cabecalho = &xml[tag_ini + 1..tag_fim - 1];
        let (fechando, auto_fechando, nome) = analisar_cabecalho_tag(cabecalho);

        if nome == "w:p" || nome_local(nome) == "p" && nome.starts_with("w:") {
            if fechando {
                if let Some(frame) = pilha.pop() {
                    if !frame.is_empty() {
                        blocos.push(frame);
                    }
                }
            } else if !auto_fechando {
                pilha.push(Vec::new());
            }
            pos = tag_fim;
            continue;
        }

        if nome == "w:t" && !fechando && !auto_fechando {
            let (conteudo, fim_no) = ler_conteudo_no_texto(xml, tag_fim, "w:t")?;
            let no = NoTextoXml {
                tag_inicio: tag_ini,
                tag_fim: fim_no,
                conteudo_decodificado: conteudo,
            };
            if let Some(topo) = pilha.last_mut() {
                topo.push(no);
            } else {
                soltos.push(no);
            }
            pos = fim_no;
            continue;
        }

        pos = tag_fim;
    }

    while let Some(frame) = pilha.pop() {
        if !frame.is_empty() {
            blocos.push(frame);
        }
    }
    if !soltos.is_empty() {
        blocos.push(soltos);
    }

    Ok(blocos)
}

/// Coleta os nós `<t>` dentro de blocos `<si>` (`xl/sharedStrings.xml`) ou `<is>` (`xl/worksheets/*.xml`),
/// ignorando runs fonéticos `<rPh>`.
fn coletar_blocos_xlsx(
    xml: &str,
    tag_bloco: &str,
) -> Result<Vec<Vec<NoTextoXml>>, ErroSubstituicao> {
    let mut blocos: Vec<Vec<NoTextoXml>> = Vec::new();
    let mut pilha: Vec<Vec<NoTextoXml>> = Vec::new();
    let mut prof_rph = 0usize;

    let mut pos = 0usize;
    while let Some(rel_lt) = xml[pos..].find('<') {
        let tag_ini = pos + rel_lt;
        let resto = &xml[tag_ini..];
        if resto.starts_with("<!--") {
            pos = avancar_delimitador(xml, tag_ini + 4, "-->")?;
            continue;
        }
        if resto.starts_with("<?") {
            pos = avancar_delimitador(xml, tag_ini + 2, "?>")?;
            continue;
        }
        if resto.starts_with("<![CDATA[") {
            pos = avancar_delimitador(xml, tag_ini + 9, "]]>")?;
            continue;
        }

        let tag_fim = encontrar_fim_tag(xml, tag_ini)?;
        let cabecalho = &xml[tag_ini + 1..tag_fim - 1];
        let (fechando, auto_fechando, nome) = analisar_cabecalho_tag(cabecalho);
        let local = nome_local(nome);

        if local == "rPh" {
            if fechando {
                prof_rph = prof_rph.saturating_sub(1);
            } else if !auto_fechando {
                prof_rph += 1;
            }
            pos = tag_fim;
            continue;
        }

        if local == tag_bloco {
            if fechando {
                if let Some(frame) = pilha.pop() {
                    if !frame.is_empty() {
                        blocos.push(frame);
                    }
                }
            } else if !auto_fechando {
                pilha.push(Vec::new());
            }
            pos = tag_fim;
            continue;
        }

        if local == "t" && !fechando && !auto_fechando && prof_rph == 0 && !pilha.is_empty() {
            let (conteudo, fim_no) = ler_conteudo_no_texto(xml, tag_fim, nome)?;
            if let Some(topo) = pilha.last_mut() {
                topo.push(NoTextoXml {
                    tag_inicio: tag_ini,
                    tag_fim: fim_no,
                    conteudo_decodificado: conteudo,
                });
            }
            pos = fim_no;
            continue;
        }

        pos = tag_fim;
    }

    while let Some(frame) = pilha.pop() {
        if !frame.is_empty() {
            blocos.push(frame);
        }
    }

    Ok(blocos)
}

fn avancar_delimitador(
    xml: &str,
    inicio: usize,
    delimitador: &str,
) -> Result<usize, ErroSubstituicao> {
    xml[inicio..]
        .find(delimitador)
        .map(|rel| inicio + rel + delimitador.len())
        .ok_or_else(|| {
            ErroSubstituicao::FormatoArquivoInvalido(format!(
                "XML inválido: marcador de fechamento \"{delimitador}\" ausente."
            ))
        })
}

fn encontrar_fim_tag(xml: &str, tag_ini: usize) -> Result<usize, ErroSubstituicao> {
    let bytes = xml.as_bytes();
    let mut i = tag_ini + 1;
    let mut aspas: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        match aspas {
            Some(q) if b == q => aspas = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => aspas = Some(b),
            None if b == b'>' => return Ok(i + 1),
            None => {}
        }
        i += 1;
    }
    Err(ErroSubstituicao::FormatoArquivoInvalido(
        "XML inválido: tag sem fechamento '>'.".to_string(),
    ))
}

fn analisar_cabecalho_tag(cabecalho: &str) -> (bool, bool, &str) {
    let aparado = cabecalho.trim();
    if let Some(sem_barra) = aparado.strip_prefix('/') {
        let nome = sem_barra
            .split(|c: char| c.is_ascii_whitespace())
            .next()
            .unwrap_or("");
        return (true, false, nome);
    }
    let auto_fechando = aparado.ends_with('/');
    let sem_fim = aparado.strip_suffix('/').unwrap_or(aparado).trim_end();
    let nome = sem_fim
        .split(|c: char| c.is_ascii_whitespace())
        .next()
        .unwrap_or("");
    (false, auto_fechando, nome)
}

fn nome_local(nome: &str) -> &str {
    nome.split_once(':').map_or(nome, |(_, local)| local)
}

fn ler_conteudo_no_texto(
    xml: &str,
    inicio_conteudo: usize,
    nome_tag_esperada: &str,
) -> Result<(String, usize), ErroSubstituicao> {
    let mut pos = inicio_conteudo;
    let mut texto = String::new();

    while pos < xml.len() {
        let Some(rel_lt) = xml[pos..].find('<') else {
            return Err(ErroSubstituicao::FormatoArquivoInvalido(format!(
                "XML inválido: tag <{nome_tag_esperada}> sem fechamento."
            )));
        };
        let prox_lt = pos + rel_lt;
        if prox_lt > pos {
            texto.push_str(&decodificar_xml(&xml[pos..prox_lt]));
        }
        let resto = &xml[prox_lt..];
        if resto.starts_with("<![CDATA[") {
            let fim_cdata = avancar_delimitador(xml, prox_lt + 9, "]]>")?;
            texto.push_str(&xml[prox_lt + 9..fim_cdata - 3]);
            pos = fim_cdata;
            continue;
        }
        if resto.starts_with("<!--") {
            pos = avancar_delimitador(xml, prox_lt + 4, "-->")?;
            continue;
        }
        let tag_fim = encontrar_fim_tag(xml, prox_lt)?;
        let cabecalho = &xml[prox_lt + 1..tag_fim - 1];
        let (fechando, _, nome) = analisar_cabecalho_tag(cabecalho);
        if fechando && nome == nome_tag_esperada {
            return Ok((texto, tag_fim));
        }
        pos = tag_fim;
    }

    Err(ErroSubstituicao::FormatoArquivoInvalido(format!(
        "XML inválido: tag <{nome_tag_esperada}> sem fechamento."
    )))
}

fn decodificar_xml(bruto: &str) -> String {
    if !bruto.contains('&') {
        return bruto.to_string();
    }
    let mut saida = String::with_capacity(bruto.len());
    let mut rest = bruto;
    while let Some(idx) = rest.find('&') {
        saida.push_str(&rest[..idx]);
        let apos = &rest[idx + 1..];
        if let Some(semi) = apos.find(';') {
            let entidade = &apos[..semi];
            if let Some(ch) = resolver_entidade_xml(entidade) {
                saida.push(ch);
                rest = &apos[semi + 1..];
                continue;
            }
        }
        saida.push('&');
        rest = apos;
    }
    saida.push_str(rest);
    saida
}

fn resolver_entidade_xml(entidade: &str) -> Option<char> {
    match entidade {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        num if num.starts_with("#x") || num.starts_with("#X") => u32::from_str_radix(&num[2..], 16)
            .ok()
            .and_then(char::from_u32),
        num if num.starts_with('#') => num[1..].parse::<u32>().ok().and_then(char::from_u32),
        _ => None,
    }
}

fn escapar_xml_para(texto: &str, saida: &mut String) {
    for c in texto.chars() {
        match c {
            '&' => saida.push_str("&amp;"),
            '<' => saida.push_str("&lt;"),
            '>' => saida.push_str("&gt;"),
            '"' => saida.push_str("&quot;"),
            '\'' => saida.push_str("&apos;"),
            '\t' | '\n' | '\r' => saida.push(c),
            c if (c as u32) < 0x20 => {}
            c if matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => saida.push(c),
        }
    }
}
