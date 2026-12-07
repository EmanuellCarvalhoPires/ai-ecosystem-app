import { useState } from "react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { atualizarTicketComHistorico } from "../acoesKanban";
import type { Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { Popover } from "./Popover";
import { valorCampoParaTexto } from "./ticketModal";

export interface PropsPopoverCampos {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoFechar: () => void;
}

/** Popover de edição dos campos personalizados configurados para os tickets. */
export function PopoverCampos({
  ticket,
  caminhoQuadro,
  aoAdotarTicket,
  aoFechar,
}: PropsPopoverCampos) {
  const { config, recarregar } = useKanban();
  const [valores, setValores] = useState<Record<string, unknown>>(() => ({
    ...(ticket.customFields ?? {}),
  }));
  const [salvando, setSalvando] = useState(false);

  const campos = config.camposPersonalizados;

  function atualizarCampo(id: string, valor: unknown) {
    setValores((atual) => ({ ...atual, [id]: valor }));
  }

  async function aoSalvar() {
    if (salvando) return;
    setSalvando(true);
    try {
      const limpo: Record<string, unknown> = {};
      for (const [chave, val] of Object.entries(valores)) {
        limpo[chave] = val === undefined ? null : val;
      }
      const salvo = await atualizarTicketComHistorico(ticket, caminhoQuadro, {
        camposPersonalizados: limpo,
      });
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
    <Popover titulo="Campos personalizados" largura={360} aoFechar={aoFechar}>
      {campos.length === 0 ? (
        <div className="ai-kanban-feed-time">
          Nenhum campo personalizado configurado nas opções do plugin.
        </div>
      ) : (
        <>
          {campos.map((campo) => {
            const idControle = `ai-kanban-cf-${campo.id}`;
            const valor = valores[campo.id];
            return (
              <div key={campo.id} className="ai-kanban-popover-field">
                <label className="ai-kanban-popover-label" htmlFor={idControle}>
                  {campo.name}
                </label>

                {campo.type === "text" && (
                  <input
                    id={idControle}
                    type="text"
                    className="ai-kanban-popover-input"
                    aria-label={campo.name}
                    value={valorCampoParaTexto(valor)}
                    onChange={(e) => atualizarCampo(campo.id, e.target.value)}
                  />
                )}

                {campo.type === "number" && (
                  <input
                    id={idControle}
                    type="number"
                    className="ai-kanban-popover-input"
                    aria-label={campo.name}
                    value={valorCampoParaTexto(valor)}
                    onChange={(e) =>
                      atualizarCampo(
                        campo.id,
                        e.target.value === "" ? null : Number(e.target.value),
                      )
                    }
                  />
                )}

                {campo.type === "date" && (
                  <input
                    id={idControle}
                    type="date"
                    className="ai-kanban-popover-input"
                    aria-label={campo.name}
                    value={valorCampoParaTexto(valor)}
                    onChange={(e) => atualizarCampo(campo.id, e.target.value)}
                  />
                )}

                {campo.type === "checkbox" && (
                  <div className="ai-kanban-popover-check-row">
                    <input
                      id={idControle}
                      type="checkbox"
                      aria-label={campo.name}
                      checked={Boolean(valor)}
                      onChange={(e) => atualizarCampo(campo.id, e.target.checked)}
                    />
                    <label className="ai-kanban-clickable" htmlFor={idControle}>
                      Sim
                    </label>
                  </div>
                )}

                {campo.type === "select" && (
                  <select
                    id={idControle}
                    className="ai-kanban-popover-input"
                    aria-label={campo.name}
                    value={valorCampoParaTexto(valor)}
                    onChange={(e) => atualizarCampo(campo.id, e.target.value)}
                  >
                    <option value="">Selecione…</option>
                    {(campo.options ?? []).map((opt) => (
                      <option key={opt} value={opt}>
                        {opt}
                      </option>
                    ))}
                  </select>
                )}
              </div>
            );
          })}

          <div className="ai-kanban-popover-footer">
            <button
              type="button"
              className="ai-kanban-btn-primary ai-kanban-btn-grow"
              disabled={salvando}
              onClick={() => void aoSalvar()}
            >
              Salvar
            </button>
            <button
              type="button"
              className="ai-kanban-btn-secondary"
              disabled={salvando}
              onClick={aoFechar}
            >
              Cancelar
            </button>
          </div>
        </>
      )}
    </Popover>
  );
}
