//! Pasta de dados do app e gravação atômica de arquivos.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::erros::{ErroNucleo, Resultado};

/// Nome da pasta de dados dentro de %APPDATA%.
pub const NOME_PASTA: &str = "AI Ecosystem";
/// Nome provisório da pasta de dados usado antes da identidade definitiva (LANC-1); migrado uma vez.
pub const NOME_PASTA_LEGADA: &str = "AI Ecosystem 2.0";
/// Sufixo da cópia de segurança da pasta legada quando a migração precisou copiar em vez de renomear.
pub const SUFIXO_BACKUP_MIGRACAO: &str = ".migrado-backup";
/// Variável de ambiente que troca a pasta de dados (testes e desenvolvimento).
pub const VARIAVEL_PASTA: &str = "AI_ECOSYSTEM_DADOS";
/// Arquivo de configuração.
pub const ARQUIVO_CONFIG: &str = "config.json";
/// Arquivo de descoberta lido por hooks, scripts e plugins.
pub const ARQUIVO_DESCOBERTA: &str = "servico.json";
/// Banco SQLite de uso.
pub const ARQUIVO_USO: &str = "uso.sqlite";
/// Rotas dos módulos (plugin, sombra ou serviço).
pub const ARQUIVO_MODULOS: &str = "modulos.json";
/// Regras do motor de políticas.
pub const ARQUIVO_POLITICAS: &str = "politicas.json";
/// Clientes do app (hash dos tokens e tokens do plugin cifrados).
pub const ARQUIVO_CLIENTES: &str = "clientes.json";
/// Pasta dos backups dos arquivos dos agentes.
pub const PASTA_BACKUPS: &str = "backups";
/// Pasta dos arquivos do Log Manager dentro da pasta de dados.
pub const PASTA_LOGS: &str = "logs";
/// Subpasta do spool de eventos recebidos pelos hooks do Log Manager.
pub const PASTA_SPOOL: &str = "spool";
/// Pasta dos temas instalados (um por subpasta, com manifest.json e theme.css).
pub const PASTA_TEMAS: &str = "temas";
/// Pasta dos trechos CSS soltos.
pub const PASTA_TRECHOS: &str = "trechos";
/// Arquivo com a escolha de aparência (tema, modo e trechos ligados).
pub const ARQUIVO_APARENCIA: &str = "aparencia.json";
/// Pasta das versões guardadas dos arquivos salvos pelo app.
pub const PASTA_HISTORICO: &str = "historico";
/// Arquivo dos favoritos do app.
pub const ARQUIVO_FAVORITOS: &str = "favoritos.json";

/// Pasta de dados: a da variável AI_ECOSYSTEM_DADOS, se definida e não vazia; senão %APPDATA%\AI Ecosystem.
pub fn pasta_dados() -> PathBuf {
    if let Some(valor) = std::env::var_os(VARIAVEL_PASTA) {
        if !valor.is_empty() {
            return PathBuf::from(valor);
        }
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(NOME_PASTA)
}

/// Pasta de dados para processos auxiliares (ex.: `ai-ecosystem-hook`): respeita `AI_ECOSYSTEM_DADOS`
/// e usa `%APPDATA%\AI Ecosystem`; enquanto a pasta definitiva ainda não existir mas a legada
/// (`%APPDATA%\AI Ecosystem 2.0`) existir (app antigo ainda rodando antes da migração), lê da legada.
pub fn pasta_dados_leitura() -> PathBuf {
    if let Some(valor) = std::env::var_os(VARIAVEL_PASTA) {
        if !valor.is_empty() {
            return PathBuf::from(valor);
        }
    }
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    pasta_dados_leitura_em(&base)
}

/// Núcleo testável de `pasta_dados_leitura`.
pub fn pasta_dados_leitura_em(base: &Path) -> PathBuf {
    let definitiva = base.join(NOME_PASTA);
    if definitiva.exists() {
        return definitiva;
    }
    let legada = base.join(NOME_PASTA_LEGADA);
    if legada.is_dir() {
        return legada;
    }
    definitiva
}

/// Resultado de `migrar_pasta_legada`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultadoMigracao {
    /// A pasta legada foi movida para o nome definitivo.
    Migrada,
    /// A pasta legada foi copiada (rename falhou) e o original ficou como `.migrado-backup` ou intacto.
    MigradaPorCopia,
    /// Nada a fazer: a pasta legada não existe.
    SemPastaLegada,
    /// Nada a fazer: a pasta definitiva já existe e nunca é sobrescrita.
    DestinoJaExiste,
    /// Nada a fazer: `AI_ECOSYSTEM_DADOS` está definida (testes e desenvolvimento).
    IgnoradaPorVariavel,
}

/// Migração única de `%APPDATA%\AI Ecosystem 2.0` para `%APPDATA%\AI Ecosystem`. Roda no início do
/// app, antes de ler o `config.json`. Ignorada se `AI_ECOSYSTEM_DADOS` estiver definida e não vazia.
pub fn migrar_pasta_legada_se_necessario() -> Resultado<ResultadoMigracao> {
    if std::env::var_os(VARIAVEL_PASTA).is_some_and(|v| !v.is_empty()) {
        return Ok(ResultadoMigracao::IgnoradaPorVariavel);
    }
    match dirs::config_dir() {
        Some(base) => migrar_pasta_legada(&base),
        None => Ok(ResultadoMigracao::SemPastaLegada),
    }
}

/// Núcleo testável da migração: `base` é a pasta que contém as duas pastas de dados.
///
/// Só migra se a pasta legada existe e a definitiva não. Tenta `fs::rename`; se falhar (trava
/// temporária ou volume distinto), copia tudo para uma pasta temporária ao lado, renomeia essa
/// cópia para o nome definitivo e preserva a pasta legada como `<legada>.migrado-backup` (ou
/// intacta, se nem isso for possível) até a pessoa conferir.
pub fn migrar_pasta_legada(base: &Path) -> Resultado<ResultadoMigracao> {
    let legada = base.join(NOME_PASTA_LEGADA);
    let definitiva = base.join(NOME_PASTA);
    if !legada.is_dir() {
        return Ok(ResultadoMigracao::SemPastaLegada);
    }
    if definitiva.exists() {
        return Ok(ResultadoMigracao::DestinoJaExiste);
    }
    if renomear_com_retentativa(&legada, &definitiva).is_ok() {
        return Ok(ResultadoMigracao::Migrada);
    }
    let temporaria = base.join(format!("{NOME_PASTA}.migrando"));
    if temporaria.exists() {
        fs::remove_dir_all(&temporaria).map_err(ErroNucleo::arquivo(&temporaria))?;
    }
    if let Err(erro) = copiar_recursivo(&legada, &temporaria) {
        let _ = fs::remove_dir_all(&temporaria);
        return Err(erro);
    }
    if let Err(erro) = renomear_com_retentativa(&temporaria, &definitiva) {
        let _ = fs::remove_dir_all(&temporaria);
        return Err(ErroNucleo::arquivo(&definitiva)(erro));
    }
    let backup = base.join(format!("{NOME_PASTA_LEGADA}{SUFIXO_BACKUP_MIGRACAO}"));
    if !backup.exists() {
        let _ = renomear_com_retentativa(&legada, &backup);
    }
    Ok(ResultadoMigracao::MigradaPorCopia)
}

fn copiar_recursivo(origem: &Path, destino: &Path) -> Resultado<()> {
    fs::create_dir_all(destino).map_err(ErroNucleo::arquivo(destino))?;
    for entrada in fs::read_dir(origem).map_err(ErroNucleo::arquivo(origem))? {
        let entrada = entrada.map_err(ErroNucleo::arquivo(origem))?;
        let de = entrada.path();
        let para = destino.join(entrada.file_name());
        if entrada
            .file_type()
            .map_err(ErroNucleo::arquivo(&de))?
            .is_dir()
        {
            copiar_recursivo(&de, &para)?;
        } else {
            fs::copy(&de, &para).map_err(ErroNucleo::arquivo(&de))?;
        }
    }
    Ok(())
}

/// Pasta do spool de eventos do Log Manager (`<pasta_dados>\logs\spool`).
pub fn pasta_spool(pasta_dados: &Path) -> PathBuf {
    pasta_dados.join(PASTA_LOGS).join(PASTA_SPOOL)
}

/// Cria a pasta e as pastas-pai, se faltarem.
pub fn garantir_pasta(pasta: &Path) -> Resultado<()> {
    fs::create_dir_all(pasta).map_err(ErroNucleo::arquivo(pasta))
}

static PROXIMA_SEQ_TEMPORARIO: AtomicU64 = AtomicU64::new(0);

/// Garante a pasta pai (se houver) e grava `conteudo` em um arquivo temporário único `.tmp.<pid>.<seq>`
/// na mesma pasta de `caminho`, removendo-o se a escrita falhar.
pub(crate) fn gravar_temporario(caminho: &Path, conteudo: &[u8]) -> Resultado<PathBuf> {
    if let Some(pai) = caminho.parent().filter(|p| !p.as_os_str().is_empty()) {
        garantir_pasta(pai)?;
    }
    let seq = PROXIMA_SEQ_TEMPORARIO.fetch_add(1, Ordering::Relaxed);
    let mut nome_temporario = caminho.as_os_str().to_owned();
    nome_temporario.push(format!(".tmp.{}.{seq}", std::process::id()));
    let temporario = PathBuf::from(nome_temporario);
    if let Err(erro) = fs::write(&temporario, conteudo) {
        let _ = fs::remove_file(&temporario);
        return Err(ErroNucleo::arquivo(&temporario)(erro));
    }
    Ok(temporario)
}

/// Pausa progressiva (~1,1 s no máximo) entre retentativas de `fs::rename` quando antivírus ou
/// indexador do Windows segura brevemente um arquivo recém-criado (`PermissionDenied`).
const PAUSAS_RENAME_MS: [u64; 10] = [5, 10, 20, 30, 50, 100, 150, 200, 250, 300];

fn renomear_com_retentativa(origem: &Path, destino: &Path) -> std::io::Result<()> {
    let mut pausas = PAUSAS_RENAME_MS.iter().copied();
    loop {
        match fs::rename(origem, destino) {
            Ok(()) => return Ok(()),
            Err(erro) if erro.kind() == ErrorKind::PermissionDenied && !destino.is_dir() => {
                let Some(pausa_ms) = pausas.next() else {
                    return Err(erro);
                };
                std::thread::sleep(Duration::from_millis(pausa_ms));
            }
            Err(erro) => return Err(erro),
        }
    }
}

/// Grava o conteúdo em arquivo temporário único na mesma pasta e renomeia para o caminho final,
/// retentando brevemente em `PermissionDenied` no Windows e removendo o temporário se falhar.
pub fn gravar_atomico(caminho: &Path, conteudo: &[u8]) -> Resultado<()> {
    let temporario = gravar_temporario(caminho, conteudo)?;
    if let Err(erro) = renomear_com_retentativa(&temporario, caminho) {
        let _ = fs::remove_file(&temporario);
        return Err(ErroNucleo::arquivo(caminho)(erro));
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn gravar_atomico_cria_arquivo_sem_deixar_tmp() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("teste.txt");

        gravar_atomico(&caminho, b"conteudo").unwrap();

        assert_eq!(fs::read(&caminho).unwrap(), b"conteudo");
        let entradas: Vec<_> = fs::read_dir(pasta.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entradas, vec!["teste.txt".to_string()]);
    }

    #[test]
    fn gravar_atomico_concorrente_no_mesmo_destino_nao_falha_nem_deixa_temporarios() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = std::sync::Arc::new(pasta.path().join("compartilhado.txt"));
        let barreira = std::sync::Arc::new(std::sync::Barrier::new(8));

        let mut handles = Vec::new();
        for tid in 0..8 {
            let caminho = std::sync::Arc::clone(&caminho);
            let barreira = std::sync::Arc::clone(&barreira);
            handles.push(std::thread::spawn(move || {
                barreira.wait();
                for passo in 0..20 {
                    let payload = format!("thread-{tid}-passo-{passo}");
                    gravar_atomico(&caminho, payload.as_bytes()).unwrap();
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }

        let conteudo = fs::read_to_string(&*caminho).unwrap();
        assert!(conteudo.starts_with("thread-"));
        let entradas: Vec<_> = fs::read_dir(pasta.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entradas, vec!["compartilhado.txt".to_string()]);
    }

    #[test]
    fn gravar_atomico_cria_subpasta_inexistente() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("a").join("b").join("teste.txt");

        gravar_atomico(&caminho, b"oi").unwrap();

        assert_eq!(fs::read(&caminho).unwrap(), b"oi");
    }

    #[test]
    fn gravar_atomico_sobrescreve_arquivo_existente() {
        let pasta = tempfile::tempdir().unwrap();
        let caminho = pasta.path().join("teste.txt");
        fs::write(&caminho, b"antigo").unwrap();

        gravar_atomico(&caminho, b"novo").unwrap();

        assert_eq!(fs::read(&caminho).unwrap(), b"novo");
    }

    #[test]
    fn pasta_dados_respeita_variavel_de_ambiente() {
        std::env::set_var(VARIAVEL_PASTA, "/caminho/de/teste");
        assert_eq!(pasta_dados(), PathBuf::from("/caminho/de/teste"));
        // Com a variável definida, a migração da pasta legada é ignorada.
        assert_eq!(
            migrar_pasta_legada_se_necessario().unwrap(),
            ResultadoMigracao::IgnoradaPorVariavel
        );

        std::env::remove_var(VARIAVEL_PASTA);
        assert!(pasta_dados().ends_with("AI Ecosystem"));
    }

    #[test]
    fn migracao_move_a_pasta_legada_quando_so_ela_existe() {
        let base = tempfile::tempdir().unwrap();
        let legada = base.path().join(NOME_PASTA_LEGADA);
        fs::create_dir_all(legada.join("logs")).unwrap();
        fs::write(legada.join("config.json"), b"{\"a\":1}").unwrap();
        fs::write(legada.join("segredos.enc"), b"cifrado").unwrap();
        fs::write(legada.join("logs").join("x.json"), b"x").unwrap();

        let resultado = migrar_pasta_legada(base.path()).unwrap();

        assert_eq!(resultado, ResultadoMigracao::Migrada);
        let nova = base.path().join(NOME_PASTA);
        assert_eq!(fs::read(nova.join("config.json")).unwrap(), b"{\"a\":1}");
        assert_eq!(fs::read(nova.join("segredos.enc")).unwrap(), b"cifrado");
        assert_eq!(fs::read(nova.join("logs").join("x.json")).unwrap(), b"x");
        assert!(!legada.exists());
    }

    #[test]
    fn migracao_nao_sobrescreve_quando_as_duas_existem() {
        let base = tempfile::tempdir().unwrap();
        let legada = base.path().join(NOME_PASTA_LEGADA);
        let nova = base.path().join(NOME_PASTA);
        fs::create_dir_all(&legada).unwrap();
        fs::create_dir_all(&nova).unwrap();
        fs::write(legada.join("config.json"), b"antigo").unwrap();
        fs::write(nova.join("config.json"), b"novo").unwrap();

        let resultado = migrar_pasta_legada(base.path()).unwrap();

        assert_eq!(resultado, ResultadoMigracao::DestinoJaExiste);
        assert_eq!(fs::read(nova.join("config.json")).unwrap(), b"novo");
        assert_eq!(fs::read(legada.join("config.json")).unwrap(), b"antigo");
    }

    #[test]
    fn migracao_e_noop_quando_so_a_nova_existe_ou_nenhuma() {
        let base = tempfile::tempdir().unwrap();
        assert_eq!(
            migrar_pasta_legada(base.path()).unwrap(),
            ResultadoMigracao::SemPastaLegada
        );

        let nova = base.path().join(NOME_PASTA);
        fs::create_dir_all(&nova).unwrap();
        fs::write(nova.join("config.json"), b"novo").unwrap();

        assert_eq!(
            migrar_pasta_legada(base.path()).unwrap(),
            ResultadoMigracao::SemPastaLegada
        );
        assert_eq!(fs::read(nova.join("config.json")).unwrap(), b"novo");
    }

    #[test]
    fn migracao_roda_so_uma_vez() {
        let base = tempfile::tempdir().unwrap();
        let legada = base.path().join(NOME_PASTA_LEGADA);
        fs::create_dir_all(&legada).unwrap();
        fs::write(legada.join("config.json"), b"x").unwrap();

        assert_eq!(
            migrar_pasta_legada(base.path()).unwrap(),
            ResultadoMigracao::Migrada
        );
        assert_eq!(
            migrar_pasta_legada(base.path()).unwrap(),
            ResultadoMigracao::SemPastaLegada
        );
    }

    #[test]
    fn copia_recursiva_reproduz_a_arvore() {
        let base = tempfile::tempdir().unwrap();
        let origem = base.path().join("origem");
        fs::create_dir_all(origem.join("a").join("b")).unwrap();
        fs::write(origem.join("raiz.txt"), b"1").unwrap();
        fs::write(origem.join("a").join("b").join("fundo.txt"), b"2").unwrap();
        let destino = base.path().join("destino");

        copiar_recursivo(&origem, &destino).unwrap();

        assert_eq!(fs::read(destino.join("raiz.txt")).unwrap(), b"1");
        assert_eq!(
            fs::read(destino.join("a").join("b").join("fundo.txt")).unwrap(),
            b"2"
        );
    }

    #[test]
    fn gravar_atomico_remove_temporario_quando_rename_falha() {
        let pasta = tempfile::tempdir().unwrap();
        let destino_pasta = pasta.path().join("ja_e_diretorio");
        fs::create_dir(&destino_pasta).unwrap();

        let err = gravar_atomico(&destino_pasta, b"conteudo").unwrap_err();
        assert!(matches!(err, ErroNucleo::Arquivo { .. }));

        let sobras: Vec<_> = fs::read_dir(pasta.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(sobras, vec!["ja_e_diretorio".to_string()]);
    }
}
