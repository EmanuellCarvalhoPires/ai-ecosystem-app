import { FileSpreadsheet, GitBranch, Send, Terminal } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import type { Ticket } from "../apiKanban";
import { nomeDeBranchSugerido, resumoParaCompartilhar } from "./rodape";

export interface PropsRodapeEcossistema {
  ticket: Ticket;
  chaveCard?: string;
  tituloCard?: string;
}

/** Rodapé "AI Ecosystem" do modal do ticket com 4 botões de cópia rápida para a área de transferência. */
export function RodapeEcossistema({
  ticket,
  chaveCard,
  tituloCard,
}: PropsRodapeEcossistema) {
  const chave = chaveCard || ticket.key;
  const titulo = ticket.title || tituloCard || ticket.fileTitle;

  function copiarTexto(texto: string, mensagem: string) {
    navigator.clipboard
      .writeText(texto)
      .then(() => avisar(mensagem, { tipo: "sucesso" }))
      .catch((err: unknown) =>
        avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" }),
      );
  }

  return (
    <div className="ai-kanban-ecosystem-bar">
      <span className="ai-kanban-ecosystem-label">AI Ecosystem</span>
      <div className="ai-kanban-ecosystem-btns">
        <button
          type="button"
          className="ai-kanban-ecosystem-btn"
          title="Copia o caminho da nota do ticket"
          onClick={() => copiarTexto(ticket.filePath, "Caminho do ticket copiado.")}
        >
          <span className="ai-kanban-eco-icon" aria-hidden>
            <Terminal size={14} strokeWidth={1.75} />
          </span>
          <span>AI Scripts</span>
        </button>

        <button
          type="button"
          className="ai-kanban-ecosystem-btn"
          title="Copia o link do ticket"
          onClick={() =>
            copiarTexto(`[[${ticket.fileTitle}|${titulo}]]`, "Link do ticket copiado.")
          }
        >
          <span className="ai-kanban-eco-icon" aria-hidden>
            <FileSpreadsheet size={14} strokeWidth={1.75} />
          </span>
          <span>AI Templates</span>
        </button>

        <button
          type="button"
          className="ai-kanban-ecosystem-btn"
          title="Copia um resumo do ticket"
          onClick={() =>
            copiarTexto(
              resumoParaCompartilhar(ticket, chaveCard, tituloCard),
              "Resumo do ticket copiado.",
            )
          }
        >
          <span className="ai-kanban-eco-icon" aria-hidden>
            <Send size={14} strokeWidth={1.75} />
          </span>
          <span>Resumo</span>
        </button>

        <button
          type="button"
          className="ai-kanban-ecosystem-btn"
          title="Copia um nome de branch sugerido para o ticket"
          onClick={() => {
            const branch = nomeDeBranchSugerido(chave, titulo);
            copiarTexto(branch, `Nome de branch copiado: ${branch}`);
          }}
        >
          <span className="ai-kanban-eco-icon" aria-hidden>
            <GitBranch size={14} strokeWidth={1.75} />
          </span>
          <span>Git Tools</span>
        </button>
      </div>
    </div>
  );
}
