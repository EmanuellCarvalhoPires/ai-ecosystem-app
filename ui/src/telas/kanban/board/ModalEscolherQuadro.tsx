import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Search, SquareKanban } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { nomeDaNota } from "../../../casca/modulos";
import { avisar } from "../../comum/avisos";
import { Modal } from "../../comum/Modal";
import {
  kanbanCriarTicket,
  kanbanQuadros,
  kanbanVincularKanban,
  type ResumoQuadro,
} from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { normalizarCaminho } from "../quadrosConhecidos";
import { normalizarTexto } from "./filtroBoard";

export interface PropsModalEscolherQuadro {
  coluna: string;
  aoCriado: () => void;
  aoFechar: () => void;
}

function pastaDe(caminho: string): string {
  const idx = caminho.lastIndexOf("/");
  return idx >= 0 ? caminho.slice(0, idx) : "";
}

/**
 * Seletor de outro quadro Kanban para criar um card já vinculado a ele
 * (espelha `BoardSuggestModal` + `createTicketFromKanban` do plugin).
 */
export function ModalEscolherQuadro({ coluna, aoCriado, aoFechar }: PropsModalEscolherQuadro) {
  const { caminho, recarregar } = useKanban();
  const [quadros, setQuadros] = useState<ResumoQuadro[]>([]);
  const [carregando, setCarregando] = useState(true);
  const [consulta, setConsulta] = useState("");
  const [selecionado, setSelecionado] = useState(0);
  const [criando, setCriando] = useState(false);
  const buscaRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let ativo = true;
    setCarregando(true);
    kanbanQuadros()
      .then((res) => {
        if (!ativo) return;
        const proprio = normalizarCaminho(caminho);
        const outros = res.quadros
          .filter((q) => normalizarCaminho(q.filePath) !== proprio)
          .sort((a, b) => nomeDaNota(a.filePath).localeCompare(nomeDaNota(b.filePath)));
        setQuadros(outros);
      })
      .catch((err) => {
        if (ativo) avisar(mensagemDeErro(err), { tipo: "erro" });
      })
      .finally(() => {
        if (ativo) setCarregando(false);
      });
    return () => {
      ativo = false;
    };
  }, [caminho]);

  useEffect(() => {
    const t = window.setTimeout(() => buscaRef.current?.focus(), 0);
    return () => window.clearTimeout(t);
  }, []);

  const filtrados = useMemo(() => {
    const q = normalizarTexto(consulta).trim();
    if (!q) return quadros;
    const termos = q.split(/\s+/);
    return quadros.filter((item) => {
      const texto = normalizarTexto(`${nomeDaNota(item.filePath)} ${item.title} ${pastaDe(item.filePath)}`);
      return termos.every((termo) => texto.includes(termo));
    });
  }, [quadros, consulta]);

  useEffect(() => {
    setSelecionado(0);
  }, [consulta, filtrados.length]);

  async function escolher(alvo: ResumoQuadro) {
    if (criando) return;
    setCriando(true);
    try {
      const titulo = nomeDaNota(alvo.filePath) || alvo.title;
      const criado = await kanbanCriarTicket(caminho, coluna, titulo, null);
      await kanbanVincularKanban(criado.ticket.filePath, alvo.filePath);
      await recarregar();
      avisar(`Card "${criado.ticket.title ?? titulo}" criado com vínculo ao Kanban.`, {
        tipo: "sucesso",
      });
      aoCriado();
      aoFechar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setCriando(false);
    }
  }

  function aoTeclarBusca(e: KeyboardEvent<HTMLInputElement>) {
    if (filtrados.length === 0) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setSelecionado((i) => Math.min(i + 1, filtrados.length - 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSelecionado((i) => Math.max(i - 1, 0));
    } else if (e.key === "Enter" && !e.nativeEvent.isComposing) {
      e.preventDefault();
      const item = filtrados[selecionado];
      if (item) void escolher(item);
    }
  }

  return (
    <Modal
      titulo="Criar card a partir de outro Kanban"
      largura={680}
      classeModal="ai-kanban-dialog ai-kanban-dialog-md ai-kanban-pick ai-kanban-pick-board"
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
          placeholder="Buscar quadro Kanban…"
          aria-label="Buscar quadro Kanban"
          value={consulta}
          onChange={(e) => setConsulta(e.target.value)}
          onKeyDown={aoTeclarBusca}
        />
      </div>

      <div className="ai-kanban-pick-list" role="listbox" aria-label="Quadros Kanban disponíveis">
        {carregando ? (
          <div className="ai-kanban-archive-no-matches">Carregando quadros…</div>
        ) : quadros.length === 0 ? (
          <div className="ai-kanban-archive-no-matches">Nenhum outro quadro Kanban no cofre.</div>
        ) : filtrados.length === 0 ? (
          <div className="ai-kanban-archive-no-matches">Nenhum quadro corresponde à busca.</div>
        ) : (
          filtrados.map((item, idx) => {
            const pasta = pastaDe(item.filePath);
            const nome = nomeDaNota(item.filePath) || item.title;
            const qtdCards = item.cardsCount;
            return (
              <button
                key={item.filePath}
                type="button"
                role="option"
                aria-selected={idx === selecionado}
                disabled={criando}
                className={`suggestion-item ai-kanban-pick-item ${idx === selecionado ? "is-selected" : ""}`}
                onMouseEnter={() => setSelecionado(idx)}
                onClick={() => void escolher(item)}
              >
                <span className="ai-kanban-pick-icon" aria-hidden>
                  <SquareKanban size={18} strokeWidth={1.75} />
                </span>
                <span className="ai-kanban-pick-body">
                  <span className="ai-kanban-pick-title">{nome}</span>
                  <span className="ai-kanban-pick-meta">
                    <span className="ai-kanban-pick-folder">{pasta || "Raiz do cofre"}</span>
                  </span>
                </span>
                <span className="ai-kanban-pick-aux">
                  <span className="ai-kanban-pick-count">
                    {qtdCards === 1 ? "1 card" : `${qtdCards} cards`}
                  </span>
                </span>
              </button>
            );
          })
        )}
      </div>
    </Modal>
  );
}
