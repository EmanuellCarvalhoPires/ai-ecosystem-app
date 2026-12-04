import { useCallback, useEffect, useState } from "react";
import { Check, Download, FolderOpen, RefreshCw, Sparkles, Wrench } from "lucide-react";
import {
  lerPreferenciasSistema,
  mensagemDeErro,
  salvarPreferenciasSistema,
  type PreferenciasSistema,
} from "../../api";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { formatarMomento } from "../../formatos";
import {
  atualizacaoDefinirInstalador,
  atualizacaoEstado,
  atualizacaoExecutar,
  avisosAtualizacao,
  escolherInstalador,
  podeAtualizar,
  type EstadoAtualizacao,
  type TomAviso,
} from "./atualizacao";
import {
  atualizarModuloOpcional,
  baixarEInstalarAtualizacaoApp,
  dispensarNovidades,
  EVENTO_ATUALIZACOES_MUDARAM,
  formatarMegabytes,
  lerNovidadesPendentes,
  obterEstadoAtualizacoesOficiais,
  verificarAtualizacoesOficiais,
  type AtualizacaoModuloDisponivel,
  type EstadoAtualizacoesOficiais,
  type NovidadesVersao,
  type ProgressoDownloadAtualizacao,
} from "./atualizacaoOficial";
import { Carregando } from "./comum";
import { CartaoConstrucao } from "./cfgConstrucao";

const CLASSE_TOM: Record<TomAviso, string> = {
  ok: "texto-sucesso",
  alerta: "aviso",
  erro: "erro",
  neutro: "legenda",
};

export function SecaoAtualizacao() {
  const [estado, setEstado] = useState<EstadoAtualizacao | null>(null);
  const [prefs, setPrefs] = useState<PreferenciasSistema>({
    verificar_atualizacoes_ao_abrir: true,
    modo_desenvolvedor: false,
    modo_desenvolvedor_por_env: false,
  });
  const [oficiais, setOficiais] = useState<EstadoAtualizacoesOficiais>(() =>
    obterEstadoAtualizacoesOficiais(),
  );
  const [verificandoOficial, setVerificandoOficial] = useState(false);
  const [mensagemOficial, setMensagemOficial] = useState<string | null>(null);
  const [erroOficial, setErroOficial] = useState<string | null>(null);
  const [confirmandoOficial, setConfirmandoOficial] = useState(false);
  const [instalandoOficial, setInstalandoOficial] = useState(false);
  const [progressoOficial, setProgressoOficial] = useState<ProgressoDownloadAtualizacao | null>(null);
  const [atualizandoModuloId, setAtualizandoModuloId] = useState<string | null>(null);
  const [novidades, setNovidades] = useState<NovidadesVersao | null>(null);
  const [salvandoPrefs, setSalvandoPrefs] = useState(false);

  // Estado das ferramentas locais (apenas no Modo desenvolvedor).
  const [confirmandoLocal, setConfirmandoLocal] = useState(false);
  const [atualizandoLocal, setAtualizandoLocal] = useState(false);
  const retorno = useRetorno();
  const { mostrarErro, limpar } = retorno;

  const carregar = useCallback(async () => {
    try {
      const [est, p] = await Promise.all([
        atualizacaoEstado(),
        lerPreferenciasSistema().catch(() => ({
          verificar_atualizacoes_ao_abrir: true,
          modo_desenvolvedor: false,
          modo_desenvolvedor_por_env: false,
        })),
      ]);
      setEstado(est);
      setPrefs(p);
      setNovidades(lerNovidadesPendentes(est.versao));
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    }
  }, [mostrarErro]);

  useEffect(() => {
    void carregar();
    const aoMudar = () => setOficiais(obterEstadoAtualizacoesOficiais());
    window.addEventListener(EVENTO_ATUALIZACOES_MUDARAM, aoMudar);
    return () => window.removeEventListener(EVENTO_ATUALIZACOES_MUDARAM, aoMudar);
  }, [carregar]);

  async function alternarPreferencias(verificarAoAbrir: boolean, modoDev: boolean) {
    setSalvandoPrefs(true);
    setErroOficial(null);
    try {
      const salvas = await salvarPreferenciasSistema(verificarAoAbrir, modoDev);
      setPrefs(salvas);
    } catch (e) {
      setErroOficial(mensagemDeErro(e));
    } finally {
      setSalvandoPrefs(false);
    }
  }

  async function verificarAgora() {
    setVerificandoOficial(true);
    setErroOficial(null);
    setMensagemOficial(null);
    try {
      const resultado = await verificarAtualizacoesOficiais({ silencioso: false });
      setOficiais(resultado);
      if (!resultado.app && resultado.modulos.length === 0) {
        setMensagemOficial("Você já está na versão mais recente.");
      }
    } catch (e) {
      setErroOficial(`Não foi possível verificar atualizações agora: ${mensagemDeErro(e)}`);
    } finally {
      setVerificandoOficial(false);
    }
  }

  async function instalarAtualizacaoOficial() {
    setErroOficial(null);
    setInstalandoOficial(true);
    setProgressoOficial({ baixadoBytes: 0, totalBytes: null, percentual: 0 });
    try {
      await baixarEInstalarAtualizacaoApp((p) => setProgressoOficial(p));
    } catch (e) {
      setInstalandoOficial(false);
      setConfirmandoOficial(false);
      setProgressoOficial(null);
      setErroOficial(mensagemDeErro(e));
    }
  }

  async function atualizarModulo(modulo: AtualizacaoModuloDisponivel) {
    setErroOficial(null);
    setMensagemOficial(null);
    setAtualizandoModuloId(modulo.id);
    try {
      await atualizarModuloOpcional(modulo);
      setMensagemOficial(`Módulo ${modulo.nome} atualizado para a versão ${modulo.versao_nova}.`);
    } catch (e) {
      setErroOficial(mensagemDeErro(e));
    } finally {
      setAtualizandoModuloId(null);
    }
  }

  async function definir(caminho: string | null): Promise<boolean> {
    limpar();
    setConfirmandoLocal(false);
    try {
      setEstado(await atualizacaoDefinirInstalador(caminho));
      return true;
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
      return false;
    }
  }

  async function escolher() {
    try {
      const caminho = await escolherInstalador();
      if (caminho !== null) await definir(caminho);
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    }
  }

  async function atualizarLocal() {
    limpar();
    setAtualizandoLocal(true);
    try {
      await atualizacaoExecutar();
    } catch (e) {
      setAtualizandoLocal(false);
      setConfirmandoLocal(false);
      mostrarErro(mensagemDeErro(e));
    }
  }

  /** "Atualizar agora" do instalador recém-gerado: escolhe-o e abre a confirmação de sempre. */
  async function atualizarComGerado(caminho: string) {
    if (await definir(caminho)) setConfirmandoLocal(true);
  }

  if (estado === null) {
    return (
      <section className="secao-config" id="cfg-atualizacao">
        <Carregando />
        <Retorno retorno={retorno} />
      </section>
    );
  }

  const avisos = avisosAtualizacao(estado);
  const resultado = estado.ultimo_resultado;
  const ocupadoOficial = verificandoOficial || instalandoOficial;

  return (
    <section className="secao-config" id="cfg-atualizacao">
      {novidades && (
        <div className="cartao cartao-agente" role="status">
          <h3>
            <Sparkles className="icone-sm" strokeWidth={1.75} aria-hidden /> Novidades da versão {novidades.versao}
          </h3>
          {novidades.notas ? (
            <pre className="legenda" style={{ whiteSpace: "pre-wrap", fontFamily: "inherit" }}>
              {novidades.notas}
            </pre>
          ) : (
            <p className="legenda">O AI Ecosystem foi atualizado com sucesso.</p>
          )}
          <div className="linha-botoes">
            <button
              type="button"
              className="botao"
              onClick={() => {
                dispensarNovidades();
                setNovidades(null);
              }}
            >
              <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
              Entendi
            </button>
          </div>
        </div>
      )}

      <div className="cartao cartao-agente">
        <h3>Atualização do aplicativo</h3>
        <p>
          Versão instalada: <strong>{estado.versao}</strong>
        </p>
        <label className="campo-checkbox">
          <input
            type="checkbox"
            checked={prefs.verificar_atualizacoes_ao_abrir}
            disabled={salvandoPrefs || ocupadoOficial}
            onChange={(e) => void alternarPreferencias(e.target.checked, prefs.modo_desenvolvedor)}
          />
          <span>Verificar atualizações ao abrir</span>
        </label>

        <div className="linha-botoes">
          <button
            type="button"
            className="botao"
            onClick={() => void verificarAgora()}
            disabled={ocupadoOficial}
          >
            <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
            {verificandoOficial ? "Verificando..." : "Verificar agora"}
          </button>
        </div>

        {mensagemOficial && (
          <p className="texto-sucesso" role="status">
            {mensagemOficial}
          </p>
        )}
        {erroOficial && (
          <p className="erro" role="alert">
            {erroOficial}
          </p>
        )}

        {oficiais.app && (
          <div className="bloco-atualizacao-disponivel">
            <p className="texto-sucesso">
              Nova versão disponível: <strong>{oficiais.app.versao}</strong>
            </p>
            {oficiais.app.notas && (
              <pre className="legenda" style={{ whiteSpace: "pre-wrap", fontFamily: "inherit" }}>
                {oficiais.app.notas}
              </pre>
            )}

            {instalandoOficial && progressoOficial && (
              <p className="legenda" role="status">
                Baixando atualização:{" "}
                {progressoOficial.percentual !== null ? `${progressoOficial.percentual}% · ` : ""}
                {formatarMegabytes(progressoOficial.baixadoBytes)}
                {progressoOficial.totalBytes ? ` de ${formatarMegabytes(progressoOficial.totalBytes)}` : ""}
              </p>
            )}

            {confirmandoOficial ? (
              <>
                <p>
                  O app vai salvar as notas abertas, fechar, aplicar a atualização e reiniciar automaticamente.
                </p>
                <div className="linha-botoes">
                  <button
                    type="button"
                    className="botao botao-primario"
                    onClick={() => void instalarAtualizacaoOficial()}
                    disabled={instalandoOficial}
                  >
                    <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                    {instalandoOficial
                      ? "Baixando e instalando..."
                      : "Salvar notas abertas, fechar e reiniciar atualizado"}
                  </button>
                  <button
                    type="button"
                    className="botao"
                    onClick={() => setConfirmandoOficial(false)}
                    disabled={instalandoOficial}
                  >
                    Cancelar
                  </button>
                </div>
              </>
            ) : (
              <div className="linha-botoes">
                <button
                  type="button"
                  className="botao botao-primario"
                  onClick={() => setConfirmandoOficial(true)}
                  disabled={ocupadoOficial}
                >
                  <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Atualizar agora
                </button>
              </div>
            )}
          </div>
        )}

        {oficiais.modulos.length > 0 && (
          <div>
            <h4>Módulos opcionais com atualização</h4>
            <ul className="lista-simples">
              {oficiais.modulos.map((mod) => (
                <li key={mod.id} className="linha-botoes">
                  <span>
                    <strong>{mod.nome}</strong>: {mod.versao_atual} → {mod.versao_nova}
                  </span>
                  <button
                    type="button"
                    className="botao"
                    disabled={atualizandoModuloId !== null}
                    onClick={() => void atualizarModulo(mod)}
                  >
                    <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                    {atualizandoModuloId === mod.id ? "Atualizando..." : "Atualizar"}
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>

      <div className="cartao cartao-agente">
        <h3>
          <Wrench className="icone-sm" strokeWidth={1.75} aria-hidden /> Modo desenvolvedor
        </h3>
        <label className="campo-checkbox">
          <input
            type="checkbox"
            checked={prefs.modo_desenvolvedor}
            disabled={salvandoPrefs || prefs.modo_desenvolvedor_por_env}
            onChange={(e) => void alternarPreferencias(prefs.verificar_atualizacoes_ao_abrir, e.target.checked)}
          />
          <span>Ativar ferramentas de desenvolvimento (build local e instalador manual)</span>
        </label>
        {prefs.modo_desenvolvedor_por_env && (
          <p className="legenda">Ativado pela variável de ambiente AI_ECOSYSTEM_DEV=1.</p>
        )}
      </div>

      {prefs.modo_desenvolvedor && (
        <>
          <div className="cartao cartao-agente">
            <h3>Ferramentas de desenvolvimento — App em uso</h3>
            <p>
              Versão <strong>{estado.versao}</strong>
              {estado.exe_atual_gerado && (
                <span className="legenda"> · build de {formatarMomento(estado.exe_atual_gerado)}</span>
              )}
            </p>
            <p className="legenda mono">{estado.exe_atual}</p>
            <p className="legenda">
              {estado.exe_instalado === null
                ? "O app não está instalado neste computador."
                : estado.rodando_instalado
                  ? "Este é o app instalado."
                  : "Este não é o app instalado; o instalado fica em:"}
            </p>
            {estado.exe_instalado !== null && !estado.rodando_instalado && (
              <p className="legenda mono">{estado.exe_instalado}</p>
            )}
          </div>

          <CartaoConstrucao
            aoMudar={() => void carregar()}
            aoAtualizar={(caminho) => void atualizarComGerado(caminho)}
            bloqueado={atualizandoLocal}
          />

          <div className="cartao cartao-agente">
            <h3>Instalador local</h3>
            <p className="legenda">
              O arquivo <span className="mono">...-setup.exe</span> gerado pela build local. O app lembra o caminho; a
              cada build nova, basta clicar em Atualizar agora.
            </p>
            {estado.instalador !== null ? (
              <>
                <p className="mono">{estado.instalador}</p>
                {estado.instalador_gerado && (
                  <p className="legenda">Gerado em {formatarMomento(estado.instalador_gerado)}</p>
                )}
              </>
            ) : (
              <p className="legenda">Nenhum instalador escolhido.</p>
            )}
            <div className="linha-botoes">
              <button type="button" className="botao" onClick={() => void escolher()} disabled={atualizandoLocal}>
                <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
                Escolher instalador
              </button>
              {estado.instalador === null && estado.instalador_sugerido !== null && (
                <button
                  type="button"
                  className="botao"
                  title={estado.instalador_sugerido}
                  onClick={() => void definir(estado.instalador_sugerido)}
                  disabled={atualizandoLocal}
                >
                  Usar o da build local
                </button>
              )}
              <button
                type="button"
                className="botao botao-discreto"
                onClick={() => void carregar()}
                disabled={atualizandoLocal}
              >
                <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
                Verificar de novo
              </button>
            </div>
          </div>

          <div className="cartao cartao-agente">
            <h3>Atualizar com instalador local</h3>
            <ul className="lista-simples" role="status" aria-live="polite">
              {avisos.map((a) => (
                <li key={a.texto} className={CLASSE_TOM[a.tom]}>
                  {a.texto}
                </li>
              ))}
            </ul>
            {confirmandoLocal ? (
              <>
                <p>
                  O app vai salvar as notas, fechar, instalar a build nova e reabrir sozinho. Leva alguns segundos.
                </p>
                <div className="linha-botoes">
                  <button
                    type="button"
                    className="botao botao-primario"
                    onClick={() => void atualizarLocal()}
                    disabled={atualizandoLocal}
                  >
                    <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                    {atualizandoLocal ? "Fechando o app..." : "Fechar e atualizar"}
                  </button>
                  <button
                    type="button"
                    className="botao"
                    onClick={() => setConfirmandoLocal(false)}
                    disabled={atualizandoLocal}
                  >
                    Cancelar
                  </button>
                </div>
              </>
            ) : (
              <div className="linha-botoes">
                <button
                  type="button"
                  className="botao botao-primario"
                  onClick={() => setConfirmandoLocal(true)}
                  disabled={!podeAtualizar(estado)}
                >
                  <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Atualizar agora
                </button>
              </div>
            )}
            {resultado !== null && (
              <p className={resultado.ok ? "texto-sucesso" : "erro"} role={resultado.ok ? undefined : "alert"}>
                Última atualização ({formatarMomento(resultado.quando)}): {resultado.mensagem}
              </p>
            )}
            <Retorno retorno={retorno} />
          </div>
        </>
      )}
    </section>
  );
}
