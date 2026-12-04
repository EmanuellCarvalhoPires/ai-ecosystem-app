import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ListChecks, Puzzle, RefreshCw, Search, Star } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { Modal } from "../../comum/Modal";
import {
  kanbanSkillsDefinir,
  kanbanSkillsFavoritar,
  kanbanSkillsListar,
  type HarnessSkill,
  type OrigemSkill,
  type SkillDescoberta,
  type SkillsFavoritas,
  type SkillTicket,
  type Ticket,
} from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import {
  HARNESSES_SKILL,
  construirListaDeSkills,
  ehFavorita,
  rotuloHarness,
  skillsVisiveis,
  type ItemListaSkill,
} from "./skills";

export interface PropsModalSkills {
  ticket: Ticket;
  tituloCard?: string;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoFechar: () => void;
}

const ROTULOS_ORIGEM: Record<OrigemSkill, string> = {
  user: "Usuário",
  plugin: "Plugin",
  project: "Projeto",
  builtin: "Nativa",
};

/** Diálogo para descobrir, favoritar e ativar skills do Claude e Antigravity no ticket. */
export function ModalSkills({
  ticket,
  tituloCard,
  aoAdotarTicket,
  aoFechar,
}: PropsModalSkills) {
  const { config, editavel, recarregar } = useKanban();

  const [harness, setHarness] = useState<HarnessSkill>("claude");
  const [consulta, setConsulta] = useState("");
  const [soAtivas, setSoAtivas] = useState(false);
  const [ativas, setAtivas] = useState<SkillTicket[]>(() => [...(ticket.skills ?? [])]);
  const [favoritas, setFavoritas] = useState<SkillsFavoritas>(() => ({
    claude: [...(config.favoritas?.claude ?? [])],
    antigravity: [...(config.favoritas?.antigravity ?? [])],
  }));
  const [descobertas, setDescobertas] = useState<SkillDescoberta[]>([]);
  const [carregando, setCarregando] = useState(true);
  const [erroCarga, setErroCarga] = useState<string | null>(null);

  const montadoRef = useRef(true);
  const ocupadoRef = useRef(new Set<string>());
  const listRef = useRef<HTMLDivElement>(null);
  const tabRefs = useRef<Partial<Record<HarnessSkill, HTMLButtonElement | null>>>({});

  useEffect(() => {
    montadoRef.current = true;
    return () => {
      montadoRef.current = false;
    };
  }, []);

  const carregar = useCallback(async (atualizar: boolean): Promise<boolean> => {
    setCarregando(true);
    setErroCarga(null);
    try {
      const lista = await kanbanSkillsListar(atualizar);
      if (!montadoRef.current) return false;
      setDescobertas(lista);
      return true;
    } catch (err) {
      if (!montadoRef.current) return false;
      setDescobertas([]);
      setErroCarga(mensagemDeErro(err));
      return false;
    } finally {
      if (montadoRef.current) {
        setCarregando(false);
      }
    }
  }, []);

  useEffect(() => {
    void carregar(false);
  }, [carregar]);

  const refocar = useCallback((nome: string, controle: "star" | "switch") => {
    window.requestAnimationFrame(() => {
      if (!montadoRef.current || !listRef.current) return;
      const botoes = Array.from(
        listRef.current.querySelectorAll<HTMLElement>(`[data-skill-control="${controle}"]`),
      );
      botoes.find((el) => el.getAttribute("data-skill-name") === nome)?.focus();
    });
  }, []);

  const todosDoHarness = useMemo(
    () => construirListaDeSkills(descobertas, ativas, harness),
    [descobertas, ativas, harness],
  );

  const visiveis = useMemo(
    () => skillsVisiveis(todosDoHarness, favoritas, consulta, soAtivas),
    [todosDoHarness, favoritas, consulta, soAtivas],
  );

  const rotuloTicket = useMemo(
    () => [ticket.key, ticket.title || tituloCard || ticket.fileTitle].filter(Boolean).join(" "),
    [ticket.key, ticket.title, tituloCard, ticket.fileTitle],
  );

  function aoTeclarAbas(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
    e.preventDefault();
    const passo = e.key === "ArrowRight" ? 1 : -1;
    const indice = HARNESSES_SKILL.indexOf(harness);
    const proximo =
      HARNESSES_SKILL[(indice + passo + HARNESSES_SKILL.length) % HARNESSES_SKILL.length];
    setHarness(proximo);
    tabRefs.current[proximo]?.focus();
  }

  async function alternarFavorita(item: ItemListaSkill) {
    if (!editavel) return;
    const fav = ehFavorita(favoritas, item.harness, item.name);
    try {
      const atualizadas = await kanbanSkillsFavoritar(item.harness, item.name, !fav);
      if (!montadoRef.current) return;
      setFavoritas(atualizadas);
      void recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
      return;
    }
    refocar(item.name, "star");
  }

  async function alternarAtiva(item: ItemListaSkill) {
    if (!editavel) return;
    const chave = `${item.harness}:${item.name}`;
    if (ocupadoRef.current.has(chave)) return;
    ocupadoRef.current.add(chave);
    try {
      const atualizado = await kanbanSkillsDefinir(
        ticket.filePath,
        item.harness,
        item.ativa ? [] : [item.name],
        item.ativa ? [item.name] : [],
      );
      if (!montadoRef.current) return;
      setAtivas(atualizado.skills ?? []);
      aoAdotarTicket(atualizado);
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      ocupadoRef.current.delete(chave);
    }
    if (montadoRef.current) {
      refocar(item.name, "switch");
    }
  }

  async function recarregarLista() {
    const ok = await carregar(true);
    if (ok && montadoRef.current) {
      avisar("Skills recarregadas.", { tipo: "sucesso" });
    }
  }

  return (
    <Modal
      titulo="Skills do ticket"
      largura={680}
      classeModal="ai-kanban-dialog ai-kanban-dialog-md ai-kanban-skills-dialog"
      aoFechar={aoFechar}
      rodape={
        <button type="button" className="ai-kanban-btn-secondary" onClick={aoFechar}>
          Fechar
        </button>
      }
    >
      <div className="ai-kanban-skills-modal">
        <div className="ai-kanban-skills-intro">
          <div className="ai-kanban-skills-ticket">{rotuloTicket}</div>
          <div className="ai-kanban-skills-hint">
            Ative as skills que o agente de IA precisa carregar para executar este ticket.
          </div>
        </div>

        <div
          className="ai-kanban-tabs ai-kanban-skills-tabs"
          role="tablist"
          aria-label="Harness de IA"
          onKeyDown={aoTeclarAbas}
        >
          {HARNESSES_SKILL.map((h) => {
            const selecionada = h === harness;
            const contagem = ativas.filter((s) => s.harness === h).length;
            return (
              <button
                key={h}
                ref={(el) => {
                  tabRefs.current[h] = el;
                }}
                type="button"
                role="tab"
                className={`ai-kanban-tab${selecionada ? " is-active" : ""}`}
                aria-selected={selecionada}
                tabIndex={selecionada ? 0 : -1}
                onClick={() => setHarness(h)}
              >
                <span>{rotuloHarness(h)}</span>
                <span
                  className={`ai-kanban-skills-tab-count${contagem === 0 ? " is-empty" : ""}`}
                  title={
                    contagem > 0
                      ? contagem === 1
                        ? "1 ativada"
                        : `${contagem} ativadas`
                      : undefined
                  }
                >
                  {contagem > 0 ? contagem : ""}
                </span>
              </button>
            );
          })}
        </div>

        <div className="ai-kanban-skills-toolbar">
          <div className="ai-kanban-skills-search">
            <span className="ai-kanban-skills-search-icon" aria-hidden>
              <Search size={14} strokeWidth={1.75} />
            </span>
            <input
              data-foco-inicial
              type="text"
              className="ai-kanban-skills-search-input"
              placeholder="Buscar skills por nome"
              aria-label="Buscar skills por nome ou descrição"
              autoComplete="off"
              spellCheck={false}
              value={consulta}
              onChange={(e) => setConsulta(e.target.value)}
            />
          </div>

          <button
            type="button"
            className={`ai-kanban-skills-chip${soAtivas ? " is-on" : ""}`}
            aria-pressed={soAtivas}
            aria-label="Mostrar só as skills ativadas"
            onClick={() => setSoAtivas((v) => !v)}
          >
            <span className="ai-kanban-skills-chip-icon" aria-hidden>
              <ListChecks size={14} strokeWidth={1.75} />
            </span>
            <span>Só ativadas</span>
          </button>

          <button
            type="button"
            className="ai-kanban-skills-icon-btn"
            aria-label="Recarregar skills"
            title="Recarregar skills"
            onClick={() => void recarregarLista()}
          >
            <RefreshCw size={14} strokeWidth={1.75} aria-hidden />
          </button>
        </div>

        <div ref={listRef} className="ai-kanban-skills-list" role="list">
          {carregando ? (
            <div className="ai-kanban-skills-state">Carregando skills...</div>
          ) : erroCarga ? (
            <div className="ai-kanban-skills-state is-error" role="alert">
              {`Não foi possível ler as skills: ${erroCarga}`}
            </div>
          ) : todosDoHarness.length === 0 ? (
            <div className="ai-kanban-skills-empty">
              <span className="ai-kanban-skills-empty-icon" aria-hidden>
                <Puzzle size={28} strokeWidth={1.75} />
              </span>
              <div className="ai-kanban-skills-empty-title">
                {harness === "claude"
                  ? "Nenhuma skill do Claude encontrada."
                  : "Nenhuma skill do Antigravity encontrada."}
              </div>
              <div className="ai-kanban-skills-hint">
                {harness === "claude"
                  ? "Procuradas em ~/.claude/skills, nos plugins instalados e em .claude/skills do cofre."
                  : "Procuradas em ~/.gemini/config (skills e plugins), nas skills nativas e em .agents/skills do cofre."}
              </div>
            </div>
          ) : visiveis.length === 0 ? (
            <div className="ai-kanban-skills-state">
              {soAtivas && !consulta.trim()
                ? "Nenhuma skill ativada neste ticket."
                : "Nenhuma skill corresponde à busca."}
            </div>
          ) : (
            visiveis.map((item) => {
              const favorita = ehFavorita(favoritas, item.harness, item.name);
              const rotuloSwitch = item.ativa
                ? `Desativar a skill ${item.name}`
                : `Ativar a skill ${item.name}`;
              const descricao = item.ausente ? "" : item.description || "Sem descrição.";
              const classesLinha = [
                "ai-kanban-skill-row",
                item.ativa ? "is-active" : "",
                item.ausente ? "is-missing" : "",
              ]
                .filter(Boolean)
                .join(" ");

              return (
                <div key={`${item.harness}:${item.name}`} className={classesLinha} role="listitem">
                  <button
                    type="button"
                    className={`ai-kanban-skill-star${favorita ? " is-favorite" : ""}`}
                    aria-pressed={favorita}
                    aria-label={favorita ? "Remover dos favoritos" : "Favoritar"}
                    title={favorita ? "Remover dos favoritos" : "Favoritar"}
                    data-skill-control="star"
                    data-skill-name={item.name}
                    disabled={!editavel}
                    onClick={() => void alternarFavorita(item)}
                  >
                    <Star size={16} strokeWidth={1.75} aria-hidden />
                  </button>

                  <div className="ai-kanban-skill-body">
                    <div className="ai-kanban-skill-head">
                      <span className="ai-kanban-skill-name">{item.name}</span>
                      {item.origin && (
                        <span
                          className={`ai-kanban-skill-badge is-${item.origin}`}
                          title={item.plugin ? `Skill do plugin ${item.plugin}` : undefined}
                        >
                          {ROTULOS_ORIGEM[item.origin]}
                        </span>
                      )}
                      {item.ausente && (
                        <span
                          className="ai-kanban-skill-badge is-missing"
                          title="Esta skill está ativada no ticket, mas não existe mais no disco. Desative-a ou reinstale-a."
                        >
                          Não encontrada
                        </span>
                      )}
                    </div>
                    {descricao && (
                      <div className="ai-kanban-skill-desc" title={descricao}>
                        {descricao}
                      </div>
                    )}
                  </div>

                  <button
                    type="button"
                    role="switch"
                    className={`ai-kanban-skill-switch${item.ativa ? " is-on" : ""}`}
                    aria-checked={item.ativa}
                    aria-label={rotuloSwitch}
                    title={rotuloSwitch}
                    data-skill-control="switch"
                    data-skill-name={item.name}
                    disabled={!editavel}
                    onClick={() => void alternarAtiva(item)}
                  >
                    <span className="ai-kanban-skill-switch-knob" />
                  </button>
                </div>
              );
            })
          )}
        </div>
      </div>
    </Modal>
  );
}
