import {
  Fragment,
  useEffect,
  useMemo,
  useRef,
  useState,
  type DragEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  CloudDownload,
  Link as LinkIcon,
  MoreHorizontal,
  Pencil,
  Plus,
  SquareKanban,
  Trash2,
  X,
} from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { nomeDaNota } from "../../../casca/modulos";
import { avisar } from "../../comum/avisos";
import { Menu, type ItemMenu } from "../../comum/Menu";
import { confirmar } from "../../comum/Modal";
import { colunaConcluidaComHistorico } from "../acoesKanban";
import {
  kanbanCriarColuna,
  kanbanCriarTicket,
  kanbanExcluirColuna,
  kanbanLinkDaColuna,
  kanbanRenomearColuna,
  type Card,
  kanbanModelosPromptAgente,
  type Coluna,
} from "../apiKanban";
import { montarPromptColuna } from "../agentesKanban";
import { BotaoAgents } from "../BotaoAgents";
import { AgentBadge } from "../../../componentes/AgentBadge";
import { useKanban } from "../ContextoKanban";
import { corCssDoAgente } from "../identidadeAgente";
import {
  calcularPassoAutoScroll,
  calcularSolturaNaColuna,
  indiceDestinoDeColuna,
} from "./arrastar";
import { BarraRolagem } from "./BarraRolagem";
import { normalizarTexto } from "./filtroBoard";
import { ModalEscolherQuadro } from "./ModalEscolherQuadro";

export type StatusVisualColuna = "backlog" | "andamento" | "revisao" | "concluido";

/** Classifica o status visual da coluna pelo marcador `done` ou pelo nome normalizado. */
export function statusVisualDaColuna(
  coluna: Pick<Coluna, "name" | "done">,
): StatusVisualColuna {
  if (coluna.done) return "concluido";
  const nome = normalizarTexto(coluna.name).trim();
  if (/(conclu|done|fechad|pront|finaliz|entreg)/.test(nome)) return "concluido";
  if (/(revis|review|homolog|valid|teste|\bqa\b|aprov)/.test(nome)) return "revisao";
  if (/(andamento|progresso|doing|progress|desenvolv|fazendo|execu|ativ)/.test(nome)) {
    return "andamento";
  }
  return "backlog";
}

export interface EstadoArrastoCard {
  colunaOrigem: string;
  indiceCard: number;
  idCard: string;
}

export interface EstadoArrastoColuna {
  indiceOrigem: number;
}

export interface PropsColunaKanban {
  coluna: Coluna;
  indiceColuna: number;
  filtrando: boolean;
  cardsVisiveis: ReadonlySet<string>;
  composerAberto: boolean;
  aoMudarComposer: (nomeColuna: string, aberto: boolean) => void;
  arrastoCard: EstadoArrastoCard | null;
  arrastoColuna: EstadoArrastoColuna | null;
  aoIniciarArrastoColuna: (indice: number) => void;
  aoEncerrarArrastoColuna: () => void;
  aoMoverColuna: (indiceOrigem: number, indiceDestino: number) => Promise<void>;
  aoMoverCard: (
    colunaOrigem: string,
    indiceOrigem: number,
    idCard: string,
    colunaDestino: string,
    indiceDestino: number,
  ) => Promise<void>;
  aoRolarListaParaFim: (nomeColuna: string) => void;
  registrarListaRef: (nomeColuna: string, el: HTMLDivElement | null) => void;
  renderizarCard: (card: Card, indice: number) => ReactNode;
}

/** Coluna do quadro Kanban com cabeçalho arrastável, edição inline, menu "..." e rodapé. */
export function ColunaKanban({
  coluna,
  indiceColuna,
  filtrando,
  cardsVisiveis,
  composerAberto,
  aoMudarComposer,
  arrastoCard,
  arrastoColuna,
  aoIniciarArrastoColuna,
  aoEncerrarArrastoColuna,
  aoMoverColuna,
  aoMoverCard,
  aoRolarListaParaFim,
  registrarListaRef,
  renderizarCard,
}: PropsColunaKanban) {
  const {
    quadro,
    editavel,
    caminho,
    aplicarQuadro,
    abrirImportarJira,
    colunaAgenteAtiva,
    aoAcionarAgenteColuna,
  } = useKanban();

  const [renomeando, setRenomeando] = useState(false);
  const [novoNome, setNovoNome] = useState(coluna.name);
  const [menuAberto, setMenuAberto] = useState(false);
  const [modalKanbanAberto, setModalKanbanAberto] = useState(false);
  const [textoComposer, setTextoComposer] = useState("");
  const [adicionando, setAdicionando] = useState(false);

  const [indicadorColuna, setIndicadorColuna] = useState<"antes" | "depois" | null>(null);
  const [colArrastando, setColArrastando] = useState(false);
  const [posicaoPlaceholder, setPosicaoPlaceholder] = useState<number | null>(null);

  const laneRef = useRef<HTMLDivElement>(null);
  const colRef = useRef<HTMLDivElement>(null);
  const listaRef = useRef<HTMLDivElement>(null);
  const inputRenomearRef = useRef<HTMLInputElement>(null);
  const menuBtnRef = useRef<HTMLButtonElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const addBtnRef = useRef<HTMLButtonElement>(null);
  const finalizadoRef = useRef(false);

  useEffect(() => {
    registrarListaRef(coluna.name, listaRef.current);
    return () => registrarListaRef(coluna.name, null);
  }, [coluna.name, registrarListaRef]);

  useEffect(() => {
    if (!renomeando) return;
    finalizadoRef.current = false;
    const t = window.setTimeout(() => {
      inputRenomearRef.current?.focus();
      inputRenomearRef.current?.select();
    }, 0);
    return () => window.clearTimeout(t);
  }, [renomeando]);

  useEffect(() => {
    if (!composerAberto) return;
    const t = window.setTimeout(() => {
      textareaRef.current?.focus();
      textareaRef.current?.scrollIntoView({ block: "nearest" });
    }, 0);
    return () => window.clearTimeout(t);
  }, [composerAberto]);

  // Limpa visuais de arraste quando um drag termina fora desta lane
  useEffect(() => {
    if (!arrastoCard) setPosicaoPlaceholder(null);
  }, [arrastoCard]);

  useEffect(() => {
    if (!arrastoColuna) {
      setIndicadorColuna(null);
      setColArrastando(false);
    }
  }, [arrastoColuna]);

  function iniciarRenomear() {
    if (!editavel) return;
    setNovoNome(coluna.name);
    setRenomeando(true);
  }

  async function finalizarRenomear(salvar: boolean) {
    if (finalizadoRef.current) return;
    finalizadoRef.current = true;
    const limpo = novoNome.trim();
    setRenomeando(false);
    if (!salvar || !limpo || limpo === coluna.name) return;
    try {
      if (composerAberto) aoMudarComposer(limpo, true);
      const atualizado = await kanbanRenomearColuna(caminho, coluna.name, limpo);
      aplicarQuadro(atualizado);
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function alternarConcluida() {
    try {
      const atualizado = await colunaConcluidaComHistorico(caminho, coluna.name, !coluna.done);
      aplicarQuadro(atualizado);
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function copiarLinkColuna() {
    try {
      const link = await kanbanLinkDaColuna(caminho, coluna.name);
      await navigator.clipboard.writeText(link);
      avisar("Link copiado", { tipo: "sucesso" });
    } catch {
      avisar("Não foi possível copiar o link.", { tipo: "erro" });
    }
  }

  async function excluirColuna() {
    const qtd = coluna.cards.length;
    const texto =
      qtd === 0
        ? `Excluir a lista "${coluna.name}"?`
        : qtd === 1
          ? `Excluir a lista "${coluna.name}"? O card dentro dela sai do quadro.`
          : `Excluir a lista "${coluna.name}"? Os ${qtd} cards dentro dela saem do quadro.`;

    const ok = await confirmar({
      titulo: "Excluir lista",
      texto,
      rotuloConfirmar: "Excluir",
      perigo: true,
    });
    if (!ok) return;

    try {
      if (composerAberto) aoMudarComposer(coluna.name, false);
      const atualizado = await kanbanExcluirColuna(caminho, coluna.name);
      aplicarQuadro(atualizado);
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function adicionarCard() {
    const titulo = textoComposer.trim();
    if (!titulo || adicionando || !editavel) return;
    setAdicionando(true);
    setTextoComposer("");
    try {
      const res = await kanbanCriarTicket(caminho, coluna.name, titulo, null);
      aoMudarComposer(coluna.name, true);
      aoRolarListaParaFim(coluna.name);
      aplicarQuadro(res.board);
    } catch (err) {
      setTextoComposer(titulo);
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, {
        tipo: "erro",
        duracaoMs: 10000,
      });
    } finally {
      setAdicionando(false);
    }
  }

  function fecharComposer() {
    aoMudarComposer(coluna.name, false);
    setTextoComposer("");
    window.setTimeout(() => addBtnRef.current?.focus(), 0);
  }

  function calcularSolturaCard(clientY: number): { indiceBruto: number; posicaoVisual: number } {
    const lista = listaRef.current;
    if (!lista) return { indiceBruto: coluna.cards.length, posicaoVisual: 0 };
    const cardEls = Array.from(
      lista.querySelectorAll<HTMLElement>(".ai-kanban-card:not(.is-dragging):not(.is-filtered-out)"),
    );
    const pontosMedios = cardEls.map((el) => {
      const rect = el.getBoundingClientRect();
      return rect.top + rect.height / 2;
    });
    const indicesReais = cardEls.map((el, i) => Number(el.dataset.cardIndex ?? i));
    return calcularSolturaNaColuna(pontosMedios, indicesReais, coluna.cards.length, clientY);
  }

  function calcularDestinoColuna(clientX: number, origem: number): { para: number; depois: boolean } {
    const rect = laneRef.current?.getBoundingClientRect();
    const depois = rect ? clientX > rect.left + rect.width / 2 : false;
    const soltura = indiceColuna + (depois ? 1 : 0);
    return { para: indiceDestinoDeColuna(origem, soltura), depois };
  }

  function aoDragStartCabecalho(e: DragEvent<HTMLDivElement>) {
    if (!editavel || arrastoCard || renomeando) {
      e.preventDefault();
      return;
    }
    e.stopPropagation();
    aoIniciarArrastoColuna(indiceColuna);
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("text/plain", coluna.name);
    if (colRef.current) {
      e.dataTransfer.setDragImage(colRef.current, 16, 16);
    }
    window.requestAnimationFrame(() => setColArrastando(true));
  }

  function aoDragEndCabecalho() {
    setColArrastando(false);
    aoEncerrarArrastoColuna();
  }

  function aoDragOverLane(e: DragEvent<HTMLDivElement>) {
    if (!editavel) return;
    if (arrastoColuna) {
      e.preventDefault();
      e.stopPropagation();
      e.dataTransfer.dropEffect = "move";
      const { para, depois } = calcularDestinoColuna(e.clientX, arrastoColuna.indiceOrigem);
      const significativo = para !== arrastoColuna.indiceOrigem;
      setIndicadorColuna(significativo ? (depois ? "depois" : "antes") : null);
      return;
    }

    if (!arrastoCard) return;
    e.preventDefault();
    e.stopPropagation();
    e.dataTransfer.dropEffect = "move";
    const lista = listaRef.current;
    if (lista) {
      const rectLista = lista.getBoundingClientRect();
      const passoY = calcularPassoAutoScroll(e.clientY, rectLista.top, rectLista.bottom, 56, 16);
      if (passoY !== 0) {
        lista.scrollTop += passoY;
      }
    }
    const { posicaoVisual } = calcularSolturaCard(e.clientY);
    setPosicaoPlaceholder(posicaoVisual);
  }

  function aoDragLeaveLane(e: DragEvent<HTMLDivElement>) {
    const relacionado = e.relatedTarget as Node | null;
    if (!relacionado || !laneRef.current?.contains(relacionado)) {
      setPosicaoPlaceholder(null);
      setIndicadorColuna(null);
    }
  }

  function aoDropLane(e: DragEvent<HTMLDivElement>) {
    if (!editavel) return;
    if (arrastoColuna) {
      e.preventDefault();
      e.stopPropagation();
      const origem = arrastoColuna.indiceOrigem;
      const { para } = calcularDestinoColuna(e.clientX, origem);
      setIndicadorColuna(null);
      aoEncerrarArrastoColuna();
      if (para !== origem) {
        void aoMoverColuna(origem, para);
      }
      return;
    }

    if (!arrastoCard) return;
    e.preventDefault();
    e.stopPropagation();
    const { indiceBruto } = calcularSolturaCard(e.clientY);
    setPosicaoPlaceholder(null);
    void aoMoverCard(
      arrastoCard.colunaOrigem,
      arrastoCard.indiceCard,
      arrastoCard.idCard,
      coluna.name,
      indiceBruto,
    );
  }

  const primeiraColuna = indiceColuna <= 0;
  const ultimaColuna = indiceColuna >= quadro.columns.length - 1;

  const itensMenu = useMemo<ItemMenu[]>(
    () => [
      {
        id: "add-card",
        rotulo: "Adicionar card",
        icone: Plus,
        aoClicar: () => aoMudarComposer(coluna.name, true),
      },
      {
        id: "add-jira",
        rotulo: "Adicionar ticket do Jira",
        icone: CloudDownload,
        aoClicar: () => abrirImportarJira(coluna.name),
      },
      {
        id: "add-kanban",
        rotulo: "Criar card a partir de outro Kanban",
        icone: SquareKanban,
        aoClicar: () => setModalKanbanAberto(true),
      },
      {
        id: "renomear",
        rotulo: "Renomear lista",
        icone: Pencil,
        aoClicar: iniciarRenomear,
      },
      {
        id: "mover-esquerda",
        rotulo: "Mover coluna para esquerda",
        icone: ArrowLeft,
        desabilitado: primeiraColuna,
        aoClicar: () => {
          if (!primeiraColuna) void aoMoverColuna(indiceColuna, indiceColuna - 1);
        },
      },
      {
        id: "mover-direita",
        rotulo: "Mover coluna para direita",
        icone: ArrowRight,
        desabilitado: ultimaColuna,
        aoClicar: () => {
          if (!ultimaColuna) void aoMoverColuna(indiceColuna, indiceColuna + 1);
        },
      },
      {
        id: "copiar-link",
        rotulo: "Copiar link da coluna",
        icone: LinkIcon,
        aoClicar: () => void copiarLinkColuna(),
      },
      {
        id: "concluida",
        rotulo: "Coluna de conclusão",
        icone: CheckCircle2,
        marcado: Boolean(coluna.done),
        aoClicar: () => void alternarConcluida(),
      },
      { tipo: "separador", id: "sep-excluir" },
      {
        id: "excluir",
        rotulo: "Excluir lista",
        icone: Trash2,
        perigo: true,
        aoClicar: () => void excluirColuna(),
      },
    ],
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [
      coluna.name,
      coluna.done,
      caminho,
      composerAberto,
      editavel,
      indiceColuna,
      primeiraColuna,
      ultimaColuna,
      aoMoverColuna,
    ],
  );

  const qtdVisiveis = filtrando
    ? coluna.cards.filter((c) => cardsVisiveis.has(c.id)).length
    : coluna.cards.length;
  const textoBadge = filtrando ? `${qtdVisiveis} de ${coluna.cards.length}` : String(coluna.cards.length);

  const classesLane = ["ai-kanban-column-lane"];
  if (colArrastando) classesLane.push("is-column-dragging");
  if (indicadorColuna === "antes") classesLane.push("is-drop-before");
  if (indicadorColuna === "depois") classesLane.push("is-drop-after");

  const cardEmArraste = posicaoPlaceholder !== null;

  // Índices dos cards visíveis e não arrastados (para posicionar o placeholder exatamente antes do alvo)
  const indicesCardsVisiveis: number[] = [];
  coluna.cards.forEach((card, idx) => {
    const visivel = !filtrando || cardsVisiveis.has(card.id);
    const sendoArrastado = arrastoCard?.idCard === card.id;
    if (visivel && !sendoArrastado) {
      indicesCardsVisiveis.push(idx);
    }
  });

  const indiceAntesDe =
    posicaoPlaceholder !== null && posicaoPlaceholder < indicesCardsVisiveis.length
      ? indicesCardsVisiveis[posicaoPlaceholder]
      : null;

  const agenteColuna =
    colunaAgenteAtiva &&
    colunaAgenteAtiva.coluna.trim().toLowerCase() === coluna.name.trim().toLowerCase()
      ? colunaAgenteAtiva
      : null;

  const statusColuna = statusVisualDaColuna(coluna);

  return (
    <div
      ref={laneRef}
      className={classesLane.join(" ")}
      data-column-name={coluna.name}
      data-column-index={indiceColuna}
      onDragOver={aoDragOverLane}
      onDragLeave={aoDragLeaveLane}
      onDrop={aoDropLane}
    >
      <div
        ref={colRef}
        className={`ai-kanban-column ${cardEmArraste ? "is-drag-over" : ""} ${agenteColuna ? "is-agente-ativo" : ""}`}
        style={
          agenteColuna
            ? ({ "--kanban-agente-cor": corCssDoAgente(agenteColuna.agente) } as React.CSSProperties)
            : undefined
        }
        data-status={statusColuna}
        data-column-name={coluna.name}
        data-column-index={indiceColuna}
      >
        <div
          className="ai-kanban-column-header"
          draggable={editavel && !renomeando}
          onDragStart={aoDragStartCabecalho}
          onDragEnd={aoDragEndCabecalho}
        >
          <div className="ai-kanban-column-title-wrap">
            <span className="ai-kanban-column-dot" data-status={statusColuna} aria-hidden />
            {renomeando && editavel ? (
              <input
                ref={inputRenomearRef}
                type="text"
                className="ai-kanban-column-title-input"
                aria-label="Renomear lista"
                value={novoNome}
                onChange={(e) => setNovoNome(e.target.value)}
                onBlur={() => void finalizarRenomear(true)}
                onKeyDown={(e: KeyboardEvent<HTMLInputElement>) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    void finalizarRenomear(true);
                  } else if (e.key === "Escape") {
                    e.preventDefault();
                    e.stopPropagation();
                    void finalizarRenomear(false);
                  }
                }}
              />
            ) : (
              <span
                className="ai-kanban-column-title"
                role={editavel ? "button" : undefined}
                tabIndex={editavel ? 0 : undefined}
                title={editavel ? "Clique para renomear. Arraste o cabeçalho para mover a lista." : undefined}
                onClick={editavel ? iniciarRenomear : undefined}
                onKeyDown={
                  editavel
                    ? (e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          iniciarRenomear();
                        }
                      }
                    : undefined
                }
              >
                {coluna.name}
              </span>
            )}
            <span className="ai-kanban-column-badge" data-total={coluna.cards.length}>
              {textoBadge}
            </span>
            {coluna.done && (
              <span
                className="ai-kanban-column-done-icon"
                role="img"
                aria-label="Coluna de conclusão: os tickets daqui podem ser arquivados"
                title="Coluna de conclusão: os tickets daqui podem ser arquivados"
              >
                <CheckCircle2 size={13} strokeWidth={1.75} aria-hidden />
              </span>
            )}
          </div>

          <div className="ai-kanban-column-header-actions">
            <BotaoAgents
              variante="coluna"
              rotuloAcessivel={`Enviar coluna ${coluna.name} para Agents`}
              tituloTooltip="Enviar coluna para Agents"
              aoDisparar={(agenteId) => aoAcionarAgenteColuna?.(coluna.name, agenteId)}
              obterPrompt={async () =>
                montarPromptColuna(
                  {
                    nomeColuna: coluna.name,
                    tituloQuadro: quadro.title.trim() || nomeDaNota(caminho),
                    caminhoQuadro: quadro.filePath || caminho,
                  },
                  await kanbanModelosPromptAgente(),
                )
              }
            />

            {editavel && (
              <button
                ref={menuBtnRef}
                type="button"
                className="ai-kanban-column-menu-btn"
                aria-label="Ações da lista"
                title="Ações da lista"
                aria-expanded={menuAberto}
                aria-haspopup="menu"
                onClick={(e) => {
                  e.stopPropagation();
                  setMenuAberto((v) => !v);
                }}
              >
                <MoreHorizontal size={16} strokeWidth={1.75} aria-hidden />
              </button>
            )}
          </div>
        </div>

        {agenteColuna && (
          <div className="ai-kanban-column-agent-banner" role="status" aria-live="polite">
            <AgentBadge agente={agenteColuna.agente} tamanho={16} decorativo />
            <span className="ai-kanban-column-agent-texto">{agenteColuna.rotulo}</span>
            <span className="ai-kanban-agent-dots" aria-hidden>
              <span />
              <span />
              <span />
            </span>
          </div>
        )}

        <div className="ai-kanban-cards-area">
          <div
            ref={listaRef}
            className={`ai-kanban-cards-list ${cardEmArraste ? "is-drag-over" : ""}`}
            data-column-name={coluna.name}
          >
            {coluna.cards.length === 0 && !cardEmArraste && (
              <div className="ai-kanban-empty-hint">
                Nenhum card ainda. Arraste um card para cá ou adicione um.
              </div>
            )}

            {coluna.cards.map((card, idx) => (
              <Fragment key={card.id}>
                {indiceAntesDe === idx && <div className="ai-kanban-drop-placeholder" />}
                {renderizarCard(card, idx)}
              </Fragment>
            ))}

            {cardEmArraste && indiceAntesDe === null && (
              <div className="ai-kanban-drop-placeholder" />
            )}
          </div>
          <BarraRolagem alvoRef={listaRef} eixo="y" />
        </div>

        {editavel && (
          <div className="ai-kanban-column-footer">
            <div className={`ai-kanban-footer-row ${composerAberto ? "is-hidden" : ""}`}>
              <button
                ref={addBtnRef}
                type="button"
                className="ai-kanban-add-card-btn"
                onClick={(e) => {
                  e.stopPropagation();
                  aoMudarComposer(coluna.name, true);
                }}
              >
                <Plus size={14} strokeWidth={1.75} aria-hidden />
                <span>Adicionar card</span>
              </button>

              <div className="ai-kanban-footer-secondary">
                <button
                  type="button"
                  className="ai-kanban-footer-action-btn ai-kanban-add-jira-btn"
                  aria-label="Importar do Jira"
                  title="Importar do Jira"
                  onClick={(e) => {
                    e.stopPropagation();
                    abrirImportarJira(coluna.name);
                  }}
                >
                  <CloudDownload size={14} strokeWidth={1.75} aria-hidden />
                </button>

                <button
                  type="button"
                  className="ai-kanban-footer-action-btn ai-kanban-add-jira-btn ai-kanban-add-kanban-btn"
                  aria-label="Copiar de outro Kanban"
                  title="Copiar de outro Kanban"
                  onClick={(e) => {
                    e.stopPropagation();
                    setModalKanbanAberto(true);
                  }}
                >
                  <SquareKanban size={14} strokeWidth={1.75} aria-hidden />
                </button>
              </div>
            </div>

            <div className={`ai-kanban-composer ${composerAberto ? "" : "is-hidden"}`}>
              <textarea
                ref={textareaRef}
                className="ai-kanban-composer-input"
                placeholder="Digite um título ou cole um link"
                aria-label="Digite um título ou cole um link"
                value={textoComposer}
                onChange={(e) => setTextoComposer(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                    e.preventDefault();
                    void adicionarCard();
                  } else if (e.key === "Escape") {
                    e.preventDefault();
                    e.stopPropagation();
                    fecharComposer();
                  }
                }}
              />
              <div className="ai-kanban-composer-actions">
                <button
                  type="button"
                  className="ai-kanban-btn-primary"
                  disabled={adicionando}
                  onClick={(e) => {
                    e.stopPropagation();
                    void adicionarCard();
                  }}
                >
                  Adicionar card
                </button>
                <button
                  type="button"
                  className="ai-kanban-btn-icon-cancel"
                  aria-label="Fechar (Esc)"
                  title="Fechar (Esc)"
                  onClick={(e) => {
                    e.stopPropagation();
                    fecharComposer();
                  }}
                >
                  <X size={16} strokeWidth={1.75} aria-hidden />
                </button>
              </div>
            </div>
          </div>
        )}
      </div>

      {editavel && (
        <Menu
          aberto={menuAberto}
          ancora={menuBtnRef.current}
          itens={itensMenu}
          rotuloAcessivel={`Ações da lista ${coluna.name}`}
          aoFechar={() => setMenuAberto(false)}
        />
      )}

      {modalKanbanAberto && (
        <ModalEscolherQuadro
          coluna={coluna.name}
          aoCriado={() => aoRolarListaParaFim(coluna.name)}
          aoFechar={() => setModalKanbanAberto(false)}
        />
      )}
    </div>
  );
}

export interface PropsAdicionarColuna {
  aberto: boolean;
  aoMudarAberto: (aberto: boolean) => void;
  arrastoColuna: EstadoArrastoColuna | null;
  totalColunas: number;
  aoEncerrarArrastoColuna: () => void;
  aoMoverColuna: (indiceOrigem: number, indiceDestino: number) => Promise<void>;
}

/** Botão e compositor inline "Adicionar outra lista" à direita das colunas (também recebe drop de coluna). */
export function BotaoAdicionarColuna({
  aberto,
  aoMudarAberto,
  arrastoColuna,
  totalColunas,
  aoEncerrarArrastoColuna,
  aoMoverColuna,
}: PropsAdicionarColuna) {
  const { editavel, caminho, aplicarQuadro } = useKanban();
  const [titulo, setTitulo] = useState("");
  const [adicionando, setAdicionando] = useState(false);
  const [alvoDrop, setAlvoDrop] = useState(false);

  const wrapRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const btnRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!aberto) return;
    const t = window.setTimeout(() => {
      inputRef.current?.focus();
      wrapRef.current?.scrollIntoView({ block: "nearest", inline: "nearest" });
    }, 0);
    return () => window.clearTimeout(t);
  }, [aberto]);

  useEffect(() => {
    if (!arrastoColuna) setAlvoDrop(false);
  }, [arrastoColuna]);

  if (!editavel) return null;

  async function enviar() {
    const nome = titulo.trim();
    if (!nome || adicionando) return;
    setAdicionando(true);
    setTitulo("");
    try {
      const atualizado = await kanbanCriarColuna(caminho, nome);
      aoMudarAberto(true);
      aplicarQuadro(atualizado);
    } catch (err) {
      setTitulo(nome);
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setAdicionando(false);
    }
  }

  function fechar() {
    aoMudarAberto(false);
    setTitulo("");
    window.setTimeout(() => btnRef.current?.focus(), 0);
  }

  return (
    <div
      ref={wrapRef}
      className={`ai-kanban-add-column-wrap ${alvoDrop ? "is-drop-target" : ""}`}
      onDragOver={(e) => {
        if (!arrastoColuna) return;
        e.preventDefault();
        e.stopPropagation();
        e.dataTransfer.dropEffect = "move";
        setAlvoDrop(true);
      }}
      onDragLeave={() => setAlvoDrop(false)}
      onDrop={(e) => {
        if (!arrastoColuna) return;
        e.preventDefault();
        e.stopPropagation();
        setAlvoDrop(false);
        const origem = arrastoColuna.indiceOrigem;
        const ultimo = Math.max(0, totalColunas - 1);
        aoEncerrarArrastoColuna();
        if (origem !== ultimo) {
          void aoMoverColuna(origem, ultimo);
        }
      }}
    >
      <button
        ref={btnRef}
        type="button"
        className={`ai-kanban-add-column-btn ${aberto ? "is-hidden" : ""}`}
        onClick={() => {
          setTitulo("");
          aoMudarAberto(true);
        }}
      >
        <Plus size={16} strokeWidth={1.75} aria-hidden />
        <span>Adicionar outra lista</span>
      </button>

      <div className={`ai-kanban-add-column-composer ${aberto ? "" : "is-hidden"}`}>
        <input
          ref={inputRef}
          type="text"
          className="ai-kanban-add-column-input"
          placeholder="Digite o título da lista"
          aria-label="Digite o título da lista"
          value={titulo}
          onChange={(e) => setTitulo(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void enviar();
            } else if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              fechar();
            }
          }}
        />
        <div className="ai-kanban-composer-actions">
          <button
            type="button"
            className="ai-kanban-btn-primary"
            disabled={adicionando}
            onClick={() => void enviar()}
          >
            Adicionar lista
          </button>
          <button
            type="button"
            className="ai-kanban-btn-icon-cancel"
            aria-label="Fechar (Esc)"
            title="Fechar (Esc)"
            onClick={fechar}
          >
            <X size={16} strokeWidth={1.75} aria-hidden />
          </button>
        </div>
      </div>
    </div>
  );
}
