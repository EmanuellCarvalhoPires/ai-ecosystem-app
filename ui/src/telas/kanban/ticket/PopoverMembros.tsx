import { useEffect, useId, useState, type CSSProperties } from "react";
import { X } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { atualizarTicketComHistorico } from "../acoesKanban";
import type { Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { Popover } from "./Popover";
import { corDoAvatar, iniciaisDoNome } from "./ticketModal";

export interface PropsPopoverMembros {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoFechar: () => void;
}

/** Popover de gerenciamento de membros atribuídos ao ticket (salva na hora). */
export function PopoverMembros({
  ticket,
  caminhoQuadro,
  aoAdotarTicket,
  aoFechar,
}: PropsPopoverMembros) {
  const { config, recarregar } = useKanban();
  const [membros, setMembros] = useState<string[]>(() => [...(ticket.members ?? [])]);
  const [novoMembro, setNovoMembro] = useState("");
  const [salvando, setSalvando] = useState(false);
  const idCampo = useId();

  useEffect(() => {
    setMembros([...(ticket.members ?? [])]);
  }, [ticket.filePath, ticket.members]);

  async function persistir(proximos: string[]) {
    const anteriores = membros;
    setMembros(proximos);
    setSalvando(true);
    try {
      const salvo = await atualizarTicketComHistorico(ticket, caminhoQuadro, {
        membros: proximos,
      });
      aoAdotarTicket(salvo);
      await recarregar();
    } catch (err) {
      setMembros(anteriores);
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setSalvando(false);
    }
  }

  async function adicionar() {
    if (salvando) return;
    const limpo = novoMembro.trim();
    if (!limpo) return;
    setNovoMembro("");
    if (membros.includes(limpo)) return;
    await persistir([...membros, limpo]);
  }

  async function atribuirAMim() {
    if (salvando || !config.usuarioAtivo || membros.includes(config.usuarioAtivo)) return;
    await persistir([...membros, config.usuarioAtivo]);
  }

  async function removerMembro(indice: number) {
    if (salvando) return;
    await persistir(membros.filter((_, idx) => idx !== indice));
  }

  const podeAtribuirAMim =
    Boolean(config.usuarioAtivo) && !membros.includes(config.usuarioAtivo);

  return (
    <Popover titulo="Membros" largura={340} aoFechar={aoFechar}>
      <div className="ai-kanban-popover-field">
        <label className="ai-kanban-popover-label" htmlFor={idCampo}>
          Adicionar membro
        </label>
        <div className="ai-kanban-popover-input-row">
          <input
            id={idCampo}
            type="text"
            className="ai-kanban-popover-input"
            placeholder="Nome do membro…"
            aria-label="Adicionar membro"
            value={novoMembro}
            onChange={(e) => setNovoMembro(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void adicionar();
              }
            }}
          />
          <button
            type="button"
            className="ai-kanban-btn-primary"
            disabled={salvando}
            onClick={() => void adicionar()}
          >
            Adicionar
          </button>
        </div>
      </div>

      {podeAtribuirAMim && (
        <button
          type="button"
          className="ai-kanban-btn-secondary ai-kanban-btn-block"
          disabled={salvando}
          onClick={() => void atribuirAMim()}
        >
          {`Atribuir a mim (${config.usuarioAtivo})`}
        </button>
      )}

      <div className="ai-kanban-popover-field">
        <span className="ai-kanban-popover-label">Membros do ticket</span>
        {membros.length === 0 ? (
          <div className="ai-kanban-feed-time">Nenhum membro atribuído.</div>
        ) : (
          <div className="ai-kanban-members-list">
            {membros.map((membro, idx) => (
              <div key={membro} className="ai-kanban-member-row">
                <div className="ai-kanban-member-row-left">
                  <div
                    className="ai-kanban-member-avatar"
                    style={{ "--kanban-avatar-color": corDoAvatar(membro) } as CSSProperties}
                  >
                    {iniciaisDoNome(membro)}
                  </div>
                  <span>{membro}</span>
                </div>
                <button
                  type="button"
                  className="ai-kanban-popover-close"
                  aria-label="Remover membro"
                  title="Remover membro"
                  disabled={salvando}
                  onClick={() => void removerMembro(idx)}
                >
                  <X size={14} strokeWidth={1.75} aria-hidden />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="ai-kanban-popover-footer">
        <button
          type="button"
          className="ai-kanban-btn-primary ai-kanban-btn-block"
          onClick={aoFechar}
        >
          Pronto
        </button>
      </div>
    </Popover>
  );
}
