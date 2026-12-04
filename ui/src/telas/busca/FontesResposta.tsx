import { useCallback, useEffect, useId, useRef, useState } from "react";
import { ChevronRight, ExternalLink, Info } from "lucide-react";
import type { Fonte } from "./apiBusca";
import { encurtarCaminho, rotuloOrigem } from "./estadoBusca";
import { ICONES_ORIGEM } from "./iconesBusca";
import { Recolhivel } from "./Recolhivel";

/** Quantos chips aparecem na linha recolhida; o resto vira "+N". */
const CHIPS_VISIVEIS = 3;
/** Tempo do destaque da fonte que a citação apontou. */
const DURACAO_DESTAQUE_MS = 2200;
/** Espera a altura terminar de abrir antes de rolar até a fonte. */
const ESPERA_ABRIR_MS = 200;

/** Pedido para abrir as fontes e levar até a número `n` (o `tick` repete o pedido da mesma fonte). */
export interface PedidoFonte {
  n: number;
  tick: number;
}

function movimentoReduzido(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * Fontes da resposta (AIE-61): uma linha "Fontes (N)" recolhida, com chips pequenos (ícone da
 * origem e título); ao abrir, uma lista compacta, uma linha por fonte. Clicar numa citação [n] do
 * texto abre a lista, rola até a fonte e a destaca.
 */
export function FontesResposta({
  fontes,
  pedido,
  aoAbrir,
}: {
  fontes: readonly Fonte[];
  pedido: PedidoFonte | null;
  aoAbrir: (f: Fonte) => void;
}) {
  const [aberto, setAberto] = useState(false);
  const [destaque, setDestaque] = useState<number | null>(null);
  const idBase = useId();
  const idCorpo = `${idBase}-corpo`;
  const limpar = useRef<number | null>(null);

  /** Rola até a linha da fonte `n` (depois de a lista abrir), foca e destaca por um instante. */
  const levarAte = useCallback(
    (n: number, listaJaAberta: boolean): number => {
      const reduzido = movimentoReduzido();
      return window.setTimeout(
        () => {
          const linha = document.getElementById(`${idBase}-fonte-${n}`);
          if (linha === null) return;
          linha.scrollIntoView({ block: "center", behavior: reduzido ? "auto" : "smooth" });
          linha.focus({ preventScroll: true });
          setDestaque(n);
          if (limpar.current !== null) window.clearTimeout(limpar.current);
          limpar.current = window.setTimeout(() => setDestaque(null), DURACAO_DESTAQUE_MS);
        },
        listaJaAberta || reduzido ? 0 : ESPERA_ABRIR_MS,
      );
    },
    [idBase],
  );

  // Pedido de uma citação do texto: abre a lista e leva até a fonte.
  useEffect(() => {
    if (pedido === null) return;
    setAberto(true);
    const t = levarAte(pedido.n, false);
    return () => window.clearTimeout(t);
  }, [pedido, levarAte]);

  useEffect(
    () => () => {
      if (limpar.current !== null) window.clearTimeout(limpar.current);
    },
    [],
  );

  if (fontes.length === 0) return null;
  const resto = fontes.length - CHIPS_VISIVEIS;

  function revelar(n: number) {
    setAberto(true);
    levarAte(n, aberto);
  }

  return (
    <section className="busca-fontes" aria-label="Fontes">
      <div className="busca-fontes-topo">
        <button
          type="button"
          className="busca-fontes-alternar"
          aria-expanded={aberto}
          aria-controls={idCorpo}
          onClick={() => setAberto((a) => !a)}
        >
          <ChevronRight className="icone-sm busca-seta" aria-hidden />
          Fontes ({fontes.length})
        </button>
        {!aberto && (
          <ul className="busca-chips" aria-label="Fontes usadas">
            {fontes.slice(0, CHIPS_VISIVEIS).map((f) => {
              const Icone = ICONES_ORIGEM[f.origem] ?? Info;
              return (
                <li key={f.n}>
                  <button type="button" className="busca-chip-fonte" onClick={() => revelar(f.n)} title={`${rotuloOrigem(f.origem)}: ${f.titulo}`}>
                    <Icone className="icone-sm" aria-hidden />
                    <span className="busca-chip-titulo">{f.titulo}</span>
                  </button>
                </li>
              );
            })}
            {resto > 0 && (
              <li>
                <button type="button" className="busca-chip-fonte busca-chip-mais" onClick={() => setAberto(true)}>
                  +{resto}
                </button>
              </li>
            )}
          </ul>
        )}
      </div>
      <Recolhivel id={idCorpo} aberto={aberto}>
        <ol className="busca-fontes-lista">
          {fontes.map((f) => {
            const Icone = ICONES_ORIGEM[f.origem] ?? Info;
            return (
              <li key={f.n} id={`${idBase}-fonte-${f.n}`} tabIndex={-1} className={destaque === f.n ? "busca-fonte-linha is-destaque" : "busca-fonte-linha"}>
                <span className="busca-fonte-numero">{f.n}</span>
                <Icone className="icone-sm busca-fonte-icone" aria-hidden />
                <span className="busca-fonte-titulo" title={f.trecho !== "" ? f.trecho : f.titulo}>
                  {f.titulo}
                </span>
                <span className="busca-fonte-meta">
                  <span className="busca-fonte-origem">{rotuloOrigem(f.origem)}</span>
                  <span className="busca-fonte-caminho" title={f.link.alvo}>
                    {encurtarCaminho(f.link.alvo, 60)}
                  </span>
                </span>
                <button
                  type="button"
                  className="busca-fonte-abrir"
                  onClick={() => aoAbrir(f)}
                  aria-label={`Abrir a fonte ${f.n}: ${f.titulo}`}
                  title="Abrir"
                >
                  <ExternalLink className="icone-sm" aria-hidden />
                </button>
              </li>
            );
          })}
        </ol>
      </Recolhivel>
    </section>
  );
}
