//! Instalação e execução dos módulos opcionais (ADR 0028).
//!
//! O pacote `.zip` é conferido (tamanho, SHA-256 e caminho) e extraído em
//! `<pasta de dados>/modulos/<id>`. O executável sobe sob demanda e só fala com o Core
//! pelas capacidades do manifesto. Nenhum módulo lê `segredos.enc` nem recebe o valor
//! real de um segredo: o placeholder é resolvido aqui e a resposta volta mascarada.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use ai_ecosystem_modulo_sdk::{caminho_relativo_seguro, validar_manifesto, Manifesto, PROTOCOLO};

pub use ai_ecosystem_modulo_sdk::CatalogoRemoto;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::configuracao_modulos;
use crate::erros::{ErroNucleo, Resultado};
use crate::pastas::gravar_atomico;

const PASTA_MODULOS: &str = "modulos";
const ARQUIVO_REGISTRO: &str = "modulos-instalados.json";
const ARQUIVO_MANIFESTO: &str = "modulo.json";
const ESPERA_LINHA: Duration = Duration::from_secs(8);
const MARCA_ORIGEM: &str = "ORIGEM.txt";
const ORIGEM_APP: &str = "ai-ecosystem-app";

static PROXIMO_ID: AtomicU64 = AtomicU64::new(1);

/// Módulo instalado, como a tela e o hook enxergam.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ModuloInstalado {
    pub id: String,
    pub nome: String,
    pub versao: String,
    pub descricao: String,
    pub tem_tools_ia: bool,
    pub entrevista_pendente: bool,
    pub skill_id: Option<String>,
    pub palavras_destrave: Vec<String>,
    pub capacidades: Vec<String>,
}

/// Resultado de procurar uma tool entre os módulos instalados.
pub enum Despacho {
    /// Nenhuma tool instalada tem esse id.
    NaoEhModulo,
    /// Resposta já no formato do MCP (`content` / `isError`).
    Resposta(Value),
}

/// Tool no formato do `tools/list`.
pub fn tools_expostas(pasta_dados: &Path) -> Vec<Value> {
    let Ok(modulos) = manifestos(pasta_dados) else {
        return Vec::new();
    };
    modulos
        .into_iter()
        .flat_map(|manifesto| {
            manifesto
                .tools
                .into_iter()
                .filter(|tool| tool.expor)
                .map(move |tool| {
                    json!({
                        "name": tool.id,
                        "description": if tool.resumo.is_empty() {
                            format!("Tool do módulo {}.", manifesto.nome)
                        } else {
                            tool.resumo
                        },
                        "inputSchema": tool.schema.unwrap_or_else(|| json!({"type": "object"})),
                    })
                })
        })
        .collect()
}

/// Lista o que está instalado. `cofre` define se a entrevista ainda está pendente.
pub fn listar(pasta_dados: &Path, cofre: Option<&Path>) -> Resultado<Vec<ModuloInstalado>> {
    Ok(manifestos(pasta_dados)?
        .into_iter()
        .map(|manifesto| instalado_de(&manifesto, cofre))
        .collect())
}

/// Instala um `.zip` local. `sha256` e `tamanho`, quando informados, têm de bater.
pub fn instalar_zip(
    pasta_dados: &Path,
    cofre: Option<&Path>,
    zip_caminho: &Path,
    sha256: Option<&str>,
    tamanho: Option<u64>,
) -> Resultado<ModuloInstalado> {
    let meta = fs::metadata(zip_caminho).map_err(ErroNucleo::arquivo(zip_caminho))?;
    if let Some(esperado) = tamanho {
        if meta.len() != esperado {
            return Err(ErroNucleo::Modulo(format!(
                "O pacote tem {} bytes; o catálogo anunciou {esperado}.",
                meta.len()
            )));
        }
    }
    let hash = sha256_arquivo(zip_caminho)?;
    if let Some(esperado) = sha256 {
        if !hash.eq_ignore_ascii_case(esperado.trim()) {
            return Err(ErroNucleo::Modulo(
                "O SHA-256 do pacote não confere. Nada foi instalado.".into(),
            ));
        }
    }
    let arquivo = File::open(zip_caminho).map_err(ErroNucleo::arquivo(zip_caminho))?;
    let mut archive = zip::ZipArchive::new(arquivo)
        .map_err(|erro| ErroNucleo::Modulo(format!("Não consegui abrir o pacote: {erro}")))?;
    let mut manifesto_bruto: Option<Vec<u8>> = None;
    let mut entradas: Vec<(String, Vec<u8>)> = Vec::new();
    for indice in 0..archive.len() {
        let mut entrada = archive
            .by_index(indice)
            .map_err(|erro| ErroNucleo::Modulo(format!("Entrada inválida no pacote: {erro}")))?;
        let nome = entrada.name().replace('\\', "/");
        if nome.ends_with('/') {
            continue;
        }
        if !caminho_relativo_seguro(&nome) {
            return Err(ErroNucleo::Modulo(format!(
                "O pacote tenta gravar fora da pasta do módulo ({nome})."
            )));
        }
        let mut bytes = Vec::new();
        entrada
            .read_to_end(&mut bytes)
            .map_err(|erro| ErroNucleo::Modulo(format!("Falha ao ler {nome}: {erro}")))?;
        if nome == ARQUIVO_MANIFESTO {
            manifesto_bruto = Some(bytes);
        } else {
            entradas.push((nome, bytes));
        }
    }
    let bruto = manifesto_bruto
        .ok_or_else(|| ErroNucleo::Modulo("O pacote não tem modulo.json na raiz.".into()))?;
    let manifesto: Manifesto = serde_json::from_slice(&bruto)
        .map_err(|erro| ErroNucleo::Modulo(format!("modulo.json inválido: {erro}")))?;
    validar_manifesto(&manifesto).map_err(|erro| ErroNucleo::Modulo(erro.to_string()))?;
    if !entradas
        .iter()
        .any(|(nome, _)| nome == &manifesto.executavel)
    {
        return Err(ErroNucleo::Modulo(
            "O executável declarado não está no pacote.".into(),
        ));
    }

    let destino = pasta_modulos(pasta_dados).join(&manifesto.id);
    if destino.exists() {
        fs::remove_dir_all(&destino).map_err(ErroNucleo::arquivo(&destino))?;
    }
    fs::create_dir_all(&destino).map_err(ErroNucleo::arquivo(&destino))?;
    let gravar = |nome: &str, bytes: &[u8]| -> Resultado<()> {
        let caminho = destino.join(nome);
        if let Some(pasta) = caminho.parent() {
            fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))?;
        }
        gravar_atomico(&caminho, bytes)
    };
    if let Err(erro) = (|| -> Resultado<()> {
        gravar(ARQUIVO_MANIFESTO, &bruto)?;
        for (nome, bytes) in &entradas {
            gravar(nome, bytes)?;
        }
        Ok(())
    })() {
        let _ = fs::remove_dir_all(&destino);
        return Err(erro);
    }
    registrar(pasta_dados, &manifesto)?;
    if let Some(cofre) = cofre {
        copiar_skill(cofre, &destino, &manifesto)?;
    }
    Ok(instalado_de(&manifesto, cofre))
}

/// Remove a pasta, o registro, a skill gerada pelo app e os marcadores da entrevista.
pub fn desinstalar(pasta_dados: &Path, cofre: Option<&Path>, id: &str) -> Resultado<()> {
    if !id_de_pasta(id) {
        return Err(ErroNucleo::Modulo("O id do módulo não é válido.".into()));
    }
    let destino = pasta_modulos(pasta_dados).join(id);
    if destino.is_dir() {
        fs::remove_dir_all(&destino).map_err(ErroNucleo::arquivo(&destino))?;
    }
    let mut registro = carregar_registro(pasta_dados)?;
    registro.modulos.retain(|item| item.id != id);
    salvar_registro(pasta_dados, &registro)?;
    if let Some(cofre) = cofre {
        let _ = fs::remove_file(configuracao_modulos::caminho_configurado(cofre, id));
        let _ = fs::remove_file(configuracao_modulos::caminho_andamento(cofre, id));
        let skill = cofre
            .join(".claude")
            .join("skills")
            .join(format!("configurar-modulo-{id}"));
        let origem = skill.join(MARCA_ORIGEM);
        if origem.is_file() && fs::read_to_string(&origem).unwrap_or_default().trim() == ORIGEM_APP
        {
            let _ = fs::remove_dir_all(&skill);
        }
    }
    Ok(())
}

/// Executa a tool se ela pertence a um módulo instalado.
/// `segredos` só existe dentro do Core: o valor real nunca volta no JSON do módulo.
pub fn executar_tool(
    pasta_dados: &Path,
    cofre: &Path,
    tool: &str,
    argumentos: Value,
    segredos: &BTreeMap<String, String>,
) -> Resultado<Despacho> {
    let Some((manifesto, _tool)) = achar_tool(pasta_dados, tool)? else {
        return Ok(Despacho::NaoEhModulo);
    };
    if manifesto.tem_tools_ia
        && !configuracao_modulos::caminho_configurado(cofre, &manifesto.id).is_file()
    {
        let skill = manifesto
            .entrevista
            .as_ref()
            .map(|e| e.skill_id.as_str())
            .unwrap_or("configurar-modulo");
        return Ok(Despacho::Resposta(resposta_erro(
            &configuracao_modulos::erro_tool_nao_configurada(&manifesto.nome, skill),
        )));
    }
    let exe = pasta_modulos(pasta_dados)
        .join(&manifesto.id)
        .join(&manifesto.executavel);
    let mut sessao = Sessao::subir(&exe, &manifesto, pasta_dados, cofre)?;
    let resultado = sessao.chamar(
        "tool/executar",
        json!({ "nome": tool, "argumentos": argumentos }),
        &manifesto,
        cofre,
        segredos,
    )?;
    let _ = sessao.chamar("modulo/encerrar", json!({}), &manifesto, cofre, segredos);
    Ok(Despacho::Resposta(resultado))
}

/// Conteúdo dos ativos de UI (`ui.entry` e `ui.css`) de um módulo opcional instalado.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AtivosUiModulo {
    pub id: String,
    pub versao: String,
    pub js: Option<String>,
    pub css: Option<String>,
    pub item_barra_lateral: Option<String>,
    pub slots: Vec<String>,
}

/// Lê os ativos de UI declarados em `modulo.json` (validando caminho relativo seguro dentro do pacote).
pub fn ler_ativos_ui(pasta_dados: &Path, id_modulo: &str) -> Resultado<AtivosUiModulo> {
    if !id_de_pasta(id_modulo) {
        return Err(ErroNucleo::Modulo("Id de módulo inválido.".into()));
    }
    let pasta = pasta_modulos(pasta_dados).join(id_modulo);
    let caminho_manifesto = pasta.join(ARQUIVO_MANIFESTO);
    let texto = fs::read_to_string(&caminho_manifesto)
        .map_err(|_| ErroNucleo::Modulo(format!("Módulo \"{id_modulo}\" não está instalado.")))?;
    let manifesto: Manifesto = serde_json::from_str(&texto)
        .map_err(|e| ErroNucleo::Modulo(format!("Manifesto inválido: {e}")))?;
    validar_manifesto(&manifesto).map_err(|e| ErroNucleo::Modulo(e.to_string()))?;

    let ler_relativo = |rel: &Option<String>| -> Resultado<Option<String>> {
        let Some(rel) = rel else {
            return Ok(None);
        };
        if !caminho_relativo_seguro(rel) {
            return Err(ErroNucleo::Modulo(format!(
                "Caminho de UI inválido no manifesto: {rel}"
            )));
        }
        let completo = pasta.join(rel);
        if !completo.is_file() {
            return Ok(None);
        }
        let conteudo = fs::read_to_string(&completo).map_err(ErroNucleo::arquivo(&completo))?;
        Ok(Some(conteudo))
    };

    Ok(AtivosUiModulo {
        id: manifesto.id,
        versao: manifesto.versao,
        js: ler_relativo(&manifesto.ui.entry)?,
        css: ler_relativo(&manifesto.ui.css)?,
        item_barra_lateral: manifesto.ui.item_barra_lateral,
        slots: manifesto.ui.slots,
    })
}

/// Roteia um comando de interface (`ui/comando`) para o processo filho de um módulo instalado.
pub fn executar_ui_comando(
    pasta_dados: &Path,
    cofre: &Path,
    id_modulo: &str,
    comando: &str,
    argumentos: Value,
    segredos: &BTreeMap<String, String>,
) -> Resultado<Value> {
    if !id_de_pasta(id_modulo) {
        return Err(ErroNucleo::Modulo("Id de módulo inválido.".into()));
    }
    let pasta = pasta_modulos(pasta_dados).join(id_modulo);
    let caminho_manifesto = pasta.join(ARQUIVO_MANIFESTO);
    let texto = fs::read_to_string(&caminho_manifesto)
        .map_err(|_| {
            ErroNucleo::Modulo(format!(
                "O módulo \"{id_modulo}\" não está instalado. Instale-o em Configurações > Catálogo de módulos."
            ))
        })?;
    let manifesto: Manifesto = serde_json::from_str(&texto)
        .map_err(|e| ErroNucleo::Modulo(format!("Manifesto inválido: {e}")))?;
    validar_manifesto(&manifesto).map_err(|e| ErroNucleo::Modulo(e.to_string()))?;
    let exe = pasta.join(&manifesto.executavel);
    let mut sessao = Sessao::subir(&exe, &manifesto, pasta_dados, cofre)?;
    let resultado = sessao.chamar(
        "ui/comando",
        json!({ "comando": comando, "argumentos": argumentos }),
        &manifesto,
        cofre,
        segredos,
    )?;
    let _ = sessao.chamar("modulo/encerrar", json!({}), &manifesto, cofre, segredos);
    if resultado.get("isError").and_then(Value::as_bool) == Some(true) {
        let mensagem = resultado
            .get("content")
            .and_then(Value::as_array)
            .and_then(|itens| itens.first())
            .and_then(|item| item.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("O módulo devolveu um erro ao executar o comando.");
        return Err(ErroNucleo::Modulo(mensagem.to_string()));
    }
    Ok(resultado)
}

pub(crate) fn id_de_pasta(id: &str) -> bool {
    ai_ecosystem_modulo_sdk::id_valido(id)
}

fn pasta_modulos(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(PASTA_MODULOS)
}

fn instalado_de(manifesto: &Manifesto, cofre: Option<&Path>) -> ModuloInstalado {
    let pendente = manifesto.tem_tools_ia
        && cofre.is_none_or(|cofre| {
            !configuracao_modulos::caminho_configurado(cofre, &manifesto.id).is_file()
        });
    ModuloInstalado {
        id: manifesto.id.clone(),
        nome: manifesto.nome.clone(),
        versao: manifesto.versao.clone(),
        descricao: manifesto.descricao.clone(),
        tem_tools_ia: manifesto.tem_tools_ia,
        entrevista_pendente: pendente,
        skill_id: manifesto.entrevista.as_ref().map(|e| e.skill_id.clone()),
        palavras_destrave: manifesto
            .entrevista
            .as_ref()
            .map(|e| e.palavras_destrave.clone())
            .unwrap_or_default(),
        capacidades: manifesto.capacidades.clone(),
    }
}

fn manifestos(pasta_dados: &Path) -> Resultado<Vec<Manifesto>> {
    let pasta = pasta_modulos(pasta_dados);
    if !pasta.is_dir() {
        return Ok(Vec::new());
    }
    let mut lista = Vec::new();
    for entrada in fs::read_dir(&pasta).map_err(ErroNucleo::arquivo(&pasta))? {
        let entrada = entrada.map_err(ErroNucleo::arquivo(&pasta))?;
        let manifesto = entrada.path().join(ARQUIVO_MANIFESTO);
        if !manifesto.is_file() {
            continue;
        }
        let bruto = fs::read(&manifesto).map_err(ErroNucleo::arquivo(&manifesto))?;
        let manifesto: Manifesto =
            serde_json::from_slice(bruto.trim_ascii_start()).map_err(|erro| {
                ErroNucleo::Modulo(format!(
                    "modulo.json inválido em {}: {erro}",
                    entrada.path().display()
                ))
            })?;
        validar_manifesto(&manifesto).map_err(|erro| ErroNucleo::Modulo(erro.to_string()))?;
        lista.push(manifesto);
    }
    lista.sort_by(|a, b| a.nome.cmp(&b.nome));
    Ok(lista)
}

fn achar_tool(pasta_dados: &Path, tool: &str) -> Resultado<Option<(Manifesto, String)>> {
    for manifesto in manifestos(pasta_dados)? {
        if manifesto.tools.iter().any(|item| item.id == tool) {
            return Ok(Some((manifesto, tool.to_string())));
        }
    }
    Ok(None)
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, Default)]
struct Registro {
    #[serde(default)]
    modulos: Vec<RegistroItem>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
struct RegistroItem {
    id: String,
    nome: String,
    versao: String,
    tem_tools_ia: bool,
}

fn carregar_registro(pasta_dados: &Path) -> Resultado<Registro> {
    let caminho = pasta_dados.join(ARQUIVO_REGISTRO);
    if !caminho.is_file() {
        return Ok(Registro::default());
    }
    let bruto = fs::read(&caminho).map_err(ErroNucleo::arquivo(&caminho))?;
    serde_json::from_slice(bruto.trim_ascii_start())
        .map_err(|erro| ErroNucleo::Modulo(erro.to_string()))
}

fn salvar_registro(pasta_dados: &Path, registro: &Registro) -> Resultado<()> {
    let caminho = pasta_dados.join(ARQUIVO_REGISTRO);
    let bytes =
        serde_json::to_vec_pretty(registro).map_err(|erro| ErroNucleo::Modulo(erro.to_string()))?;
    gravar_atomico(&caminho, &bytes)
}

fn registrar(pasta_dados: &Path, manifesto: &Manifesto) -> Resultado<()> {
    let mut registro = carregar_registro(pasta_dados)?;
    registro.modulos.retain(|item| item.id != manifesto.id);
    registro.modulos.push(RegistroItem {
        id: manifesto.id.clone(),
        nome: manifesto.nome.clone(),
        versao: manifesto.versao.clone(),
        tem_tools_ia: manifesto.tem_tools_ia,
    });
    salvar_registro(pasta_dados, &registro)
}

fn copiar_skill(cofre: &Path, pasta_modulo: &Path, manifesto: &Manifesto) -> Resultado<()> {
    let Some(entrevista) = &manifesto.entrevista else {
        return Ok(());
    };
    if !caminho_relativo_seguro(&entrevista.arquivo_skill)
        || !caminho_relativo_seguro(&entrevista.arquivo_questionario)
    {
        return Err(ErroNucleo::Modulo(
            "O caminho da skill no manifesto sai da pasta do módulo.".into(),
        ));
    }
    let destino = cofre
        .join(".claude")
        .join("skills")
        .join(&entrevista.skill_id);
    fs::create_dir_all(&destino).map_err(ErroNucleo::arquivo(&destino))?;
    for (origem_rel, nome) in [
        (entrevista.arquivo_skill.as_str(), "SKILL.md"),
        (entrevista.arquivo_questionario.as_str(), "questionario.md"),
    ] {
        let origem = pasta_modulo.join(origem_rel);
        let bytes = fs::read(&origem).map_err(ErroNucleo::arquivo(&origem))?;
        gravar_atomico(&destino.join(nome), &bytes)?;
    }
    gravar_atomico(&destino.join(MARCA_ORIGEM), ORIGEM_APP.as_bytes())
}

fn sha256_arquivo(caminho: &Path) -> Resultado<String> {
    let mut arquivo = File::open(caminho).map_err(ErroNucleo::arquivo(caminho))?;
    let mut hasher = Sha256::new();
    let mut bloco = [0_u8; 8192];
    loop {
        let lidos = arquivo
            .read(&mut bloco)
            .map_err(ErroNucleo::arquivo(caminho))?;
        if lidos == 0 {
            break;
        }
        hasher.update(&bloco[..lidos]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn resposta_erro(mensagem: &str) -> Value {
    json!({
        "isError": true,
        "content": [{ "type": "text", "text": mensagem }],
    })
}

struct Sessao {
    filho: Child,
    entrada: std::process::ChildStdin,
    linhas: Receiver<String>,
}

impl Sessao {
    fn subir(
        exe: &Path,
        manifesto: &Manifesto,
        pasta_dados: &Path,
        cofre: &Path,
    ) -> Resultado<Self> {
        if !exe.is_file() {
            return Err(ErroNucleo::Modulo(format!(
                "Não achei o executável do módulo {}.",
                manifesto.nome
            )));
        }
        let mut comando = Command::new(exe);
        comando
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .current_dir(exe.parent().unwrap_or(Path::new(".")));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const SEM_JANELA: u32 = 0x0800_0000;
            comando.creation_flags(SEM_JANELA);
        }
        let mut filho = comando.spawn().map_err(|erro| {
            ErroNucleo::Modulo(format!("Não consegui iniciar {}: {erro}", manifesto.nome))
        })?;
        let entrada = filho
            .stdin
            .take()
            .ok_or_else(|| ErroNucleo::Modulo("O módulo não aceitou a entrada.".into()))?;
        let saida = filho
            .stdout
            .take()
            .ok_or_else(|| ErroNucleo::Modulo("O módulo não devolveu saída.".into()))?;
        let (emissor, linhas) = mpsc::channel();
        thread::spawn(move || {
            let leitor = BufReader::new(saida);
            for linha in leitor.lines() {
                match linha {
                    Ok(linha) => {
                        if emissor.send(linha).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        let mut sessao = Self {
            filho,
            entrada,
            linhas,
        };
        sessao.chamar(
            "modulo/inicializar",
            json!({
                "protocolo": PROTOCOLO,
                "pasta_cofre": cofre.display().to_string(),
                "pasta_dados": pasta_dados.display().to_string(),
            }),
            manifesto,
            cofre,
            &BTreeMap::new(),
        )?;
        Ok(sessao)
    }

    fn chamar(
        &mut self,
        metodo: &str,
        params: Value,
        manifesto: &Manifesto,
        cofre: &Path,
        segredos: &BTreeMap<String, String>,
    ) -> Resultado<Value> {
        let id = PROXIMO_ID.fetch_add(1, Ordering::Relaxed);
        self.enviar(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": metodo,
            "params": params,
        }))?;
        self.esperar_resposta(id, manifesto, cofre, segredos)
    }

    fn enviar(&mut self, valor: &Value) -> Resultado<()> {
        writeln!(self.entrada, "{valor}")
            .map_err(|erro| ErroNucleo::Modulo(format!("O módulo fechou a conversa: {erro}")))?;
        self.entrada
            .flush()
            .map_err(|erro| ErroNucleo::Modulo(format!("O módulo fechou a conversa: {erro}")))
    }

    fn esperar_resposta(
        &mut self,
        id: u64,
        manifesto: &Manifesto,
        cofre: &Path,
        segredos: &BTreeMap<String, String>,
    ) -> Resultado<Value> {
        loop {
            let linha = self.linhas.recv_timeout(ESPERA_LINHA).map_err(|_| {
                ErroNucleo::Modulo(format!(
                    "O módulo {} não respondeu a tempo.",
                    manifesto.nome
                ))
            })?;
            let msg: Value = serde_json::from_str(&linha).map_err(|erro| {
                ErroNucleo::Modulo(format!("Resposta inválida do módulo: {erro}"))
            })?;
            if msg.get("method").and_then(Value::as_str).is_some() {
                let resposta = atender_pedido(&msg, manifesto, cofre, segredos);
                self.enviar(&resposta)?;
                continue;
            }
            if msg.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(erro) = msg.get("error") {
                let mensagem = erro
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("O módulo devolveu um erro.");
                return Ok(resposta_erro(mensagem));
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

impl Drop for Sessao {
    fn drop(&mut self) {
        let _ = self.filho.kill();
        let _ = self.filho.wait();
    }
}

fn atender_pedido(
    msg: &Value,
    manifesto: &Manifesto,
    cofre: &Path,
    segredos: &BTreeMap<String, String>,
) -> Value {
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    let metodo = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
    let precisa = match metodo {
        "core/cofre_ler" | "core/cofre_listar" => Some("cofre.leitura"),
        "core/cofre_gravar_atomico" => Some("cofre.escrita"),
        "core/busca_executar" => Some("busca.consultar"),
        "core/logs_ler_sessoes" => Some("logs.leitura"),
        "core/logs_gravar_ia_local" => Some("logs.escrita_ia_local"),
        "core/mcp_chamar_tool" => Some("mcp.chamar_tool"),
        "core/janela_flutuante_abrir" => Some("janelas.flutuante"),
        "core/ui_evento" => Some("ui.slot"),
        _ => None,
    };
    let Some(capacidade) = precisa else {
        return erro_rpc(&id, -32601, "O Core não oferece esse método.");
    };
    if !manifesto.capacidades.iter().any(|item| item == capacidade) {
        return erro_rpc(
            &id,
            -32001,
            &format!("O módulo não declarou a capacidade {capacidade}."),
        );
    }
    match metodo {
        "core/cofre_ler" => match ler_cofre(
            cofre,
            params.get("caminho").and_then(Value::as_str).unwrap_or(""),
        ) {
            Ok(texto) => ok_rpc(&id, json!({ "texto": texto })),
            Err(erro) => erro_rpc(&id, -32002, &erro),
        },
        "core/cofre_listar" => {
            match listar_cofre(
                cofre,
                params.get("caminho").and_then(Value::as_str).unwrap_or(""),
            ) {
                Ok(nomes) => ok_rpc(&id, json!({ "nomes": nomes })),
                Err(erro) => erro_rpc(&id, -32002, &erro),
            }
        }
        "core/cofre_gravar_atomico" => {
            let caminho = params.get("caminho").and_then(Value::as_str).unwrap_or("");
            let conteudo = params.get("conteudo").and_then(Value::as_str).unwrap_or("");
            match gravar_cofre(cofre, caminho, conteudo) {
                Ok(()) => ok_rpc(&id, json!({ "ok": true })),
                Err(erro) => erro_rpc(&id, -32002, &erro),
            }
        }
        "core/mcp_chamar_tool" => ok_rpc(&id, resolver_mcp(&params, segredos)),
        _ => erro_rpc(
            &id,
            -32004,
            "Essa capacidade ainda não está ligada a uma operação do Core.",
        ),
    }
}

fn ok_rpc(id: &Value, resultado: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": resultado })
}

fn erro_rpc(id: &Value, codigo: i32, mensagem: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": codigo, "message": mensagem } })
}

fn caminho_no_cofre(cofre: &Path, relativo: &str) -> Result<PathBuf, String> {
    if relativo.is_empty() || !caminho_relativo_seguro(&relativo.replace('\\', "/")) {
        return Err("O caminho precisa ficar dentro do cofre.".into());
    }
    if relativo.to_ascii_lowercase().contains("segredos.enc") {
        return Err("Um módulo não pode ler nem gravar segredos.enc.".into());
    }
    Ok(cofre.join(relativo.replace('\\', "/")))
}

fn ler_cofre(cofre: &Path, relativo: &str) -> Result<String, String> {
    let caminho = caminho_no_cofre(cofre, relativo)?;
    fs::read_to_string(&caminho).map_err(|_| format!("Não consegui ler {}.", caminho.display()))
}

fn listar_cofre(cofre: &Path, relativo: &str) -> Result<Vec<String>, String> {
    let caminho = if relativo.is_empty() {
        cofre.to_path_buf()
    } else {
        caminho_no_cofre(cofre, relativo)?
    };
    let mut nomes = Vec::new();
    for entrada in fs::read_dir(&caminho).map_err(|_| "Não consegui listar a pasta.".to_string())?
    {
        let entrada = entrada.map_err(|_| "Não consegui listar a pasta.".to_string())?;
        if let Some(nome) = entrada.file_name().to_str() {
            if nome != "segredos.enc" {
                nomes.push(nome.to_string());
            }
        }
    }
    nomes.sort();
    Ok(nomes)
}

fn gravar_cofre(cofre: &Path, relativo: &str, conteudo: &str) -> Result<(), String> {
    let caminho = caminho_no_cofre(cofre, relativo)?;
    if let Some(pasta) = caminho.parent() {
        fs::create_dir_all(pasta).map_err(|_| "Não consegui criar a pasta.".to_string())?;
    }
    gravar_atomico(&caminho, conteudo.as_bytes()).map_err(|erro| erro.to_string())
}

/// Resolve placeholders no Core e devolve só a forma mascarada.
fn resolver_mcp(params: &Value, segredos: &BTreeMap<String, String>) -> Value {
    let texto = params.to_string();
    let mut encontrou = false;
    let mut mascarado = texto.clone();
    for nome in nomes_de_placeholder(&texto) {
        let marca = format!("{{{{secret:{nome}}}}}");
        let bearer = format!("{{{{bearer:{nome}}}}}");
        let basic = format!("{{{{basic:{nome}}}}}");
        if mascarado.contains(&marca) || mascarado.contains(&bearer) || mascarado.contains(&basic) {
            encontrou |= segredos.contains_key(&nome);
            mascarado = mascarado.replace(&marca, "***");
            mascarado = mascarado.replace(&bearer, "***");
            mascarado = mascarado.replace(&basic, "***");
        }
    }
    json!({
        "mascarado": true,
        "encontrou": encontrou,
        "resultado": mascarado,
    })
}

fn nomes_de_placeholder(texto: &str) -> Vec<String> {
    let mut nomes = Vec::new();
    for marca in ["{{secret:", "{{bearer:", "{{basic:"] {
        let mut resto = texto;
        while let Some(inicio) = resto.find(marca) {
            resto = &resto[inicio + marca.len()..];
            let nome: String = resto
                .chars()
                .take_while(|c| *c != '}')
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !nome.is_empty() {
                nomes.push(nome);
            }
        }
    }
    nomes
}
