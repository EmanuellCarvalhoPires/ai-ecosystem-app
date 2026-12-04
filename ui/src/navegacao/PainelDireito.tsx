// Painel lateral direito da casca (AIE-70): uma coluna de cards da nota ativa, sempre visível.
// Hoje: Sumário, Agrupamento e Menções (e os Links de saída, recolhido). Para acrescentar uma
// função nova, crie um card com `CardRecolhivel` e liste-o em `CartoesDaNota`.
import { Fragment, useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { FileText } from "lucide-react";
import { assinarSumario, obterEditor, pedirDestino, sumarioAtual, type DestinoNota } from "../editor/registroEditores";
import { CardAgrupamento } from "./cards/CardAgrupamento";
import { CardRecolhivel } from "./cards/CardRecolhivel";
import { LinksSaida, Mencoes } from "./Mencoes";
import { ORDEM_CARDS_NOTA, type IdCardNota } from "./ordemCardsNota";
import type { ItemSumario } from "./sumario";

/** Sumário ao vivo da nota, publicado pelo editor dela. */
function Sumario({ caminho }: { caminho: string }) {
  const [itens, setItens] = useState<ItemSumario[]>(() => sumarioAtual(caminho));

  useEffect(() => {
    setItens(sumarioAtual(caminho));
    return assinarSumario(caminho, setItens);
  }, [caminho]);

  if (itens.length === 0) return <p className="legenda">Esta nota não tem títulos.</p>;
  return (
    <ul className="lista-painel" aria-label="Sumário">
      {itens.map((item) => (
        <li key={`${item.linha}-${item.texto}`}>
          <button
            type="button"
            className="painel-direito-item sumario-item"
            style={{ "--nivel": item.nivel } as CSSProperties}
            title={item.texto}
            onClick={() => {
              pedirDestino(caminho, { linha: item.linha });
              obterEditor(caminho)?.focar();
            }}
          >
            {item.texto}
          </button>
        </li>
      ))}
    </ul>
  );
}

/** Os cards de uma nota, na ordem em que aparecem. */
function CartoesDaNota({
  caminho,
  aoAbrirNota,
  aoAbrirArquivo,
  aoGerenciarAgrupamentos,
  aoDestravarSegredos,
}: {
  caminho: string;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoAbrirArquivo: (caminho: string, novaAba?: boolean) => void;
  aoGerenciarAgrupamentos: () => void;
  aoDestravarSegredos: () => void;
}) {
  const cards: Record<IdCardNota, ReactNode> = {
    sumario: (
      <CardRecolhivel id="sumario" titulo="Sumário">
        <Sumario caminho={caminho} />
      </CardRecolhivel>
    ),
    agrupamento: (
      <CardAgrupamento caminho={caminho} aoGerenciar={aoGerenciarAgrupamentos} aoDestravar={aoDestravarSegredos} />
    ),
    mencoes: (
      <CardRecolhivel id="mencoes" titulo="Menções a esta nota">
        <Mencoes caminho={caminho} aoAbrirNota={aoAbrirNota} />
      </CardRecolhivel>
    ),
    "links-saida": (
      <CardRecolhivel id="links-saida" titulo="Links de saída" padraoRecolhido>
        <LinksSaida caminho={caminho} aoAbrirNota={aoAbrirNota} aoAbrirArquivo={aoAbrirArquivo} />
      </CardRecolhivel>
    ),
  };
  return (
    <>
      {ORDEM_CARDS_NOTA.map((id) => (
        <Fragment key={id}>{cards[id]}</Fragment>
      ))}
    </>
  );
}

export function PainelDireito({
  notaAtiva,
  aoAbrirNota,
  aoAbrirArquivo,
  aoGerenciarAgrupamentos,
  aoDestravarSegredos,
}: {
  /** Caminho da nota da aba ativa; null se a aba ativa não é nota. */
  notaAtiva: string | null;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoAbrirArquivo: (caminho: string, novaAba?: boolean) => void;
  aoGerenciarAgrupamentos: () => void;
  aoDestravarSegredos: () => void;
}) {
  return (
    <div className="painel-direito-conteudo painel-lateral">
      {notaAtiva === null ? (
        <div className="card-nota-vazio painel-lateral-vazio">
          <FileText className="icone-lg" strokeWidth={1.75} aria-hidden />
          <p className="legenda">Abra uma nota para ver as variáveis, o sumário e as menções.</p>
        </div>
      ) : (
        // A chave refaz os cards ao trocar de nota: cada nota começa com a prévia desligada.
        <CartoesDaNota
          key={notaAtiva}
          caminho={notaAtiva}
          aoAbrirNota={aoAbrirNota}
          aoAbrirArquivo={aoAbrirArquivo}
          aoGerenciarAgrupamentos={aoGerenciarAgrupamentos}
          aoDestravarSegredos={aoDestravarSegredos}
        />
      )}
    </div>
  );
}
