// Editor Markdown da nota adesiva (CodeMirror com o live preview do app): checklist clicável,
// Ctrl+Enter marca a caixa da linha, [[wikilinks]] e links coloridos. Sem a casca: serve para a
// nota aberta no módulo e para a janela flutuante. O texto vem de `useEdicaoNota`.
import { useEffect, useRef } from "react";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { extensoesLivePreview } from "../../editor/livePreview";
import { extensaoMarkdown } from "../../editor/markdown";
import { alternarTarefaNaLinha } from "./notasLogica";
import { ComDitado } from "../../ditado/BotaoDitado";

export interface PropsEditorSticky {
  /** Texto mostrado quando a `revisao` muda (e na montagem). */
  textoInicial: string;
  revisao: number;
  /** Chamado a cada alteração do usuário com o texto inteiro. */
  aoMudar: (texto: string) => void;
  /** Chamado ao clicar num [[wikilink]] ou link interno. */
  aoAbrirLink?: (alvo: string, novaAba?: boolean) => void;
  /** Leva o cursor ao fim do texto ao montar. */
  autoFoco?: boolean;
  /** Nome acessível do campo de texto. */
  rotulo?: string;
  classeExtra?: string;
}

/** Marca ou desmarca a caixa de tarefa da linha do cursor; true se havia caixa. */
function alternarCaixaDaLinha(view: EditorView): boolean {
  const linha = view.state.doc.lineAt(view.state.selection.main.head);
  const novo = alternarTarefaNaLinha(linha.text, 0);
  if (novo === linha.text) return false;
  view.dispatch({ changes: { from: linha.from, to: linha.to, insert: novo } });
  return true;
}

export function EditorSticky({
  textoInicial,
  revisao,
  aoMudar,
  aoAbrirLink,
  autoFoco = false,
  rotulo = "Texto da nota, em Markdown",
  classeExtra,
}: PropsEditorSticky) {
  const pai = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const aoMudarRef = useRef(aoMudar);
  const aoAbrirLinkRef = useRef(aoAbrirLink);
  const inicialRef = useRef({ texto: textoInicial, autoFoco, rotulo });
  useEffect(() => {
    aoMudarRef.current = aoMudar;
    aoAbrirLinkRef.current = aoAbrirLink;
  });

  // Cria o editor uma vez; o texto muda de fora pelo efeito seguinte.
  useEffect(() => {
    const raiz = pai.current;
    if (raiz === null) return;
    const { texto, autoFoco: focar, rotulo: nome } = inicialRef.current;
    const view = new EditorView({
      parent: raiz,
      state: EditorState.create({
        doc: texto,
        extensions: [
          history(),
          keymap.of([
            { key: "Mod-Enter", run: alternarCaixaDaLinha, preventDefault: true },
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          extensaoMarkdown(),
          EditorView.lineWrapping,
          ...extensoesLivePreview({
            resolvido: () => undefined,
            aoAbrirArquivo: (alvo, novaAba) => aoAbrirLinkRef.current?.(alvo, novaAba),
          }),
          EditorView.contentAttributes.of({ "aria-label": nome, "aria-multiline": "true" }),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) aoMudarRef.current(u.state.doc.toString());
          }),
        ],
      }),
    });
    viewRef.current = view;
    if (focar) {
      view.dispatch({ selection: { anchor: view.state.doc.length } });
      view.focus();
    }
    return () => {
      view.destroy();
      viewRef.current = null;
    };
  }, []);

  // Troca o texto de fora (recarregar do disco ou mudança feita em outro lugar).
  useEffect(() => {
    const view = viewRef.current;
    if (view === null) return;
    const atual = view.state.doc.toString();
    if (atual === textoInicial) return;
    view.dispatch({ changes: { from: 0, to: atual.length, insert: textoInicial } });
    // O texto trocado de fora não conta como edição do usuário: quem chamou já o conhece.
  }, [revisao, textoInicial]);

  return (
    <ComDitado>
      <div ref={pai} className={classeExtra ? `sn-editor ${classeExtra}` : "sn-editor"} />
    </ComDitado>
  );
}
