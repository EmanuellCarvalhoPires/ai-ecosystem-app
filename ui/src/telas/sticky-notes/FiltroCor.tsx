// Botão de filtro por cor com o popover de 7 linhas (padrão e as 6 cores), cada uma com a
// contagem de notas; cor sem nota fica desabilitada. A escolha fica salva (ver `estadoSticky`).
import { useId, useRef, useState } from "react";
import { Palette } from "lucide-react";
import type { CorNota } from "./apiSticky";
import { usePopoverAncorado } from "./MenuNota";
import { CORES, NOMES_COR } from "./notasLogica";
import { classeDaCor } from "./SeletorCor";

export function FiltroCor({
  contagens,
  selecionadas,
  aoAlternar,
  aoLimpar,
  classeBotao = "sn-btn-icone",
  estreito = false,
}: {
  contagens: Record<CorNota, number>;
  selecionadas: readonly CorNota[];
  aoAlternar: (cor: CorNota) => void;
  aoLimpar: () => void;
  classeBotao?: string;
  /** Popover maior, em duas colunas (a barra do corpo no mural estreito). */
  estreito?: boolean;
}) {
  const [aberto, setAberto] = useState(false);
  const botao = useRef<HTMLButtonElement>(null);
  const id = useId();
  const raiz = usePopoverAncorado(aberto, () => setAberto(false), botao);
  const ativo = selecionadas.length > 0;

  return (
    <span className="sn-ancora">
      <button
        ref={botao}
        type="button"
        className={`${classeBotao}${aberto || ativo ? " sn-ativo" : ""}`}
        aria-label={ativo ? `Filtrar por cor (${selecionadas.length} marcada${selecionadas.length === 1 ? "" : "s"})` : "Filtrar por cor"}
        aria-haspopup="dialog"
        aria-expanded={aberto}
        aria-controls={aberto ? id : undefined}
        title="Filtrar por cor"
        onClick={() => setAberto((a) => !a)}
      >
        <Palette aria-hidden strokeWidth={1.75} />
      </button>
      {aberto && (
        <div
          ref={raiz}
          id={id}
          className={`sn-popover sn-filtro${estreito ? " sn-filtro-estreito" : ""}`}
          role="dialog"
          aria-label="Filtrar por cor"
        >
          <div className="sn-filtro-cab">
            <strong>Filtrar por cor</strong>
            <button type="button" className="sn-botao sn-botao-discreto" disabled={!ativo} onClick={aoLimpar}>
              Limpar
            </button>
          </div>
          <p className="legenda sn-filtro-legenda">Mostra só as cores marcadas. A escolha fica salva.</p>
          <div className="sn-cores">
            {CORES.map((cor) => {
              const marcada = selecionadas.includes(cor);
              const vazia = contagens[cor] === 0 && !marcada;
              return (
                <label
                  key={cor}
                  className={`sn-linha ${classeDaCor(cor)}${vazia ? " desabilitada" : ""}`}
                  title={vazia ? "Nenhuma nota desta cor" : undefined}
                >
                  <input type="checkbox" checked={marcada} disabled={vazia} onChange={() => aoAlternar(cor)} />
                  <span className={`sn-bolinha${cor === 0 ? " padrao" : ""}`} aria-hidden />
                  <span className="sn-rotulo-cor">{NOMES_COR[cor]}</span>
                  <span className="sn-contagem">{contagens[cor]}</span>
                </label>
              );
            })}
          </div>
        </div>
      )}
    </span>
  );
}
