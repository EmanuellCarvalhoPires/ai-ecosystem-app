// Prévia de uma nota ao passar o mouse com Ctrl ou Cmd sobre um wikilink:
// mostra a nota num CodeMirror somente leitura, rolado até o destino do link.
// Nunca grava nada.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { FileText } from "lucide-react";
import { mensagemDeErro } from "../api";
import { linkResolver, notaLer } from "../editor/apiNotas";
import { posicionarMenu } from "../editor/barra/posicionar";
import { extensoesLivePreview } from "../editor/livePreview";
import { extensaoMarkdown } from "../editor/markdown";
import type { DestinoNota } from "../editor/registroEditores";
import { linhaDoDestino, separarAlvo } from "./sumario";

/** Distância entre o ponteiro e o canto da prévia. */
const AFASTAMENTO_PX = 12;
/** Tempo máximo de análise sintática ao procurar um título. */
const TEMPO_ARVORE_MS = 200;

type Carga =
  | { tipo: "carregando" }
  | { tipo: "nao-encontrada" }
  | { tipo: "erro"; mensagem: string }
  | { tipo: "arquivo"; caminho: string }
  | { tipo: "nota"; caminho: string; texto: string };

/** Nome do arquivo sem a pasta e sem ".md". */
function nomeDoArquivo(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1).replace(/\.md$/i, "");
}

export function PreviaNota({
  alvo,
  origem,
  x,
  y,
  aoAbrir,
  aoEntrar,
  aoSair,
  aoFechar,
}: {
  /** Alvo do wikilink, como escrito (pode ter "#seção" ou "#^bloco"). */
  alvo: string;
  /** Nota de onde o link sai. */
  origem: string;
  /** Posição do ponteiro na janela. */
  x: number;
  y: number;
  aoAbrir: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoEntrar: () => void;
  aoSair: () => void;
  aoFechar: () => void;
}) {
  const [carga, setCarga] = useState<Carga>({ tipo: "carregando" });
  const [posicao, setPosicao] = useState({ x: x + AFASTAMENTO_PX, y: y + AFASTAMENTO_PX });
  const caixaRef = useRef<HTMLDivElement | null>(null);
  const corpoRef = useRef<HTMLDivElement | null>(null);
  const aoFecharRef = useRef(aoFechar);
  const separado = useMemo(() => separarAlvo(alvo), [alvo]);

  useLayoutEffect(() => {
    aoFecharRef.current = aoFechar;
  });

  // Resolve o link e lê a nota; respostas de um alvo anterior são descartadas.
  useEffect(() => {
    let vivo = true;
    const nota = separado.nota || origem;
    linkResolver(nota, origem)
      .then(async (caminho): Promise<Carga> => {
        if (caminho === null) return { tipo: "nao-encontrada" };
        if (!caminho.toLowerCase().endsWith(".md")) return { tipo: "arquivo", caminho };
        const lida = await notaLer(caminho);
        return { tipo: "nota", caminho, texto: lida.texto };
      })
      .then((nova) => {
        if (vivo) setCarga(nova);
      })
      .catch((erro: unknown) => {
        if (vivo) setCarga({ tipo: "erro", mensagem: mensagemDeErro(erro) });
      });
    return () => {
      vivo = false;
    };
  }, [separado, origem]);

  // Editor somente leitura da nota, rolado até o destino.
  useEffect(() => {
    const corpo = corpoRef.current;
    if (carga.tipo !== "nota" || !corpo) return;
    const v = new EditorView({
      parent: corpo,
      state: EditorState.create({
        doc: carga.texto,
        extensions: [
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          extensaoMarkdown(),
          EditorView.lineWrapping,
          ...extensoesLivePreview({ resolvido: () => undefined }),
          EditorView.contentAttributes.of({ "aria-label": "Texto da prévia" }),
        ],
      }),
    });
    const destino = separado.destino;
    if (destino) {
      const state = v.state;
      const numero = linhaDoDestino(
        state.doc,
        () => ensureSyntaxTree(state, state.doc.length, TEMPO_ARVORE_MS) ?? syntaxTree(state),
        destino,
      );
      if (numero !== null) {
        const linha = state.doc.line(numero);
        v.dispatch({ effects: EditorView.scrollIntoView(linha.from, { y: "start", yMargin: 48 }) });
      }
    }
    return () => v.destroy();
  }, [carga, separado]);

  // Mantém a prévia dentro da janela, perto do ponteiro, inclusive quando o tamanho muda.
  useLayoutEffect(() => {
    const caixa = caixaRef.current;
    if (!caixa) return;
    function reposicionar() {
      if (!caixa) return;
      const nova = posicionarMenu(
        { x: x + AFASTAMENTO_PX, y, largura: 0, altura: AFASTAMENTO_PX },
        { largura: caixa.offsetWidth, altura: caixa.offsetHeight },
        { largura: window.innerWidth, altura: window.innerHeight },
      );
      setPosicao((atual) => (atual.x === nova.x && atual.y === nova.y ? atual : nova));
    }
    reposicionar();
    const observador = new ResizeObserver(reposicionar);
    observador.observe(caixa);
    return () => observador.disconnect();
  }, [x, y]);

  // Esc fecha.
  useEffect(() => {
    function aoTeclar(evento: KeyboardEvent) {
      if (evento.key === "Escape") aoFecharRef.current();
    }
    window.addEventListener("keydown", aoTeclar);
    return () => window.removeEventListener("keydown", aoTeclar);
  }, []);

  const caminho = carga.tipo === "nota" || carga.tipo === "arquivo" ? carga.caminho : null;

  function abrir(novaAba = false) {
    if (caminho === null) return;
    aoAbrir(caminho, carga.tipo === "nota" ? (separado.destino ?? undefined) : undefined, novaAba);
    aoFechar();
  }

  return (
    <div
      ref={caixaRef}
      className="previa-nota"
      role="dialog"
      aria-label="Prévia da nota"
      style={{ left: posicao.x, top: posicao.y }}
      onMouseEnter={aoEntrar}
      onMouseLeave={aoSair}
    >
      {carga.tipo === "carregando" ? (
        <p className="previa-nota-aviso legenda" role="status">
          Carregando a prévia...
        </p>
      ) : null}
      {carga.tipo === "nao-encontrada" ? (
        <p className="previa-nota-aviso legenda" role="status">
          Nota não encontrada.
        </p>
      ) : null}
      {carga.tipo === "erro" ? (
        <p className="previa-nota-aviso" role="alert">
          {carga.mensagem}
        </p>
      ) : null}
      {carga.tipo === "arquivo" ? (
        <div className="previa-nota-cabecalho">
          <FileText aria-hidden />
          <span className="previa-nota-nome">{nomeDoArquivo(carga.caminho)}</span>
          <button
            type="button"
            className="botao"
            onClick={() => abrir(false)}
            onMouseDown={(e) => {
              if (e.button === 1) e.preventDefault();
            }}
            onAuxClick={(e) => {
              if (e.button === 1) {
                e.preventDefault();
                abrir(true);
              }
            }}
          >
            Abrir
          </button>
        </div>
      ) : null}
      {carga.tipo === "nota" ? (
        <>
          <div className="previa-nota-cabecalho">
            <FileText aria-hidden />
            <button
              type="button"
              className="previa-nota-nome previa-nota-abrir"
              onClick={() => abrir(false)}
              onMouseDown={(e) => {
                if (e.button === 1) e.preventDefault();
              }}
              onAuxClick={(e) => {
                if (e.button === 1) {
                  e.preventDefault();
                  abrir(true);
                }
              }}
            >
              {nomeDoArquivo(carga.caminho)}
            </button>
          </div>
          <div className="previa-nota-corpo" ref={corpoRef} />
        </>
      ) : null}
    </div>
  );
}
