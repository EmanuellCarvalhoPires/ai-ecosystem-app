import type { KeyboardEvent, ReactNode } from "react";

export interface VisaoScreenHeader {
  id: string;
  rotulo: string;
}

/**
 * Cabeçalho único da zona 5 (componente ScreenHeader do Design System):
 * altura fixa 56px, título em `screen-title`, meta opcional em `ui-small`,
 * seletor segmentado de visões opcional e ações alinhadas à direita.
 */
export function ScreenHeader({
  titulo,
  icone,
  selo,
  meta,
  visoes,
  visaoAtiva,
  aoMudarVisao,
  acoes,
  classeExtra,
}: {
  titulo: string;
  /** Ícone opcional exibido antes do título. */
  icone?: ReactNode;
  /** Selo curto ao lado do título (ex.: chave do quadro `AIE` ou estado). */
  selo?: ReactNode;
  /** Uma linha curta de metadados ou descrição da tela. */
  meta?: ReactNode;
  /** Controle segmentado de visões (ex.: Conversa, Markdown, Bruto). */
  visoes?: readonly VisaoScreenHeader[];
  visaoAtiva?: string;
  aoMudarVisao?: (id: string) => void;
  /** Ações alinhadas à direita (busca, botões discretos/secundários, até um primário, menu). */
  acoes?: ReactNode;
  classeExtra?: string;
}) {
  function aoTeclarSegmento(evento: KeyboardEvent<HTMLDivElement>) {
    if (!visoes || visoes.length === 0 || !aoMudarVisao) return;
    const atual = Math.max(0, visoes.findIndex((v) => v.id === visaoAtiva));
    let destino: number | null = null;
    if (evento.key === "ArrowRight") destino = (atual + 1) % visoes.length;
    else if (evento.key === "ArrowLeft") destino = (atual - 1 + visoes.length) % visoes.length;
    else if (evento.key === "Home") destino = 0;
    else if (evento.key === "End") destino = visoes.length - 1;
    if (destino === null) return;
    evento.preventDefault();
    aoMudarVisao(visoes[destino].id);
    evento.currentTarget.querySelectorAll<HTMLElement>('[role="tab"]')[destino]?.focus();
  }

  return (
    <header className={classeExtra ? `screen-header ${classeExtra}` : "screen-header"}>
      <div className="screen-header-esquerda">
        <div className="screen-header-titulo-linha">
          {icone ? <span className="screen-header-icone">{icone}</span> : null}
          <h1 className="screen-header-titulo" title={titulo}>
            {titulo}
          </h1>
          {selo ? <div className="screen-header-selo">{selo}</div> : null}
        </div>
        {meta ? <p className="screen-header-meta">{meta}</p> : null}
      </div>

      {(visoes && visoes.length > 0) || acoes ? (
        <div className="screen-header-direita">
          {visoes && visoes.length > 0 && aoMudarVisao ? (
            <div
              className="screen-header-segmentado"
              role="tablist"
              aria-label="Visões"
              onKeyDown={aoTeclarSegmento}
            >
              {visoes.map((v, indice) => {
                const selecionada = v.id === visaoAtiva || (visaoAtiva === undefined && indice === 0);
                return (
                  <button
                    key={v.id}
                    type="button"
                    role="tab"
                    aria-selected={v.id === visaoAtiva}
                    tabIndex={selecionada ? 0 : -1}
                    className="screen-header-segmento"
                    onClick={() => aoMudarVisao(v.id)}
                  >
                    {v.rotulo}
                  </button>
                );
              })}
            </div>
          ) : null}
          {acoes ? <div className="screen-header-acoes">{acoes}</div> : null}
        </div>
      ) : null}
    </header>
  );
}
