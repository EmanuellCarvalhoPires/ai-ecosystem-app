import { useState } from "react";
import { Puzzle, X } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { kanbanSkillsDefinir, kanbanTicket, type SkillTicket, type Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { rotuloHarness } from "./skills";

export interface PropsSecaoSkills {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
}

/** Seção "Skills ativadas" no modal do ticket, com desativação direta sem confirmação. */
export function SecaoSkills({ ticket, caminhoQuadro, aoAdotarTicket }: PropsSecaoSkills) {
  const { editavel, recarregar } = useKanban();
  const [ocupada, setOcupada] = useState<string | null>(null);

  const skills = ticket.skills ?? [];
  if (skills.length === 0) return null;

  async function desativar(skill: SkillTicket) {
    if (!editavel) return;
    const chave = `${skill.harness}:${skill.name}`;
    if (ocupada === chave) return;
    setOcupada(chave);
    try {
      const salvo = await kanbanSkillsDefinir(ticket.filePath, skill.harness, [], [skill.name]);
      const fresco = await kanbanTicket(ticket.filePath, caminhoQuadro).catch(() => null);
      aoAdotarTicket(fresco ?? salvo);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setOcupada(null);
    }
  }

  return (
    <div className="ai-kanban-section ai-kanban-skills-section">
      <div className="ai-kanban-section-header-row">
        <div className="ai-kanban-section-header">
          <span className="ai-kanban-section-icon" aria-hidden>
            <Puzzle size={18} strokeWidth={1.75} />
          </span>
          <span>Skills ativadas</span>
        </div>
      </div>

      <div className="ai-kanban-section-body">
        <div className="ai-kanban-skills-section-hint">
          O agente de IA carrega estas skills antes de executar este ticket.
        </div>
        <div className="ai-kanban-linked-list">
          {skills.map((skill) => {
            const chave = `${skill.harness}:${skill.name}`;
            return (
              <div key={chave} className="ai-kanban-linked-row ai-kanban-skill-chip-row">
                <span className="ai-kanban-key-chip">{rotuloHarness(skill.harness)}</span>
                <span className="ai-kanban-linked-title">{skill.name}</span>
                {editavel && (
                  <button
                    type="button"
                    className="ai-kanban-linked-remove"
                    aria-label="Desativar skill"
                    title="Desativar skill"
                    disabled={ocupada === chave}
                    onClick={(e) => {
                      e.stopPropagation();
                      void desativar(skill);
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
  );
}
