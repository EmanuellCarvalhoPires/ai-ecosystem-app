import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { FileText, Search, SquareKanban, X } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { AgentBadge } from "../../../componentes/AgentBadge";
import { SELETOR_FOCAVEL, destinoDoTab } from "../../../componentes/modalFoco";
import { kanbanListarNotas, kanbanQuadros, type NotaResumo, type ResumoQuadro } from "../apiKanban";
import {
  agenteDasTags,
  agruparPorDia,
  dataDoNomeDoLog,
  dividirDestaqueConsulta,
  formatarDataNota,
  formatarHora,
  limparTituloDeLog,
  pastaDe,
  rotuloDoDia,
  type AgenteLog,
} from "./vinculos";

export type TipoSeletorItem = "nota" | "kanban" | "log";

export interface PropsSeletorDeItem {
  tipo: TipoSeletorItem;
  caminhosExcluidos: ReadonlySet<string>;
  aoEscolher: (caminho: string) => Promise<void> | void;
  aoFechar: () => void;
}

type ItemSeletor =
  | { kind: "nota"; caminho: string; nota: NotaResumo }
  | { kind: "kanban"; caminho: string; quadro: ResumoQuadro; pasta: string }
  | {
      kind: "log";
      caminho: string;
      nota: NotaResumo;
      tituloLimpo: string;
      agente: AgenteLog;
      dataMs: number;
      cabecalhoDia?: string;
    };

function TextoDestacado({ texto, consulta }: { texto: string; consulta: string }) {
  const partes = dividirDestaqueConsulta(texto, consulta);
  return (
    <>
      {partes.map((p, idx) =>
        p.destaque ? (
          <span key={idx} className="suggestion-highlight">
            {p.texto}
          </span>
        ) : (
          <span key={idx}>{p.texto}</span>
        ),
      )}
    </>
  );
}

function IconeAgente({ agente }: { agente: AgenteLog }) {
  return <AgentBadge agente={agente} tamanho={24} decorativo />;
}

function rotuloAgente(agente: AgenteLog): string {
  if (agente === "claude") return "Claude";
  if (agente === "gemini") return "Gemini";
  if (agente === "antigravity") return "Antigravity";
  return "Outro agente";
}

function dobrar(texto: string): string {
  return texto
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
}

/** Seletor pesquisável para notas do cofre, quadros Kanban e logs do AI Log Manager. */
export function SeletorDeItem({
  tipo,
  caminhosExcluidos,
  aoEscolher,
  aoFechar,
}: PropsSeletorDeItem) {
  const [consulta, setConsulta] = useState("");
  const [notas, setNotas] = useState<NotaResumo[]>([]);
  const [quadros, setQuadros] = useState<ResumoQuadro[]>([]);
  const [carregando, setCarregando] = useState(true);
  const [erro, setErro] = useState<string | null>(null);
  const [ativo, setAtivo] = useState(0);
  const [enviando, setEnviando] = useState(false);

  const dialogRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const pedidoRef = useRef(0);
  const aoFecharRef = useRef(aoFechar);
  aoFecharRef.current = aoFechar;

  useEffect(() => {
    const abridor = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const frame = window.requestAnimationFrame(() => inputRef.current?.focus());
    return () => {
      window.cancelAnimationFrame(frame);
      if (abridor && abridor.isConnected) abridor.focus();
    };
  }, []);

  // Carrega quadros uma única vez quando tipo === "kanban".
  useEffect(() => {
    if (tipo !== "kanban") return;
    let ativoReq = true;
    setCarregando(true);
    setErro(null);
    kanbanQuadros()
      .then((res) => {
        if (!ativoReq) return;
        const filtrados = res.quadros
          .filter((q) => !caminhosExcluidos.has(q.filePath))
          .sort((a, b) => a.title.localeCompare(b.title));
        setQuadros(filtrados);
      })
      .catch((err) => {
        if (ativoReq) setErro(mensagemDeErro(err));
      })
      .finally(() => {
        if (ativoReq) setCarregando(false);
      });
    return () => {
      ativoReq = false;
    };
  }, [tipo, caminhosExcluidos]);

  // Carrega notas ou logs do cofre com debounce curto conforme a consulta.
  useEffect(() => {
    if (tipo === "kanban") return;
    const meuPedido = ++pedidoRef.current;
    const tag = tipo === "log" ? "log" : null;
    setCarregando(true);
    setErro(null);

    const timer = window.setTimeout(
      () => {
        kanbanListarNotas(consulta.trim(), tag, 100)
          .then((lista) => {
            if (meuPedido !== pedidoRef.current) return;
            setNotas(lista.filter((n) => !caminhosExcluidos.has(n.caminho)));
          })
          .catch((err) => {
            if (meuPedido === pedidoRef.current) setErro(mensagemDeErro(err));
          })
          .finally(() => {
            if (meuPedido === pedidoRef.current) setCarregando(false);
          });
      },
      consulta ? 120 : 0,
    );

    return () => window.clearTimeout(timer);
  }, [tipo, consulta, caminhosExcluidos]);

  const itens = useMemo<ItemSeletor[]>(() => {
    if (tipo === "kanban") {
      const termos = dobrar(consulta.trim()).split(/\s+/).filter(Boolean);
      const visiveis =
        termos.length === 0
          ? quadros
          : quadros.filter((q) => {
              const alvo = dobrar(`${q.title} ${pastaDe(q.filePath)} ${q.filePath}`);
              return termos.every((t) => alvo.includes(t));
            });
      return visiveis.map((q) => ({
        kind: "kanban",
        caminho: q.filePath,
        quadro: q,
        pasta: pastaDe(q.filePath),
      }));
    }

    if (tipo === "nota") {
      return notas.map((nota) => ({
        kind: "nota",
        caminho: nota.caminho,
        nota,
      }));
    }

    // Logs: ordenados mais novos primeiro; sem busca ficam agrupados por dia.
    const agora = Date.now();
    const comData = notas
      .map((nota) => ({
        nota,
        tituloLimpo: limparTituloDeLog(nota.titulo),
        agente: agenteDasTags(nota.tags),
        dataMs: dataDoNomeDoLog(nota.titulo) ?? nota.modificadoMs,
      }))
      .sort((a, b) => b.dataMs - a.dataMs);

    if (consulta.trim().length > 0) {
      return comData.map((l) => ({
        kind: "log",
        caminho: l.nota.caminho,
        ...l,
      }));
    }

    const grupos = agruparPorDia(comData, (l) => l.dataMs);
    const saida: ItemSeletor[] = [];
    for (const grupo of grupos) {
      const rotulo = rotuloDoDia(grupo.epoch, agora);
      grupo.itens.forEach((l, idx) => {
        saida.push({
          kind: "log",
          caminho: l.nota.caminho,
          ...l,
          cabecalhoDia: idx === 0 ? rotulo : undefined,
        });
      });
    }
    return saida;
  }, [tipo, quadros, notas, consulta]);

  useEffect(() => {
    setAtivo((atual) => (itens.length === 0 ? -1 : Math.min(Math.max(atual, 0), itens.length - 1)));
  }, [itens.length]);

  useEffect(() => {
    if (ativo >= 0) {
      itemRefs.current[ativo]?.scrollIntoView({ block: "nearest" });
    }
  }, [ativo]);

  async function escolherIndice(indice: number) {
    if (enviando) return;
    const item = itens[indice];
    if (!item) return;
    setEnviando(true);
    try {
      await aoEscolher(item.caminho);
    } finally {
      setEnviando(false);
    }
  }

  useEffect(() => {
    function aoTeclar(e: KeyboardEvent) {
      if (document.querySelector(".fundo-modal, .menu-suspenso")) return;
      if (e.key === "Escape" && !e.defaultPrevented && !e.isComposing) {
        e.preventDefault();
        e.stopPropagation();
        aoFecharRef.current();
        return;
      }

      if (e.key === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey && dialogRef.current) {
        const focaveis = Array.from(
          dialogRef.current.querySelectorAll<HTMLElement>(SELETOR_FOCAVEL),
        ).filter((el) => !el.hasAttribute("hidden") && el.getClientRects().length > 0);
        const atual = focaveis.indexOf(document.activeElement as HTMLElement);
        const destino = destinoDoTab(focaveis.length, atual, e.shiftKey);
        if (destino !== null) {
          e.preventDefault();
          e.stopPropagation();
          (focaveis[destino] ?? inputRef.current)?.focus();
        }
      }
    }
    window.addEventListener("keydown", aoTeclar, true);
    return () => window.removeEventListener("keydown", aoTeclar, true);
  }, []);

  function aoTeclarInput(e: React.KeyboardEvent<HTMLInputElement>) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (itens.length > 0) setAtivo((i) => (i + 1) % itens.length);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (itens.length > 0) setAtivo((i) => (i - 1 + itens.length) % itens.length);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (ativo >= 0) void escolherIndice(ativo);
    }
  }

  const placeholder =
    tipo === "nota"
      ? "Buscar nota do cofre…"
      : tipo === "kanban"
        ? "Buscar quadro Kanban…"
        : "Buscar log…";

  const classeTipo =
    tipo === "nota"
      ? "ai-kanban-pick-note"
      : tipo === "kanban"
        ? "ai-kanban-pick-board"
        : "ai-kanban-pick-log";

  const n = itens.length;
  const textoContador =
    tipo === "nota"
      ? `${n} ${n === 1 ? "nota" : "notas"}`
      : tipo === "kanban"
        ? `${n} ${n === 1 ? "quadro" : "quadros"}`
        : `${n} ${n === 1 ? "log" : "logs"}`;

  const agoraMs = Date.now();
  const buscando = consulta.trim().length > 0;

  const conteudo = (
    <div
      className="ai-kanban-pick-overlay"
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget) aoFechar();
      }}
      onClick={(e) => e.stopPropagation()}
    >
      <div
        ref={dialogRef}
        className={`modal ai-kanban-dialog ai-kanban-dialog-md ai-kanban-pick ${classeTipo}`}
        role="dialog"
        aria-modal="true"
        aria-label={placeholder}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="ai-kanban-pick-header">
          <span className="ai-kanban-pick-search-icon" aria-hidden>
            <Search size={16} strokeWidth={1.75} />
          </span>
          <input
            ref={inputRef}
            type="text"
            className="prompt-input"
            placeholder={placeholder}
            aria-label={placeholder}
            value={consulta}
            onChange={(e) => setConsulta(e.target.value)}
            onKeyDown={aoTeclarInput}
          />
          <button
            type="button"
            className="ai-kanban-pick-close clickable-icon"
            aria-label="Fechar"
            title="Fechar"
            onClick={aoFechar}
          >
            <X size={16} strokeWidth={1.75} aria-hidden />
          </button>
        </div>

        <div className="prompt-results" role="listbox" aria-label={placeholder}>
          {erro ? (
            <div className="ai-kanban-pick-empty">{erro}</div>
          ) : carregando && itens.length === 0 ? (
            <div className="ai-kanban-pick-empty">Buscando…</div>
          ) : itens.length === 0 ? (
            <div className="ai-kanban-pick-empty">Nenhum resultado encontrado.</div>
          ) : (
            itens.map((item, idx) => {
              const selecionado = idx === ativo;
              if (item.kind === "nota") {
                const { nota } = item;
                return (
                  <button
                    key={item.caminho}
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    type="button"
                    role="option"
                    aria-selected={selecionado}
                    className={`suggestion-item ai-kanban-pick-item${selecionado ? " is-selected" : ""}`}
                    onMouseMove={() => {
                      if (ativo !== idx) setAtivo(idx);
                    }}
                    onClick={() => void escolherIndice(idx)}
                  >
                    <span className="ai-kanban-pick-icon" aria-hidden>
                      <FileText size={16} strokeWidth={1.75} />
                    </span>
                    <div className="ai-kanban-pick-body">
                      <div className="ai-kanban-pick-top">
                        <span className="ai-kanban-pick-title">
                          <TextoDestacado texto={nota.titulo} consulta={consulta} />
                        </span>
                        <span className="ai-kanban-pick-date">
                          {formatarDataNota(nota.modificadoMs, agoraMs)}
                        </span>
                      </div>
                      {nota.trecho && <div className="ai-kanban-pick-excerpt">{nota.trecho}</div>}
                      <div className="ai-kanban-pick-meta">
                        <span className="ai-kanban-pick-folder">
                          {nota.pasta ? (
                            <TextoDestacado texto={nota.pasta} consulta={consulta} />
                          ) : (
                            "Raiz do cofre"
                          )}
                        </span>
                      </div>
                    </div>
                  </button>
                );
              }

              if (item.kind === "kanban") {
                const { quadro, pasta } = item;
                const contagemCards = `${quadro.cardsCount} ${quadro.cardsCount === 1 ? "card" : "cards"}`;
                return (
                  <button
                    key={item.caminho}
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    type="button"
                    role="option"
                    aria-selected={selecionado}
                    className={`suggestion-item ai-kanban-pick-item${selecionado ? " is-selected" : ""}`}
                    onMouseMove={() => {
                      if (ativo !== idx) setAtivo(idx);
                    }}
                    onClick={() => void escolherIndice(idx)}
                  >
                    <span className="ai-kanban-pick-icon" aria-hidden>
                      <SquareKanban size={18} strokeWidth={1.75} />
                    </span>
                    <div className="ai-kanban-pick-body">
                      <div className="ai-kanban-pick-title">
                        <TextoDestacado texto={quadro.title} consulta={consulta} />
                      </div>
                      <div className="ai-kanban-pick-meta">
                        <span className="ai-kanban-pick-folder">
                          {pasta ? (
                            <TextoDestacado texto={pasta} consulta={consulta} />
                          ) : (
                            "Raiz do cofre"
                          )}
                        </span>
                      </div>
                    </div>
                    <div className="ai-kanban-pick-aux">
                      <span className="ai-kanban-pick-count">{contagemCards}</span>
                    </div>
                  </button>
                );
              }

              // Log
              return (
                <button
                  key={item.caminho}
                  ref={(el) => {
                    itemRefs.current[idx] = el;
                  }}
                  type="button"
                  role="option"
                  aria-selected={selecionado}
                  className={`suggestion-item ai-kanban-pick-item ai-kanban-pick-log-item${
                    selecionado ? " is-selected" : ""
                  }`}
                  onMouseMove={() => {
                    if (ativo !== idx) setAtivo(idx);
                  }}
                  onClick={() => void escolherIndice(idx)}
                >
                  {item.cabecalhoDia && (
                    <div className="ai-kanban-pick-day">{item.cabecalhoDia}</div>
                  )}
                  <div className="ai-kanban-pick-row" data-agent={item.agente}>
                    <span
                      className="ai-kanban-pick-avatar"
                      title={rotuloAgente(item.agente)}
                      aria-label={rotuloAgente(item.agente)}
                    >
                      <IconeAgente agente={item.agente} />
                    </span>
                    <div className="ai-kanban-pick-body">
                      <div className="ai-kanban-pick-title">
                        <TextoDestacado texto={item.tituloLimpo} consulta={consulta} />
                      </div>
                      <div className="ai-kanban-pick-meta">
                        <span className="ai-kanban-pick-time">{formatarHora(item.dataMs)}</span>
                        {buscando && (
                          <span className="ai-kanban-pick-chip">
                            {rotuloDoDia(item.dataMs, agoraMs)}
                          </span>
                        )}
                      </div>
                    </div>
                  </div>
                </button>
              );
            })
          )}
        </div>

        <div className="prompt-instructions">
          <div className="prompt-instruction">
            <span className="prompt-instruction-command">↑↓</span>
            <span>navegar</span>
          </div>
          <div className="prompt-instruction">
            <span className="prompt-instruction-command">↵</span>
            <span>escolher</span>
          </div>
          <div className="prompt-instruction">
            <span className="prompt-instruction-command">esc</span>
            <span>fechar</span>
          </div>
          <div className="prompt-instruction ai-kanban-pick-footer-count">
            <span>{textoContador}</span>
          </div>
        </div>
      </div>
    </div>
  );

  return typeof document !== "undefined" ? createPortal(conteudo, document.body) : conteudo;
}
