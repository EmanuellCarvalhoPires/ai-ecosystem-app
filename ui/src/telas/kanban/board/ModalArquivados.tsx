import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Archive, ArchiveRestore, Search, Trash2 } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { confirmar, Modal } from "../../comum/Modal";
import { restaurarTicketComHistorico } from "../acoesKanban";
import { kanbanExcluirArquivado, kanbanListarArquivados, type Card } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { normalizarTexto } from "./filtroBoard";

export interface PropsModalArquivados {
  aoFechar: () => void;
  /** Avisa a quantidade de tickets arquivados depois de listar, restaurar ou excluir. */
  aoMudarQuantidade?: (quantidade: number) => void;
}

interface ItemArquivado {
  card: Card;
  titulo: string;
  chave: string;
  coluna: string;
  existe: boolean;
}

/** Modal de tickets arquivados do quadro: busca, restaurar e excluir do quadro. */
export function ModalArquivados({ aoFechar, aoMudarQuantidade }: PropsModalArquivados) {
  const { editavel, caminho, aplicarQuadro } = useKanban();
  const [consulta, setConsulta] = useState("");
  const [ocupado, setOcupado] = useState(false);
  // AIE-94: a lista vem das notas dos tickets (`null` enquanto carrega), não do arquivo do quadro.
  const [arquivados, setArquivados] = useState<Card[] | null>(null);
  const buscaRef = useRef<HTMLInputElement>(null);
  const avisarQuantidadeRef = useRef(aoMudarQuantidade);
  avisarQuantidadeRef.current = aoMudarQuantidade;

  const carregar = useCallback(async () => {
    try {
      const lista = await kanbanListarArquivados(caminho);
      setArquivados(lista);
      avisarQuantidadeRef.current?.(lista.filter((c) => c.isTicket).length);
    } catch (err) {
      setArquivados((atual) => atual ?? []);
      avisar(`Não foi possível listar os arquivados: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }, [caminho]);

  useEffect(() => {
    void carregar();
  }, [carregar]);

  useEffect(() => {
    const t = window.setTimeout(() => buscaRef.current?.focus(), 0);
    return () => window.clearTimeout(t);
  }, []);

  const itens = useMemo<ItemArquivado[]>(() => {
    return (arquivados ?? [])
      .map((card) => ({
        card,
        titulo: card.ticketData?.title ?? card.title,
        chave: card.ticketData?.key ?? card.key ?? "",
        coluna: card.archivedFrom ?? "",
        existe: Boolean(card.ticketData),
      }))
      .filter((item) => item.card.isTicket && Boolean(item.card.notePath))
      .reverse();
  }, [arquivados]);

  const visiveis = useMemo(() => {
    const q = normalizarTexto(consulta).trim();
    if (!q) return itens;
    const palavras = q.split(/\s+/);
    return itens.filter((item) => {
      const palheiro = normalizarTexto(`${item.titulo} ${item.chave} ${item.coluna}`);
      return palavras.every((p) => palheiro.includes(p));
    });
  }, [itens, consulta]);

  async function restaurar(item: ItemArquivado) {
    if (ocupado || !editavel) return;
    const caminhoTicket = item.card.ticketData?.filePath ?? item.card.notePath;
    if (!caminhoTicket) return;

    setOcupado(true);
    try {
      const atualizado = await restaurarTicketComHistorico(caminho, caminhoTicket);
      aplicarQuadro(atualizado);
      await carregar();
      const colDestino =
        atualizado.columns.find((col) =>
          col.cards.some(
            (c) =>
              (c.ticketData?.filePath && c.ticketData.filePath === caminhoTicket) ||
              (c.notePath && c.notePath === item.card.notePath),
          ),
        )?.name ?? item.coluna;
      avisar(
        colDestino
          ? `Ticket "${item.titulo}" restaurado para "${colDestino}".`
          : `Ticket "${item.titulo}" restaurado.`,
        { tipo: "sucesso" },
      );
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  async function excluir(item: ItemArquivado) {
    if (ocupado || !editavel) return;
    const ok = await confirmar({
      titulo: "Excluir do quadro",
      texto: `Excluir "${item.titulo}" do quadro? O arquivo do ticket continua na pasta.`,
      rotuloConfirmar: "Excluir do quadro",
      perigo: true,
    });
    if (!ok) return;

    setOcupado(true);
    try {
      const caminhoTicket = item.card.ticketData?.filePath ?? item.card.notePath;
      if (!caminhoTicket) return;
      const atualizado = await kanbanExcluirArquivado(caminho, caminhoTicket);
      aplicarQuadro(atualizado);
      await carregar();
      avisar(`Ticket "${item.titulo}" excluído do quadro. O arquivo continua na pasta.`, {
        tipo: "info",
      });
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  return (
    <Modal
      titulo="Tickets arquivados"
      largura={680}
      classeModal="ai-kanban-dialog ai-kanban-dialog-md ai-kanban-archive-modal"
      aoFechar={aoFechar}
      rodape={
        <button type="button" className="ai-kanban-btn-secondary" onClick={aoFechar}>
          Fechar
        </button>
      }
    >
      <div className="ai-kanban-archive-search">
        <span className="ai-kanban-archive-search-icon" aria-hidden>
          <Search size={14} strokeWidth={1.75} />
        </span>
        <input
          ref={buscaRef}
          type="text"
          className="ai-kanban-archive-search-input"
          placeholder="Buscar tickets arquivados"
          aria-label="Buscar nos tickets arquivados"
          value={consulta}
          onChange={(e) => setConsulta(e.target.value)}
        />
      </div>

      <div className="ai-kanban-archive-list">
        {arquivados === null ? (
          <div className="ai-kanban-archive-no-matches" role="status">
            Carregando tickets arquivados...
          </div>
        ) : itens.length === 0 ? (
          <div className="ai-kanban-archive-empty">
            <span className="ai-kanban-archive-empty-icon" aria-hidden>
              <Archive size={28} strokeWidth={1.75} />
            </span>
            <div className="ai-kanban-archive-empty-title">
              Nenhum ticket arquivado neste quadro.
            </div>
            <div className="ai-kanban-archive-empty-hint">
              Nas colunas de conclusão, o botão de arquivar do card tira o ticket do quadro sem
              apagar o arquivo.
            </div>
          </div>
        ) : visiveis.length === 0 ? (
          <div className="ai-kanban-archive-no-matches">
            Nenhum ticket arquivado corresponde à busca.
          </div>
        ) : (
          visiveis.map((item) => (
            <div key={item.card.ticketData?.filePath ?? item.card.id} className="ai-kanban-archive-row">
              <div className="ai-kanban-archive-row-body">
                <div className="ai-kanban-archive-row-title">{item.titulo}</div>
                <div className="ai-kanban-archive-row-meta">
                  {item.chave && <span className="ai-kanban-archive-row-key">{item.chave}</span>}
                  <span className="ai-kanban-archive-row-column">
                    {item.coluna
                      ? `Coluna: ${item.coluna}`
                      : "Coluna de origem desconhecida"}
                  </span>
                  {!item.existe && (
                    <span className="ai-kanban-archive-row-missing">
                      Nota do ticket não encontrada
                    </span>
                  )}
                </div>
              </div>

              {editavel && (
                <div className="ai-kanban-archive-row-actions">
                  <button
                    type="button"
                    className="ai-kanban-archive-btn"
                    disabled={ocupado}
                    aria-label="Restaurar para a coluna de origem"
                    title="Restaurar para a coluna de origem"
                    onClick={() => void restaurar(item)}
                  >
                    <ArchiveRestore size={14} strokeWidth={1.75} aria-hidden />
                    <span>Restaurar</span>
                  </button>
                  <button
                    type="button"
                    className="ai-kanban-archive-btn mod-warning"
                    disabled={ocupado}
                    aria-label="Excluir do quadro"
                    title="Excluir do quadro"
                    onClick={() => void excluir(item)}
                  >
                    <Trash2 size={14} strokeWidth={1.75} aria-hidden />
                    <span>Excluir do quadro</span>
                  </button>
                </div>
              )}
            </div>
          ))
        )}
      </div>
    </Modal>
  );
}
