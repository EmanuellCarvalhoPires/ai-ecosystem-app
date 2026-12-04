import { useCallback, useEffect, useRef, useState } from "react";
import { Copy, Pause, Play, RefreshCw, Trash2, X } from "lucide-react";
import {
  limparChamadasInspector,
  listarChamadas,
  mensagemDeErro,
  resumoUso,
  type ChamadaRegistrada,
  type FiltroChamadas,
  type ResumoUso,
} from "../api";
import { confirmar } from "../componentes/DialogoConfirmacao";
import { ScreenHeader } from "../componentes/ScreenHeader";
import {
  formatarBytes,
  formatarDuracao,
  formatarMomento,
  formatarTokens,
  resumirSessao,
  rotuloDestino,
} from "../formatos";
import { navegarPorSetas } from "./comum/navegacaoLista";

const LIMITE = 200;
const INTERVALO_MS = 3000;
const MAX_ERRO = 80;

function cortar(texto: string): string {
  return texto.length > MAX_ERRO ? `${texto.slice(0, MAX_ERRO)}…` : texto;
}

/**
 * Formata o resumo de argumentos registrados em JSON legível quando válido;
 * se o JSON foi truncado pelo limite de tamanho, devolve o texto original.
 */
export function formatarArgsInspector(args: string | null | undefined): string | null {
  if (!args) return null;
  const limpo = args.trim();
  if (limpo.length === 0) return null;
  try {
    return JSON.stringify(JSON.parse(limpo), null, 2);
  } catch {
    return limpo;
  }
}

/** Tamanho da resposta com a estimativa de tokens (bytes / 4, aproximada). */
export function tamanhoComTokens(chamada: Pick<ChamadaRegistrada, "bytes_resposta" | "tokens_estimados">): string {
  return `${formatarBytes(chamada.bytes_resposta)} (${formatarTokens(chamada.tokens_estimados)})`;
}

/** Monta o texto de tamanho da resposta e erro para cópia no detalhe da chamada. */
export function resumoRespostaErro(
  chamada: Pick<ChamadaRegistrada, "bytes_resposta" | "tokens_estimados" | "erro">,
): string {
  const tamanho = tamanhoComTokens(chamada);
  return chamada.erro ? `${tamanho} — Erro: ${chamada.erro}` : `${tamanho} — Sem erro`;
}

export function Inspector() {
  const [agente, setAgente] = useState("");
  const [sessao, setSessao] = useState("");
  const [tool, setTool] = useState("");
  const [texto, setTexto] = useState("");
  const [destino, setDestino] = useState("");
  const [soErros, setSoErros] = useState(false);
  const [pausado, setPausado] = useState(false);
  const [chamadas, setChamadas] = useState<ChamadaRegistrada[]>([]);
  const [resumo, setResumo] = useState<ResumoUso | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [carregando, setCarregando] = useState(true);
  const [maisPendente, setMaisPendente] = useState(false);
  // Id da chamada marcada e uma cópia dos dados dela: se a chamada sair da lista (filtro ou
  // atualização), o detalhe continua mostrando os dados até ser fechado.
  const [selecionada, setSelecionada] = useState<number | null>(null);
  const [guardada, setGuardada] = useState<ChamadaRegistrada | null>(null);
  const [avisoCopia, setAvisoCopia] = useState<string | null>(null);
  const montado = useRef(true);
  // Verdadeiro depois de "Carregar mais": a atualização automática preserva as páginas extras.
  const paginasExtras = useRef(false);

  useEffect(() => {
    montado.current = true;
    return () => {
      montado.current = false;
    };
  }, []);

  const montarFiltro = useCallback(
    (antesDeId?: number): FiltroChamadas => ({
      agente: agente || null,
      sessao: sessao || null,
      tool: tool.trim() || null,
      texto: texto.trim() || null,
      destino: destino || null,
      so_erros: soErros,
      limite: LIMITE,
      antes_de_id: antesDeId ?? null,
    }),
    [agente, sessao, tool, texto, destino, soErros],
  );

  const buscar = useCallback(async () => {
    try {
      const [lista, uso] = await Promise.all([listarChamadas(montarFiltro()), resumoUso()]);
      if (!montado.current) return;
      if (paginasExtras.current && lista.length > 0) {
        // Mantém as chamadas mais antigas já carregadas e só renova o começo da lista.
        const menor = Math.min(...lista.map((c) => c.id));
        setChamadas((atual) => [...lista, ...atual.filter((c) => c.id < menor)]);
      } else {
        setChamadas(lista);
        setMaisPendente(lista.length >= LIMITE);
      }
      setResumo(uso);
      setErro(null);
    } catch (e) {
      if (montado.current) setErro(mensagemDeErro(e));
    } finally {
      if (montado.current) setCarregando(false);
    }
  }, [montarFiltro]);

  useEffect(() => {
    // Mudou o filtro: volta à primeira página.
    paginasExtras.current = false;
    void buscar();
  }, [buscar]);

  useEffect(() => {
    if (pausado) return;
    const id = setInterval(() => void buscar(), INTERVALO_MS);
    return () => clearInterval(id);
  }, [buscar, pausado]);

  async function carregarMais() {
    if (chamadas.length === 0) return;
    const menor = Math.min(...chamadas.map((c) => c.id));
    try {
      const mais = await listarChamadas(montarFiltro(menor));
      if (!montado.current) return;
      paginasExtras.current = true;
      setChamadas((atual) => [...atual, ...mais]);
      setMaisPendente(mais.length >= LIMITE);
      setErro(null);
    } catch (e) {
      if (montado.current) setErro(mensagemDeErro(e));
    }
  }

  async function limparHistorico() {
    const confirmado = await confirmar({
      titulo: "Limpar histórico do Inspector",
      mensagem:
        "Apagar todas as chamadas registradas no Inspector? Esta ação não pode ser desfeita.",
      rotuloConfirmar: "Limpar histórico",
      perigosa: true,
    });
    if (!confirmado) return;
    try {
      await limparChamadasInspector();
      if (!montado.current) return;
      paginasExtras.current = false;
      setSelecionada(null);
      setGuardada(null);
      setAvisoCopia(null);
      await buscar();
    } catch (e) {
      if (montado.current) setErro(mensagemDeErro(e));
    }
  }

  function selecionar(chamada: ChamadaRegistrada) {
    setSelecionada(chamada.id);
    setGuardada(chamada);
    setAvisoCopia(null);
  }

  function fecharDetalhe() {
    setSelecionada(null);
    setGuardada(null);
    setAvisoCopia(null);
  }

  const filtroAtivo =
    agente !== "" ||
    sessao !== "" ||
    tool.trim() !== "" ||
    texto.trim() !== "" ||
    destino !== "" ||
    soErros;

  function limparFiltros() {
    setAgente("");
    setSessao("");
    setTool("");
    setTexto("");
    setDestino("");
    setSoErros(false);
  }

  const detalhe =
    selecionada === null ? null : (chamadas.find((c) => c.id === selecionada) ?? guardada);
  const argsFormatados = detalhe ? formatarArgsInspector(detalhe.args) : null;

  // Esc fecha o detalhe em qualquer ponto da tela, menos durante a edição de um campo.
  useEffect(() => {
    if (selecionada === null) return;
    function aoTeclar(e: KeyboardEvent) {
      if (e.key !== "Escape") return;
      const alvo = e.target;
      if (alvo instanceof HTMLElement && alvo.matches("input, textarea, select")) return;
      setSelecionada(null);
      setGuardada(null);
      setAvisoCopia(null);
    }
    document.addEventListener("keydown", aoTeclar);
    return () => document.removeEventListener("keydown", aoTeclar);
  }, [selecionada]);

  function copiarTexto(conteudo: string, aviso: string) {
    void navigator.clipboard
      ?.writeText(conteudo)
      .then(() => {
        if (montado.current) setAvisoCopia(aviso);
      })
      .catch(() => undefined);
  }

  return (
    <div className="tela-estrutura-fixa">
      <ScreenHeader
        titulo="Inspector"
        meta="Cada chamada de tool que passou pelo app, da mais nova para a mais antiga."
      />
      <div className="tela-estrutura-corpo-grade">

      <div className="filtros">
        <label className="grupo-campo">
          <span className="rotulo">Busca</span>
          <input
            className="campo"
            type="search"
            value={texto}
            placeholder="Tool, agente, erro ou argumento"
            onChange={(e) => setTexto(e.target.value)}
          />
        </label>
        <label className="grupo-campo">
          <span className="rotulo">Agente</span>
          <select className="campo" value={agente} onChange={(e) => setAgente(e.target.value)}>
            <option value="">Todos</option>
            {(resumo?.agentes ?? []).map((a) => (
              <option key={a} value={a}>
                {a}
              </option>
            ))}
          </select>
        </label>
        <label className="grupo-campo">
          <span className="rotulo">Sessão</span>
          <select className="campo" value={sessao} onChange={(e) => setSessao(e.target.value)}>
            <option value="">Todas</option>
            {(resumo?.sessoes ?? []).map((s) => (
              <option key={s} value={s}>
                {resumirSessao(s)}
              </option>
            ))}
          </select>
        </label>
        <label className="grupo-campo">
          <span className="rotulo">Tool</span>
          <input
            className="campo"
            type="text"
            value={tool}
            placeholder="Trecho do nome"
            onChange={(e) => setTool(e.target.value)}
          />
        </label>
        <label className="grupo-campo">
          <span className="rotulo">Destino</span>
          <select className="campo" value={destino} onChange={(e) => setDestino(e.target.value)}>
            <option value="">Todos</option>
            {(resumo?.destinos ?? []).map((d) => (
              <option key={d} value={d}>
                {rotuloDestino(d)}
              </option>
            ))}
          </select>
        </label>
        <label className="opcao">
          <input type="checkbox" checked={soErros} onChange={(e) => setSoErros(e.target.checked)} />
          Só erros
        </label>
        <button
          className="botao"
          type="button"
          aria-pressed={pausado}
          onClick={() => setPausado((atual) => !atual)}
        >
          {pausado ? (
            <>
              <Play className="icone-sm" strokeWidth={1.75} aria-hidden />
              Retomar
            </>
          ) : (
            <>
              <Pause className="icone-sm" strokeWidth={1.75} aria-hidden />
              Pausar
            </>
          )}
        </button>
        <button className="botao" type="button" onClick={() => void buscar()}>
          <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
          Atualizar
        </button>
        <button
          className="botao"
          type="button"
          disabled={(resumo?.total ?? 0) === 0 && chamadas.length === 0}
          onClick={() => void limparHistorico()}
        >
          <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
          Limpar histórico
        </button>
      </div>

      {erro && (
        <p className="erro" role="alert">
          {erro}
        </p>
      )}

      {resumo && (
        <p className="legenda" role="status" aria-live="polite">
          {filtroAtivo ? `Mostrando ${chamadas.length} de ${resumo.total} chamadas` : `${resumo.total} chamadas`},{" "}
          {resumo.erros} com erro · {pausado ? "Atualização pausada" : "Ao vivo (a cada 3 s)"}
        </p>
      )}

      {!carregando && chamadas.length === 0 && !erro && filtroAtivo && (
        <div>
          <p className="descricao">Nenhuma chamada corresponde aos filtros.</p>
          <button className="botao" type="button" onClick={limparFiltros}>
            Limpar filtros
          </button>
        </div>
      )}
      {!carregando && chamadas.length === 0 && !erro && !filtroAtivo && (
        <p className="descricao">Nenhuma chamada ainda. Quando um agente usar uma tool, ela aparece aqui.</p>
      )}
      {(chamadas.length > 0 || detalhe) && (
        <div className="inspector-area">
          <div className={detalhe ? "inspector-com-detalhe" : "inspector-sem-detalhe"}>
            {chamadas.length > 0 && (
              <div className="tabela-rolagem tabela-inspector">
                <table className="tabela">
                  <thead>
                    <tr>
                      <th>Hora</th>
                      <th className="coluna-secundaria">Agente</th>
                      <th className="coluna-secundaria">Sessão</th>
                      <th>Tool</th>
                      <th>Destino</th>
                      <th>Duração</th>
                      <th className="coluna-secundaria">Tamanho</th>
                      <th className="coluna-secundaria" title="Estimativa aproximada: bytes da resposta / 4">
                        Tokens (est.)
                      </th>
                      <th>Erro</th>
                    </tr>
                  </thead>
                  <tbody onKeyDown={(e) => navegarPorSetas(e, "tr.linha-clicavel")}>
                    {chamadas.map((c) => (
                      <tr
                        key={c.id}
                        className={c.id === selecionada ? "linha-clicavel linha-escolhida" : "linha-clicavel"}
                        tabIndex={0}
                        aria-selected={c.id === selecionada}
                        onClick={() => selecionar(c)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            selecionar(c);
                          }
                        }}
                      >
                        <td>{formatarMomento(c.momento)}</td>
                        <td className="coluna-secundaria">{c.agente ?? "-"}</td>
                        <td className="coluna-secundaria" title={c.sessao ?? undefined}>
                          {resumirSessao(c.sessao)}
                        </td>
                        <td className="mono">{c.tool}</td>
                        <td>
                          <span className={`tag tag-${c.destino}`}>{rotuloDestino(c.destino)}</span>
                        </td>
                        <td>{formatarDuracao(c.duracao_ms)}</td>
                        <td className="coluna-secundaria">{formatarBytes(c.bytes_resposta)}</td>
                        <td className="coluna-secundaria">{formatarTokens(c.tokens_estimados)}</td>
                        <td className="erro" title={c.erro ?? undefined}>
                          {c.erro ? cortar(c.erro) : ""}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            {detalhe && (
              <aside className="detalhe-chamada" aria-label="Detalhe da chamada">
                <div className="detalhe-chamada-topo">
                  <h2>Detalhe da chamada</h2>
                  <button
                    type="button"
                    className="botao-icone-modulo"
                    aria-label="Fechar detalhe"
                    onClick={fecharDetalhe}
                  >
                    <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                  </button>
                </div>
                <dl className="detalhe-chamada-lista">
                  <dt>Hora</dt>
                  <dd>{formatarMomento(detalhe.momento)}</dd>
                  <dt>Agente</dt>
                  <dd>{detalhe.agente ?? "-"}</dd>
                  <dt>Sessão</dt>
                  <dd className="detalhe-chamada-sessao">
                    <span className="mono">{detalhe.sessao ?? "-"}</span>
                    {detalhe.sessao && (
                      <button
                        type="button"
                        className="botao-icone-modulo"
                        aria-label="Copiar a sessão"
                        onClick={() => copiarTexto(detalhe.sessao ?? "", "Sessão copiada.")}
                      >
                        <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                      </button>
                    )}
                  </dd>
                  <dt>Tool</dt>
                  <dd className="mono">{detalhe.tool}</dd>
                  <dt>Destino</dt>
                  <dd>{rotuloDestino(detalhe.destino)}</dd>
                  <dt>Duração</dt>
                  <dd>{formatarDuracao(detalhe.duracao_ms)}</dd>
                  <dt>Tamanho</dt>
                  <dd className="detalhe-chamada-sessao">
                    <span>{tamanhoComTokens(detalhe)}</span>
                    <button
                      type="button"
                      className="botao"
                      aria-label="Copiar tamanho e erro da resposta"
                      onClick={() => copiarTexto(resumoRespostaErro(detalhe), "Resposta/erro copiados.")}
                    >
                      <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                      Copiar
                    </button>
                  </dd>
                  <dt>Erro</dt>
                  <dd className={detalhe.erro ? "detalhe-chamada-erro" : undefined}>
                    {detalhe.erro ?? "Sem erro"}
                  </dd>
                </dl>

                <div className="detalhe-chamada-bloco">
                  <div className="detalhe-chamada-topo">
                    <h3>Argumentos (mascarados)</h3>
                    {argsFormatados && (
                      <button
                        type="button"
                        className="botao"
                        aria-label="Copiar argumentos"
                        onClick={() => copiarTexto(argsFormatados, "Argumentos copiados.")}
                      >
                        <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                        Copiar
                      </button>
                    )}
                  </div>
                  {argsFormatados ? (
                    <pre className="bloco-args mono">{argsFormatados}</pre>
                  ) : (
                    <p className="legenda">Sem argumentos registrados para esta chamada.</p>
                  )}
                </div>

                <p className="legenda" role="status" aria-live="polite">
                  {avisoCopia ?? ""}
                </p>

                <p className="legenda">
                  Valores sensíveis são mascarados antes de gravar; o corpo bruto da resposta não é armazenado em disco.
                </p>
              </aside>
            )}
          </div>
        </div>
      )}

      {maisPendente && chamadas.length > 0 && (
        <div className="linha-botoes">
          <button className="botao" type="button" onClick={() => void carregarMais()}>
            Carregar mais
          </button>
        </div>
      )}

      </div>
    </div>
  );
}
