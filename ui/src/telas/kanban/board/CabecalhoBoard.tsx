import { useMemo, useRef, useState, type RefObject } from "react";
import { Archive, FileText, Filter, FilterX, Pencil, RefreshCw, Search, X } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { nomeDaNota } from "../../../casca/modulos";
import { avisar } from "../../comum/avisos";
import { Menu, type ItemMenu } from "../../comum/Menu";
import { montarPromptBoard } from "../agentesKanban";
import { kanbanJiraAtualizarTodos, kanbanModelosPromptAgente } from "../apiKanban";
import { BotaoAgents } from "../BotaoAgents";
import { useKanban } from "../ContextoKanban";
import { resumoDaAtualizacaoJira } from "../jira/jira";
import {
  coletarEtiquetasDoQuadro,
  coletarMembrosDoQuadro,
  contarFiltrosAtivos,
  estaFiltrando,
  type FiltroBoard,
  type FiltroPrazo,
} from "./filtroBoard";
import { ModalChaveQuadro } from "./ModalChaveQuadro";

export interface PropsCabecalhoBoard {
  filtro: FiltroBoard;
  totalVisiveis: number;
  totalCards?: number;
  buscaRef: RefObject<HTMLInputElement | null>;
  aoMudarConsulta: (consulta: string) => void;
  aoAlternarEtiqueta: (etiqueta: string) => void;
  aoAlternarMembro: (membro: string) => void;
  aoAlternarPrazo: (prazo: FiltroPrazo) => void;
  aoAlternarSomenteNaoConcluidos: () => void;
  aoLimparFiltros: () => void;
  aoAbrirArquivados: () => void;
  /** Quantidade de tickets arquivados do quadro (AIE-94: vem das notas, não do quadro). */
  qtdArquivados: number;
}

const OPCOES_PRAZO: ReadonlyArray<[FiltroPrazo, string]> = [
  ["atrasado", "Atrasados"],
  ["hoje", "Vencem hoje"],
  ["semana", "Vencem nesta semana"],
  ["sem_data", "Sem data"],
];

/** Cabeçalho do board Kanban: título, pílula da chave, busca, popover Filtrar, Arquivados e Markdown. */
export function CabecalhoBoard({
  filtro,
  totalVisiveis,
  totalCards = totalVisiveis,
  buscaRef,
  aoMudarConsulta,
  aoAlternarEtiqueta,
  aoAlternarMembro,
  aoAlternarPrazo,
  aoAlternarSomenteNaoConcluidos,
  aoLimparFiltros,
  aoAbrirArquivados,
  qtdArquivados,
}: PropsCabecalhoBoard) {
  const { quadro, config, editavel, caminho, recarregar, aoAbrirNotaNoEditor } = useKanban();
  const [modalChaveAberto, setModalChaveAberto] = useState(false);
  const [menuFiltroAberto, setMenuFiltroAberto] = useState(false);
  const [atualizandoJira, setAtualizandoJira] = useState(false);
  const botaoFiltroRef = useRef<HTMLButtonElement>(null);

  const temTicketsJira = useMemo(
    () => quadro.columns.some((col) => col.cards.some((card) => Boolean(card.ticketData?.jira))),
    [quadro.columns],
  );

  async function atualizarTodosJira() {
    if (!editavel || atualizandoJira) return;
    setAtualizandoJira(true);
    try {
      const res = await kanbanJiraAtualizarTodos(caminho);
      const resumo = resumoDaAtualizacaoJira(res);
      avisar(resumo.mensagem, {
        tipo: resumo.tipo,
        ...(resumo.duracaoMs !== undefined ? { duracaoMs: resumo.duracaoMs } : {}),
      });
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setAtualizandoJira(false);
      await recarregar();
    }
  }

  const titulo = quadro.title.trim() || nomeDaNota(caminho);
  const qtdFiltros = contarFiltrosAtivos(filtro);
  const filtrando = estaFiltrando(filtro);

  const etiquetas = useMemo(
    () => coletarEtiquetasDoQuadro(quadro, config.coresEtiquetas),
    [quadro, config.coresEtiquetas],
  );
  const membros = useMemo(() => coletarMembrosDoQuadro(quadro), [quadro]);

  const itensFiltro = useMemo<ItemMenu[]>(() => {
    const lista: ItemMenu[] = [{ tipo: "rotulo", id: "rot-prazo", rotulo: "Prazo" }];

    for (const [chave, rotulo] of OPCOES_PRAZO) {
      lista.push({
        id: `prazo-${chave}`,
        rotulo,
        marcado: filtro.prazos.has(chave),
        manterAberto: true,
        aoClicar: () => aoAlternarPrazo(chave),
      });
    }

    lista.push(
      { tipo: "separador", id: "sep-etiq" },
      { tipo: "rotulo", id: "rot-etiq", rotulo: "Etiquetas" },
    );
    if (etiquetas.length === 0) {
      lista.push({
        id: "sem-etiquetas",
        rotulo: "Nenhuma etiqueta no quadro",
        desabilitado: true,
        aoClicar: () => {},
      });
    } else {
      for (const etiqueta of etiquetas) {
        lista.push({
          id: `etiqueta-${etiqueta}`,
          rotulo: etiqueta,
          marcado: filtro.etiquetas.has(etiqueta),
          manterAberto: true,
          aoClicar: () => aoAlternarEtiqueta(etiqueta),
        });
      }
    }

    lista.push(
      { tipo: "separador", id: "sep-memb" },
      { tipo: "rotulo", id: "rot-memb", rotulo: "Membros" },
    );
    if (membros.length === 0) {
      lista.push({
        id: "sem-membros",
        rotulo: "Nenhum membro nos cards",
        desabilitado: true,
        aoClicar: () => {},
      });
    } else {
      for (const membro of membros) {
        lista.push({
          id: `membro-${membro}`,
          rotulo: membro,
          marcado: filtro.membros.has(membro),
          manterAberto: true,
          aoClicar: () => aoAlternarMembro(membro),
        });
      }
    }

    lista.push(
      { tipo: "separador", id: "sep-concluidos" },
      {
        id: "somente-nao-concluidos",
        rotulo: "Somente não concluídos",
        marcado: filtro.somenteNaoConcluidos,
        manterAberto: true,
        aoClicar: aoAlternarSomenteNaoConcluidos,
      },
    );

    if (filtrando) {
      lista.push({
        id: "limpar-filtros-menu",
        rotulo: "Limpar filtros",
        icone: FilterX,
        aoClicar: aoLimparFiltros,
      });
    }

    return lista;
  }, [
    filtro,
    etiquetas,
    membros,
    filtrando,
    aoAlternarPrazo,
    aoAlternarEtiqueta,
    aoAlternarMembro,
    aoAlternarSomenteNaoConcluidos,
    aoLimparFiltros,
  ]);

  return (
    <header className="ai-kanban-header">
      <div className="ai-kanban-header-left">
        <div className="ai-kanban-board-title" title={quadro.filePath}>
          {titulo}
        </div>
        {editavel ? (
          <button
            type="button"
            className="ai-kanban-board-key-pill ai-kanban-board-key-btn"
            aria-label="Chave dos tickets deste quadro. Clique para alterar."
            title="Chave dos tickets deste quadro. Clique para alterar."
            onClick={() => setModalChaveAberto(true)}
          >
            <span>{quadro.key ?? ""}</span>
            <span className="ai-kanban-board-key-icon" aria-hidden>
              <Pencil size={11} strokeWidth={1.75} />
            </span>
          </button>
        ) : (
          quadro.key && <span className="ai-kanban-board-key-pill">{quadro.key}</span>
        )}
      </div>

      <div className="ai-kanban-header-actions">
        <div className="ai-kanban-search">
          <span className="ai-kanban-search-icon" aria-hidden>
            <Search size={14} strokeWidth={1.75} />
          </span>
          <input
            ref={buscaRef}
            type="text"
            className="ai-kanban-search-input"
            placeholder="Buscar cards"
            aria-label="Buscar cards neste quadro"
            value={filtro.consulta}
            onChange={(e) => aoMudarConsulta(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape" && filtro.consulta) {
                e.preventDefault();
                e.stopPropagation();
                aoMudarConsulta("");
              }
            }}
          />
          <button
            type="button"
            className={`ai-kanban-search-clear ${filtro.consulta.length > 0 ? "is-visible" : ""}`}
            aria-label="Limpar busca"
            title="Limpar busca"
            onClick={() => {
              aoMudarConsulta("");
              buscaRef.current?.focus();
            }}
          >
            <X size={14} strokeWidth={1.75} aria-hidden />
          </button>
        </div>

        <button
          ref={botaoFiltroRef}
          type="button"
          className={`ai-kanban-header-btn ${qtdFiltros > 0 ? "is-active" : ""}`}
          aria-expanded={menuFiltroAberto}
          aria-haspopup="menu"
          onClick={() => setMenuFiltroAberto((aberto) => !aberto)}
        >
          <Filter size={14} strokeWidth={1.75} aria-hidden />
          <span>{qtdFiltros > 0 ? `Filtros (${qtdFiltros})` : "Filtrar"}</span>
        </button>

        <button
          type="button"
          className={`ai-kanban-header-btn ai-kanban-clear-filters ${filtrando ? "is-visible" : ""}`}
          onClick={aoLimparFiltros}
        >
          <FilterX size={14} strokeWidth={1.75} aria-hidden />
          <span>Limpar filtros</span>
        </button>

        {editavel && temTicketsJira && (
          <button
            type="button"
            className={`ai-kanban-header-btn ai-kanban-jira-refresh-btn${atualizandoJira ? " is-busy" : ""}`}
            aria-label="Atualizar do Jira todos os tickets deste quadro que vieram de lá"
            title="Atualizar do Jira todos os tickets deste quadro que vieram de lá"
            disabled={atualizandoJira}
            onClick={() => void atualizarTodosJira()}
          >
            <RefreshCw size={14} strokeWidth={1.75} aria-hidden />
            <span>{atualizandoJira ? "Atualizando..." : "Atualizar do Jira"}</span>
          </button>
        )}

        <div className="ai-kanban-filter-status" aria-live="polite">
          {filtrando
            ? totalVisiveis === 0
              ? "Nenhum card corresponde aos filtros."
              : `${totalVisiveis} de ${totalCards} ${totalCards === 1 ? "card" : "cards"}`
            : ""}
        </div>

        <BotaoAgents
          variante="board"
          obterPrompt={async () =>
            montarPromptBoard(
              {
                tituloQuadro: titulo,
                caminhoQuadro: quadro.filePath || caminho,
              },
              await kanbanModelosPromptAgente(),
            )
          }
        />

        <button
          type="button"
          className="ai-kanban-header-btn ai-kanban-archive-header-btn"
          aria-label="Ver os tickets arquivados deste quadro"
          title="Ver os tickets arquivados deste quadro"
          onClick={aoAbrirArquivados}
        >
          <Archive size={14} strokeWidth={1.75} aria-hidden />
          <span>{qtdArquivados > 0 ? `Arquivados (${qtdArquivados})` : "Arquivados"}</span>
        </button>

        <button
          type="button"
          className="ai-kanban-header-btn"
          onClick={() => aoAbrirNotaNoEditor(caminho)}
        >
          <FileText size={14} strokeWidth={1.75} aria-hidden />
          <span>Abrir como Markdown</span>
        </button>
      </div>

      <Menu
        aberto={menuFiltroAberto}
        ancora={botaoFiltroRef.current}
        itens={itensFiltro}
        rotuloAcessivel="Filtrar cards do quadro"
        aoFechar={() => setMenuFiltroAberto(false)}
      />

      {modalChaveAberto && <ModalChaveQuadro aoFechar={() => setModalChaveAberto(false)} />}
    </header>
  );
}
