import { useEffect, useRef, useState } from "react";
import { Check, ScrollText } from "lucide-react";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { mensagemDeErro } from "../../../api";
import { LinkExterno } from "../../../links/ChipLink";
import { ehUrlExterna } from "../../../links/urls";
import { avisar } from "../../comum/avisos";
import { atualizarTicketComHistorico } from "../acoesKanban";
import type { Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { LEGENDA_CONTEXTO_REGRAS, contextoAlterado, normalizarContexto } from "./contextoRegras";
import "./secaoContextoRegras.css";
import { ComDitado } from "../../../ditado/BotaoDitado";

export interface PropsSecaoContextoRegras {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
}

/**
 * Seção "Contexto e Regras" (AIE-56), logo abaixo da Descrição: decisões, restrições e regras da demanda.
 * A IA lê o campo pelas tools e também o atualiza com o que o usuário decide no chat.
 */
export function SecaoContextoRegras({ ticket, caminhoQuadro, aoAdotarTicket }: PropsSecaoContextoRegras) {
  const { editavel, recarregar } = useKanban();
  const [rascunho, setRascunho] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);
  const [salvoRecente, setSalvoRecente] = useState(false);
  const editorRef = useRef<HTMLTextAreaElement | null>(null);
  const timerSalvoRef = useRef<number>(0);

  const textoSalvo = ticket.contextRules ?? "";
  const editando = rascunho !== null;
  const sujo = contextoAlterado(textoSalvo, rascunho);
  const idLegenda = `contexto-legenda-${ticket.fileTitle}`;

  useEffect(() => () => window.clearTimeout(timerSalvoRef.current), []);

  useEffect(() => {
    if (editando) editorRef.current?.focus();
  }, [editando]);

  function iniciar() {
    if (editavel) setRascunho(textoSalvo);
  }

  function cancelar() {
    setRascunho(null);
  }

  async function salvar() {
    if (!editavel || rascunho === null || salvando) return;
    const novo = normalizarContexto(rascunho);
    if (novo === normalizarContexto(textoSalvo)) {
      setRascunho(null);
      return;
    }
    setSalvando(true);
    try {
      const atualizado = await atualizarTicketComHistorico(ticket, caminhoQuadro, { contextoRegras: novo });
      setRascunho(null);
      aoAdotarTicket(atualizado);
      setSalvoRecente(true);
      window.clearTimeout(timerSalvoRef.current);
      timerSalvoRef.current = window.setTimeout(() => setSalvoRecente(false), 2200);
      avisar("Contexto e regras salvos.", { tipo: "sucesso" });
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setSalvando(false);
    }
  }

  const vazio = normalizarContexto(textoSalvo) === "";

  return (
    <div className="ai-kanban-section ai-kanban-contexto-section">
      <div className="ai-kanban-section-header-row">
        <div className="ai-kanban-section-header">
          <span className="ai-kanban-section-icon" aria-hidden>
            <ScrollText size={18} strokeWidth={1.75} />
          </span>
          <span>Contexto e Regras</span>
        </div>

        <span className={`ai-kanban-saved-indicator${salvoRecente ? " is-visible" : ""}`} aria-live="polite">
          {salvoRecente && (
            <>
              <span className="ai-kanban-saved-icon" aria-hidden>
                <Check size={13} strokeWidth={1.75} />
              </span>
              <span>Salvo</span>
            </>
          )}
        </span>
      </div>

      <div className="ai-kanban-section-body">
        <p className="ai-kanban-contexto-legenda" id={idLegenda}>
          {LEGENDA_CONTEXTO_REGRAS}
        </p>

        {!editando ? (
          <div
            className={`ai-kanban-desc-view ${vazio ? "is-empty" : "markdown-rendered"}`}
            role={editavel ? "button" : undefined}
            tabIndex={editavel ? 0 : undefined}
            aria-label={editavel ? "Editar contexto e regras" : undefined}
            aria-describedby={idLegenda}
            title={editavel ? "Editar contexto e regras" : undefined}
            onClick={(e) => {
              const alvo = e.target instanceof HTMLElement ? e.target : null;
              if (alvo?.closest("a, button")) {
                e.stopPropagation();
                return;
              }
              iniciar();
            }}
            onKeyDown={(e) => {
              if (!editavel) return;
              if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
                e.preventDefault();
                iniciar();
              }
            }}
          >
            {vazio ? (
              <span className="ai-kanban-desc-placeholder">
                {editavel ? "Registre as decisões e regras desta demanda…" : "Nenhuma decisão ou regra registrada."}
              </span>
            ) : (
              <Markdown
                remarkPlugins={[remarkGfm]}
                components={{
                  a: ({ href, children }) =>
                    ehUrlExterna(href) ? (
                      <LinkExterno href={href}>{children}</LinkExterno>
                    ) : (
                      <a href={href} target="_blank" rel="noopener noreferrer" onClick={(e) => e.stopPropagation()}>
                        {children}
                      </a>
                    ),
                }}
              >
                {textoSalvo}
              </Markdown>
            )}
          </div>
        ) : (
          <>
            <ComDitado>
              <textarea
                ref={editorRef}
                className="ai-kanban-desc-editor"
                placeholder="Registre as decisões e regras desta demanda…"
                aria-label="Contexto e Regras"
                aria-describedby={idLegenda}
                rows={5}
                value={rascunho}
                disabled={salvando}
                onChange={(e) => setRascunho(e.target.value)}
                onKeyDown={(e) => {
                  if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                    e.preventDefault();
                    void salvar();
                  } else if (e.key === "Escape") {
                    e.stopPropagation();
                    if (sujo) {
                      avisar("Há alterações não salvas. Use Ctrl+Enter para salvar ou o botão Cancelar.", {
                        tipo: "aviso",
                      });
                    } else {
                      cancelar();
                    }
                  }
                }}
              />
            </ComDitado>
            <div className="ai-kanban-desc-actions">
              <button
                type="button"
                className="ai-kanban-btn-primary"
                disabled={salvando}
                onClick={(e) => {
                  e.preventDefault();
                  void salvar();
                }}
              >
                Salvar
              </button>
              <button
                type="button"
                className="ai-kanban-btn-secondary"
                disabled={salvando}
                onClick={(e) => {
                  e.preventDefault();
                  cancelar();
                }}
              >
                Cancelar
              </button>
              <span className="ai-kanban-hint">Ctrl+Enter para salvar</span>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
