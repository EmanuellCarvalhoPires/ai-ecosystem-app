import { useState, type CSSProperties } from "react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { atualizarTicketComHistorico } from "../acoesKanban";
import type { Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { CORES_CAPA } from "../paletas";
import { Popover } from "./Popover";

export interface PropsPopoverCapa {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoFechar: () => void;
}

/** Popover de seleção da cor de capa do ticket em grade 5×2 (salva na hora). */
export function PopoverCapa({
  ticket,
  caminhoQuadro,
  aoAdotarTicket,
  aoFechar,
}: PropsPopoverCapa) {
  const { recarregar } = useKanban();
  const [salvando, setSalvando] = useState(false);

  async function salvarCapa(cor: string) {
    if (salvando) return;
    setSalvando(true);
    try {
      const salvo = await atualizarTicketComHistorico(ticket, caminhoQuadro, { capa: cor });
      aoAdotarTicket(salvo);
      await recarregar();
      aoFechar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setSalvando(false);
    }
  }

  return (
    <Popover titulo="Capa do ticket" largura={320} aoFechar={aoFechar}>
      <div className="ai-kanban-popover-field">
        <span className="ai-kanban-popover-label">Cores</span>
        <div className="ai-kanban-cover-grid">
          {CORES_CAPA.map((cor) => {
            const selecionada = ticket.coverColor === cor;
            return (
              <button
                key={cor}
                type="button"
                className={`ai-kanban-cover-swatch${selecionada ? " is-selected" : ""}`}
                aria-label={cor}
                aria-pressed={selecionada}
                style={{ "--kanban-dyn-color": cor } as CSSProperties}
                disabled={salvando}
                onClick={() => void salvarCapa(cor)}
              />
            );
          })}
        </div>
      </div>

      <div className="ai-kanban-popover-footer">
        <button
          type="button"
          className="ai-kanban-btn-secondary ai-kanban-btn-block"
          disabled={salvando}
          onClick={() => void salvarCapa("")}
        >
          Remover capa
        </button>
      </div>
    </Popover>
  );
}
