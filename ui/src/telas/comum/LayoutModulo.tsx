import { useId, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { ChevronDown, X } from "lucide-react";
import { ScreenHeader } from "../../componentes/ScreenHeader";

/**
 * Layout comum das telas de módulo: lista lateral opcional, área principal com
 * cabeçalho (título e ações) e painel de detalhe opcional à direita.
 *
 * Cada coluna tem rolagem própria e o cabeçalho da área principal fica fixo. O
 * arranjo responde à largura do próprio módulo (container query em
 * `modulos.css`), não à da janela:
 * - larga: lateral, principal e detalhe lado a lado;
 * - média: o detalhe vira gaveta sobreposta (`detalheModo="gaveta"`) ou seção
 *   abaixo da área principal (`detalheModo="secao"`);
 * - estreita: a lista lateral vira um seletor recolhível no topo.
 */
export function LayoutModulo({
  titulo,
  meta,
  acoes,
  lateral,
  rotuloLateral,
  itemAtual,
  principal,
  detalhe,
  rotuloDetalhe,
  detalheModo = "gaveta",
  corpoAjustado = false,
  aoFecharDetalhe,
}: {
  titulo: string;
  meta?: ReactNode;
  acoes?: ReactNode;
  lateral?: ReactNode;
  /** Nome da lista lateral, mostrado no seletor que a recolhe em largura estreita. */
  rotuloLateral?: string;
  /** Item escolhido na lista lateral, mostrado ao lado do rótulo no seletor. */
  itemAtual?: string | null;
  principal: ReactNode;
  detalhe?: ReactNode;
  /** Nome acessível do painel de detalhe. */
  rotuloDetalhe?: string;
  /** Em largura menor: "gaveta" sobrepõe o detalhe; "secao" o põe abaixo da área principal. */
  detalheModo?: "gaveta" | "secao";
  /** A área principal não rola: quem a preenche (ex.: quadro Kanban) ocupa a altura e rola por dentro. */
  corpoAjustado?: boolean;
  aoFecharDetalhe?: () => void;
}) {
  const [lateralAberta, setLateralAberta] = useState(false);
  const idLateral = useId();

  // Escolher um item da lista recolhe o seletor (em largura estreita).
  function aoClicarLateral(evento: MouseEvent<HTMLDivElement>) {
    const alvo = evento.target;
    if (!(alvo instanceof Element)) return;
    const item = alvo.closest(".item-lista-modulo");
    if (item !== null && !item.hasAttribute("aria-expanded")) setLateralAberta(false);
  }

  // Esc fecha a gaveta sobreposta, menos durante a edição de um campo.
  function aoTeclarDetalhe(evento: KeyboardEvent<HTMLElement>) {
    if (evento.key !== "Escape" || !aoFecharDetalhe) return;
    if (window.getComputedStyle(evento.currentTarget).position !== "absolute") return;
    const alvo = evento.target;
    if (alvo instanceof HTMLElement && alvo.matches("input, textarea, select")) return;
    aoFecharDetalhe();
  }

  return (
    <div className="layout-modulo">
      <div className="layout-modulo-grade" data-detalhe={detalhe ? detalheModo : undefined}>
        {lateral ? (
          <aside
            className="layout-modulo-lateral"
            data-aberta={lateralAberta ? "true" : undefined}
            aria-label={`${titulo}: lista`}
          >
            <button
              type="button"
              className="layout-modulo-lateral-alternar"
              aria-expanded={lateralAberta}
              aria-controls={idLateral}
              onClick={() => setLateralAberta((aberta) => !aberta)}
            >
              <span className="layout-modulo-lateral-rotulo">{rotuloLateral ?? titulo}</span>
              {itemAtual ? <span className="layout-modulo-lateral-atual">{itemAtual}</span> : null}
              <ChevronDown className="icone-sm layout-modulo-lateral-seta" strokeWidth={1.75} aria-hidden />
            </button>
            <div id={idLateral} className="layout-modulo-lateral-corpo" onClick={aoClicarLateral}>
              {lateral}
            </div>
          </aside>
        ) : null}
        <main className="layout-modulo-principal">
          <ScreenHeader titulo={titulo} meta={meta} acoes={acoes} />
          <div className={corpoAjustado ? "layout-modulo-corpo layout-modulo-corpo-ajustado" : "layout-modulo-corpo"}>
            {principal}
          </div>
        </main>
        {detalhe ? (
          <>
            {aoFecharDetalhe && detalheModo === "gaveta" ? (
              <div className="layout-modulo-veu" aria-hidden onClick={aoFecharDetalhe} />
            ) : null}
            <aside className="layout-modulo-detalhe" aria-label={rotuloDetalhe ?? "Detalhe"} onKeyDown={aoTeclarDetalhe}>
              {aoFecharDetalhe && (
                <div className="layout-modulo-detalhe-topo">
                  <button type="button" className="botao-icone-modulo" aria-label="Fechar detalhe" onClick={aoFecharDetalhe}>
                    <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                  </button>
                </div>
              )}
              {detalhe}
            </aside>
          </>
        ) : null}
      </div>
    </div>
  );
}
