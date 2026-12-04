import { CheckCircle2, ExternalLink, FileText, Link2, ScrollText, SquareKanban, X } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import {
  kanbanDesvincularKanban,
  kanbanDesvincularLog,
  kanbanDesvincularNota,
  kanbanDesvincularTicket,
  kanbanTicket,
  type Ticket,
  type VinculoTicket,
} from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { agruparVinculosPorTipo, descreverVinculoNota, rotuloTipoVinculo } from "./vinculos";

export interface PropsSecoesVinculos {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoAbrirTicketVinculado: (vinculo: VinculoTicket) => void;
  aoAbrirVinculoNota: (caminhoNota: string) => void;
}

/** Seções de tickets relacionados, notas vinculadas, Kanbans vinculados e logs vinculados. */
export function SecoesVinculos({
  ticket,
  caminhoQuadro,
  aoAdotarTicket,
  aoAbrirTicketVinculado,
  aoAbrirVinculoNota,
}: PropsSecoesVinculos) {
  const { editavel, recarregar } = useKanban();

  const gruposTickets = agruparVinculosPorTipo(ticket.links);
  const notas = ticket.notes ?? [];
  const kanbans = ticket.kanbans ?? [];
  const logs = ticket.logs ?? [];

  async function atualizarDepoisDeDesvincular(salvo: Ticket) {
    const fresco = await kanbanTicket(ticket.filePath, caminhoQuadro);
    aoAdotarTicket(fresco ?? salvo);
    await recarregar();
  }

  async function desvincularTicket(vinculo: VinculoTicket) {
    if (!editavel) return;
    const alvo = vinculo.targetPath || vinculo.target;
    if (!alvo) return;
    try {
      const salvo = await kanbanDesvincularTicket(ticket.filePath, alvo);
      await atualizarDepoisDeDesvincular(salvo);
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function desvincularNota(link: string) {
    if (!editavel) return;
    try {
      const salvo = await kanbanDesvincularNota(ticket.filePath, link);
      await atualizarDepoisDeDesvincular(salvo);
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function desvincularKanban(link: string) {
    if (!editavel) return;
    try {
      const salvo = await kanbanDesvincularKanban(ticket.filePath, link);
      await atualizarDepoisDeDesvincular(salvo);
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function desvincularLog(link: string) {
    if (!editavel) return;
    try {
      const salvo = await kanbanDesvincularLog(ticket.filePath, link);
      await atualizarDepoisDeDesvincular(salvo);
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  return (
    <>
      {gruposTickets.length > 0 && (
        <div className="ai-kanban-section">
          <div className="ai-kanban-section-header-row">
            <div className="ai-kanban-section-header">
              <span className="ai-kanban-section-icon" aria-hidden>
                <Link2 size={18} strokeWidth={1.75} />
              </span>
              <span>Tickets relacionados</span>
            </div>
          </div>

          <div className="ai-kanban-section-body">
            {gruposTickets.map((grupo) => (
              <div key={grupo.tipo} className="ai-kanban-link-group">
                <div className="ai-kanban-link-group-title">{rotuloTipoVinculo(grupo.tipo)}</div>
                <div className="ai-kanban-linked-list">
                  {grupo.vinculos.map((vinculo) => {
                    const resolvido = Boolean(vinculo.targetPath);
                    return (
                      <div
                        key={`${grupo.tipo}:${vinculo.target}`}
                        className={`ai-kanban-linked-row${resolvido ? "" : " is-missing"}${
                          vinculo.targetCompleted ? " is-completed" : ""
                        }`}
                        role={resolvido ? "button" : undefined}
                        tabIndex={resolvido ? 0 : undefined}
                        title={resolvido ? undefined : "Não foi possível abrir o ticket vinculado."}
                        aria-disabled={resolvido ? undefined : true}
                        onClick={resolvido ? () => aoAbrirTicketVinculado(vinculo) : undefined}
                        onKeyDown={
                          resolvido
                            ? (e) => {
                                if (
                                  e.target === e.currentTarget &&
                                  (e.key === "Enter" || e.key === " ")
                                ) {
                                  e.preventDefault();
                                  aoAbrirTicketVinculado(vinculo);
                                }
                              }
                            : undefined
                        }
                      >
                        {vinculo.targetKey && (
                          <span className="ai-kanban-key-chip">{vinculo.targetKey}</span>
                        )}
                        <span className="ai-kanban-linked-title">
                          {vinculo.targetTitle || vinculo.target}
                        </span>
                        {vinculo.targetStatus && (
                          <span className="ai-kanban-status-chip">{vinculo.targetStatus}</span>
                        )}
                        {vinculo.targetCompleted && (
                          <span
                            className="ai-kanban-linked-done"
                            title="Concluído"
                            aria-label="Concluído"
                          >
                            <CheckCircle2 size={16} strokeWidth={1.75} aria-hidden />
                          </span>
                        )}
                        {editavel && (
                          <button
                            type="button"
                            className="ai-kanban-linked-remove"
                            aria-label="Desvincular"
                            title="Desvincular"
                            onClick={(e) => {
                              e.stopPropagation();
                              void desvincularTicket(vinculo);
                            }}
                          >
                            <X size={14} strokeWidth={1.75} aria-hidden />
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {notas.length > 0 && (
        <div className="ai-kanban-section">
          <div className="ai-kanban-section-header-row">
            <div className="ai-kanban-section-header">
              <span className="ai-kanban-section-icon" aria-hidden>
                <FileText size={18} strokeWidth={1.75} />
              </span>
              <span>Notas vinculadas</span>
            </div>
          </div>

          <div className="ai-kanban-section-body">
            <div className="ai-kanban-linked-list">
              {notas.map((nota) => {
                const { nome, pasta } = descreverVinculoNota(nota);
                const existe = Boolean(nota.path);
                return (
                  <div
                    key={nota.link}
                    className={`ai-kanban-linked-row${existe ? "" : " is-missing"}`}
                    role={existe ? "button" : undefined}
                    tabIndex={existe ? 0 : undefined}
                    title={existe ? undefined : "Nota não encontrada no cofre"}
                    aria-disabled={existe ? undefined : true}
                    onClick={existe ? () => aoAbrirVinculoNota(nota.path || nota.link) : undefined}
                    onKeyDown={
                      existe
                        ? (e) => {
                            if (
                              e.target === e.currentTarget &&
                              (e.key === "Enter" || e.key === " ")
                            ) {
                              e.preventDefault();
                              aoAbrirVinculoNota(nota.path || nota.link);
                            }
                          }
                        : undefined
                    }
                  >
                    <span className="ai-kanban-linked-icon" aria-hidden>
                      <FileText size={16} strokeWidth={1.75} />
                    </span>
                    <div className="ai-kanban-linked-note-text">
                      <div className="ai-kanban-linked-title">{nome}</div>
                      {pasta && <div className="ai-kanban-linked-folder">{pasta}</div>}
                    </div>
                    {editavel && (
                      <button
                        type="button"
                        className="ai-kanban-linked-remove"
                        aria-label="Desvincular"
                        title="Desvincular"
                        onClick={(e) => {
                          e.stopPropagation();
                          void desvincularNota(nota.link);
                        }}
                      >
                        <X size={14} strokeWidth={1.75} aria-hidden />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {kanbans.length > 0 && (
        <div className="ai-kanban-section">
          <div className="ai-kanban-section-header-row">
            <div className="ai-kanban-section-header">
              <span className="ai-kanban-section-icon" aria-hidden>
                <SquareKanban size={18} strokeWidth={1.75} />
              </span>
              <span>Kanbans vinculados</span>
            </div>
          </div>

          <div className="ai-kanban-section-body">
            <div className="ai-kanban-linked-list">
              {kanbans.map((kb) => {
                const { nome, pasta } = descreverVinculoNota(kb);
                const existe = Boolean(kb.path);
                const abrir = () => aoAbrirVinculoNota(kb.path || kb.link);
                return (
                  <div
                    key={kb.link}
                    className={`ai-kanban-linked-row${existe ? "" : " is-missing"}`}
                    role={existe ? "button" : undefined}
                    tabIndex={existe ? 0 : undefined}
                    title={existe ? undefined : "Kanban não encontrado no cofre"}
                    aria-disabled={existe ? undefined : true}
                    onClick={existe ? abrir : undefined}
                    onKeyDown={
                      existe
                        ? (e) => {
                            if (
                              e.target === e.currentTarget &&
                              (e.key === "Enter" || e.key === " ")
                            ) {
                              e.preventDefault();
                              abrir();
                            }
                          }
                        : undefined
                    }
                  >
                    <span className="ai-kanban-linked-icon" aria-hidden>
                      <SquareKanban size={16} strokeWidth={1.75} />
                    </span>
                    <div className="ai-kanban-linked-note-text">
                      <div className="ai-kanban-linked-title">{nome}</div>
                      {pasta && <div className="ai-kanban-linked-folder">{pasta}</div>}
                    </div>
                    {existe && (
                      <button
                        type="button"
                        className="ai-kanban-btn-primary ai-kanban-linked-open"
                        aria-label="Abrir Kanban"
                        title="Abrir Kanban"
                        onClick={(e) => {
                          e.stopPropagation();
                          abrir();
                        }}
                      >
                        <span className="ai-kanban-linked-open-icon" aria-hidden>
                          <ExternalLink size={13} strokeWidth={1.75} />
                        </span>
                        <span>Abrir Kanban</span>
                      </button>
                    )}
                    {editavel && (
                      <button
                        type="button"
                        className="ai-kanban-linked-remove"
                        aria-label="Desvincular"
                        title="Desvincular"
                        onClick={(e) => {
                          e.stopPropagation();
                          void desvincularKanban(kb.link);
                        }}
                      >
                        <X size={14} strokeWidth={1.75} aria-hidden />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {logs.length > 0 && (
        <div className="ai-kanban-section">
          <div className="ai-kanban-section-header-row">
            <div className="ai-kanban-section-header">
              <span className="ai-kanban-section-icon" aria-hidden>
                <ScrollText size={18} strokeWidth={1.75} />
              </span>
              <span>Logs vinculados</span>
            </div>
          </div>

          <div className="ai-kanban-section-body">
            <div className="ai-kanban-linked-list">
              {logs.map((log) => {
                const { nome, pasta } = descreverVinculoNota(log);
                const existe = Boolean(log.path);
                const abrir = () => aoAbrirVinculoNota(log.path || log.link);
                return (
                  <div
                    key={log.link}
                    className={`ai-kanban-linked-row${existe ? "" : " is-missing"}`}
                    role={existe ? "button" : undefined}
                    tabIndex={existe ? 0 : undefined}
                    title={existe ? undefined : "Log não encontrado no cofre"}
                    aria-disabled={existe ? undefined : true}
                    onClick={existe ? abrir : undefined}
                    onKeyDown={
                      existe
                        ? (e) => {
                            if (
                              e.target === e.currentTarget &&
                              (e.key === "Enter" || e.key === " ")
                            ) {
                              e.preventDefault();
                              abrir();
                            }
                          }
                        : undefined
                    }
                  >
                    <span className="ai-kanban-linked-icon" aria-hidden>
                      <ScrollText size={16} strokeWidth={1.75} />
                    </span>
                    <div className="ai-kanban-linked-note-text">
                      <div className="ai-kanban-linked-title">{nome}</div>
                      {pasta && <div className="ai-kanban-linked-folder">{pasta}</div>}
                    </div>
                    {existe && (
                      <button
                        type="button"
                        className="ai-kanban-btn-primary ai-kanban-linked-open"
                        aria-label="Abrir log"
                        title="Abrir log"
                        onClick={(e) => {
                          e.stopPropagation();
                          abrir();
                        }}
                      >
                        <span className="ai-kanban-linked-open-icon" aria-hidden>
                          <ExternalLink size={13} strokeWidth={1.75} />
                        </span>
                        <span>Abrir log</span>
                      </button>
                    )}
                    {editavel && (
                      <button
                        type="button"
                        className="ai-kanban-linked-remove"
                        aria-label="Desvincular"
                        title="Desvincular"
                        onClick={(e) => {
                          e.stopPropagation();
                          void desvincularLog(log.link);
                        }}
                      >
                        <X size={14} strokeWidth={1.75} aria-hidden />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}
    </>
  );
}
