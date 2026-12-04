import type { ReactNode } from "react";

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
            <div className="screen-header-segmentado" role="tablist" aria-label="Visões">
              {visoes.map((v) => (
                <button
                  key={v.id}
                  type="button"
                  role="tab"
                  aria-selected={v.id === visaoAtiva}
                  className="screen-header-segmento"
                  onClick={() => aoMudarVisao(v.id)}
                >
                  {v.rotulo}
                </button>
              ))}
            </div>
          ) : null}
          {acoes ? <div className="screen-header-acoes">{acoes}</div> : null}
        </div>
      ) : null}
    </header>
  );
}
