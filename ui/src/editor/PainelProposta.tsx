// Painel fixo na lateral direita da nota com o resumo da edição proposta por uma
// IA (AIE-49): autor, descrição, totais, Aceitar tudo e Recusar tudo, mais a
// lista de trechos, que leva ao trecho no texto e o destaca.
import { useEffect, useRef, type KeyboardEvent } from "react";
import {
  Check,
  ChevronDown,
  ChevronUp,
  PanelRightClose,
  PanelRightOpen,
  Sparkles,
  X,
} from "lucide-react";
import type { Proposta } from "./apiNotas";
import type { InfoTrecho, ResumoProposta } from "./proposta";

interface PropsPainelProposta {
  proposta: Proposta;
  resumo: ResumoProposta | null;
  emDiff: boolean;
  notaMudou: boolean;
  trechos: InfoTrecho[];
  /** Índice do trecho ativo na lista; -1 se não há trechos. */
  ativo: number;
  recolhido: boolean;
  aoAlternarRecolher: () => void;
  aoVerDiferenca: () => void;
  aoDescartar: () => void;
  aoAceitarTudo: () => void;
  aoRecusarTudo: () => void;
  aoIrParaTrecho: (indice: number) => void;
  aoAceitarTrecho: (de: number) => void;
  aoRecusarTrecho: (de: number) => void;
}

const ROTULO_TIPO: Record<InfoTrecho["tipo"], string> = {
  troca: "Troca",
  adicao: "Acréscimo",
  remocao: "Remoção",
};

/** "1 trecho" ou "5 trechos". */
function rotuloTrechos(n: number): string {
  return n === 1 ? "1 trecho" : `${n} trechos`;
}

export function PainelProposta({
  proposta,
  resumo,
  emDiff,
  notaMudou,
  trechos,
  ativo,
  recolhido,
  aoAlternarRecolher,
  aoVerDiferenca,
  aoDescartar,
  aoAceitarTudo,
  aoRecusarTudo,
  aoIrParaTrecho,
  aoAceitarTrecho,
  aoRecusarTrecho,
}: PropsPainelProposta) {
  const listaRef = useRef<HTMLOListElement | null>(null);

  // O item ativo acompanha a navegação feita no texto da nota.
  useEffect(() => {
    if (ativo < 0 || recolhido) return;
    const item = listaRef.current?.querySelectorAll<HTMLElement>(".painel-proposta-item")[ativo];
    item?.scrollIntoView?.({ block: "nearest" });
  }, [ativo, recolhido, trechos.length]);

  const total = emDiff ? trechos.length : (resumo?.trechos ?? 0);

  if (recolhido) {
    return (
      <aside
        className="painel-proposta painel-proposta-recolhido"
        role="complementary"
        aria-label="Edição proposta"
      >
        <button
          type="button"
          className="painel-proposta-icone-botao"
          onClick={aoAlternarRecolher}
          title="Mostrar o painel da edição proposta"
          aria-label="Mostrar o painel da edição proposta"
          aria-expanded={false}
        >
          <PanelRightOpen aria-hidden />
        </button>
        <span className="painel-proposta-selo" title={`Edição proposta por ${proposta.origem}`}>
          <Sparkles aria-hidden />
          {emDiff ? <span className="painel-proposta-contagem">{total}</span> : null}
        </span>
        {emDiff ? (
          <>
            <button
              type="button"
              className="painel-proposta-icone-botao painel-proposta-icone-recusar"
              onClick={aoRecusarTudo}
              title="Recusar tudo"
              aria-label="Recusar tudo"
            >
              <X aria-hidden />
            </button>
            <button
              type="button"
              className="painel-proposta-icone-botao painel-proposta-icone-aceitar"
              onClick={aoAceitarTudo}
              title="Aceitar tudo"
              aria-label="Aceitar tudo"
            >
              <Check aria-hidden />
            </button>
          </>
        ) : null}
      </aside>
    );
  }

  function aoTeclarNaLista(evento: KeyboardEvent<HTMLOListElement>) {
    const itens = Array.from(
      listaRef.current?.querySelectorAll<HTMLElement>(".painel-proposta-item") ?? [],
    );
    if (itens.length === 0) return;
    const atual = itens.findIndex((i) => i === document.activeElement);
    let destino = -1;
    if (evento.key === "ArrowDown") destino = Math.min(itens.length - 1, atual + 1);
    else if (evento.key === "ArrowUp") destino = Math.max(0, atual < 0 ? 0 : atual - 1);
    else if (evento.key === "Home") destino = 0;
    else if (evento.key === "End") destino = itens.length - 1;
    if (destino < 0) return;
    evento.preventDefault();
    itens[destino].focus();
    aoIrParaTrecho(destino);
  }

  function irParaVizinho(passo: 1 | -1) {
    if (trechos.length === 0) return;
    aoIrParaTrecho((Math.max(ativo, 0) + passo + trechos.length) % trechos.length);
  }

  return (
    <aside className="painel-proposta" role="complementary" aria-label="Edição proposta">
      <header className="painel-proposta-cabecalho">
        <span className="painel-proposta-selo painel-proposta-selo-grande" aria-hidden>
          <Sparkles />
        </span>
        <div className="painel-proposta-titulo">
          <h2>Edição proposta</h2>
          <span className="legenda">por {proposta.origem}</span>
        </div>
        <button
          type="button"
          className="painel-proposta-icone-botao"
          onClick={aoAlternarRecolher}
          title="Recolher o painel"
          aria-label="Recolher o painel"
          aria-expanded
        >
          <PanelRightClose aria-hidden />
        </button>
      </header>

      {proposta.motivo ? <p className="painel-proposta-motivo">{proposta.motivo}</p> : null}

      {resumo ? (
        <p className="painel-proposta-totais">
          <span>{rotuloTrechos(emDiff ? trechos.length : resumo.trechos)}</span>
          <span className="painel-proposta-mais" title="Linhas adicionadas">
            +{resumo.linhasAdicionadas}
          </span>
          <span className="painel-proposta-menos" title="Linhas removidas">
            −{resumo.linhasRemovidas}
          </span>
        </p>
      ) : null}

      {notaMudou ? (
        <p className="painel-proposta-aviso" role="status">
          A nota mudou depois da proposta. O diff mostra a diferença para o texto atual.
        </p>
      ) : null}

      <div className="painel-proposta-acoes">
        {emDiff ? (
          <>
            <button type="button" className="botao" onClick={aoRecusarTudo}>
              <X aria-hidden />
              Recusar tudo
            </button>
            <button type="button" className="botao botao-primario" onClick={aoAceitarTudo}>
              <Check aria-hidden />
              Aceitar tudo
            </button>
          </>
        ) : (
          <>
            <button type="button" className="botao" onClick={aoDescartar}>
              Descartar proposta
            </button>
            <button type="button" className="botao botao-primario" onClick={aoVerDiferenca}>
              Ver diferença
            </button>
          </>
        )}
      </div>

      {emDiff && trechos.length > 0 ? (
        <section className="painel-proposta-trechos" aria-label="Trechos propostos">
          <div className="painel-proposta-navegar">
            <span className="painel-proposta-subtitulo" id="painel-proposta-lista-titulo">
              Trechos
            </span>
            <span className="legenda painel-proposta-posicao" aria-live="polite">
              {Math.max(ativo, 0) + 1} de {trechos.length}
            </span>
            <button
              type="button"
              className="painel-proposta-icone-botao"
              onClick={() => irParaVizinho(-1)}
              title="Trecho anterior (Alt+P)"
              aria-label="Trecho anterior"
            >
              <ChevronUp aria-hidden />
            </button>
            <button
              type="button"
              className="painel-proposta-icone-botao"
              onClick={() => irParaVizinho(1)}
              title="Próximo trecho (Alt+N)"
              aria-label="Próximo trecho"
            >
              <ChevronDown aria-hidden />
            </button>
          </div>
          <ol
            className="painel-proposta-lista"
            ref={listaRef}
            aria-labelledby="painel-proposta-lista-titulo"
            onKeyDown={aoTeclarNaLista}
          >
            {trechos.map((trecho) => (
              <li
                key={trecho.de}
                className="painel-proposta-linha"
                data-ativo={trecho.indice === ativo ? "true" : undefined}
              >
                <button
                  type="button"
                  className="painel-proposta-item"
                  aria-current={trecho.indice === ativo ? "true" : undefined}
                  onClick={() => aoIrParaTrecho(trecho.indice)}
                >
                  <span className="painel-proposta-item-topo">
                    <span className="painel-proposta-numero">{trecho.indice + 1}</span>
                    <span className="painel-proposta-tipo">{ROTULO_TIPO[trecho.tipo]}</span>
                    <span className="legenda">linha {trecho.linha}</span>
                  </span>
                  <span className="painel-proposta-previa">{trecho.previa || "(linha em branco)"}</span>
                  <span className="painel-proposta-item-totais">
                    {trecho.linhasAdicionadas > 0 ? (
                      <span className="painel-proposta-mais">+{trecho.linhasAdicionadas}</span>
                    ) : null}
                    {trecho.linhasRemovidas > 0 ? (
                      <span className="painel-proposta-menos">−{trecho.linhasRemovidas}</span>
                    ) : null}
                  </span>
                </button>
                <span className="painel-proposta-item-acoes">
                  <button
                    type="button"
                    className="painel-proposta-icone-botao painel-proposta-icone-recusar"
                    onClick={() => aoRecusarTrecho(trecho.de)}
                    title={`Recusar o trecho ${trecho.indice + 1}`}
                    aria-label={`Recusar o trecho ${trecho.indice + 1}`}
                  >
                    <X aria-hidden />
                  </button>
                  <button
                    type="button"
                    className="painel-proposta-icone-botao painel-proposta-icone-aceitar"
                    onClick={() => aoAceitarTrecho(trecho.de)}
                    title={`Aceitar o trecho ${trecho.indice + 1}`}
                    aria-label={`Aceitar o trecho ${trecho.indice + 1}`}
                  >
                    <Check aria-hidden />
                  </button>
                </span>
              </li>
            ))}
          </ol>
          <p className="legenda painel-proposta-dica">
            Alt+N e Alt+P navegam. Alt+A aceita e Alt+R recusa o trecho ativo.
          </p>
        </section>
      ) : null}
    </aside>
  );
}
