import { useState } from "react";
import { ExternalLink, RefreshCw } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { kanbanJiraAtualizar, type Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { tempoRelativo } from "./ticketModal";

export interface PropsBarraJira {
  ticket: Ticket;
  caminhoQuadro: string;
  aoLimparRascunhoDescricao: () => void;
  aoAdotarTicket: (ticket: Ticket) => void;
}

/** Barra de origem Jira sob o título do ticket (somente leitura: abrir no navegador e atualizar do Jira). */
export function BarraJira({
  ticket,
  caminhoQuadro,
  aoLimparRascunhoDescricao,
  aoAdotarTicket,
}: PropsBarraJira) {
  const { editavel, recarregar } = useKanban();
  const [atualizando, setAtualizando] = useState(false);

  const link = ticket.jira;
  if (!link) return null;

  async function atualizarDoJira() {
    if (!editavel || atualizando || !link) return;
    setAtualizando(true);
    try {
      const atualizado = await kanbanJiraAtualizar(ticket.filePath, caminhoQuadro);
      aoLimparRascunhoDescricao();
      aoAdotarTicket(atualizado);
      await recarregar();
      avisar(`Ticket ${link.key} atualizado do Jira.`, { tipo: "sucesso" });
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setAtualizando(false);
    }
  }

  return (
    <div className="ai-kanban-jira-bar">
      <div className="ai-kanban-jira-bar-info">
        <span className="ai-kanban-jira-bar-key">
          {link.instance ? `${link.key} · ${link.instance}` : link.key}
        </span>
        <span
          className="ai-kanban-jira-bar-sync"
          title="Só leitura: nada é gravado no Jira."
        >
          {link.syncedAt
            ? `Sincronizado do Jira ${tempoRelativo(link.syncedAt)}`
            : "Ainda não sincronizado com o Jira"}
        </span>
      </div>

      <div className="ai-kanban-jira-bar-actions">
        {link.url && (
          <button
            type="button"
            className="ai-kanban-action-pill"
            title={`Abrir o ticket ${link.key} no navegador`}
            onClick={() => window.open(link.url, "_blank", "noopener")}
          >
            <span className="ai-kanban-pill-icon" aria-hidden>
              <ExternalLink size={15} strokeWidth={1.75} />
            </span>
            <span>Abrir no Jira</span>
          </button>
        )}

        {editavel && (
          <button
            type="button"
            className="ai-kanban-action-pill"
            title={`Ler o ticket ${link.key} de novo no Jira e atualizar título, descrição, responsável, prazo, etiquetas e prioridade`}
            disabled={atualizando}
            onClick={() => void atualizarDoJira()}
          >
            <span
              className={`ai-kanban-pill-icon${atualizando ? " is-spinning" : ""}`}
              aria-hidden
            >
              <RefreshCw size={15} strokeWidth={1.75} />
            </span>
            <span>{atualizando ? "Atualizando..." : "Atualizar do Jira"}</span>
          </button>
        )}
      </div>
    </div>
  );
}
