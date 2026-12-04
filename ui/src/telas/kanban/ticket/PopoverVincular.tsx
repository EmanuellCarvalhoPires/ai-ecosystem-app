import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import {
  kanbanBuscarTickets,
  kanbanTicket,
  kanbanVincularTicket,
  type ResultadoBuscaTicket,
  type Ticket,
  type TipoVinculo,
} from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { Popover } from "./Popover";
import type { TipoSeletorItem } from "./SeletorDeItem";
import { ORDEM_TIPOS_VINCULO, rotuloTipoVinculo } from "./vinculos";

type AbaVincular = "ticket" | "note" | "kanban" | "log";
const ORDEM_ABAS: readonly AbaVincular[] = ["ticket", "note", "kanban", "log"];

const ROTULO_ABA: Record<AbaVincular, string> = {
  ticket: "Ticket",
  note: "Nota do cofre",
  kanban: "Kanban",
  log: "Log",
};

export interface PropsPopoverVincular {
  ticket: Ticket;
  caminhoQuadro: string;
  seletorAberto: boolean;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoAbrirSeletor: (tipo: TipoSeletorItem) => void;
  aoRegistrarQuadro?: (caminhoTicket: string, caminhoQuadro: string, tituloQuadro: string) => void;
  aoFechar: () => void;
}

/** Popover de vínculos com 4 abas (Ticket, Nota do cofre, Kanban, Log). */
export function PopoverVincular({
  ticket,
  caminhoQuadro,
  seletorAberto,
  aoAdotarTicket,
  aoAbrirSeletor,
  aoRegistrarQuadro,
  aoFechar,
}: PropsPopoverVincular) {
  const { recarregar } = useKanban();
  const [aba, setAba] = useState<AbaVincular>("ticket");
  const [tipoVinculo, setTipoVinculo] = useState<TipoVinculo>("relates");
  const [consulta, setConsulta] = useState("");
  const [resultados, setResultados] = useState<ResultadoBuscaTicket[]>([]);
  const [buscando, setBuscando] = useState(false);
  const [erroBusca, setErroBusca] = useState<string | null>(null);
  const [ativo, setAtivo] = useState(-1);
  const [vinculando, setVinculando] = useState(false);

  const pedidoRef = useRef(0);
  const inputBuscaRef = useRef<HTMLInputElement>(null);
  const abaBtnsRef = useRef<Record<AbaVincular, HTMLButtonElement | null>>({
    ticket: null,
    note: null,
    kanban: null,
    log: null,
  });
  const opcoesRefs = useRef<Array<HTMLDivElement | null>>([]);
  const idTipo = useId();
  const idBusca = useId();

  const ticketsVinculados = useMemo(() => {
    const caminhos = new Set<string>();
    const titulos = new Set<string>();
    for (const v of ticket.links ?? []) {
      if (v.targetPath) caminhos.add(v.targetPath);
      if (v.target) titulos.add(v.target);
    }
    return { caminhos, titulos };
  }, [ticket.links]);

  function estaVinculado(r: ResultadoBuscaTicket): boolean {
    return (
      ticketsVinculados.caminhos.has(r.filePath) ||
      ticketsVinculados.titulos.has(r.fileTitle)
    );
  }

  function proximoSelecionavel(
    lista: readonly ResultadoBuscaTicket[],
    de: number,
    dir: 1 | -1,
  ): number {
    if (lista.length === 0) return -1;
    let i = de;
    for (let n = 0; n < lista.length; n++) {
      i = (i + dir + lista.length) % lista.length;
      if (!estaVinculado(lista[i])) return i;
    }
    return -1;
  }

  // Busca tickets com atraso de 180 ms enquanto estiver na aba Ticket.
  useEffect(() => {
    if (aba !== "ticket") return;
    const meuPedido = ++pedidoRef.current;
    setBuscando(true);
    setErroBusca(null);

    const timer = window.setTimeout(
      () => {
        kanbanBuscarTickets(consulta.trim(), 12)
          .then((encontrados) => {
            if (meuPedido !== pedidoRef.current) return;
            const filtrados = encontrados.filter((r) => r.filePath !== ticket.filePath);
            setResultados(filtrados);
            setAtivo(proximoSelecionavel(filtrados, -1, 1));
          })
          .catch((err) => {
            if (meuPedido !== pedidoRef.current) return;
            setResultados([]);
            setAtivo(-1);
            setErroBusca(mensagemDeErro(err));
          })
          .finally(() => {
            if (meuPedido === pedidoRef.current) setBuscando(false);
          });
      },
      consulta ? 180 : 0,
    );

    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [aba, consulta, ticket.filePath]);

  useEffect(() => {
    if (aba === "ticket" && !seletorAberto) {
      const frame = window.requestAnimationFrame(() => inputBuscaRef.current?.focus());
      return () => window.cancelAnimationFrame(frame);
    }
  }, [aba, seletorAberto]);

  async function escolherTicket(indice: number) {
    if (vinculando) return;
    const alvo = resultados[indice];
    if (!alvo || estaVinculado(alvo)) return;
    setVinculando(true);
    try {
      aoRegistrarQuadro?.(alvo.filePath, alvo.boardPath, alvo.boardTitle);
      const atualizado = await kanbanVincularTicket(
        ticket.filePath,
        alvo.filePath,
        tipoVinculo,
      );
      const fresco = await kanbanTicket(ticket.filePath, caminhoQuadro);
      aoAdotarTicket(fresco ?? atualizado);
      await recarregar();
      aoFechar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setVinculando(false);
    }
  }

  function aoTeclarTablist(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
    e.preventDefault();
    const passo = e.key === "ArrowRight" ? 1 : -1;
    const proxima = ORDEM_ABAS[(ORDEM_ABAS.indexOf(aba) + passo + ORDEM_ABAS.length) % ORDEM_ABAS.length];
    setAba(proxima);
    abaBtnsRef.current[proxima]?.focus();
  }

  function aoTeclarBusca(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      const prox = proximoSelecionavel(resultados, ativo, 1);
      if (prox >= 0) {
        setAtivo(prox);
        opcoesRefs.current[prox]?.scrollIntoView({ block: "nearest" });
      }
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      const prox = proximoSelecionavel(resultados, ativo < 0 ? 0 : ativo, -1);
      if (prox >= 0) {
        setAtivo(prox);
        opcoesRefs.current[prox]?.scrollIntoView({ block: "nearest" });
      }
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (ativo >= 0) void escolherTicket(ativo);
    }
  }

  const textoStatus = erroBusca
    ? erroBusca
    : buscando
      ? "Buscando…"
      : resultados.length === 0
        ? "Nenhum ticket encontrado."
        : "";

  return (
    <Popover
      titulo="Vincular"
      largura={420}
      suspenderTeclado={seletorAberto}
      oculto={seletorAberto}
      aoFechar={aoFechar}
    >
      <div className="ai-kanban-tabs" role="tablist" onKeyDown={aoTeclarTablist}>
        {ORDEM_ABAS.map((chave) => {
          const selecionada = aba === chave;
          return (
            <button
              key={chave}
              ref={(el) => {
                abaBtnsRef.current[chave] = el;
              }}
              type="button"
              role="tab"
              aria-selected={selecionada}
              tabIndex={selecionada ? 0 : -1}
              className={`ai-kanban-tab${selecionada ? " is-active" : ""}`}
              onClick={() => {
                setAba(chave);
                if (chave === "note") aoAbrirSeletor("nota");
                else if (chave === "kanban") aoAbrirSeletor("kanban");
                else if (chave === "log") aoAbrirSeletor("log");
              }}
            >
              {ROTULO_ABA[chave]}
            </button>
          );
        })}
      </div>

      <div className="ai-kanban-tab-panel" role="tabpanel">
        {aba === "ticket" && (
          <>
            <div className="ai-kanban-popover-field">
              <label className="ai-kanban-popover-label" htmlFor={idTipo}>
                Tipo de vínculo
              </label>
              <select
                id={idTipo}
                className="ai-kanban-popover-input"
                value={tipoVinculo}
                onChange={(e) => setTipoVinculo(e.target.value as TipoVinculo)}
              >
                {ORDEM_TIPOS_VINCULO.map((lt) => (
                  <option key={lt} value={lt}>
                    {rotuloTipoVinculo(lt)}
                  </option>
                ))}
              </select>
            </div>

            <div className="ai-kanban-popover-field">
              <label className="ai-kanban-popover-label" htmlFor={idBusca}>
                Buscar ticket
              </label>
              <input
                ref={inputBuscaRef}
                id={idBusca}
                type="text"
                className="ai-kanban-popover-input"
                placeholder="Buscar ticket por chave ou título…"
                role="combobox"
                aria-expanded="true"
                aria-controls="ai-kanban-link-results"
                aria-activedescendant={ativo >= 0 ? `ai-kanban-link-opt-${ativo}` : undefined}
                autoComplete="off"
                value={consulta}
                onChange={(e) => setConsulta(e.target.value)}
                onKeyDown={aoTeclarBusca}
              />
            </div>

            <div id="ai-kanban-link-results" className="ai-kanban-link-results" role="listbox">
              {resultados.map((r, i) => {
                const vinculado = estaVinculado(r);
                const selecionado = !vinculado && i === ativo;
                return (
                  <div
                    key={r.filePath}
                    ref={(el) => {
                      opcoesRefs.current[i] = el;
                    }}
                    id={`ai-kanban-link-opt-${i}`}
                    role="option"
                    aria-selected={selecionado}
                    aria-disabled={vinculado}
                    className={`ai-kanban-link-result${vinculado ? " is-disabled" : ""}${
                      selecionado ? " is-active" : ""
                    }`}
                    onMouseMove={() => {
                      if (!vinculado && ativo !== i) setAtivo(i);
                    }}
                    onClick={() => void escolherTicket(i)}
                  >
                    <div className="ai-kanban-link-result-top">
                      {r.key && <span className="ai-kanban-key-chip">{r.key}</span>}
                      <span className="ai-kanban-link-result-title">{r.title || r.fileTitle}</span>
                    </div>
                    <div className="ai-kanban-link-result-meta">
                      <span>{r.boardTitle}</span>
                      {r.status && <span className="ai-kanban-status-chip">{r.status}</span>}
                      {vinculado && (
                        <span className="ai-kanban-link-result-linked">Já vinculado</span>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>

            <div className="ai-kanban-feed-time ai-kanban-link-status">{textoStatus}</div>
          </>
        )}

        {aba === "note" && (
          <>
            <div className="ai-kanban-feed-time">
              Escolha uma nota do cofre para vincular a este ticket.
            </div>
            <button
              type="button"
              className="ai-kanban-btn-primary ai-kanban-btn-block"
              onClick={() => aoAbrirSeletor("nota")}
            >
              Escolher nota…
            </button>
          </>
        )}

        {aba === "kanban" && (
          <>
            <div className="ai-kanban-feed-time">
              Escolha um quadro Kanban para vincular a este ticket.
            </div>
            <button
              type="button"
              className="ai-kanban-btn-primary ai-kanban-btn-block"
              onClick={() => aoAbrirSeletor("kanban")}
            >
              Escolher Kanban…
            </button>
          </>
        )}

        {aba === "log" && (
          <>
            <div className="ai-kanban-feed-time">
              Escolha um log do AI Log Manager para vincular a este ticket. A IA lerá o log por
              completo antes de executar a demanda.
            </div>
            <button
              type="button"
              className="ai-kanban-btn-primary ai-kanban-btn-block"
              onClick={() => aoAbrirSeletor("log")}
            >
              Escolher log…
            </button>
          </>
        )}
      </div>
    </Popover>
  );
}
