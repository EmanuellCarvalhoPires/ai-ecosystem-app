import { useEffect, useState } from "react";
import {
  AlertCircle,
  AlertTriangle,
  CheckCircle2,
  Lock,
  Play,
  RefreshCw,
} from "lucide-react";
import {
  gitSalvarRepositorio,
  gitSyncAgora,
  gitSyncDesligar,
  gitSyncLigar,
  gitSyncRetomar,
  gitSyncRodadasListar,
  gitSyncTextoConfirmacao,
  gitSyncValidarRemoto,
  type ModoFiltro,
  type ModoSync,
  type RepositorioCadastrado,
  type ResultadoConferenciaAcesso,
  type ResultadoSync,
  type RodadaSync,
} from "./apiGit";
import {
  definirSincronizandoGit,
  definirSubvisaoGit,
  recarregarRepositoriosGit,
  useEstadoGit,
} from "./estadoGit";
import { Modal } from "../componentes/Modal";
import { avisar } from "../telas/comum/avisos";

function rotuloGatilho(g: RodadaSync["gatilho"]): string {
  if (g === "intervalo") return "Intervalo";
  if (g === "apos_edicao") return "Após edição";
  if (g === "abertura") return "Ao abrir";
  return "Manual";
}

function rotuloResultado(r: ResultadoSync): { texto: string; classe: string } {
  if (r === "ok") return { texto: "Concluído", classe: "git-selo git-selo-ok" };
  if (r === "sem_mudancas") return { texto: "Sem mudanças", classe: "git-selo" };
  if (r === "conflito") return { texto: "Conflito", classe: "git-selo git-selo-erro" };
  return { texto: "Falhou", classe: "git-selo git-selo-aviso" };
}

export function PainelSync({ repo }: { repo: RepositorioCadastrado }) {
  const git = useEstadoGit();
  const [form, setForm] = useState<RepositorioCadastrado>(repo);
  const [globsTexto, setGlobsTexto] = useState(repo.filtros.globs.join("\n"));
  const [rodadas, setRodadas] = useState<RodadaSync[]>([]);
  const [filtroResultado, setFiltroResultado] = useState<"todos" | ResultadoSync>("todos");
  const [salvando, setSalvando] = useState(false);
  const [validandoRemoto, setValidandoRemoto] = useState(false);
  const [rodandoAgora, setRodandoAgora] = useState(false);
  const [modalConfirmacao, setModalConfirmacao] = useState<string | null>(null);
  const [remotoConfirmado, setRemotoConfirmado] = useState<ResultadoConferenciaAcesso | null>(null);
  const [erroRemoto, setErroRemoto] = useState(false);
  const [erro, setErro] = useState<string | null>(null);

  useEffect(() => {
    setForm(repo);
    setGlobsTexto(repo.filtros.globs.join("\n"));
    setErro(null);
    setErroRemoto(false);
    setRemotoConfirmado(null);
  }, [repo.id, repo.sync.ativo, repo.sync.pausado_por, repo.sync.ultima_rodada_em]);

  useEffect(() => {
    void gitSyncRodadasListar(repo.id, 100)
      .then(setRodadas)
      .catch(() => setRodadas([]));
  }, [repo.id, git.versaoRodadas]);

  async function confirmarRemotoParaSync(repositorioId: string): Promise<ResultadoConferenciaAcesso | null> {
    setValidandoRemoto(true);
    setErro(null);
    setErroRemoto(false);
    try {
      const res = await gitSyncValidarRemoto(repositorioId);
      if (!res.ok) {
        setRemotoConfirmado(null);
        setErroRemoto(true);
        setErro(res.mensagem);
        return null;
      }
      setRemotoConfirmado(res);
      return res;
    } catch (e) {
      setRemotoConfirmado(null);
      setErroRemoto(true);
      setErro(typeof e === "string" ? e : "Não foi possível confirmar o repositório remoto.");
      return null;
    } finally {
      setValidandoRemoto(false);
    }
  }

  async function salvarConfigSync(validarRemoto = true): Promise<RepositorioCadastrado | null> {
    setErro(null);
    setErroRemoto(false);
    if (validarRemoto && form.sync.ativo) {
      const ok = await confirmarRemotoParaSync(form.id);
      if (!ok) return null;
    }
    setSalvando(true);
    try {
      const globs = globsTexto
        .split(/\r?\n/)
        .map((l) => l.trim())
        .filter((l) => l.length > 0);
      const atualizado: RepositorioCadastrado = {
        ...form,
        filtros: { ...form.filtros, globs },
      };
      const salvo = await gitSalvarRepositorio(atualizado);
      setForm(salvo);
      avisar("Configurações de sync salvas.", { tipo: "sucesso" });
      await recarregarRepositoriosGit(salvo.id);
      return salvo;
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao salvar configurações de sync.");
      return null;
    } finally {
      setSalvando(false);
    }
  }

  async function pedirAtivacao() {
    setErro(null);
    setErroRemoto(false);
    // Confirma URL e acesso ao repositório remoto ANTES de salvar ou abrir a confirmação do sync.
    const conferencia = await confirmarRemotoParaSync(form.id);
    if (!conferencia) return;
    const salvo = await salvarConfigSync(false);
    if (!salvo) return;
    try {
      const texto = await gitSyncTextoConfirmacao(salvo.id);
      setModalConfirmacao(texto);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Não foi possível preparar a confirmação do sync.");
    }
  }

  async function confirmarLigar() {
    if (!modalConfirmacao) return;
    setSalvando(true);
    try {
      const atualizado = await gitSyncLigar(form.id, modalConfirmacao);
      setForm(atualizado);
      setModalConfirmacao(null);
      avisar(`Sync automático ligado para "${atualizado.nome}".`, { tipo: "sucesso" });
      await recarregarRepositoriosGit(atualizado.id);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao ligar o sync automático.");
    } finally {
      setSalvando(false);
    }
  }

  async function desligar() {
    setSalvando(true);
    try {
      const atualizado = await gitSyncDesligar(form.id);
      setForm(atualizado);
      avisar(`Sync automático desligado para "${atualizado.nome}".`, { tipo: "info" });
      await recarregarRepositoriosGit(atualizado.id);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao desligar o sync automático.");
    } finally {
      setSalvando(false);
    }
  }

  async function retomar() {
    setErro(null);
    setSalvando(true);
    try {
      const atualizado = await gitSyncRetomar(form.id);
      setForm(atualizado);
      avisar(`Sync retomado para "${atualizado.nome}".`, { tipo: "sucesso" });
      await recarregarRepositoriosGit(atualizado.id);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Ainda há conflitos pendentes.");
    } finally {
      setSalvando(false);
    }
  }

  async function sincronizarAgora() {
    setErro(null);
    setRodandoAgora(true);
    definirSincronizandoGit(form.id);
    try {
      const resp = await gitSyncAgora(form.id);
      const lista = await gitSyncRodadasListar(form.id, 100);
      setRodadas(lista);
      await recarregarRepositoriosGit(form.id);
      if (resp.rodada.resultado === "sem_mudancas") {
        avisar("Tudo já está sincronizado (sem mudanças).", { tipo: "info" });
      }
    } catch (e) {
      setErro(typeof e === "string" ? e : "Erro ao executar sync manual.");
    } finally {
      setRodandoAgora(false);
      definirSincronizandoGit(null);
    }
  }

  const pausadoConflito = form.sync.pausado_por === "conflito";
  const conflitosAtuais = git.status?.em_conflito.length ?? 0;
  const rodadasFiltradas =
    filtroResultado === "todos"
      ? rodadas
      : rodadas.filter((r) => r.resultado === filtroResultado);

  return (
    <div className="git-tela">
      <header className="git-cabecalho">
        <div className="git-cabecalho-info">
          <h2 className="git-cabecalho-titulo">Sync automático</h2>
          <span className="git-cabecalho-meta">
            {`${form.nome} · ${form.remoto}/${form.branch} · ${form.estrategia_pull}`}
          </span>
        </div>
        <div className="git-acoes-cab">
          <button
            type="button"
            className="botao"
            disabled={rodandoAgora}
            onClick={() => void sincronizarAgora()}
          >
            <RefreshCw size={14} strokeWidth={1.75} aria-hidden />
            {rodandoAgora ? "Sincronizando..." : "Sincronizar agora"}
          </button>
          <button
            type="button"
            className="botao botao-primario"
            disabled={salvando || validandoRemoto}
            onClick={() => void salvarConfigSync()}
          >
            {validandoRemoto ? "Confirmando repositório..." : salvando ? "Salvando..." : "Salvar alterações"}
          </button>
        </div>
      </header>

      <div className="git-corpo-principal">
        <div className="git-coluna-leitura">
          {erro && (
            <div className="git-aviso git-aviso-erro" role="alert">
              <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
              <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: "var(--space-2)" }}>
                <span>{erro}</span>
                {erroRemoto && (
                  <div className="git-acoes-cab">
                    <button
                      type="button"
                      className="botao"
                      onClick={() => definirSubvisaoGit("gerenciar")}
                    >
                      Configurar remoto
                    </button>
                    <button
                      type="button"
                      className="botao"
                      onClick={() => definirSubvisaoGit("config")}
                    >
                      Ajustar credencial
                    </button>
                  </div>
                )}
              </div>
            </div>
          )}

      {/* Cartão de conflito pausado */}
      {pausadoConflito && (
        <div className="git-aviso git-aviso-erro">
          <AlertTriangle size={16} strokeWidth={1.75} aria-hidden />
          <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: "var(--space-2)" }}>
            <strong>Sync pausado por conflito no pull</strong>
            <span>
              O app nunca resolve conflitos sozinho. Resolva os arquivos listados em Em conflito no Controle de versão e depois retome o sync.
            </span>
            <div className="git-acoes-cab">
              <button
                type="button"
                className="botao botao-primario"
                onClick={() => definirSubvisaoGit("controle")}
              >
                Ver arquivos em conflito
              </button>
              <button
                type="button"
                className="botao"
                disabled={salvando || conflitosAtuais > 0}
                title={
                  conflitosAtuais > 0
                    ? "Resolva todos os arquivos em conflito antes de retomar."
                    : "Retomar o sync automático"
                }
                onClick={() => void retomar()}
              >
                <Play size={13} strokeWidth={1.75} aria-hidden />
                Retomar sync
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Chave ligar/desligar */}
      <section className="git-cartao">
        <div className="git-seletor-linha" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
          <div>
            <h3 className="git-cartao-titulo">
              Estado do sync:{" "}
              <span className={form.sync.ativo ? "git-selo git-selo-ok" : "git-selo"}>
                {pausadoConflito ? "Pausado (conflito)" : form.sync.ativo ? "Ativo" : "Desligado"}
              </span>
            </h3>
            <p className="git-cartao-desc">
              {form.sync.ativo && form.sync.ativado_em
                ? `Ativado em ${new Date(form.sync.ativado_em).toLocaleString("pt-BR")}.`
                : "O sync automático vem desligado. Ligar pede uma confirmação única para este repositório."}
            </p>
            {form.sync.ultima_rodada_em && (
              <p className="git-campo-ajuda">
                Última rodada: {new Date(form.sync.ultima_rodada_em).toLocaleString("pt-BR")}
              </p>
            )}
          </div>
          <div>
            {form.sync.ativo ? (
              <button type="button" className="botao" disabled={salvando} onClick={() => void desligar()}>
                Desligar sync
              </button>
            ) : (
              <button
                type="button"
                className="botao botao-primario"
                disabled={salvando || validandoRemoto}
                onClick={() => void pedirAtivacao()}
              >
                {validandoRemoto ? "Confirmando repositório..." : "Ligar sync automático"}
              </button>
            )}
          </div>
        </div>
      </section>

      {/* Quando sincronizar */}
      <section className="git-cartao">
        <h3 className="git-cartao-titulo">Quando sincronizar</h3>
        <div className="git-opcoes-radio" role="radiogroup" aria-label="Modo de disparo do sync">
          <button
            type="button"
            role="radio"
            aria-checked={form.sync.modo === "intervalo"}
            className={`git-cartao-opcao${form.sync.modo === "intervalo" ? " git-cartao-opcao-ativo" : ""}`}
            onClick={() => setForm({ ...form, sync: { ...form.sync, modo: "intervalo" as ModoSync } })}
          >
            <strong>A cada N minutos</strong>
            <span className="git-campo-ajuda">
              Roda no intervalo escolhido. Se o app estava fechado na hora, a rodada atrasada roda ao abrir.
            </span>
          </button>
          <button
            type="button"
            role="radio"
            aria-checked={form.sync.modo === "apos_edicao"}
            className={`git-cartao-opcao${form.sync.modo === "apos_edicao" ? " git-cartao-opcao-ativo" : ""}`}
            onClick={() => setForm({ ...form, sync: { ...form.sync, modo: "apos_edicao" as ModoSync } })}
          >
            <strong>N minutos após parar de editar</strong>
            <span className="git-campo-ajuda">
              Espera o tempo escolhido depois da última alteração salva para criar o commit e sincronizar.
            </span>
          </button>
        </div>

        <div className="git-linha-form">
          <div className="git-campo">
            <label htmlFor="sync-minutos">Minutos (1 a 1440)</label>
            <input
              id="sync-minutos"
              type="number"
              min={1}
              max={1440}
              value={form.sync.minutos}
              onChange={(e) =>
                setForm({
                  ...form,
                  sync: { ...form.sync, minutos: Math.max(1, Number(e.target.value) || 5) },
                })
              }
            />
          </div>
        </div>

        <label className="git-checkbox">
          <input
            type="checkbox"
            checked={form.sync.pull_ao_abrir}
            onChange={(e) =>
              setForm({ ...form, sync: { ...form.sync, pull_ao_abrir: e.target.checked } })
            }
          />
          <span>Trazer alterações (pull) automaticamente ao abrir o app.</span>
        </label>
      </section>

      {/* O que cada rodada faz */}
      <section className="git-cartao">
        <h3 className="git-cartao-titulo">O que cada rodada faz</h3>
        <label className="git-checkbox">
          <input
            type="checkbox"
            checked={form.sync.fazer_pull}
            onChange={(e) =>
              setForm({ ...form, sync: { ...form.sync, fazer_pull: e.target.checked } })
            }
          />
          <span>
            Trazer alterações do remoto (pull) usando a estratégia <strong className="git-mono">{form.estrategia_pull}</strong>.
          </span>
        </label>
        <label className="git-checkbox">
          <input
            type="checkbox"
            checked={form.sync.fazer_push}
            onChange={(e) =>
              setForm({ ...form, sync: { ...form.sync, fazer_push: e.target.checked } })
            }
          />
          <span>Enviar commits locais para o remoto (push).</span>
        </label>
        <div>
          <button type="button" className="botao" onClick={() => definirSubvisaoGit("config")}>
            Alterar estratégia de pull e modelo de mensagem
          </button>
        </div>
      </section>

      {/* Filtros glob */}
      <section className="git-cartao">
        <h3 className="git-cartao-titulo">Filtros de arquivos (glob)</h3>
        <div className="git-aviso git-aviso-info">
          <Lock size={15} strokeWidth={1.75} aria-hidden />
          <span>
            Arquivos de credenciais (.env, segredos.enc, chaves .pem/.key, id_rsa, .ssh/) nunca entram no sync automático, mesmo se você usar o modo Incluir.
          </span>
        </div>
        <div className="git-campo">
          <label htmlFor="sync-modo-filtro">Modo do filtro</label>
          <select
            id="sync-modo-filtro"
            value={form.filtros.modo}
            onChange={(e) =>
              setForm({ ...form, filtros: { ...form.filtros, modo: e.target.value as ModoFiltro } })
            }
          >
            <option value="excluir">Excluir caminhos que casem com os padrões abaixo</option>
            <option value="incluir">Incluir apenas caminhos que casem com os padrões abaixo</option>
          </select>
        </div>
        <div className="git-campo">
          <label htmlFor="sync-globs">Padrões glob (um por linha)</label>
          <textarea
            id="sync-globs"
            placeholder={"*.tmp\nRascunhos/**"}
            value={globsTexto}
            onChange={(e) => setGlobsTexto(e.target.value)}
          />
        </div>
      </section>

      {/* Registro de rodadas */}
      <section className="git-cartao">
        <div className="git-seletor-linha" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
          <h3 className="git-cartao-titulo">Registro de rodadas</h3>
          <select
            className="git-seletor-mini"
            aria-label="Filtrar rodadas por resultado"
            value={filtroResultado}
            onChange={(e) => setFiltroResultado(e.target.value as "todos" | ResultadoSync)}
          >
            <option value="todos">Todos os resultados</option>
            <option value="ok">Concluído</option>
            <option value="sem_mudancas">Sem mudanças</option>
            <option value="conflito">Conflito</option>
            <option value="falhou">Falhou</option>
          </select>
        </div>

        {rodadasFiltradas.length === 0 ? (
          <p className="git-cartao-desc">Nenhuma rodada registrada ainda.</p>
        ) : (
          <table className="git-tabela">
            <thead>
              <tr>
                <th>Hora</th>
                <th>Gatilho</th>
                <th>Resultado</th>
                <th>Commit</th>
                <th>Arquivos</th>
                <th>Detalhe</th>
              </tr>
            </thead>
            <tbody>
              {rodadasFiltradas.slice(0, 30).map((r) => {
                const selo = rotuloResultado(r.resultado);
                return (
                  <tr key={r.id}>
                    <td className="git-mono">{new Date(r.inicio).toLocaleString("pt-BR")}</td>
                    <td>{rotuloGatilho(r.gatilho)}</td>
                    <td>
                      <span className={selo.classe}>{selo.texto}</span>
                    </td>
                    <td className="git-mono">{r.commit ?? "—"}</td>
                    <td className="git-mono">{r.arquivos}</td>
                    <td>{r.erro ?? "—"}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </section>
        </div>
      </div>

      {/* Modal de confirmação única ao ligar o sync */}
      {modalConfirmacao && (
        <Modal
          papel="alertdialog"
          rotulo="Confirmar ativação do sync automático"
          classeModal="git-modal"
          aoFechar={() => {
            if (!salvando) setModalConfirmacao(null);
          }}
        >
          <div className="git-modal-cab">
            <h3 className="git-cartao-titulo">
              <CheckCircle2 size={16} strokeWidth={1.75} aria-hidden />
              Ligar o sync automático de {form.nome}?
            </h3>
          </div>
          <div className="git-modal-corpo">
            <p className="git-cartao-desc">
              Confira o resumo abaixo. Sua confirmação vale apenas para este repositório e pode ser revogada a qualquer momento desligando o sync.
            </p>
            {remotoConfirmado && remotoConfirmado.ok && (
              <div className="git-aviso git-aviso-ok" role="status">
                <CheckCircle2 size={15} strokeWidth={1.75} aria-hidden />
                <div>
                  <strong>{remotoConfirmado.mensagem}</strong>
                  {remotoConfirmado.url_remoto && (
                    <div className="git-mono">{remotoConfirmado.url_remoto}</div>
                  )}
                </div>
              </div>
            )}
            <div className="git-aviso git-aviso-info">
              <span>{modalConfirmacao}</span>
            </div>
            <div className="git-campo-ajuda">
              • Arquivos de credenciais nunca são enviados automaticamente.<br />
              • Em conflito no pull, o sync pausa e avisa dentro do app (nada é resolvido sozinho).<br />
              • Em falha de rede ou credencial, o commit local fica salvo e a próxima rodada tenta de novo.
            </div>
          </div>
          <div className="git-modal-rodape">
            <button type="button" className="botao" onClick={() => setModalConfirmacao(null)} disabled={salvando}>
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-primario"
              disabled={salvando}
              onClick={() => void confirmarLigar()}
            >
              {salvando ? "Ligando..." : "Confirmar e ligar sync"}
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
