import { useMemo, useRef, useState, type CSSProperties } from "react";
import {
  ChevronDown,
  Clock,
  Cpu,
  Gauge,
  Link2,
  Paperclip,
  Plus,
  Puzzle,
  SlidersHorizontal,
  SquareCheck,
  Tag,
  User,
  X,
} from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { AgentBadge } from "../../../componentes/AgentBadge";
import { avisar } from "../../comum/avisos";
import { Menu, type ItemMenu } from "../../comum/Menu";
import { ESFORCOS_AGENTE, MODELOS_AGENTE } from "../agentesKanban";
import { atualizarTicketComHistorico } from "../acoesKanban";
import type { Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { nomeExibicaoAgente } from "../identidadeAgente";
import {
  classeSituacaoData,
  corDaEtiqueta,
  corDoAvatar,
  formatarDataCurta,
  iniciaisDoNome,
  rotuloSituacaoData,
  situacaoDaData,
  valorCampoParaTexto,
} from "./ticketModal";

export interface PropsLinhaDeCampos {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoAbrirChecklist: () => void;
}

/** Fileira de botões de campos e linha de metadados ativos do modal do ticket. */
export function LinhaDeCampos({
  ticket,
  caminhoQuadro,
  aoAdotarTicket,
  aoAbrirChecklist,
}: PropsLinhaDeCampos) {
  const { config, editavel, abrirCampo, recarregar } = useKanban();
  const [salvandoAgente, setSalvandoAgente] = useState(false);
  const [menuModeloAberto, setMenuModeloAberto] = useState(false);
  const [menuEsforcoAberto, setMenuEsforcoAberto] = useState(false);

  const btnModeloRef = useRef<HTMLButtonElement>(null);
  const btnEsforcoRef = useRef<HTMLButtonElement>(null);

  const membros = ticket.members ?? [];
  const etiquetas = ticket.labels ?? [];
  const datas = ticket.dates;
  const temDatas = Boolean(datas?.due || datas?.start);
  const camposAtivos = config.camposPersonalizados.filter((campo) => {
    const valor = ticket.customFields?.[campo.id];
    return valor !== undefined && valor !== null && valor !== "" && valor !== false;
  });

  const modeloAtual = ticket.agentModel ?? "";
  const esforcoAtual = ticket.agentEffort ?? "";
  const rotuloModeloAtual =
    MODELOS_AGENTE.find((m) => m.id === modeloAtual)?.nome ?? (modeloAtual || "Não definido");
  const rotuloEsforcoAtual =
    ESFORCOS_AGENTE.find((e) => e.id === esforcoAtual)?.rotulo ?? (esforcoAtual || "Não definido");

  async function salvarCampoAgente(patch: {
    agentModel?: string;
    agentEffort?: string;
    assignee?: string;
  }) {
    if (!editavel || salvandoAgente) return;
    setSalvandoAgente(true);
    try {
      const salvo = await atualizarTicketComHistorico(ticket, caminhoQuadro, patch);
      aoAdotarTicket(salvo);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setSalvandoAgente(false);
    }
  }

  const itensModelo = useMemo<ItemMenu[]>(
    () => [
      ...MODELOS_AGENTE.map((m) => ({
        id: `modelo-${m.id}`,
        rotulo: `${m.nome} — ${m.resumo}`,
        marcado: modeloAtual === m.id,
        aoClicar: () => {
          if (modeloAtual !== m.id) {
            void salvarCampoAgente({ agentModel: m.id });
          }
        },
      })),
      { tipo: "separador" as const, id: "sep-modelo" },
      {
        id: "modelo-vazio",
        rotulo: "Não definido",
        marcado: !modeloAtual,
        aoClicar: () => {
          if (modeloAtual !== "") {
            void salvarCampoAgente({ agentModel: "" });
          }
        },
      },
    ],
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [modeloAtual, editavel, salvandoAgente, ticket.filePath, caminhoQuadro],
  );

  const itensEsforco = useMemo<ItemMenu[]>(
    () => [
      ...ESFORCOS_AGENTE.map((e) => ({
        id: `esforco-${e.id}`,
        rotulo: e.rotulo,
        marcado: esforcoAtual === e.id,
        aoClicar: () => {
          if (esforcoAtual !== e.id) {
            void salvarCampoAgente({ agentEffort: e.id });
          }
        },
      })),
      { tipo: "separador" as const, id: "sep-esforco" },
      {
        id: "esforco-vazio",
        rotulo: "Não definido",
        marcado: !esforcoAtual,
        aoClicar: () => {
          if (esforcoAtual !== "") {
            void salvarCampoAgente({ agentEffort: "" });
          }
        },
      },
    ],
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [esforcoAtual, editavel, salvandoAgente, ticket.filePath, caminhoQuadro],
  );

  const situacao = situacaoDaData(datas);
  const rotuloSituacao = rotuloSituacaoData(situacao);
  const classeSituacao = classeSituacaoData(situacao);

  const textoDatas =
    datas?.start && datas?.due
      ? `${formatarDataCurta(datas.start)} – ${formatarDataCurta(datas.due)}`
      : formatarDataCurta(datas?.due || datas?.start);

  return (
    <>
      <div className="ai-kanban-modal-pills">
        <button
          type="button"
          className="ai-kanban-action-pill"
          disabled={!editavel}
          onClick={() => abrirCampo("etiquetas")}
        >
          <span className="ai-kanban-pill-icon" aria-hidden>
            <Tag size={15} strokeWidth={1.75} />
          </span>
          <span>Etiquetas</span>
        </button>

        <button
          type="button"
          className="ai-kanban-action-pill"
          disabled={!editavel}
          onClick={() => abrirCampo("datas")}
        >
          <span className="ai-kanban-pill-icon" aria-hidden>
            <Clock size={15} strokeWidth={1.75} />
          </span>
          <span>Datas</span>
        </button>

        <button
          type="button"
          className="ai-kanban-action-pill"
          disabled={!editavel}
          onClick={aoAbrirChecklist}
        >
          <span className="ai-kanban-pill-icon" aria-hidden>
            <SquareCheck size={15} strokeWidth={1.75} />
          </span>
          <span>Checklist</span>
        </button>

        <button
          type="button"
          className="ai-kanban-action-pill"
          disabled={!editavel}
          onClick={() => abrirCampo("membros")}
        >
          <span className="ai-kanban-pill-icon" aria-hidden>
            <User size={15} strokeWidth={1.75} />
          </span>
          <span>Membros</span>
        </button>

        <button
          type="button"
          className="ai-kanban-action-pill"
          title="Anexar arquivos"
          disabled={!editavel}
          onClick={() => abrirCampo("anexar")}
        >
          <span className="ai-kanban-pill-icon" aria-hidden>
            <Paperclip size={15} strokeWidth={1.75} />
          </span>
          <span>Anexar</span>
        </button>

        <button
          type="button"
          className="ai-kanban-action-pill"
          title="Vincular"
          disabled={!editavel}
          onClick={() => abrirCampo("vincular")}
        >
          <span className="ai-kanban-pill-icon" aria-hidden>
            <Link2 size={15} strokeWidth={1.75} />
          </span>
          <span>Vincular</span>
        </button>

        <button
          type="button"
          className="ai-kanban-action-pill"
          title="Escolher as skills de IA que o agente deve carregar neste ticket"
          disabled={!editavel}
          onClick={() => abrirCampo("skills")}
        >
          <span className="ai-kanban-pill-icon" aria-hidden>
            <Puzzle size={15} strokeWidth={1.75} />
          </span>
          <span>Skills</span>
        </button>

        {config.camposPersonalizados.length > 0 && (
          <button
            type="button"
            className="ai-kanban-action-pill"
            disabled={!editavel}
            onClick={() => abrirCampo("campos")}
          >
            <span className="ai-kanban-pill-icon" aria-hidden>
              <SlidersHorizontal size={15} strokeWidth={1.75} />
            </span>
            <span>Campos</span>
          </button>
        )}
      </div>

      <div className="ai-kanban-modal-meta-row">
        <div className="ai-kanban-meta-block">
          <div className="ai-kanban-meta-label">Modelo</div>
          <div className="ai-kanban-meta-items">
            <button
              ref={btnModeloRef}
              type="button"
              className={`ai-kanban-meta-dropdown-btn${modeloAtual ? "" : " is-empty"}${menuModeloAberto ? " is-open" : ""}`}
              aria-label="Modelo do agente"
              aria-haspopup="menu"
              aria-expanded={menuModeloAberto}
              disabled={!editavel || salvandoAgente}
              onClick={() => {
                setMenuEsforcoAberto(false);
                setMenuModeloAberto((aberto) => !aberto);
              }}
            >
              <Cpu size={15} strokeWidth={1.75} className="ai-kanban-meta-dropdown-icon" aria-hidden />
              <span>{rotuloModeloAtual}</span>
              <ChevronDown
                size={14}
                strokeWidth={1.75}
                className="ai-kanban-meta-dropdown-chevron"
                aria-hidden
              />
            </button>
          </div>
        </div>

        <div className="ai-kanban-meta-block">
          <div className="ai-kanban-meta-label">Esforço</div>
          <div className="ai-kanban-meta-items">
            <button
              ref={btnEsforcoRef}
              type="button"
              className={`ai-kanban-meta-dropdown-btn${esforcoAtual ? "" : " is-empty"}${menuEsforcoAberto ? " is-open" : ""}`}
              aria-label="Esforço do agente"
              aria-haspopup="menu"
              aria-expanded={menuEsforcoAberto}
              disabled={!editavel || salvandoAgente}
              onClick={() => {
                setMenuModeloAberto(false);
                setMenuEsforcoAberto((aberto) => !aberto);
              }}
            >
              <Gauge size={15} strokeWidth={1.75} className="ai-kanban-meta-dropdown-icon" aria-hidden />
              <span>{rotuloEsforcoAtual}</span>
              <ChevronDown
                size={14}
                strokeWidth={1.75}
                className="ai-kanban-meta-dropdown-chevron"
                aria-hidden
              />
            </button>
          </div>
        </div>

        <Menu
          aberto={menuModeloAberto}
          itens={itensModelo}
          ancora={btnModeloRef.current}
          rotuloAcessivel="Selecionar modelo do agente"
          aoFechar={() => setMenuModeloAberto(false)}
        />

        <Menu
          aberto={menuEsforcoAberto}
          itens={itensEsforco}
          ancora={btnEsforcoRef.current}
          rotuloAcessivel="Selecionar esforço do agente"
          aoFechar={() => setMenuEsforcoAberto(false)}
        />

          {ticket.assignee && ticket.assignee.trim() !== "" && (
            <div className="ai-kanban-meta-block">
              <div className="ai-kanban-meta-label">Agente responsável</div>
              <div className="ai-kanban-meta-items">
                <div className="ai-kanban-meta-assignee" title={`Agente responsável: ${ticket.assignee}`}>
                  <AgentBadge agente={ticket.assignee} tamanho={24} decorativo />
                  <span>{nomeExibicaoAgente(ticket.assignee)}</span>
                  {editavel && (
                    <button
                      type="button"
                      className="ai-kanban-meta-assignee-limpar"
                      aria-label="Remover agente responsável"
                      title="Remover agente responsável"
                      disabled={salvandoAgente}
                      onClick={() => void salvarCampoAgente({ assignee: "" })}
                    >
                      <X size={13} strokeWidth={1.75} aria-hidden />
                    </button>
                  )}
                </div>
              </div>
            </div>
          )}

          {membros.length > 0 && (
            <div className="ai-kanban-meta-block">
              <div className="ai-kanban-meta-label">Membros</div>
              <div className="ai-kanban-meta-items">
                {membros.map((membro) => (
                  <button
                    key={membro}
                    type="button"
                    className="ai-kanban-meta-avatar"
                    style={{ "--kanban-dyn-color": corDoAvatar(membro) } as CSSProperties}
                    aria-label={membro}
                    title={membro}
                    disabled={!editavel}
                    onClick={() => abrirCampo("membros")}
                  >
                    {iniciaisDoNome(membro)}
                  </button>
                ))}
                <button
                  type="button"
                  className="ai-kanban-meta-add-circle"
                  aria-label="Adicionar ou gerenciar membros"
                  title="Adicionar ou gerenciar membros"
                  disabled={!editavel}
                  onClick={() => abrirCampo("membros")}
                >
                  <Plus size={15} strokeWidth={1.75} aria-hidden />
                </button>
              </div>
            </div>
          )}

          {etiquetas.length > 0 && (
            <div className="ai-kanban-meta-block">
              <div className="ai-kanban-meta-label">Etiquetas</div>
              <div className="ai-kanban-meta-items">
                {etiquetas.map((etiqueta) => (
                  <button
                    key={etiqueta}
                    type="button"
                    className="ai-kanban-meta-label-chip"
                    style={
                      {
                        "--kanban-dyn-color": corDaEtiqueta(etiqueta, config.coresEtiquetas),
                      } as CSSProperties
                    }
                    disabled={!editavel}
                    onClick={() => abrirCampo("etiquetas")}
                  >
                    {etiqueta}
                  </button>
                ))}
                <button
                  type="button"
                  className="ai-kanban-meta-add-square"
                  aria-label="Adicionar etiqueta"
                  title="Adicionar etiqueta"
                  disabled={!editavel}
                  onClick={() => abrirCampo("etiquetas")}
                >
                  <Plus size={15} strokeWidth={1.75} aria-hidden />
                </button>
              </div>
            </div>
          )}

          {temDatas && datas && (
            <div className="ai-kanban-meta-block">
              <div className="ai-kanban-meta-label">Datas</div>
              <div className="ai-kanban-meta-items">
                <button
                  type="button"
                  className="ai-kanban-meta-date-btn"
                  disabled={!editavel}
                  onClick={() => abrirCampo("datas")}
                >
                  <span>{textoDatas}</span>
                  {rotuloSituacao && (
                    <span className={`ai-kanban-date-status ${classeSituacao}`}>
                      {rotuloSituacao}
                    </span>
                  )}
                </button>
              </div>
            </div>
          )}

          {camposAtivos.map((campo) => {
            const valor = ticket.customFields?.[campo.id];
            return (
              <div key={campo.id} className="ai-kanban-meta-block">
                <div className="ai-kanban-meta-label">{campo.name}</div>
                <div className="ai-kanban-meta-items">
                  <button
                    type="button"
                    className="ai-kanban-meta-date-btn"
                    disabled={!editavel}
                    onClick={() => abrirCampo("campos")}
                  >
                    {valor === true ? "Sim" : valorCampoParaTexto(valor)}
                  </button>
                </div>
              </div>
            );
          })}
      </div>
    </>
  );
}
