import { useId, useState } from "react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { atualizarTicketComHistorico } from "../acoesKanban";
import type { DatasTicket, Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { Popover } from "./Popover";

export interface PropsPopoverDatas {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoFechar: () => void;
}

/** Popover de datas de início, entrega e conclusão (salva somente ao confirmar). */
export function PopoverDatas({
  ticket,
  caminhoQuadro,
  aoAdotarTicket,
  aoFechar,
}: PropsPopoverDatas) {
  const { recarregar } = useKanban();
  const [inicio, setInicio] = useState(ticket.dates?.start ?? "");
  const [entrega, setEntrega] = useState(ticket.dates?.due ?? "");
  const [concluido, setConcluido] = useState(Boolean(ticket.dates?.completed));
  const [salvando, setSalvando] = useState(false);

  const idInicio = useId();
  const idEntrega = useId();
  const idConcluido = useId();

  async function enviarDatas(datas: DatasTicket) {
    setSalvando(true);
    try {
      const salvo = await atualizarTicketComHistorico(ticket, caminhoQuadro, { datas });
      aoAdotarTicket(salvo);
      await recarregar();
      aoFechar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setSalvando(false);
    }
  }

  function aoSalvar() {
    if (salvando) return;
    const limpo: DatasTicket =
      inicio || entrega || concluido
        ? {
            start: inicio || undefined,
            due: entrega || undefined,
            completed: concluido,
          }
        : { start: "", due: "", completed: false };
    void enviarDatas(limpo);
  }

  function aoRemover() {
    if (salvando) return;
    void enviarDatas({ start: "", due: "", completed: false });
  }

  return (
    <Popover titulo="Datas" largura={340} aoFechar={aoFechar}>
      <div className="ai-kanban-popover-field">
        <label className="ai-kanban-popover-label" htmlFor={idInicio}>
          Data de início
        </label>
        <input
          id={idInicio}
          type="date"
          className="ai-kanban-popover-input"
          value={inicio}
          onChange={(e) => setInicio(e.target.value)}
        />
      </div>

      <div className="ai-kanban-popover-field">
        <label className="ai-kanban-popover-label" htmlFor={idEntrega}>
          Data de entrega
        </label>
        <input
          id={idEntrega}
          type="date"
          className="ai-kanban-popover-input"
          value={entrega}
          onChange={(e) => setEntrega(e.target.value)}
        />
      </div>

      <div className="ai-kanban-popover-check-row">
        <input
          id={idConcluido}
          type="checkbox"
          checked={concluido}
          onChange={(e) => setConcluido(e.target.checked)}
        />
        <label className="ai-kanban-clickable" htmlFor={idConcluido}>
          Marcar como concluído
        </label>
      </div>

      <div className="ai-kanban-popover-footer">
        <button
          type="button"
          className="ai-kanban-btn-primary ai-kanban-btn-grow"
          disabled={salvando}
          onClick={aoSalvar}
        >
          Salvar
        </button>
        <button
          type="button"
          className="ai-kanban-btn-secondary"
          disabled={salvando}
          onClick={aoRemover}
        >
          Remover
        </button>
      </div>
    </Popover>
  );
}
