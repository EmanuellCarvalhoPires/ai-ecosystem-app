import { useCallback, useEffect, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from "react";
import {
  ArrowRightToLine,
  CircleX,
  Copy,
  File,
  FileText,
  FolderSearch,
  History,
  PanelLeft,
  PanelRight,
  SquareKanban,
  X,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { Situacao } from "../editor/salvamento";
import { LogoGraphify } from "../componentes/LogoGraphify";
import { extensaoDoCaminho } from "./menuAbrirNota";
import { MenuContexto, type ItemMenu } from "./MenuContexto";
import {
  caminhoDaAba,
  caminhoDaNota,
  caminhoDoArquivo,
  caminhoDoQuadro,
  definicaoDoModulo,
  ehIdAba,
  ehIdArquivo,
  ehIdModulo,
  ehIdQuadro,
  rotuloDaAba,
  type IdAba,
} from "./modulos";

/** Tipo de dado do arraste de abas (o valor é o id da aba). */
const TIPO_ARRASTE = "application/x-aie2-aba";

/** Situações que contam como alterações ainda não gravadas. */
const SITUACOES_PENDENTES: readonly Situacao[] = ["sujo", "salvando"];
/** Situações que indicam um problema com a nota. */
const SITUACOES_ALERTA: readonly Situacao[] = ["conflito", "erro", "apagada"];

/**
 * Índice da aba para onde uma tecla de navegação leva o foco (setas em ciclo,
 * Home e End); null para qualquer outra tecla ou sem abas.
 */
export function proximaAba(total: number, atual: number, tecla: string): number | null {
  if (total <= 0) return null;
  if (tecla === "ArrowRight") return (atual + 1) % total;
  if (tecla === "ArrowLeft") return (atual - 1 + total) % total;
  if (tecla === "Home") return 0;
  if (tecla === "End") return total - 1;
  return null;
}

/** Ícone, rótulo, título e situação de uma aba. */
function dadosDaAba(
  id: IdAba,
  situacoes: Record<string, Situacao>,
): { icone: LucideIcon; ehGraphify: boolean; rotulo: string; titulo: string | undefined; situacao: Situacao | undefined } {
  if (ehIdModulo(id)) {
    const { rotulo, icone } = definicaoDoModulo(id);
    return { icone, ehGraphify: false, rotulo, titulo: undefined, situacao: undefined };
  }
  if (ehIdQuadro(id)) {
    const caminho = caminhoDoQuadro(id);
    return { icone: SquareKanban, ehGraphify: false, rotulo: rotuloDaAba(id), titulo: caminho, situacao: undefined };
  }
  if (ehIdArquivo(id)) {
    const caminho = caminhoDoArquivo(id);
    return {
      icone: File,
      ehGraphify: extensaoDoCaminho(caminho) === "graphify",
      rotulo: rotuloDaAba(id),
      titulo: caminho,
      situacao: situacoes[caminho],
    };
  }
  const caminho = caminhoDaNota(id);
  return { icone: FileText, ehGraphify: false, rotulo: rotuloDaAba(id), titulo: caminho, situacao: situacoes[caminho] };
}

/** Faixa de abas da área central, com os botões dos painéis laterais nas pontas. */
export function BarraAbas({
  abas,
  ativa,
  situacoes,
  esquerdaAberta,
  direitaAberta,
  mostrarBotaoDireita = true,
  direitaDesabilitada = false,
  aoAtivar,
  aoFechar,
  aoAlternarEsquerda,
  aoAlternarDireita,
  aoMover,
  aoFecharOutras,
  aoFecharADireita,
  aoCopiarCaminho,
  aoCopiarCaminhoAbsoluto,
  aoRevelar,
  aoVerHistorico,
}: {
  abas: IdAba[];
  ativa: IdAba | null;
  /** Situação do salvamento de cada nota aberta, pelo caminho. */
  situacoes: Record<string, Situacao>;
  esquerdaAberta: boolean;
  direitaAberta: boolean;
  mostrarBotaoDireita?: boolean;
  direitaDesabilitada?: boolean;
  aoAtivar: (id: IdAba) => void;
  aoFechar: (id: IdAba) => void;
  aoAlternarEsquerda: () => void;
  aoAlternarDireita: () => void;
  /** Move a aba para o índice dado (arrastar e soltar). */
  aoMover: (id: IdAba, indice: number) => void;
  aoFecharOutras: (id: IdAba) => void;
  aoFecharADireita: (id: IdAba) => void;
  aoCopiarCaminho: (caminho: string) => void;
  aoCopiarCaminhoAbsoluto: (caminho: string) => void;
  aoRevelar: (caminho: string) => void;
  aoVerHistorico?: (caminho: string) => void;
}) {
  // Aba sobre a qual se arrasta outra (marca o ponto de soltar) e menu aberto.
  const [alvoSoltar, setAlvoSoltar] = useState<IdAba | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; id: IdAba } | null>(null);
  const fecharMenu = useCallback(() => setMenu(null), []);
  const listaRef = useRef<HTMLDivElement>(null);

  // Mantém a aba ativa à vista: rola só a faixa de abas, na horizontal.
  useEffect(() => {
    const lista = listaRef.current;
    const aba = lista?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
    if (!lista || !aba) return;
    const caixaLista = lista.getBoundingClientRect();
    const caixaAba = aba.getBoundingClientRect();
    if (caixaAba.left < caixaLista.left) lista.scrollLeft += caixaAba.left - caixaLista.left;
    else if (caixaAba.right > caixaLista.right) lista.scrollLeft += caixaAba.right - caixaLista.right;
  }, [ativa, abas]);

  /** Itens do menu de contexto da aba. */
  function itensDoMenu(id: IdAba): ItemMenu[] {
    const itens: ItemMenu[] = [
      { id: "fechar", rotulo: "Fechar", icone: X, atalho: "Ctrl+W", acao: () => aoFechar(id) },
      { id: "fechar-outras", rotulo: "Fechar outras", icone: CircleX, acao: () => aoFecharOutras(id) },
      {
        id: "fechar-direita",
        rotulo: "Fechar abas à direita",
        icone: ArrowRightToLine,
        acao: () => aoFecharADireita(id),
      },
    ];
    const caminho = caminhoDaAba(id);
    if (caminho !== null) {
      itens.push(
        {
          id: "copiar-caminho",
          rotulo: "Copiar caminho relativo",
          icone: Copy,
          separadorAntes: true,
          acao: () => aoCopiarCaminho(caminho),
        },
        {
          id: "copiar-caminho-absoluto",
          rotulo: "Copiar caminho absoluto",
          icone: Copy,
          acao: () => aoCopiarCaminhoAbsoluto(caminho),
        },
        { id: "revelar", rotulo: "Revelar na árvore", icone: FolderSearch, acao: () => aoRevelar(caminho) },
        ...(aoVerHistorico
          ? [{ id: "historico-versao", rotulo: "Histórico de versão", icone: History, acao: () => aoVerHistorico(caminho) }]
          : []),
      );
    }
    return itens;
  }

  return (
    <div className="barra-abas" data-tauri-drag-region>
      <button
        type="button"
        className="botao-painel"
        aria-label="Mostrar ou ocultar o painel esquerdo"
        title="Mostrar ou ocultar o painel esquerdo"
        aria-pressed={esquerdaAberta}
        onClick={aoAlternarEsquerda}
      >
        <PanelLeft aria-hidden />
      </button>
      <div role="tablist" aria-label="Abas abertas" ref={listaRef}>
        {abas.map((id, indice) => {
          const { icone: Icone, ehGraphify, rotulo, titulo, situacao } = dadosDaAba(id, situacoes);

          function aoComecarArrastar(evento: DragEvent<HTMLButtonElement>) {
            evento.dataTransfer.setData(TIPO_ARRASTE, id);
            evento.dataTransfer.effectAllowed = "move";
          }

          function aoArrastarSobre(evento: DragEvent<HTMLButtonElement>) {
            if (!evento.dataTransfer.types.includes(TIPO_ARRASTE)) return;
            evento.preventDefault();
            evento.dataTransfer.dropEffect = "move";
            if (alvoSoltar !== id) setAlvoSoltar(id);
          }

          function aoSoltar(evento: DragEvent<HTMLButtonElement>) {
            const origem = evento.dataTransfer.getData(TIPO_ARRASTE);
            setAlvoSoltar(null);
            if (!ehIdAba(origem)) return;
            evento.preventDefault();
            if (origem !== id) aoMover(origem, indice);
          }

          function aoClicarFechar(evento: MouseEvent<HTMLSpanElement>) {
            evento.stopPropagation();
            aoFechar(id);
          }

          function aoTeclarFechar(evento: KeyboardEvent<HTMLSpanElement>) {
            if (evento.key === "Enter" || evento.key === " ") {
              evento.preventDefault();
              evento.stopPropagation();
              aoFechar(id);
            }
          }

          // Uma só parada de Tab na faixa (a aba ativa); as setas trocam de aba e Delete fecha.
          function aoTeclarAba(evento: KeyboardEvent<HTMLButtonElement>) {
            if (evento.target !== evento.currentTarget) return;
            if (evento.key === "Delete") {
              evento.preventDefault();
              aoFechar(id);
              return;
            }
            const destino = proximaAba(abas.length, indice, evento.key);
            if (destino === null) return;
            evento.preventDefault();
            const alvo = abas[destino];
            aoAtivar(alvo);
            listaRef.current?.querySelectorAll<HTMLElement>('[role="tab"]')[destino]?.focus();
          }

          return (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={id === ativa}
              tabIndex={id === ativa || (ativa === null && indice === 0) ? 0 : -1}
              onKeyDown={aoTeclarAba}
              className={alvoSoltar === id ? "aba-casca aba-alvo-soltar" : "aba-casca"}
              title={titulo}
              draggable
              onDragStart={aoComecarArrastar}
              onDragOver={aoArrastarSobre}
              onDragLeave={() => setAlvoSoltar((atual) => (atual === id ? null : atual))}
              onDrop={aoSoltar}
              onDragEnd={() => setAlvoSoltar(null)}
              onContextMenu={(evento) => {
                evento.preventDefault();
                setMenu({ x: evento.clientX, y: evento.clientY, id });
              }}
              onClick={() => aoAtivar(id)}
              onAuxClick={(evento) => {
                // Clique do meio fecha a aba.
                if (evento.button === 1) {
                  evento.preventDefault();
                  aoFechar(id);
                }
              }}
            >
              {ehGraphify ? <LogoGraphify tamanho={14} /> : <Icone aria-hidden />}
              <span className="aba-rotulo">{rotulo}</span>
              <span
                className={
                  situacao !== undefined &&
                  (SITUACOES_PENDENTES.includes(situacao) || SITUACOES_ALERTA.includes(situacao))
                    ? "aba-fim aba-fim-pendente"
                    : "aba-fim"
                }
              >
                {situacao !== undefined && SITUACOES_PENDENTES.includes(situacao) && (
                  <span className="aba-pendente" role="img" aria-label="Alterações não salvas" />
                )}
                {situacao !== undefined && SITUACOES_ALERTA.includes(situacao) && (
                  <span className="aba-pendente aba-pendente-alerta" role="img" aria-label="Problema com a nota" />
                )}
                <span
                  role="button"
                  tabIndex={-1}
                  className="fechar-aba"
                  aria-label={`Fechar ${rotulo}`}
                  title={`Fechar ${rotulo}`}
                  onClick={aoClicarFechar}
                  onKeyDown={aoTeclarFechar}
                >
                  <X aria-hidden />
                </span>
              </span>
            </button>
          );
        })}
      </div>
      {/* Sem barra de título nativa: o espaço livre da barra de abas move a janela. */}
      <span className="barra-abas-espaco" data-tauri-drag-region />
      {mostrarBotaoDireita && (
        <button
          type="button"
          className="botao-painel"
          aria-label="Mostrar ou ocultar o painel direito"
          title={
            direitaDesabilitada
              ? "Disponível em janelas maiores que 860px"
              : "Mostrar ou ocultar o painel direito"
          }
          aria-pressed={direitaAberta}
          disabled={direitaDesabilitada}
          onClick={aoAlternarDireita}
        >
          <PanelRight aria-hidden />
        </button>
      )}
      {menu !== null && <MenuContexto x={menu.x} y={menu.y} itens={itensDoMenu(menu.id)} aoFechar={fecharMenu} />}
    </div>
  );
}
