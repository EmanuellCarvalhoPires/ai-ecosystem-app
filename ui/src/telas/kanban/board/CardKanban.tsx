import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type DragEvent,
  type MouseEvent,
} from "react";
import {
  AlignLeft,
  Archive,
  ArrowRight,
  Check,
  CheckCircle2,
  CheckSquare,
  Clock,
  FilePlus2,
  Link as LinkIcon,
  Maximize2,
  MessageSquare,
  MoreHorizontal,
  Paperclip,
  Puzzle,
  ScrollText,
  Sparkles,
  SquareKanban,
  Trash2,
} from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { AgentBadge } from "../../../componentes/AgentBadge";
import { avisar } from "../../comum/avisos";
import { Menu, type ItemMenu } from "../../comum/Menu";
import { confirmar } from "../../comum/Modal";
import { arquivarTicketComHistorico, atualizarTicketComHistorico } from "../acoesKanban";
import { kanbanAtualizarTicket, kanbanConverterCard, kanbanExcluirCard, type Card } from "../apiKanban";
import {
  DURACAO_EFEITO_CARD_MS,
  EFEITOS_NENHUM,
  detectarEfeitosCard,
  temEfeito,
  type EfeitosCard,
  type SnapshotCard,
} from "../atividadeIa";
import { useChatEmAndamento } from "../chatEmAndamento";
import { useKanban } from "../ContextoKanban";
import { corCssDoAgente, nomeExibicaoAgente } from "../identidadeAgente";
import { corDoAvatar, iniciaisDoNome } from "../paletas";
import { formatarDataCurta, rotuloSituacaoPrazo, situacaoPrazo } from "./filtroBoard";

const MAX_AVATARES = 3;

export interface PropsCardKanban {
  card: Card;
  nomeColuna: string;
  colunaConcluida: boolean;
  indiceCard: number;
  todasColunas: readonly string[];
  ocultoPorFiltro: boolean;
  aoIniciarArrasto: (colunaOrigem: string, indiceCard: number, idCard: string) => void;
  aoEncerrarArrasto: () => void;
  aoMoverParaColuna: (colunaDestino: string, opcoes?: { viaTeclado?: boolean }) => Promise<void>;
}

function pluralizar(n: number, singular: string, plural: string): string {
  return n === 1 ? `1 ${singular}` : `${n} ${plural}`;
}

function formatarValorCampo(valor: unknown): string {
  if (typeof valor === "string") return valor;
  if (typeof valor === "number" || typeof valor === "boolean") return String(valor);
  return JSON.stringify(valor);
}

/** Card do quadro Kanban fiel ao `card-component.ts` do plugin. */
export function CardKanban({
  card,
  nomeColuna,
  colunaConcluida,
  indiceCard,
  todasColunas,
  ocultoPorFiltro,
  aoIniciarArrasto,
  aoEncerrarArrasto,
  aoMoverParaColuna,
}: PropsCardKanban) {
  const {
    config,
    editavel,
    caminho,
    aplicarQuadro,
    recarregar,
    abrirTicket,
    cardsAgenteAtivo,
    animacoesKanbanAtivas,
  } = useKanban();

  const [arrastando, setArrastando] = useState(false);
  const [menuAberto, setMenuAberto] = useState(false);
  const [efeitos, setEfeitos] = useState<EfeitosCard>(EFEITOS_NENHUM);
  const [posicaoMenu, setPosicaoMenu] = useState<{ x: number; y: number } | null>(null);
  const [ancoraMenu, setAncoraMenu] = useState<HTMLElement | null>(null);

  const menuBtnRef = useRef<HTMLButtonElement>(null);

  const ticket = card.ticketData;
  const concluido = Boolean(ticket?.dates?.completed);
  const caminhoTicket = ticket?.filePath ?? card.notePath ?? "";
  const tituloExibido = ticket?.title || card.title;
  const chaveCard = card.key || ticket?.key;
  // AIE-82: a IA do chat lateral está respondendo a uma pergunta deste ticket (em segundo plano).
  const chatIaTrabalhando = useChatEmAndamento(caminhoTicket);

  function abrirCardSeTicket() {
    if (card.isTicket && caminhoTicket) {
      abrirTicket(caminhoTicket);
    } else if (!card.isTicket) {
      abrirTicket(card.id);
    }
  }

  async function alternarConclusao() {
    if (!editavel || !card.isTicket || !caminhoTicket) return;
    try {
      if (ticket) {
        await atualizarTicketComHistorico(ticket, caminho, { concluido: !concluido });
      } else {
        await kanbanAtualizarTicket(caminhoTicket, caminho, { concluido: !concluido });
      }
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function arquivarCard() {
    if (!editavel || !card.isTicket || !caminhoTicket) return;
    try {
      const atualizado = await arquivarTicketComHistorico(caminho, caminhoTicket);
      aplicarQuadro(atualizado);
      avisar(`Ticket "${tituloExibido}" arquivado.`, { tipo: "sucesso" });
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function converterEmTicket() {
    if (!editavel || card.isTicket) return;
    try {
      await kanbanConverterCard(caminho, nomeColuna, card.title);
      await recarregar();
      avisar("Card convertido em ticket.", { tipo: "sucesso" });
    } catch (err) {
      avisar(`Erro ao converter: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function excluirCard() {
    if (!editavel) return;
    const ok = await confirmar({
      titulo: "Excluir card",
      texto: `Excluir o card "${tituloExibido}" do quadro?`,
      rotuloConfirmar: "Excluir",
      perigo: true,
    });
    if (!ok) return;

    try {
      const atualizado = await kanbanExcluirCard(caminho, nomeColuna, card.id);
      aplicarQuadro(atualizado);
      avisar(`Card "${tituloExibido}" removido do quadro.`, { tipo: "info" });
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  const itensMenu = useMemo<ItemMenu[]>(() => {
    const lista: ItemMenu[] = [];

    if ((card.isTicket && caminhoTicket) || !card.isTicket) {
      lista.push({
        id: "abrir-card",
        rotulo: "Abrir card",
        icone: Maximize2,
        aoClicar: abrirCardSeTicket,
      });
    }

    if (card.isTicket) {
      lista.push({
        id: "alternar-concluido",
        rotulo: concluido ? "Marcar como não concluído" : "Marcar como concluído",
        icone: CheckCircle2,
        aoClicar: () => void alternarConclusao(),
      });
    } else {
      lista.push({
        id: "converter-ticket",
        rotulo: "Converter em ticket com nota",
        icone: FilePlus2,
        aoClicar: () => void converterEmTicket(),
      });
    }

    if (todasColunas.length > 1) {
      for (const col of todasColunas) {
        if (col !== nomeColuna) {
          lista.push({
            id: `mover-${col}`,
            rotulo: `Mover para "${col}"`,
            icone: ArrowRight,
            aoClicar: () => void aoMoverParaColuna(col),
          });
        }
      }
    }

    if (card.isTicket && colunaConcluida) {
      lista.push({
        id: "arquivar-ticket",
        rotulo: "Arquivar ticket",
        icone: Archive,
        aoClicar: () => void arquivarCard(),
      });
    }

    lista.push(
      { tipo: "separador", id: "sep-excluir-card" },
      {
        id: "excluir-card",
        rotulo: "Excluir card",
        icone: Trash2,
        perigo: true,
        aoClicar: () => void excluirCard(),
      },
    );

    return lista;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    card.id,
    card.isTicket,
    card.title,
    caminhoTicket,
    concluido,
    nomeColuna,
    colunaConcluida,
    todasColunas,
  ]);

  function aoDragStart(e: DragEvent<HTMLDivElement>) {
    if (!editavel) {
      e.preventDefault();
      return;
    }
    e.stopPropagation();
    e.dataTransfer.setData("text/plain", card.title);
    e.dataTransfer.effectAllowed = "move";
    aoIniciarArrasto(nomeColuna, indiceCard, card.id);
    window.requestAnimationFrame(() => setArrastando(true));
  }

  function aoDragEnd() {
    setArrastando(false);
    aoEncerrarArrasto();
  }

  function abrirMenuPorBotao(e: MouseEvent<HTMLButtonElement>) {
    e.stopPropagation();
    setPosicaoMenu(null);
    setAncoraMenu(menuBtnRef.current);
    setMenuAberto(true);
  }

  function abrirMenuContexto(e: MouseEvent<HTMLDivElement>) {
    if (!editavel) return;
    e.preventDefault();
    e.stopPropagation();
    setAncoraMenu(null);
    setPosicaoMenu({ x: e.clientX, y: e.clientY });
    setMenuAberto(true);
  }

  const estadoAgente = cardsAgenteAtivo?.get(card.id);
  const classesCard = [
    "ai-kanban-card",
    card.isTicket ? "is-ticket" : "is-legacy",
    concluido ? "is-completed" : "",
    arrastando ? "is-dragging" : "",
    ocultoPorFiltro ? "is-filtered-out" : "",
    estadoAgente ? "is-agente-destaque" : "",
    estadoAgente?.modo === "comentando" ? "is-agente-comentando" : "",
    estadoAgente?.modo === "editando" ? "is-agente-editando" : "",
    estadoAgente?.modo === "movendo" ? "is-agente-movendo" : "",
    estadoAgente?.modo === "trabalhando" ? "is-agente-trabalhando" : "",
    estadoAgente?.modo === "concluido" ? "is-agente-concluido" : "",
    estadoAgente?.modo === "destaque" ? "is-agente-lendo" : "",
    estadoAgente?.intensidade === "leve" ? "is-agente-leve" : "",
    chatIaTrabalhando ? "is-chat-ia-trabalhando" : "",
    efeitos.checklist ? "is-efeito-checklist" : "",
    efeitos.comentario ? "is-efeito-comentario" : "",
  ]
    .filter(Boolean)
    .join(" ");

  // Preparação dos badges na ordem exata de `card-component.ts`
  const temJira = Boolean(ticket?.jira);
  const temDescricao = Boolean(
    ticket?.description && ticket.description.trim().length > 0 && config.exibirBadgeDescricao,
  );
  const prazo = ticket?.dates?.due;
  const statusPrazo = prazo ? situacaoPrazo(prazo, concluido) : "none";
  const textoPrazo = prazo ? formatarDataCurta(prazo) : "";
  const rotuloPrazo = prazo ? rotuloSituacaoPrazo(statusPrazo) : "";

  const totalChecklist = ticket?.checklists?.length ?? 0;
  const feitosChecklist = ticket?.checklists?.filter((item) => item.completed).length ?? 0;

  const camposExibidos = useMemo(() => {
    if (!ticket?.customFields || config.camposPersonalizados.length === 0) return [];
    const itens: Array<{ id: string; texto: string }> = [];
    for (const campo of config.camposPersonalizados) {
      if (!campo.showBadge) continue;
      const val = ticket.customFields[campo.id];
      if (val !== undefined && val !== null && val !== "" && val !== false) {
        itens.push({ id: campo.id, texto: `${campo.name}: ${formatarValorCampo(val)}` });
      }
    }
    return itens;
  }, [config.camposPersonalizados, ticket?.customFields]);

  const qtdComentarios = ticket?.comments?.length ?? 0;
  const qtdAnexos = ticket?.attachments?.length ?? 0;
  const qtdLinks = ticket?.links?.length ?? 0;
  const qtdKanbans = ticket?.kanbans?.length ?? 0;
  const qtdLogs = ticket?.logs?.length ?? 0;
  const qtdSkills = ticket?.skills?.length ?? 0;
  const membros = ticket?.members ?? [];
  const assignee = ticket?.assignee?.trim() || "";

  // AIE-48: efeitos pontuais quando a IA marca um item do checklist ou comenta no ticket.
  const snapshotRef = useRef<SnapshotCard>({
    feitos: feitosChecklist,
    comentarios: qtdComentarios,
    coluna: nomeColuna,
  });
  const iaAgindoRef = useRef(false);
  iaAgindoRef.current = Boolean(estadoAgente) && animacoesKanbanAtivas !== false;
  const timerEfeitoRef = useRef<number | undefined>(undefined);
  useEffect(() => {
    const atual: SnapshotCard = {
      feitos: feitosChecklist,
      comentarios: qtdComentarios,
      coluna: nomeColuna,
    };
    const marcas = detectarEfeitosCard(snapshotRef.current, atual);
    snapshotRef.current = atual;
    if (!iaAgindoRef.current || !temEfeito(marcas)) return;
    window.clearTimeout(timerEfeitoRef.current);
    setEfeitos(marcas);
    timerEfeitoRef.current = window.setTimeout(() => setEfeitos(EFEITOS_NENHUM), DURACAO_EFEITO_CARD_MS);
  }, [feitosChecklist, qtdComentarios, nomeColuna]);
  useEffect(() => () => window.clearTimeout(timerEfeitoRef.current), []);

  const temBadges = ticket
    ? temJira ||
      temDescricao ||
      Boolean(prazo) ||
      totalChecklist > 0 ||
      camposExibidos.length > 0 ||
      qtdComentarios > 0 ||
      qtdAnexos > 0 ||
      qtdLinks > 0 ||
      qtdKanbans > 0 ||
      qtdLogs > 0 ||
      qtdSkills > 0 ||
      membros.length > 0 ||
      Boolean(assignee)
    : !card.isTicket;

  return (
    <>
      <div
        className={classesCard}
        style={
          estadoAgente
            ? ({ "--kanban-agente-cor": corCssDoAgente(estadoAgente.agente) } as CSSProperties)
            : undefined
        }
        draggable={editavel}
        tabIndex={0}
        role="button"
        aria-keyshortcuts={editavel && todasColunas.length > 1 ? "Alt+ArrowLeft Alt+ArrowRight" : undefined}
        data-card-id={card.id}
        data-card-index={indiceCard}
        data-column-name={nomeColuna}
        onDragStart={aoDragStart}
        onDragEnd={aoDragEnd}
        onClick={(e) => {
          e.stopPropagation();
          abrirCardSeTicket();
        }}
        onKeyDown={(e) => {
          if (e.target !== e.currentTarget) return;
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            abrirCardSeTicket();
            return;
          }
          if (editavel && e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
            e.preventDefault();
            e.stopPropagation();
            const idxAtual = todasColunas.indexOf(nomeColuna);
            const idxDestino = e.key === "ArrowLeft" ? idxAtual - 1 : idxAtual + 1;
            if (idxAtual >= 0 && idxDestino >= 0 && idxDestino < todasColunas.length) {
              void aoMoverParaColuna(todasColunas[idxDestino], { viaTeclado: true });
            }
          }
        }}
        onContextMenu={abrirMenuContexto}
      >
        {ticket?.coverColor && (
          <div
            className="ai-kanban-card-cover"
            style={{ "--kanban-cover-color": ticket.coverColor } as CSSProperties}
          />
        )}

        {estadoAgente?.rotulo && (
          <div
            className={`ai-kanban-card-agent-chip is-${estadoAgente.modo}`}
            role="status"
            aria-live="polite"
          >
            <AgentBadge agente={estadoAgente.agente} tamanho={16} decorativo />
            {estadoAgente.modo === "concluido" ? (
              <Check
                className="ai-kanban-card-agent-chip-check"
                size={12}
                strokeWidth={1.75}
                aria-hidden
              />
            ) : (
              <span className="ai-kanban-card-agent-chip-pulso" aria-hidden />
            )}
            <span>{estadoAgente.rotulo}</span>
            {estadoAgente.modo === "trabalhando" && (
              <span className="ai-kanban-agent-dots" aria-hidden>
                <span />
                <span />
                <span />
              </span>
            )}
          </div>
        )}

        {chatIaTrabalhando && (
          <div
            className={`ai-kanban-card-chat-ia${animacoesKanbanAtivas !== false ? " is-animado" : ""}`}
            role="status"
            aria-live="polite"
            title="A IA do chat está respondendo uma pergunta deste ticket"
          >
            <span className="ai-kanban-card-chat-ia-halo" aria-hidden>
              <Sparkles size={10} strokeWidth={1.75} />
            </span>
            <span>IA respondendo</span>
          </div>
        )}

        {(chaveCard || editavel) && (
          <div className="ai-kanban-card-top">
            {chaveCard && <span className="ai-kanban-card-key">{chaveCard}</span>}
            {editavel && (
              <div className="ai-kanban-card-top-actions">
                {card.isTicket && (
                  <button
                    type="button"
                    className={`ai-kanban-card-check ${concluido ? "is-checked" : ""}`}
                    aria-label={concluido ? "Marcar como não concluído" : "Marcar como concluído"}
                    aria-pressed={concluido}
                    title={concluido ? "Marcar como não concluído" : "Marcar como concluído"}
                    draggable={false}
                    onClick={(e) => {
                      e.stopPropagation();
                      void alternarConclusao();
                    }}
                    onKeyDown={(e) => e.stopPropagation()}
                  >
                    {concluido && <Check size={11} strokeWidth={1.75} aria-hidden />}
                  </button>
                )}

                {card.isTicket && colunaConcluida && (
                  <button
                    type="button"
                    className="ai-kanban-card-archive-btn"
                    aria-label="Arquivar ticket"
                    title="Arquivar ticket"
                    draggable={false}
                    onClick={(e) => {
                      e.stopPropagation();
                      void arquivarCard();
                    }}
                    onKeyDown={(e) => e.stopPropagation()}
                  >
                    <Archive size={14} strokeWidth={1.75} aria-hidden />
                  </button>
                )}

                <button
                  ref={menuBtnRef}
                  type="button"
                  className="ai-kanban-card-menu-btn"
                  aria-label="Ações do card"
                  title="Ações do card"
                  draggable={false}
                  onClick={abrirMenuPorBotao}
                  onKeyDown={(e) => e.stopPropagation()}
                >
                  <MoreHorizontal size={14} strokeWidth={1.75} aria-hidden />
                </button>
              </div>
            )}
          </div>
        )}

        <div className="ai-kanban-card-title">{tituloExibido}</div>

        {ticket && ticket.labels.length > 0 && (
          <div className="ai-kanban-card-labels">
            {ticket.labels.map((etiqueta) => {
              const cor = config.coresEtiquetas[etiqueta] || "var(--accent)";
              return (
                <span
                  key={etiqueta}
                  className="ai-kanban-card-label"
                  style={{ "--cor-etiqueta": cor } as CSSProperties}
                >
                  {etiqueta}
                </span>
              );
            })}
          </div>
        )}

        <div className={`ai-kanban-card-badges ${temBadges ? "" : "is-empty"}`}>
          {ticket ? (
            <>
              {temJira && (
                <span
                  className="ai-kanban-card-badge ai-kanban-card-jira-chip"
                  title="Status no Jira"
                >
                  {ticket.jira?.status ? `Jira: ${ticket.jira.status}` : "Jira"}
                </span>
              )}

              {temDescricao && (
                <span className="ai-kanban-card-badge" title="Este card tem descrição">
                  <AlignLeft size={13} strokeWidth={1.75} aria-hidden />
                </span>
              )}

              {prazo && (
                <span
                  className={[
                    "ai-kanban-card-badge",
                    statusPrazo === "complete"
                      ? "due-completed"
                      : statusPrazo === "overdue"
                        ? "due-overdue"
                        : statusPrazo === "today" || statusPrazo === "tomorrow"
                          ? "due-soon"
                          : "",
                  ]
                    .filter(Boolean)
                    .join(" ")}
                  title={
                    rotuloPrazo ? `Prazo: ${textoPrazo} (${rotuloPrazo})` : `Prazo: ${textoPrazo}`
                  }
                >
                  <Clock size={13} strokeWidth={1.75} aria-hidden />
                  <span>{textoPrazo}</span>
                </span>
              )}

              {totalChecklist > 0 && (
                <span
                  data-badge="checklist"
                  className={`ai-kanban-card-badge ${feitosChecklist === totalChecklist ? "checklist-done" : ""}`}
                  title={`Checklist: ${feitosChecklist} de ${totalChecklist} concluídos`}
                >
                  <CheckSquare size={13} strokeWidth={1.75} aria-hidden />
                  <span>{`${feitosChecklist}/${totalChecklist}`}</span>
                </span>
              )}

              {camposExibidos.map((campo) => (
                <span key={campo.id} className="ai-kanban-card-badge ai-kanban-card-custom-badge">
                  {campo.texto}
                </span>
              ))}

              {qtdComentarios > 0 && (
                <span
                  data-badge="comentarios"
                  className="ai-kanban-card-badge"
                  title={pluralizar(qtdComentarios, "comentário", "comentários")}
                >
                  <MessageSquare size={13} strokeWidth={1.75} aria-hidden />
                  <span>{qtdComentarios}</span>
                </span>
              )}

              {qtdAnexos > 0 && (
                <span
                  className="ai-kanban-card-badge"
                  title={pluralizar(qtdAnexos, "anexo", "anexos")}
                >
                  <Paperclip size={13} strokeWidth={1.75} aria-hidden />
                  <span>{qtdAnexos}</span>
                </span>
              )}

              {qtdLinks > 0 && (
                <span
                  className="ai-kanban-card-badge"
                  title={pluralizar(qtdLinks, "link", "links")}
                >
                  <LinkIcon size={13} strokeWidth={1.75} aria-hidden />
                  <span>{qtdLinks}</span>
                </span>
              )}

              {qtdKanbans > 0 && (
                <span
                  className="ai-kanban-card-badge"
                  title={pluralizar(qtdKanbans, "Kanban vinculado", "Kanbans vinculados")}
                >
                  <SquareKanban size={13} strokeWidth={1.75} aria-hidden />
                  <span>{qtdKanbans}</span>
                </span>
              )}

              {qtdLogs > 0 && (
                <span
                  className="ai-kanban-card-badge"
                  title={pluralizar(qtdLogs, "log vinculado", "logs vinculados")}
                >
                  <ScrollText size={13} strokeWidth={1.75} aria-hidden />
                  <span>{qtdLogs}</span>
                </span>
              )}

              {qtdSkills > 0 && (
                <span
                  className="ai-kanban-card-badge ai-kanban-card-skills-badge"
                  title={pluralizar(qtdSkills, "skill ativada", "skills ativadas")}
                >
                  <Puzzle size={13} strokeWidth={1.75} aria-hidden />
                  <span>{qtdSkills}</span>
                </span>
              )}

              {(assignee || membros.length > 0) && (
                <div className="ai-kanban-card-people">
                  {assignee && (
                    <span
                      className="ai-kanban-card-assignee"
                      title={`Agente responsável: ${nomeExibicaoAgente(assignee)}`}
                    >
                      <AgentBadge agente={assignee} tamanho={16} decorativo />
                      <span>{nomeExibicaoAgente(assignee)}</span>
                    </span>
                  )}
                  {membros.length > 0 && (
                    <div className="ai-kanban-card-members">
                      {membros.slice(0, MAX_AVATARES).map((membro) => (
                        <div
                          key={membro}
                          className="ai-kanban-member-avatar"
                          style={{ "--kanban-avatar-color": corDoAvatar(membro) } as CSSProperties}
                          title={membro}
                        >
                          {iniciaisDoNome(membro)}
                        </div>
                      ))}
                      {membros.length > MAX_AVATARES && (
                        <div
                          className="ai-kanban-member-avatar is-more"
                          title={membros.slice(MAX_AVATARES).join(", ")}
                        >
                          {`+${membros.length - MAX_AVATARES}`}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              )}
            </>
          ) : (
            !card.isTicket && (
              <span
                className="ai-kanban-legacy-pill"
                title="Use o menu do card para convertê-lo em ticket com nota própria"
              >
                Card simples
              </span>
            )
          )}
        </div>
      </div>

      {editavel && (
        <Menu
          aberto={menuAberto}
          ancora={ancoraMenu}
          posicao={posicaoMenu}
          itens={itensMenu}
          rotuloAcessivel={`Ações do card ${tituloExibido}`}
          aoFechar={() => setMenuAberto(false)}
        />
      )}
    </>
  );
}
