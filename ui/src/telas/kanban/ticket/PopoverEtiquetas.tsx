import { useEffect, useId, useMemo, useState, type CSSProperties } from "react";
import { Check } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { atualizarTicketComHistorico } from "../acoesKanban";
import type { Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { ETIQUETAS_PADRAO } from "../paletas";
import { Popover } from "./Popover";
import { corDaEtiqueta } from "./ticketModal";

export interface PropsPopoverEtiquetas {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoFechar: () => void;
}

/** Popover de seleção e criação de etiquetas do ticket (salva na hora). */
export function PopoverEtiquetas({
  ticket,
  caminhoQuadro,
  aoAdotarTicket,
  aoFechar,
}: PropsPopoverEtiquetas) {
  const { config, recarregar } = useKanban();
  const [etiquetas, setEtiquetas] = useState<string[]>(() => [...(ticket.labels ?? [])]);
  const [novaEtiqueta, setNovaEtiqueta] = useState("");
  const [salvando, setSalvando] = useState(false);
  const idCampoNova = useId();

  useEffect(() => {
    setEtiquetas([...(ticket.labels ?? [])]);
  }, [ticket.filePath, ticket.labels]);

  const conhecidas = useMemo(() => {
    return Array.from(
      new Set([
        ...ETIQUETAS_PADRAO.map((e) => e.nome),
        ...Object.keys(config.coresEtiquetas),
        ...etiquetas,
      ]),
    );
  }, [config.coresEtiquetas, etiquetas]);

  async function persistir(proximas: string[]) {
    const anteriores = etiquetas;
    setEtiquetas(proximas);
    setSalvando(true);
    try {
      const salvo = await atualizarTicketComHistorico(ticket, caminhoQuadro, {
        etiquetas: proximas,
      });
      aoAdotarTicket(salvo);
      await recarregar();
    } catch (err) {
      setEtiquetas(anteriores);
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setSalvando(false);
    }
  }

  async function criarNova() {
    if (salvando) return;
    const limpa = novaEtiqueta.trim();
    if (!limpa) return;
    setNovaEtiqueta("");
    if (etiquetas.includes(limpa)) return;
    await persistir([...etiquetas, limpa]);
  }

  async function alternarEtiqueta(nome: string) {
    if (salvando) return;
    const existe = etiquetas.includes(nome);
    const proximas = existe ? etiquetas.filter((e) => e !== nome) : [...etiquetas, nome];
    await persistir(proximas);
  }

  return (
    <Popover titulo="Etiquetas" largura={340} aoFechar={aoFechar}>
      <div className="ai-kanban-popover-field">
        <label className="ai-kanban-popover-label" htmlFor={idCampoNova}>
          Nova etiqueta
        </label>
        <div className="ai-kanban-popover-input-row">
          <input
            id={idCampoNova}
            type="text"
            className="ai-kanban-popover-input"
            placeholder="Nome da etiqueta…"
            aria-label="Nova etiqueta"
            value={novaEtiqueta}
            onChange={(e) => setNovaEtiqueta(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void criarNova();
              }
            }}
          />
          <button
            type="button"
            className="ai-kanban-btn-primary"
            disabled={salvando}
            onClick={() => void criarNova()}
          >
            Criar
          </button>
        </div>
      </div>

      <div className="ai-kanban-popover-field">
        <span className="ai-kanban-popover-label">Etiquetas disponíveis</span>
        <div className="ai-kanban-label-swatch-list">
          {conhecidas.map((lbl) => {
            const selecionada = etiquetas.includes(lbl);
            const cor = corDaEtiqueta(lbl, config.coresEtiquetas);
            return (
              <div
                key={lbl}
                className={`ai-kanban-label-swatch-row${selecionada ? " is-selected" : ""}`}
              >
                <input
                  type="checkbox"
                  aria-label={lbl}
                  checked={selecionada}
                  disabled={salvando}
                  onChange={() => void alternarEtiqueta(lbl)}
                />
                <button
                  type="button"
                  className="ai-kanban-label-swatch-pill"
                  style={{ "--kanban-dyn-color": cor } as CSSProperties}
                  disabled={salvando}
                  aria-pressed={selecionada}
                  onClick={() => void alternarEtiqueta(lbl)}
                >
                  <span className="ai-kanban-label-swatch-text">{lbl}</span>
                  {selecionada && (
                    <Check
                      className="ai-kanban-label-swatch-check"
                      size={14}
                      strokeWidth={1.75}
                      aria-hidden
                    />
                  )}
                </button>
              </div>
            );
          })}
        </div>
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
