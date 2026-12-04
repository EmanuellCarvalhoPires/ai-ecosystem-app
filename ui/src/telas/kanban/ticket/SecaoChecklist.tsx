import { useEffect, useRef, useState } from "react";
import { SquareCheck, Trash2 } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { confirmar } from "../../comum/Modal";
import { checklistComHistorico } from "../acoesKanban";
import type { Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { progressoChecklist } from "../kanban";

export interface PropsSecaoChecklist {
  ticket: Ticket;
  aberta: boolean;
  pedidoFocoAdicionar: number;
  aoFecharSecao: () => void;
  aoAdotarTicket: (ticket: Ticket) => void;
}

/** Seção de checklist do ticket: barra de progresso, itens editáveis e adição contínua. */
export function SecaoChecklist({
  ticket,
  aberta,
  pedidoFocoAdicionar,
  aoFecharSecao,
  aoAdotarTicket,
}: PropsSecaoChecklist) {
  const { editavel, recarregar } = useKanban();

  const [novoItem, setNovoItem] = useState("");
  const [renomeandoIndice, setRenomeandoIndice] = useState<number | null>(null);
  const [textoRenomear, setTextoRenomear] = useState("");

  const addInputRef = useRef<HTMLInputElement>(null);
  const renameInputRef = useRef<HTMLInputElement>(null);
  const cancelandoRenomearRef = useRef(false);

  const items = ticket.checklists ?? [];
  const visivel = items.length > 0 || aberta;

  useEffect(() => {
    if (!visivel || pedidoFocoAdicionar <= 0) return;
    const id = window.requestAnimationFrame(() => {
      addInputRef.current?.scrollIntoView({ block: "nearest" });
      addInputRef.current?.focus();
    });
    return () => window.cancelAnimationFrame(id);
  }, [visivel, pedidoFocoAdicionar]);

  useEffect(() => {
    if (renomeandoIndice === null) return;
    const id = window.requestAnimationFrame(() => {
      renameInputRef.current?.focus();
      renameInputRef.current?.select();
    });
    return () => window.cancelAnimationFrame(id);
  }, [renomeandoIndice]);

  // Limpa edição inline ao trocar de ticket.
  useEffect(() => {
    setRenomeandoIndice(null);
    setTextoRenomear("");
    setNovoItem("");
  }, [ticket.filePath]);

  if (!visivel) return null;

  const { feitos, total } = progressoChecklist(items);
  const percentual = total > 0 ? Math.round((feitos / total) * 100) : 0;

  async function alternarItem(indice: number) {
    if (!editavel) return;
    try {
      const atualizado = await checklistComHistorico(ticket, "alternar", String(indice));
      aoAdotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function removerItem(indice: number) {
    if (!editavel) return;
    try {
      const atualizado = await checklistComHistorico(ticket, "remover", String(indice));
      aoAdotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function finalizarRenomear(salvar: boolean) {
    if (renomeandoIndice === null) return;
    if (cancelandoRenomearRef.current) {
      cancelandoRenomearRef.current = false;
      return;
    }
    const indice = renomeandoIndice;
    const atual = items[indice]?.text ?? "";
    const proximo = textoRenomear.trim();
    setRenomeandoIndice(null);
    setTextoRenomear("");

    if (!salvar || !proximo || proximo === atual) return;
    try {
      const atualizado = await checklistComHistorico(
        ticket,
        "renomear",
        String(indice),
        proximo,
      );
      aoAdotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function adicionarItem() {
    if (!editavel) return;
    const texto = novoItem.trim();
    if (!texto) return;
    setNovoItem("");
    window.requestAnimationFrame(() => addInputRef.current?.focus());
    try {
      const atualizado = await checklistComHistorico(ticket, "adicionar", texto);
      aoAdotarTicket(atualizado);
      await recarregar();
      window.requestAnimationFrame(() => addInputRef.current?.focus());
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function excluirChecklist() {
    if (!editavel) return;
    if (items.length > 0) {
      const ok = await confirmar({
        titulo: "Confirmar exclusão",
        texto: "Excluir o checklist e todos os seus itens?",
        rotuloConfirmar: "Excluir",
        perigo: true,
      });
      if (!ok) return;
    }
    aoFecharSecao();
    if (items.length === 0) return;
    try {
      const atualizado = await checklistComHistorico(ticket, "limpar", "0");
      aoAdotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  return (
    <div className="ai-kanban-section">
      <div className="ai-kanban-section-header-row">
        <div className="ai-kanban-section-header">
          <span className="ai-kanban-section-icon" aria-hidden>
            <SquareCheck size={18} strokeWidth={1.75} />
          </span>
          <span>Checklist</span>
        </div>

        {editavel && (
          <button
            type="button"
            className="ai-kanban-btn-secondary ai-kanban-btn-sm"
            onClick={() => void excluirChecklist()}
          >
            Excluir checklist
          </button>
        )}
      </div>

      <div className="ai-kanban-section-body">
        {items.length > 0 && (
          <div className="ai-kanban-checklist-progress-bar-wrap">
            <span className="ai-kanban-checklist-percent">{`${percentual}%`}</span>
            <div
              className="ai-kanban-progress-track"
              role="progressbar"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percentual}
            >
              <div
                className={`ai-kanban-progress-fill${percentual === 100 ? " is-complete" : ""}`}
                style={{ width: `${percentual}%` }}
              />
            </div>
          </div>
        )}

        <div className="ai-kanban-checklist-items">
          {items.map((item, idx) => (
            <div
              key={item.id || `${idx}-${item.text}`}
              className={`ai-kanban-checklist-item${item.completed ? " is-completed" : ""}`}
            >
              <input
                type="checkbox"
                checked={item.completed}
                disabled={!editavel}
                aria-label={item.text}
                onChange={() => void alternarItem(idx)}
              />

              {renomeandoIndice === idx && editavel ? (
                <input
                  ref={renameInputRef}
                  type="text"
                  className="ai-kanban-checklist-rename"
                  aria-label="Clique para editar o item"
                  value={textoRenomear}
                  onChange={(e) => setTextoRenomear(e.target.value)}
                  onBlur={() => void finalizarRenomear(true)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      void finalizarRenomear(true);
                    } else if (e.key === "Escape") {
                      e.stopPropagation();
                      cancelandoRenomearRef.current = true;
                      setRenomeandoIndice(null);
                      setTextoRenomear("");
                    }
                  }}
                />
              ) : (
                <span
                  className="ai-kanban-checklist-text"
                  role={editavel ? "button" : undefined}
                  tabIndex={editavel ? 0 : undefined}
                  title={editavel ? "Clique para editar o item" : undefined}
                  onClick={() => {
                    if (!editavel) return;
                    setRenomeandoIndice(idx);
                    setTextoRenomear(item.text);
                  }}
                  onKeyDown={(e) => {
                    if (!editavel) return;
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      setRenomeandoIndice(idx);
                      setTextoRenomear(item.text);
                    }
                  }}
                >
                  {item.text}
                </span>
              )}

              {editavel && (
                <button
                  type="button"
                  className="ai-kanban-checklist-item-delete"
                  aria-label="Remover item"
                  title="Remover item"
                  onClick={() => void removerItem(idx)}
                >
                  <Trash2 size={14} strokeWidth={1.75} aria-hidden />
                </button>
              )}
            </div>
          ))}
        </div>

        {editavel && (
          <input
            ref={addInputRef}
            type="text"
            className="ai-kanban-popover-input ai-kanban-checklist-add"
            placeholder="Adicionar item"
            aria-label="Adicionar item"
            value={novoItem}
            onChange={(e) => setNovoItem(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void adicionarItem();
              } else if (e.key === "Escape") {
                e.stopPropagation();
                if (novoItem) {
                  setNovoItem("");
                } else {
                  e.currentTarget.blur();
                  if (items.length === 0) aoFecharSecao();
                }
              }
            }}
          />
        )}
      </div>
    </div>
  );
}
