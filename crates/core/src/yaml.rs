//! Leitura, conversão e emissão de YAML de frontmatter compatível com o pacote JS `yaml` (2.x).

use serde_json::{Map as JsonMap, Number as JsonNumber, Value as JsonValue};
use serde_yaml::{Mapping as YamlMapping, Number as YamlNumber, Value as YamlValue};

const LARGURA_LINHA: usize = 80;
const LARGURA_MIN_CONTEUDO: usize = 20;
const PASSO_INDENT: &str = "  ";
const TAMANHO_CHAVE_IMPLICITA_MAX: usize = 1024;

/// Separa o frontmatter YAML (entre `---`) do corpo restante da nota.
///
/// Reproduz a regex `/^---\r?\n([\s\S]*?)\r?\n---\r?\n?/` usada nos plugins TypeScript,
/// preservando as quebras de linha originais (`\r\n` ou `\n`) no bloco YAML e no corpo.
pub fn separar_frontmatter(texto: &str) -> (Option<String>, String) {
    let inicio = if texto.starts_with("---\r\n") {
        5
    } else if texto.starts_with("---\n") {
        4
    } else {
        return (None, texto.to_string());
    };

    let restante = &texto[inicio..];
    let Some(idx_nl) = restante.find("\n---") else {
        return (None, texto.to_string());
    };

    let fim_yaml = if idx_nl > 0 && restante.as_bytes()[idx_nl - 1] == b'\r' {
        idx_nl - 1
    } else {
        idx_nl
    };

    let mut pos_corpo = inicio + idx_nl + 4;
    if texto.as_bytes().get(pos_corpo) == Some(&b'\r') {
        pos_corpo += 1;
    }
    if texto.as_bytes().get(pos_corpo) == Some(&b'\n') {
        pos_corpo += 1;
    }

    (
        Some(restante[..fim_yaml].to_string()),
        texto[pos_corpo..].to_string(),
    )
}

/// Faz o parsing de um texto YAML para `serde_yaml::Value`.
///
/// Texto vazio ou composto apenas de espaços retorna `Ok(Value::Null)`.
pub fn parsear(yaml: &str) -> Result<YamlValue, String> {
    if yaml.trim().is_empty() {
        return Ok(YamlValue::Null);
    }
    let normalizado;
    let texto = if yaml.ends_with('\n') {
        yaml
    } else {
        normalizado = format!("{yaml}\n");
        &normalizado
    };
    match serde_yaml::from_str(texto) {
        Ok(v) => Ok(v),
        Err(erro) => {
            if let Some(reindentado) = reindentar_bloco_raiz(texto) {
                if let Ok(v) = serde_yaml::from_str(&reindentado) {
                    return Ok(v);
                }
            }
            Err(erro.to_string())
        }
    }
}

/// `yaml` 2.x emite blocos na raiz sem indentação (`|-\nlinha 1\nlinha 2` ou `|1-\n linha 1\nlinha 2`),
/// o que `serde_yaml` interpreta erroneamente como múltiplos documentos ou erro de indentação;
/// reindenta o corpo apenas quando a linha 1 é cabeçalho de bloco válido.
fn reindentar_bloco_raiz(texto: &str) -> Option<String> {
    let (cabecalho, corpo) = texto.split_once('\n')?;
    let cab = cabecalho.trim_end_matches('\r');
    let resto = cab.strip_prefix(['|', '>'])?;
    let mut chomp = None;
    let mut recuo_explicito: Option<usize> = None;
    for ch in resto.chars() {
        match ch {
            '-' | '+' if chomp.is_none() => chomp = Some(ch),
            '1'..='9' if recuo_explicito.is_none() => {
                recuo_explicito = ch.to_digit(10).map(|d| d as usize);
            }
            _ => return None,
        }
    }
    let deslocamento = " ".repeat(recuo_explicito.unwrap_or(PASSO_INDENT.len()));
    let mut saida = String::with_capacity(texto.len() + 32);
    saida.push_str(cab);
    saida.push('\n');
    for (indice, linha) in corpo.split('\n').enumerate() {
        if indice > 0 {
            saida.push('\n');
        }
        let linha_sem_cr = linha.trim_end_matches('\r');
        if !linha_sem_cr.is_empty() {
            saida.push_str(&deslocamento);
            saida.push_str(linha_sem_cr);
        }
    }
    Some(saida)
}

fn chave_yaml_para_texto(chave: &YamlValue) -> String {
    match chave {
        YamlValue::Null => "null".to_string(),
        YamlValue::Bool(b) => b.to_string(),
        YamlValue::Number(n) => n.to_string(),
        YamlValue::String(s) => s.clone(),
        YamlValue::Tagged(t) => chave_yaml_para_texto(&t.value),
        YamlValue::Sequence(_) | YamlValue::Mapping(_) => para_json(chave).to_string(),
    }
}

/// Converte um `serde_yaml::Value` para `serde_json::Value`.
///
/// Mantém a ordem de inserção dos mapas, converte chaves não textuais em texto,
/// preserva inteiros como inteiros e os demais números como `f64`, ignora tags
/// e transforma `null` em `Value::Null`.
pub fn para_json(valor: &YamlValue) -> JsonValue {
    match valor {
        YamlValue::Null => JsonValue::Null,
        YamlValue::Bool(b) => JsonValue::Bool(*b),
        YamlValue::Number(n) => {
            if let Some(i) = n.as_i64() {
                JsonValue::Number(JsonNumber::from(i))
            } else if let Some(u) = n.as_u64() {
                JsonValue::Number(JsonNumber::from(u))
            } else if let Some(f) = n.as_f64() {
                JsonNumber::from_f64(f)
                    .map(JsonValue::Number)
                    .unwrap_or(JsonValue::Null)
            } else {
                JsonValue::Null
            }
        }
        YamlValue::String(s) => JsonValue::String(s.clone()),
        YamlValue::Sequence(lista) => JsonValue::Array(lista.iter().map(para_json).collect()),
        YamlValue::Mapping(mapa) => {
            let mut obj = JsonMap::with_capacity(mapa.len());
            for (k, v) in mapa {
                obj.insert(chave_yaml_para_texto(k), para_json(v));
            }
            JsonValue::Object(obj)
        }
        YamlValue::Tagged(tag) => para_json(&tag.value),
    }
}

/// Converte um `serde_json::Value` para `serde_yaml::Value`, mantendo a ordem das chaves.
pub fn de_json(valor: &JsonValue) -> YamlValue {
    match valor {
        JsonValue::Null => YamlValue::Null,
        JsonValue::Bool(b) => YamlValue::Bool(*b),
        JsonValue::Number(n) => {
            if let Some(i) = n.as_i64() {
                YamlValue::Number(YamlNumber::from(i))
            } else if let Some(u) = n.as_u64() {
                YamlValue::Number(YamlNumber::from(u))
            } else if let Some(f) = n.as_f64() {
                YamlValue::Number(YamlNumber::from(f))
            } else {
                YamlValue::Null
            }
        }
        JsonValue::String(s) => YamlValue::String(s.clone()),
        JsonValue::Array(lista) => YamlValue::Sequence(lista.iter().map(de_json).collect()),
        JsonValue::Object(obj) => {
            let mut mapa = YamlMapping::with_capacity(obj.len());
            for (k, v) in obj {
                mapa.insert(YamlValue::String(k.clone()), de_json(v));
            }
            YamlValue::Mapping(mapa)
        }
    }
}

/// Emite um `serde_yaml::Value` em YAML compatível com `stringify(valor).trim()` do pacote `yaml` 2.x.
pub fn emitir(valor: &YamlValue) -> String {
    let ctx = ContextoEmissao {
        recuo: String::new(),
        inicio_recuo: None,
        em_fluxo: false,
        chave_implicita: false,
    };
    emitir_no(valor, &ctx).trim().to_string()
}

#[derive(Clone)]
struct ContextoEmissao {
    recuo: String,
    inicio_recuo: Option<usize>,
    em_fluxo: bool,
    chave_implicita: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModoDobra {
    Fluxo,
    Bloco,
    Aspas,
}

fn len_utf16(s: &str) -> usize {
    s.encode_utf16().count()
}

fn emitir_no(valor: &YamlValue, ctx: &ContextoEmissao) -> String {
    match valor {
        YamlValue::Null => "null".to_string(),
        YamlValue::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        YamlValue::Number(n) => formatar_numero(n),
        YamlValue::String(s) => emitir_texto(s, ctx),
        YamlValue::Sequence(lista) => emitir_lista(lista, ctx),
        YamlValue::Mapping(mapa) => emitir_mapa(mapa, ctx),
        YamlValue::Tagged(tag) => emitir_no(&tag.value, ctx),
    }
}

fn formatar_numero(n: &YamlNumber) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    if let Some(u) = n.as_u64() {
        return u.to_string();
    }
    let Some(f) = n.as_f64() else {
        return "null".to_string();
    };
    if f.is_nan() {
        return ".nan".to_string();
    }
    if f.is_infinite() {
        return if f.is_sign_positive() {
            ".inf".to_string()
        } else {
            "-.inf".to_string()
        };
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    let abs = f.abs();
    if abs >= 1e21 || abs < 1e-6 {
        let bruto = format!("{f:e}");
        if let Some((mantissa, exp)) = bruto.split_once('e') {
            if let Some(neg) = exp.strip_prefix('-') {
                return format!("{mantissa}e-{neg}");
            }
            return format!("{mantissa}e+{exp}");
        }
        bruto
    } else {
        f.to_string()
    }
}

fn emitir_lista(lista: &[YamlValue], ctx: &ContextoEmissao) -> String {
    if lista.is_empty() {
        return "[]".to_string();
    }
    let recuo_item = format!("{}{}", ctx.recuo, PASSO_INDENT);
    let ctx_item = ContextoEmissao {
        recuo: recuo_item,
        inicio_recuo: None,
        em_fluxo: ctx.em_fluxo,
        chave_implicita: false,
    };

    let mut linhas = Vec::with_capacity(lista.len());
    for item in lista {
        let item_str = emitir_no(item, &ctx_item);
        linhas.push(format!("- {item_str}"));
    }
    let separador = format!("\n{}", ctx.recuo);
    linhas.join(&separador)
}

fn emitir_mapa(mapa: &YamlMapping, ctx: &ContextoEmissao) -> String {
    if mapa.is_empty() {
        return "{}".to_string();
    }
    let mut linhas = Vec::with_capacity(mapa.len());
    for (chave, valor) in mapa {
        linhas.push(emitir_par(chave, valor, ctx));
    }
    let separador = format!("\n{}", ctx.recuo);
    linhas.join(&separador)
}

fn valor_eh_colecao_em_bloco(valor: &YamlValue) -> bool {
    match valor {
        YamlValue::Sequence(lista) => !lista.is_empty(),
        YamlValue::Mapping(mapa) => !mapa.is_empty(),
        YamlValue::Tagged(tag) => valor_eh_colecao_em_bloco(&tag.value),
        _ => false,
    }
}

fn emitir_par(chave: &YamlValue, valor: &YamlValue, ctx: &ContextoEmissao) -> String {
    let recuo_filho = format!("{}{}", ctx.recuo, PASSO_INDENT);
    let ctx_chave = ContextoEmissao {
        recuo: recuo_filho.clone(),
        inicio_recuo: None,
        em_fluxo: false,
        chave_implicita: true,
    };
    let mut chave_str = emitir_no(chave, &ctx_chave);
    let chave_explicita =
        chave_str.contains('\n') || len_utf16(&chave_str) > TAMANHO_CHAVE_IMPLICITA_MAX;

    if chave_explicita {
        // Reemitir a chave como bloco explícito (`? ...`) quando não cabe como chave implícita.
        let ctx_chave_exp = ContextoEmissao {
            recuo: recuo_filho.clone(),
            inicio_recuo: ctx.inicio_recuo,
            em_fluxo: false,
            chave_implicita: false,
        };
        chave_str = emitir_no(chave, &ctx_chave_exp);
        let ctx_valor = ContextoEmissao {
            recuo: recuo_filho,
            inicio_recuo: None,
            em_fluxo: false,
            chave_implicita: false,
        };
        let valor_str = emitir_no(valor, &ctx_valor);
        let valor_bloco = if valor_eh_colecao_em_bloco(valor) {
            format!("\n{}{}", ctx_valor.recuo, valor_str)
        } else if valor_str.is_empty() || valor_str.starts_with('\n') {
            valor_str
        } else {
            format!(" {valor_str}")
        };
        return format!("? {chave_str}\n{}:{valor_bloco}", ctx.recuo);
    }

    if valor_eh_colecao_em_bloco(valor) {
        let ctx_valor = ContextoEmissao {
            recuo: recuo_filho,
            inicio_recuo: None,
            em_fluxo: false,
            chave_implicita: false,
        };
        let valor_str = emitir_no(valor, &ctx_valor);
        format!("{chave_str}:\n{}{}", ctx_valor.recuo, valor_str)
    } else {
        let prefixo_len = len_utf16(&chave_str) + 2; // "<chave>: "
        let ctx_valor = ContextoEmissao {
            recuo: recuo_filho,
            inicio_recuo: Some(prefixo_len),
            em_fluxo: false,
            chave_implicita: false,
        };
        let valor_str = emitir_no(valor, &ctx_valor);
        if valor_str.is_empty() || valor_str.starts_with('\n') {
            format!("{chave_str}:{valor_str}")
        } else {
            format!("{chave_str}: {valor_str}")
        }
    }
}

fn contem_caracteres_controle(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\x00'..='\x08' | '\x0b'..='\x1f' | '\x7f'..='\u{009f}'
        )
    })
}

fn parece_valor_nao_string_core(s: &str) -> bool {
    if s.is_empty() || matches!(s, "~" | "null" | "Null" | "NULL") {
        return true;
    }
    if matches!(s, "true" | "True" | "TRUE" | "false" | "False" | "FALSE") {
        return true;
    }
    if s.strip_prefix("0o")
        .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| matches!(b, b'0'..=b'7')))
    {
        return true;
    }
    if s.strip_prefix("0x")
        .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return true;
    }
    let sem_sinal = s.strip_prefix(['+', '-']).unwrap_or(s);
    if !sem_sinal.is_empty() && sem_sinal.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if matches!(
        s,
        ".inf"
            | ".Inf"
            | ".INF"
            | "+.inf"
            | "+.Inf"
            | "+.INF"
            | "-.inf"
            | "-.Inf"
            | "-.INF"
            | ".nan"
            | ".NaN"
            | ".NAN"
    ) {
        return true;
    }
    // Float simples: /^[-+]?(?:\.[0-9]+|[0-9]+\.[0-9]*)$/
    if let Some((antes, depois)) = sem_sinal.split_once('.') {
        let antes_digs = !antes.is_empty() && antes.bytes().all(|b| b.is_ascii_digit());
        let depois_digs = !depois.is_empty() && depois.bytes().all(|b| b.is_ascii_digit());
        if (antes.is_empty() && depois_digs) || (antes_digs && (depois.is_empty() || depois_digs)) {
            return true;
        }
    }
    // Notação científica: /^[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)[eE][-+]?[0-9]+$/
    if let Some((mantissa, exp)) = sem_sinal.split_once(['e', 'E']) {
        let exp_sem_sinal = exp.strip_prefix(['+', '-']).unwrap_or(exp);
        if !exp_sem_sinal.is_empty() && exp_sem_sinal.bytes().all(|b| b.is_ascii_digit()) {
            if let Some((antes, depois)) = mantissa.split_once('.') {
                let antes_ok = antes.is_empty() || antes.bytes().all(|b| b.is_ascii_digit());
                let depois_ok = depois.bytes().all(|b| b.is_ascii_digit());
                if antes_ok && (!antes.is_empty() || !depois.is_empty()) && depois_ok {
                    return true;
                }
            } else if !mantissa.is_empty() && mantissa.bytes().all(|b| b.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

fn tem_espaco_com_quebra_ou_comentario(s: &str) -> bool {
    let bytes = s.as_bytes();
    for i in 0..bytes.len() {
        let b = bytes[i];
        if (b == b'\n' || b == b':') && matches!(bytes.get(i + 1), Some(b' ' | b'\t')) {
            return true;
        }
        if (b == b' ' || b == b'\t') && bytes.get(i + 1) == Some(&b'\n') {
            return true;
        }
        if matches!(b, b'\n' | b'\t' | b' ') && bytes.get(i + 1) == Some(&b'#') {
            return true;
        }
    }
    false
}

fn requer_aspas_por_indicador(s: &str) -> bool {
    let Some(primeiro) = s.chars().next() else {
        return true;
    };
    if matches!(
        primeiro,
        '\n' | '\t'
            | ' '
            | ','
            | '['
            | ']'
            | '{'
            | '}'
            | '#'
            | '&'
            | '*'
            | '!'
            | '|'
            | '>'
            | '\''
            | '"'
            | '%'
            | '@'
            | '`'
    ) {
        return true;
    }
    if s == "?"
        || s == "-"
        || s.starts_with("? ")
        || s.starts_with("?\t")
        || s.starts_with("- ")
        || s.starts_with("-\t")
    {
        return true;
    }
    if matches!(s.chars().last(), Some('\n' | '\t' | ' ' | ':')) {
        return true;
    }
    tem_espaco_com_quebra_ou_comentario(s)
}

fn termina_com_quebra_e_espacos(s: &str) -> bool {
    let trimmed = s.trim_end_matches([' ', '\t']);
    trimmed.len() < s.len() && trimmed.ends_with('\n')
}

fn tem_marcador_documento(s: &str) -> bool {
    s.split('\n')
        .any(|linha| linha.starts_with('%') || linha.starts_with("---") || linha.starts_with("..."))
}

fn linha_excede_limite(s: &str, largura: usize, recuo_len: usize) -> bool {
    let limite = largura.saturating_sub(recuo_len);
    if len_utf16(s) <= limite {
        return false;
    }
    let mut inicio_linha = 0usize;
    for (idx, c) in s.char_indices() {
        if c == '\n' {
            if len_utf16(&s[inicio_linha..idx]) > limite {
                return true;
            }
            inicio_linha = idx + 1;
            if len_utf16(&s[inicio_linha..]) <= limite {
                return false;
            }
        }
    }
    true
}

fn emitir_texto(s: &str, ctx: &ContextoEmissao) -> String {
    if contem_caracteres_controle(s) {
        return emitir_com_aspas(s, ctx);
    }
    if (ctx.chave_implicita && s.contains('\n'))
        || (ctx.em_fluxo && s.contains(['[', ']', '{', '}', ',']))
    {
        return emitir_com_aspas(s, ctx);
    }
    if requer_aspas_por_indicador(s) {
        return if ctx.chave_implicita || ctx.em_fluxo || !s.contains('\n') {
            emitir_com_aspas(s, ctx)
        } else {
            emitir_bloco(s, ctx, false)
        };
    }
    if !ctx.chave_implicita && !ctx.em_fluxo && s.contains('\n') {
        return emitir_bloco(s, ctx, false);
    }
    if tem_marcador_documento(s) {
        if ctx.recuo.is_empty() {
            return emitir_bloco(s, ctx, true);
        } else if ctx.chave_implicita && ctx.recuo == PASSO_INDENT {
            return emitir_com_aspas(s, ctx);
        }
    }
    if parece_valor_nao_string_core(s) {
        return emitir_com_aspas(s, ctx);
    }
    if ctx.chave_implicita {
        return s.to_string();
    }
    dobrar_linhas_fluxo(s, &ctx.recuo, ModoDobra::Fluxo, ctx.inicio_recuo, false).0
}

fn emitir_com_aspas(s: &str, ctx: &ContextoEmissao) -> String {
    let tem_espaco_nl =
        s.contains(" \n") || s.contains("\t\n") || s.contains("\n ") || s.contains("\n\t");
    let pode_aspas_simples = !contem_caracteres_controle(s)
        && s.contains('"')
        && !s.contains('\'')
        && !(ctx.chave_implicita && s.contains('\n'))
        && !tem_espaco_nl;

    if pode_aspas_simples {
        return emitir_aspas_simples(s, ctx);
    }
    emitir_aspas_duplas(s, ctx)
}

fn recuo_para_aspas<'a>(s: &str, ctx: &'a ContextoEmissao) -> &'a str {
    if !ctx.recuo.is_empty() {
        ctx.recuo.as_str()
    } else if tem_marcador_documento(s) {
        PASSO_INDENT
    } else {
        ""
    }
}

fn inserir_recuo_em_runs_de_nl(texto: &str, recuo: &str) -> String {
    if recuo.is_empty() || !texto.contains('\n') {
        return texto.to_string();
    }
    let mut saida = String::with_capacity(texto.len() + 8);
    let mut em_run = false;
    for c in texto.chars() {
        if c == '\n' {
            em_run = true;
            saida.push('\n');
        } else {
            if em_run {
                saida.push_str(recuo);
                em_run = false;
            }
            saida.push(c);
        }
    }
    if em_run {
        saida.push_str(recuo);
    }
    saida
}

fn emitir_aspas_simples(s: &str, ctx: &ContextoEmissao) -> String {
    let recuo = recuo_para_aspas(s, ctx);
    let escapada = s.replace('\'', "''");
    let corpo = inserir_recuo_em_runs_de_nl(&escapada, recuo);
    let com_aspas = format!("'{corpo}'");
    if ctx.chave_implicita {
        return com_aspas;
    }
    dobrar_linhas_fluxo(&com_aspas, recuo, ModoDobra::Fluxo, ctx.inicio_recuo, false).0
}

fn emitir_aspas_duplas(s: &str, ctx: &ContextoEmissao) -> String {
    let json = serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string());
    let len_json = len_utf16(&json);
    let recuo = recuo_para_aspas(s, ctx);

    let mut texto = String::with_capacity(json.len() + 8);
    let chars: Vec<char> = json.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let mut ch = chars[i];
        // Espaço imediatamente antes de `\n` vira `\ ` para não ser consumido pela dobra.
        if ch == ' ' && i + 2 < chars.len() && chars[i + 1] == '\\' && chars[i + 2] == 'n' {
            texto.push_str("\\ ");
            i += 1;
            ch = '\\';
        }
        if ch == '\\' && i + 1 < chars.len() {
            match chars[i + 1] {
                'u' if i + 5 < chars.len() => {
                    let hex: String = chars[i + 2..i + 6].iter().collect();
                    match hex.as_str() {
                        "0000" => texto.push_str("\\0"),
                        "0007" => texto.push_str("\\a"),
                        "000b" => texto.push_str("\\v"),
                        "001b" => texto.push_str("\\e"),
                        "0085" => texto.push_str("\\N"),
                        "00a0" => texto.push_str("\\_"),
                        "2028" => texto.push_str("\\L"),
                        "2029" => texto.push_str("\\P"),
                        _ => {
                            let convertido = hex
                                .strip_prefix("00")
                                .and_then(|resto| u8::from_str_radix(resto, 16).ok())
                                .filter(|&cod| cod <= 0x1f || (0x7f..=0x9f).contains(&cod));
                            if let Some(codigo) = convertido {
                                texto.push_str(&format!("\\x{:02x}", codigo));
                            } else {
                                for c in &chars[i..i + 6] {
                                    texto.push(*c);
                                }
                            }
                        }
                    }
                    i += 6;
                    continue;
                }
                'n' => {
                    if ctx.chave_implicita || chars.get(i + 2) == Some(&'"') || len_json < 40 {
                        texto.push_str("\\n");
                    } else {
                        texto.push_str("\n\n");
                        while chars.get(i + 2) == Some(&'\\')
                            && chars.get(i + 3) == Some(&'n')
                            && chars.get(i + 4) != Some(&'"')
                        {
                            texto.push('\n');
                            i += 2;
                        }
                        texto.push_str(recuo);
                        if chars.get(i + 2) == Some(&' ') {
                            texto.push('\\');
                        }
                    }
                    i += 2;
                    continue;
                }
                outro => {
                    texto.push('\\');
                    texto.push(outro);
                    i += 2;
                    continue;
                }
            }
        }
        texto.push(ch);
        i += 1;
    }

    if ctx.chave_implicita {
        return texto;
    }

    dobrar_linhas_fluxo(&texto, recuo, ModoDobra::Aspas, ctx.inicio_recuo, false).0
}

fn inserir_recuo_quebras_fim(fim: &str, recuo: &str) -> String {
    if recuo.is_empty() || !fim.contains('\n') {
        return fim.to_string();
    }
    let bytes = fim.as_bytes();
    let mut saida = String::with_capacity(fim.len() + 8);
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'\n' {
            let mut fim_run = idx + 1;
            while fim_run < bytes.len() && bytes[fim_run] == b'\n' {
                fim_run += 1;
            }
            for _ in idx..fim_run {
                saida.push('\n');
            }
            // Mesmo comportamento de `/(^|(?<!\n))\n+(?!\n|$)/g`: só recua se há conteúdo depois.
            if fim_run < bytes.len() {
                saida.push_str(recuo);
            }
            idx = fim_run;
        } else {
            let resto = &fim[idx..];
            let ch = resto.chars().next().unwrap();
            saida.push(ch);
            idx += ch.len_utf8();
        }
    }
    saida
}

fn construir_valor_bloco_dobrado(resto_valor: &str, recuo_conteudo: &str) -> String {
    let mut dobrado = String::with_capacity(resto_valor.len() + 16);
    let linhas: Vec<&str> = resto_valor.split('\n').collect();
    let mut idx = 0;
    while idx < linhas.len() {
        let linha = linhas[idx];
        dobrado.push_str(linha);
        if idx + 1 >= linhas.len() {
            break;
        }
        let mut nls = 1usize;
        while idx + nls < linhas.len() && linhas[idx + nls].is_empty() {
            nls += 1;
        }
        let eh_indentada = linha.starts_with([' ', '\t']);
        let prox_eh_indentada = linhas
            .get(idx + nls)
            .is_some_and(|prox| prox.starts_with([' ', '\t']));
        // `stringifyString.js:232-236`: linhas não indentadas dobram ganhando um `\n` extra,
        // mas quebras adjacentes a linhas mais indentadas (`[\t ].*`) preservam apenas as quebras já existentes.
        let total_nls = if eh_indentada || prox_eh_indentada {
            nls
        } else {
            nls + 1
        };
        for _ in 0..total_nls {
            dobrado.push('\n');
        }
        if idx + nls < linhas.len() {
            dobrado.push_str(recuo_conteudo);
        }
        idx += nls;
    }
    dobrado
}

fn emitir_bloco(s: &str, ctx: &ContextoEmissao, forcar_recuo: bool) -> String {
    if termina_com_quebra_e_espacos(s) {
        return emitir_com_aspas(s, ctx);
    }

    let recuo_conteudo = if !ctx.recuo.is_empty() {
        ctx.recuo.as_str()
    } else if forcar_recuo || tem_marcador_documento(s) {
        PASSO_INDENT
    } else {
        ""
    };

    if s.is_empty() {
        return "|\n".to_string();
    }

    let literal = !linha_excede_limite(s, LARGURA_LINHA, len_utf16(recuo_conteudo));

    let fim_inicio = s
        .char_indices()
        .rev()
        .find(|&(_, c)| !matches!(c, '\n' | '\t' | ' '))
        .map(|(idx, c)| idx + c.len_utf8())
        .unwrap_or(0);
    let valor_sem_fim = &s[..fim_inicio];
    let fim_bruto = &s[fim_inicio..];

    let chomp = match fim_bruto.find('\n') {
        None => "-",
        Some(pos) => {
            if s == fim_bruto || pos != fim_bruto.len() - 1 {
                "+"
            } else {
                ""
            }
        }
    };
    let fim_fmt = if fim_bruto.is_empty() {
        String::new()
    } else {
        let sem_ult_nl = fim_bruto.strip_suffix('\n').unwrap_or(fim_bruto);
        inserir_recuo_quebras_fim(sem_ult_nl, recuo_conteudo)
    };

    let mut comeca_com_espaco = false;
    let mut inicio_nl_fim: Option<usize> = None;
    for (idx, c) in valor_sem_fim.char_indices() {
        if c == ' ' {
            comeca_com_espaco = true;
        } else if c == '\n' {
            inicio_nl_fim = Some(idx + 1);
        } else {
            break;
        }
    }
    let corte_inicio = inicio_nl_fim.unwrap_or(0);
    let (inicio_bruto, resto_valor) = valor_sem_fim.split_at(corte_inicio);
    let inicio_fmt = inserir_recuo_em_runs_de_nl(inicio_bruto, recuo_conteudo);

    let indicador_recuo = if comeca_com_espaco {
        if recuo_conteudo.is_empty() {
            "1"
        } else {
            "2"
        }
    } else {
        ""
    };
    let cabecalho = format!("{indicador_recuo}{chomp}");

    if !literal {
        let dobrado_valor = construir_valor_bloco_dobrado(resto_valor, recuo_conteudo);
        let corpo_bruto = format!("{inicio_fmt}{dobrado_valor}{fim_fmt}");
        let (corpo_dobrado, estouro) =
            dobrar_linhas_fluxo(&corpo_bruto, recuo_conteudo, ModoDobra::Bloco, None, true);
        if !estouro {
            return format!(">{cabecalho}\n{recuo_conteudo}{corpo_dobrado}");
        }
    }

    let corpo_literal = inserir_recuo_em_runs_de_nl(resto_valor, recuo_conteudo);
    format!("|{cabecalho}\n{recuo_conteudo}{inicio_fmt}{corpo_literal}{fim_fmt}")
}

fn consumir_linhas_mais_indentadas(chars: &[char], mut i: isize, recuo_chars: isize) -> isize {
    let mut fim = i;
    let mut inicio = i + 1;
    let mut ch = if inicio >= 0 {
        chars.get(inicio as usize).copied()
    } else {
        None
    };
    while matches!(ch, Some(' ' | '\t')) {
        if i < inicio + recuo_chars {
            i += 1;
            ch = if i >= 0 {
                chars.get(i as usize).copied()
            } else {
                None
            };
        } else {
            loop {
                i += 1;
                ch = if i >= 0 {
                    chars.get(i as usize).copied()
                } else {
                    None
                };
                if ch.is_none() || ch == Some('\n') {
                    break;
                }
            }
            fim = i;
            inicio = i + 1;
            ch = if inicio >= 0 {
                chars.get(inicio as usize).copied()
            } else {
                None
            };
        }
    }
    fim
}

/// Port do `foldFlowLines.js` do pacote `yaml` 2.9.1 com suporte completo a UTF-8/UTF-16.
///
/// Retorna `(texto_dobrado, houve_estouro_no_modo_bloco)`.
fn dobrar_linhas_fluxo(
    texto: &str,
    recuo: &str,
    modo: ModoDobra,
    inicio_recuo: Option<usize>,
    detectar_estouro: bool,
) -> (String, bool) {
    let chars: Vec<char> = texto.chars().collect();
    let recuo_col = len_utf16(recuo);
    let recuo_chars = recuo.chars().count() as isize;
    let passo_fim = (1 + LARGURA_MIN_CONTEUDO).max(1 + LARGURA_LINHA.saturating_sub(recuo_col));

    // Mapeia prefixos UTF-16 acumulados para comparar larguras igual ao `.length` do JS.
    let mut cols: Vec<usize> = Vec::with_capacity(chars.len() + 1);
    cols.push(0);
    for &c in &chars {
        cols.push(cols.last().unwrap() + c.len_utf16());
    }
    let total_col = *cols.last().unwrap();

    if total_col <= passo_fim {
        return (texto.to_string(), false);
    }

    let mut dobras: Vec<usize> = Vec::new();
    let mut dobras_escapadas: Vec<usize> = Vec::new();
    let mut fim_col = LARGURA_LINHA.saturating_sub(recuo_col);
    if let Some(n) = inicio_recuo {
        if n > LARGURA_LINHA - LARGURA_MIN_CONTEUDO.max(2) {
            dobras.push(0);
        } else {
            fim_col = LARGURA_LINHA.saturating_sub(n);
        }
    }

    let mut quebra: Option<usize> = None;
    let mut prev: Option<char> = None;
    let mut estouro = false;
    let mut esc_inicio: isize = -1;
    let mut esc_fim: isize = -1;

    let mut i_isize: isize = -1;
    if modo == ModoDobra::Bloco {
        i_isize = consumir_linhas_mais_indentadas(&chars, i_isize, recuo_chars);
        if i_isize != -1 {
            fim_col = cols[i_isize as usize] + passo_fim;
        }
    }

    loop {
        i_isize += 1;
        let i = i_isize as usize;
        if i >= chars.len() {
            break;
        }
        let mut ch = chars[i];

        if modo == ModoDobra::Aspas && ch == '\\' {
            esc_inicio = i_isize;
            let salto = match chars.get(i + 1) {
                Some('x') => 3,
                Some('u') => 5,
                Some('U') => 9,
                _ => 1,
            };
            i_isize = (i_isize + salto).min(chars.len().saturating_sub(1) as isize);
            esc_fim = i_isize;
        }

        let i_cur = i_isize as usize;
        if ch == '\n' {
            if modo == ModoDobra::Bloco {
                i_isize = consumir_linhas_mais_indentadas(&chars, i_isize, recuo_chars);
            }
            fim_col = cols[i_isize as usize] + recuo_col + passo_fim;
            quebra = None;
        } else {
            if ch == ' ' && matches!(prev, Some(p) if p != ' ' && p != '\n' && p != '\t') {
                if let Some(&nc) = chars.get(i_cur + 1) {
                    if nc != ' ' && nc != '\n' && nc != '\t' {
                        quebra = Some(i_cur);
                    }
                }
            }

            if cols[i_cur] >= fim_col {
                if let Some(sp) = quebra {
                    dobras.push(sp);
                    fim_col = cols[sp] + passo_fim;
                    quebra = None;
                } else if modo == ModoDobra::Aspas {
                    while matches!(prev, Some(' ' | '\t')) {
                        prev = Some(ch);
                        i_isize += 1;
                        estouro = true;
                        if (i_isize as usize) >= chars.len() {
                            break;
                        }
                        ch = chars[i_isize as usize];
                    }
                    let j_isize = if i_isize > esc_fim + 1 {
                        i_isize - 2
                    } else {
                        esc_inicio - 1
                    };
                    if j_isize <= 0 {
                        return (texto.to_string(), false);
                    }
                    let j = j_isize as usize;
                    if dobras_escapadas.contains(&j) {
                        return (texto.to_string(), false);
                    }
                    dobras.push(j);
                    dobras_escapadas.push(j);
                    fim_col = cols[j] + passo_fim;
                    quebra = None;
                } else {
                    estouro = true;
                }
            }
        }
        prev = Some(ch);
    }

    if detectar_estouro && estouro {
        return (String::new(), true);
    }
    if dobras.is_empty() {
        return (texto.to_string(), false);
    }

    let mut saida: String = chars[..dobras[0]].iter().collect();
    for k in 0..dobras.len() {
        let dobra = dobras[k];
        let fim = dobras.get(k + 1).copied().unwrap_or(chars.len());
        if dobra == 0 {
            let trecho: String = chars[0..fim].iter().collect();
            saida = format!("\n{recuo}{trecho}");
        } else {
            if modo == ModoDobra::Aspas && dobras_escapadas.contains(&dobra) {
                saida.push(chars[dobra]);
                saida.push('\\');
            }
            saida.push('\n');
            saida.push_str(recuo);
            for &c in &chars[dobra + 1..fim] {
                saida.push(c);
            }
        }
    }
    (saida, false)
}
