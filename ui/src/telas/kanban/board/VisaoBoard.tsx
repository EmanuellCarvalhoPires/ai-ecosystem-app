import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { moverCardComHistorico, moverColunaComHistorico } from "../acoesKanban";
import { kanbanListarArquivados } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { indiceDestinoAposRemocao, moverCardNoQuadro } from "../kanban";
import { calcularPassoAutoScroll, colunaMaisProximaPorX } from "./arrastar";
import { BarraRolagem } from "./BarraRolagem";
import { CabecalhoBoard } from "./CabecalhoBoard";
import { CardKanban } from "./CardKanban";
import {
  BotaoAdicionarColuna,
  ColunaKanban,
  type EstadoArrastoCard,
  type EstadoArrastoColuna,
} from "./ColunaKanban";
import {
  cardPassaNoFiltro,
  criarFiltroVazio,
  estaFiltrando,
  type FiltroBoard,
  type FiltroPrazo,
} from "./filtroBoard";
import { ModalArquivados } from "./ModalArquivados";

function alternarNoConjunto<T>(conjunto: ReadonlySet<T>, valor: T): Set<T> {
  const proximo = new Set(conjunto);
  if (proximo.has(valor)) proximo.delete(valor);
  else proximo.add(valor);
  return proximo;
}

export interface PropsVisaoBoard {
  aoRegistrarRolarParaFim?: (fn: ((nomeColuna: string) => void) | null) => void;
}

/** Visão completa em colunas do quadro Kanban (fiel ao `board-view.ts` do plugin). */
export function VisaoBoard({ aoRegistrarRolarParaFim }: PropsVisaoBoard = {}) {
  const {
    quadro,
    config,
    editavel,
    caminho,
    aplicarQuadro,
    recarregar,
    animacoesKanbanAtivas,
    cardsAgenteAtivo,
  } = useKanban();

  const [filtro, setFiltro] = useState<FiltroBoard>(() => criarFiltroVazio());
  const [composerColuna, setComposerColuna] = useState<string | null>(null);
  const [adicionarListaAberto, setAdicionarListaAberto] = useState(false);
  const [arquivadosAberto, setArquivadosAberto] = useState(false);
  const [qtdArquivados, setQtdArquivados] = useState(0);
  const [arrastoCard, setArrastoCard] = useState<EstadoArrastoCard | null>(null);
  const [arrastoColuna, setArrastoColuna] = useState<EstadoArrastoColuna | null>(null);
  const [anuncioAcessivel, setAnuncioAcessivel] = useState("");

  const canvasRef = useRef<HTMLDivElement>(null);
  const buscaRef = useRef<HTMLInputElement>(null);
  const listasRef = useRef<Map<string, HTMLDivElement>>(new Map());
  const scrollHorizontalRef = useRef(0);
  const scrollVerticalRef = useRef<Map<string, number>>(new Map());
  const rolarParaFimRef = useRef<string | null>(null);
  const posicoesCardsRef = useRef<Map<string, { col: string; rect: DOMRect }>>(new Map());
  const focoCardPendenteRef = useRef<{ idCard: string; colunaDestino: string } | null>(null);

  // AIE-94: os arquivados moram nas notas dos tickets; a contagem do botão vem de uma consulta
  // própria, fora do caminho de mover cards. Refaz ao trocar de quadro e quando o total de cards das
  // colunas muda (arquivar e restaurar mexem nele).
  const totalCardsNasColunas = useMemo(
    () => quadro.columns.reduce((soma, coluna) => soma + coluna.cards.length, 0),
    [quadro.columns],
  );
  useEffect(() => {
    let cancelado = false;
    kanbanListarArquivados(caminho)
      .then((lista) => {
        if (!cancelado) setQtdArquivados(lista.filter((c) => c.isTicket).length);
      })
      .catch(() => {
        if (!cancelado) setQtdArquivados(0);
      });
    return () => {
      cancelado = true;
    };
  }, [caminho, totalCardsNasColunas]);

  // Ao trocar de quadro na mesma instância, zera estado efêmero de UI
  useEffect(() => {
    setFiltro(criarFiltroVazio());
    setComposerColuna(null);
    setAdicionarListaAberto(false);
    setArquivadosAberto(false);
    setArrastoCard(null);
    setArrastoColuna(null);
    scrollHorizontalRef.current = 0;
    scrollVerticalRef.current.clear();
    rolarParaFimRef.current = null;
    focoCardPendenteRef.current = null;
    setAnuncioAcessivel("");
  }, [caminho]);

  const registrarListaRef = useCallback((nomeColuna: string, el: HTMLDivElement | null) => {
    if (el) {
      listasRef.current.set(nomeColuna, el);
      const topoSalvo = scrollVerticalRef.current.get(nomeColuna);
      if (topoSalvo !== undefined) el.scrollTop = topoSalvo;
    } else {
      listasRef.current.delete(nomeColuna);
    }
  }, []);

  // Captura posição de rolagem contínua para sobreviver a re-renders
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    function aoRolarCanvas() {
      if (canvas) scrollHorizontalRef.current = canvas.scrollLeft;
    }
    canvas.addEventListener("scroll", aoRolarCanvas, { passive: true });
    return () => canvas.removeEventListener("scroll", aoRolarCanvas);
  }, []);

  useEffect(() => {
    const removers: Array<() => void> = [];
    for (const [nome, el] of listasRef.current.entries()) {
      const aoRolar = () => {
        scrollVerticalRef.current.set(nome, el.scrollTop);
      };
      el.addEventListener("scroll", aoRolar, { passive: true });
      removers.push(() => el.removeEventListener("scroll", aoRolar));
    }
    return () => {
      for (const rm of removers) rm();
    };
  }, [quadro]);

  // Restaura rolagem horizontal, vertical e foco da busca depois de atualizar o quadro
  useLayoutEffect(() => {
    const canvas = canvasRef.current;
    if (canvas) {
      canvas.scrollLeft = scrollHorizontalRef.current;
    }
    for (const [nome, el] of listasRef.current.entries()) {
      if (rolarParaFimRef.current === nome) {
        el.scrollTop = el.scrollHeight;
        scrollVerticalRef.current.set(nome, el.scrollTop);
      } else {
        const topo = scrollVerticalRef.current.get(nome);
        if (topo !== undefined) el.scrollTop = topo;
      }
    }
    rolarParaFimRef.current = null;

    // Transição FLIP suave quando um card muda de coluna com animação ativa por agente.
    const mapaAtual = new Map<string, { col: string; rect: DOMRect }>();
    const elementos = canvas?.querySelectorAll<HTMLElement>(".ai-kanban-card[data-card-id]") ?? [];
    const reduzMovimento =
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    for (const el of elementos) {
      const id = el.dataset.cardId;
      const col = el.dataset.columnName ?? "";
      if (!id) continue;
      const rectAtual = el.getBoundingClientRect();
      mapaAtual.set(id, { col, rect: rectAtual });

      if (!animacoesKanbanAtivas || reduzMovimento) continue;
      const anterior = posicoesCardsRef.current.get(id);
      const estadoAgente = cardsAgenteAtivo?.get(id);
      if (anterior && anterior.col !== col && estadoAgente) {
        const dx = anterior.rect.left - rectAtual.left;
        const dy = anterior.rect.top - rectAtual.top;
        if (Math.abs(dx) > 4 || Math.abs(dy) > 4) {
          el.animate(
            [
              { transform: `translate3d(${dx}px, ${dy}px, 0) scale(1.02)` },
              { transform: "translate3d(0, 0, 0) scale(1)" },
            ],
            {
              duration: 420,
              easing: "cubic-bezier(0.16, 1, 0.3, 1)",
            },
          );
          // AIE-48: brilho e rastro de chegada na coluna nova.
          el.classList.add("is-agente-chegou");
          window.setTimeout(() => el.classList.remove("is-agente-chegou"), 1_800);
        }
      }
    }
    posicoesCardsRef.current = mapaAtual;

    // A5: restaura o foco no card movido via teclado após o React remontá-lo na nova coluna.
    const focoPendente = focoCardPendenteRef.current;
    if (focoPendente && canvas) {
      const alvoFoco = Array.from(elementos).find(
        (el) => el.dataset.cardId === focoPendente.idCard,
      );
      if (
        alvoFoco &&
        (alvoFoco.dataset.columnName ?? "").toLowerCase() === focoPendente.colunaDestino.toLowerCase()
      ) {
        focoCardPendenteRef.current = null;
        alvoFoco.focus();
        scrollHorizontalRef.current = canvas.scrollLeft;
      }
    }
  }, [quadro, animacoesKanbanAtivas, cardsAgenteAtivo]);

  const filtrando = estaFiltrando(filtro);

  const { cardsVisiveis, totalVisiveis } = useMemo(() => {
    const conjunto = new Set<string>();
    let total = 0;
    const agora = new Date();
    for (const col of quadro.columns) {
      for (const card of col.cards) {
        if (!filtrando || cardPassaNoFiltro(card, filtro, agora)) {
          conjunto.add(card.id);
          total++;
        }
      }
    }
    return { cardsVisiveis: conjunto, totalVisiveis: total };
  }, [quadro.columns, filtrando, filtro]);

  const todasColunas = useMemo(() => quadro.columns.map((c) => c.name), [quadro.columns]);

  const aoMudarComposer = useCallback((nomeColuna: string, aberto: boolean) => {
    setComposerColuna((atual) => {
      if (aberto) return nomeColuna;
      return atual === nomeColuna ? null : atual;
    });
  }, []);

  const aoRolarListaParaFim = useCallback((nomeColuna: string) => {
    rolarParaFimRef.current = nomeColuna;
  }, []);

  useEffect(() => {
    aoRegistrarRolarParaFim?.(aoRolarListaParaFim);
    return () => aoRegistrarRolarParaFim?.(null);
  }, [aoRegistrarRolarParaFim, aoRolarListaParaFim]);

  const aoMoverCard = useCallback(
    async (
      colunaOrigem: string,
      indiceOrigem: number,
      idCard: string,
      colunaDestino: string,
      indiceSoltura: number,
      opcoes?: { viaTeclado?: boolean },
    ) => {
      if (!editavel) return;
      const indiceFinal =
        colunaOrigem.toLowerCase() === colunaDestino.toLowerCase()
          ? indiceDestinoAposRemocao(colunaOrigem, indiceOrigem, colunaDestino, indiceSoltura)
          : indiceSoltura;

      setArrastoCard(null);

      if (
        colunaOrigem.toLowerCase() === colunaDestino.toLowerCase() &&
        indiceOrigem === indiceFinal
      ) {
        return;
      }

      if (opcoes?.viaTeclado) {
        const cardOrigem = quadro.columns
          .find((c) => c.name.toLowerCase() === colunaOrigem.toLowerCase())
          ?.cards.find((c) => c.id === idCard);
        const tituloCard = cardOrigem?.ticketData?.title || cardOrigem?.title || "";
        focoCardPendenteRef.current = { idCard, colunaDestino };
        setAnuncioAcessivel(
          tituloCard
            ? `Card "${tituloCard}" movido para a coluna ${colunaDestino}.`
            : `Card movido para a coluna ${colunaDestino}.`,
        );
      }

      // AIE-208: o card muda de lugar na tela na hora; o backend grava em seguida e a resposta dele
      // (o quadro relido) só refaz o que for diferente.
      const otimista = moverCardNoQuadro(quadro, idCard, colunaDestino, indiceFinal);
      if (otimista) aplicarQuadro(otimista);

      try {
        const atualizado = await moverCardComHistorico(
          caminho,
          idCard,
          { coluna: colunaOrigem, indice: indiceOrigem },
          { coluna: colunaDestino, indice: indiceFinal },
        );
        aplicarQuadro(atualizado);
      } catch (err) {
        focoCardPendenteRef.current = null;
        if (opcoes?.viaTeclado) setAnuncioAcessivel("");
        if (otimista) void recarregar();
        avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
      }
    },
    [editavel, quadro, caminho, aplicarQuadro, recarregar],
  );

  const aoMoverColuna = useCallback(
    async (indiceOrigem: number, indiceDestino: number) => {
      if (!editavel) return;
      const colOrigem = quadro.columns[indiceOrigem];
      if (!colOrigem || indiceOrigem === indiceDestino) return;
      try {
        const atualizado = await moverColunaComHistorico(
          caminho,
          colOrigem.name,
          indiceOrigem,
          indiceDestino,
        );
        aplicarQuadro(atualizado);
        setAnuncioAcessivel(
          `Coluna "${colOrigem.name}" movida para a posição ${indiceDestino + 1} de ${quadro.columns.length}.`,
        );
      } catch (err) {
        avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
      }
    },
    [editavel, quadro.columns, caminho, aplicarQuadro],
  );

  function aoDragOverCanvasCapture(e: DragEvent<HTMLDivElement>) {
    if (!editavel || (!arrastoCard && !arrastoColuna)) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const passoX = calcularPassoAutoScroll(e.clientX, rect.left, rect.right, 64, 20);
    if (passoX !== 0) {
      canvas.scrollLeft += passoX;
      scrollHorizontalRef.current = canvas.scrollLeft;
    }
  }

  function aoDragOverCanvas(e: DragEvent<HTMLDivElement>) {
    if (!editavel || (!arrastoCard && !arrastoColuna)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
  }

  function aoDropCanvas(e: DragEvent<HTMLDivElement>) {
    if (!editavel || !arrastoCard || !canvasRef.current) return;
    e.preventDefault();

    const lanes = Array.from(
      canvasRef.current.querySelectorAll<HTMLElement>(".ai-kanban-column-lane"),
    );
    const centros = lanes
      .map((lane) => {
        const nome = lane.dataset.columnName ?? "";
        const rect = lane.getBoundingClientRect();
        return { nome, centroX: rect.left + rect.width / 2 };
      })
      .filter((item) => item.nome.length > 0);

    const destino = colunaMaisProximaPorX(centros, e.clientX) ?? quadro.columns[0]?.name;
    const estado = arrastoCard;
    setArrastoCard(null);
    if (!destino) return;

    void aoMoverCard(estado.colunaOrigem, estado.indiceCard, estado.idCard, destino, 9999);
  }

  return (
    <div
      className={`ai-kanban-root ${filtrando ? "is-filtering" : ""} ${arrastoCard || arrastoColuna ? "is-movendo-item" : ""}`}
    >
      <CabecalhoBoard
        filtro={filtro}
        totalVisiveis={totalVisiveis}
        totalCards={totalCardsNasColunas}
        buscaRef={buscaRef}
        aoMudarConsulta={(consulta) => setFiltro((f) => ({ ...f, consulta }))}
        aoAlternarEtiqueta={(etiqueta) =>
          setFiltro((f) => ({ ...f, etiquetas: alternarNoConjunto(f.etiquetas, etiqueta) }))
        }
        aoAlternarMembro={(membro) =>
          setFiltro((f) => ({ ...f, membros: alternarNoConjunto(f.membros, membro) }))
        }
        aoAlternarPrazo={(prazo: FiltroPrazo) =>
          setFiltro((f) => ({ ...f, prazos: alternarNoConjunto(f.prazos, prazo) }))
        }
        aoAlternarSomenteNaoConcluidos={() =>
          setFiltro((f) => ({ ...f, somenteNaoConcluidos: !f.somenteNaoConcluidos }))
        }
        aoLimparFiltros={() => setFiltro(criarFiltroVazio())}
        aoAbrirArquivados={() => setArquivadosAberto(true)}
        qtdArquivados={qtdArquivados}
      />

      {config.aviso && (
        <div className="aviso-modulo" role="status">
          {config.aviso}
        </div>
      )}

      <div className="ai-kanban-sr-only" role="status" aria-live="polite" aria-atomic="true">
        {anuncioAcessivel}
      </div>

      {filtrando && totalVisiveis === 0 && (
        <div className="ai-kanban-empty-filtered" role="status" aria-live="polite">
          <span>Nenhum card corresponde aos filtros ativos.</span>
          <button
            type="button"
            className="ai-kanban-btn-primary ai-kanban-btn-sm"
            onClick={() => setFiltro(criarFiltroVazio())}
          >
            Limpar filtros
          </button>
        </div>
      )}

      <div className="ai-kanban-canvas-area">
        <div
          ref={canvasRef}
          className="ai-kanban-canvas"
          onDragOverCapture={aoDragOverCanvasCapture}
          onDragOver={aoDragOverCanvas}
          onDrop={aoDropCanvas}
        >
          {quadro.columns.map((coluna, idxCol) => (
            <ColunaKanban
              key={coluna.id || coluna.name}
              coluna={coluna}
              indiceColuna={idxCol}
              filtrando={filtrando}
              cardsVisiveis={cardsVisiveis}
              composerAberto={composerColuna === coluna.name}
              aoMudarComposer={aoMudarComposer}
              arrastoCard={arrastoCard}
              arrastoColuna={arrastoColuna}
              aoIniciarArrastoColuna={(indiceOrigem) => setArrastoColuna({ indiceOrigem })}
              aoEncerrarArrastoColuna={() => setArrastoColuna(null)}
              aoMoverColuna={aoMoverColuna}
              aoMoverCard={aoMoverCard}
              aoRolarListaParaFim={aoRolarListaParaFim}
              registrarListaRef={registrarListaRef}
              renderizarCard={(card, idxCard) => (
                <CardKanban
                  key={card.id}
                  card={card}
                  nomeColuna={coluna.name}
                  colunaConcluida={Boolean(coluna.done)}
                  indiceCard={idxCard}
                  todasColunas={todasColunas}
                  ocultoPorFiltro={filtrando && !cardsVisiveis.has(card.id)}
                  aoIniciarArrasto={(colunaOrigem, indiceCard, idCard) =>
                    setArrastoCard({ colunaOrigem, indiceCard, idCard })
                  }
                  aoEncerrarArrasto={() => setArrastoCard(null)}
                  aoMoverParaColuna={async (colunaDestino, opcoes) => {
                    await aoMoverCard(coluna.name, idxCard, card.id, colunaDestino, 9999, opcoes);
                  }}
                />
              )}
            />
          ))}

          <BotaoAdicionarColuna
            aberto={adicionarListaAberto}
            aoMudarAberto={setAdicionarListaAberto}
            arrastoColuna={arrastoColuna}
            totalColunas={quadro.columns.length}
            aoEncerrarArrastoColuna={() => setArrastoColuna(null)}
            aoMoverColuna={aoMoverColuna}
          />
        </div>
        <BarraRolagem alvoRef={canvasRef} eixo="x" />
      </div>

      {arquivadosAberto && (
        <ModalArquivados
          aoFechar={() => setArquivadosAberto(false)}
          aoMudarQuantidade={setQtdArquivados}
        />
      )}
    </div>
  );
}
