import {
  autocompletion,
  closeBrackets,
  type Completion,
  type CompletionContext,
  type CompletionResult,
  type CompletionSource,
} from "@codemirror/autocomplete";
import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { opcaoIconeReferencia } from "./placeholdersAgrupamento";
import { abrirLinkExternoComAviso } from "../links/apiLinksExternos";
import { ehUrlExterna, urlExternaEm } from "../links/urls";
import {
  linkResolver,
  linksSugerir,
  notaTitulos,
  type SugestaoLink,
  type TituloNota,
} from "./apiNotas";

/** Acesso às consultas de links, injetável para permitir testes com um falso. */
export interface ApiLinks {
  sugerir(consulta: string, origem: string, limite: number): Promise<SugestaoLink[]>;
  resolver(link: string, origem: string): Promise<string | null>;
  titulos(caminho: string): Promise<TituloNota[]>;
}

/** Implementação real, ligada aos comandos do aplicativo. */
export const apiLinksReal: ApiLinks = {
  sugerir: linksSugerir,
  resolver: linkResolver,
  titulos: notaTitulos,
};

/** O que o cursor está digitando dentro de um wikilink aberto. */
export type ContextoLink =
  | { modo: "nota"; consulta: string }
  | { modo: "secao"; nota: string; consulta: string };

/** Descobre se o cursor está dentro de um "[[" ainda não fechado e o que está sendo digitado. */
export function contextoDoLink(textoAntesDoCursor: string): ContextoLink | null {
  const achado = /\[\[([^[\]\n]*)$/.exec(textoAntesDoCursor);
  if (!achado) return null;
  const grupo = achado[1];
  // Depois da barra vertical vem o apelido, que não tem sugestão.
  if (grupo.includes("|")) return null;
  // Referência de bloco ([[Nota#^bloco]]) não tem sugestão.
  if (grupo.includes("#^")) return null;
  const cerquilha = grupo.indexOf("#");
  if (cerquilha >= 0) {
    return {
      modo: "secao",
      nota: grupo.slice(0, cerquilha),
      consulta: grupo.slice(cerquilha + 1),
    };
  }
  return { modo: "nota", consulta: grupo };
}

/**
 * Calcula o texto a inserir no lugar da consulta e quanto o cursor deve avançar.
 * Se os colchetes de fechamento já existem logo depois do cursor, não são duplicados
 * e o cursor pula por cima deles.
 */
export function textoDeAplicacao(
  textoLink: string,
  textoDepoisDoCursor: string,
): { inserir: string; deslocamento: number } {
  if (textoDepoisDoCursor.startsWith("]]")) {
    return { inserir: textoLink, deslocamento: textoLink.length + 2 };
  }
  const inserir = textoLink + "]]";
  return { inserir, deslocamento: inserir.length };
}

/** Devolve o alvo do wikilink [[...]] que contém a coluna da linha, ou null. */
export function alvoDoWikilinkEm(linha: string, coluna: number): string | null {
  const regex = /\[\[([^[\]\n]+?)\]\]/g;
  let achado: RegExpExecArray | null;
  while ((achado = regex.exec(linha)) !== null) {
    const inicio = achado.index;
    const fim = inicio + achado[0].length;
    if (coluna >= inicio && coluna <= fim) {
      return achado[1].split("|")[0];
    }
  }
  return null;
}

/** Cria a função que aplica uma opção, fechando o wikilink com "]]" quando falta. */
function aplicador(textoLink: string): NonNullable<Completion["apply"]> {
  return (visao, _completion, de, ate) => {
    const linha = visao.state.doc.lineAt(ate);
    const depois = linha.text.slice(ate - linha.from);
    const { inserir, deslocamento } = textoDeAplicacao(textoLink, depois);
    visao.dispatch({
      changes: { from: de, to: ate, insert: inserir },
      selection: { anchor: de + deslocamento },
      userEvent: "input.complete",
    });
  };
}

/** Fonte de autocompletar para wikilinks: notas após "[[" e seções após "#". */
export function fonteLinks(api: ApiLinks, origem: () => string): CompletionSource {
  return async (contexto: CompletionContext): Promise<CompletionResult | null> => {
    const linha = contexto.state.doc.lineAt(contexto.pos);
    const antes = linha.text.slice(0, contexto.pos - linha.from);
    const ctx = contextoDoLink(antes);
    if (!ctx) return null;

    if (ctx.modo === "nota") {
      const lista = await api.sugerir(ctx.consulta, origem(), 20);
      if (contexto.aborted) return null;
      return {
        from: contexto.pos - ctx.consulta.length,
        options: lista.map((s) => ({
          label: s.exibicao,
          detail: s.pasta || undefined,
          type: "text",
          apply: aplicador(s.texto_link),
        })),
        filter: false,
      };
    }

    const nota = ctx.nota === "" ? origem() : ctx.nota;
    const caminho = await api.resolver(nota, origem());
    if (contexto.aborted || caminho === null) return null;
    const titulos = await api.titulos(caminho);
    if (contexto.aborted) return null;
    return {
      from: contexto.pos - ctx.consulta.length,
      options: titulos.map((t) => ({
        label: t.texto,
        detail: "#".repeat(t.nivel),
        type: "text",
        apply: aplicador(t.texto),
      })),
      filter: true,
    };
  };
}

/** Extensões do editor para wikilinks: autocompletar, fechamento de colchetes e clique. */
export function extensoesWikilinks(
  api: ApiLinks,
  origem: () => string,
  aoAbrirLink: (alvo: string, novaAba?: boolean) => void,
  fontesExtras: CompletionSource[] = [],
): Extension[] {
  return [
    autocompletion({
      override: [fonteLinks(api, origem), ...fontesExtras],
      activateOnTyping: true,
      icons: false,
      addToOptions: [opcaoIconeReferencia],
    }),
    closeBrackets(),
    EditorView.domEventHandlers({
      mousedown(evento, visao) {
        const alvoEvento = evento.target;
        // Links externos (AIE-41): link renderizado abre com clique simples; URL ou link em
        // edição (texto bruto) abre com Ctrl ou Cmd + clique; o botão do meio abre sempre.
        const elementoExterno =
          alvoEvento instanceof HTMLElement
            ? alvoEvento.closest<HTMLElement>(".cm-aie-link[data-href], .cm-aie-url[data-href]")
            : null;
        const hrefExterno = elementoExterno?.getAttribute("data-href") ?? null;
        const comModificador = evento.ctrlKey || evento.metaKey;
        if (hrefExterno !== null && ehUrlExterna(hrefExterno)) {
          const renderizado = elementoExterno?.classList.contains("cm-aie-link") ?? false;
          if (evento.button === 1 || (evento.button === 0 && (renderizado || comModificador))) {
            evento.preventDefault();
            abrirLinkExternoComAviso(hrefExterno);
            return true;
          }
        }
        if ((evento.button === 0 && comModificador) || evento.button === 1) {
          const pos = visao.posAtCoords({ x: evento.clientX, y: evento.clientY });
          if (pos !== null) {
            const linha = visao.state.doc.lineAt(pos);
            const coluna = pos - linha.from;
            const url =
              alvoDoWikilinkEm(linha.text, coluna) === null ? urlExternaEm(linha.text, coluna) : null;
            if (url !== null) {
              evento.preventDefault();
              abrirLinkExternoComAviso(url);
              return true;
            }
          }
        }
        const alvoRenderizado =
          alvoEvento instanceof HTMLElement
            ? alvoEvento
                .closest<HTMLElement>(".cm-aie-wikilink[data-alvo], .cm-aie-embed[data-alvo]")
                ?.getAttribute("data-alvo") ?? null
            : null;
        // (a) Botão do meio abre o wikilink ou embed em nova aba (em preview ou fonte).
        if (evento.button === 1) {
          let alvo = alvoRenderizado;
          if (alvo === null) {
            const pos = visao.posAtCoords({ x: evento.clientX, y: evento.clientY });
            if (pos !== null) {
              const linha = visao.state.doc.lineAt(pos);
              alvo = alvoDoWikilinkEm(linha.text, pos - linha.from);
            }
          }
          if (alvo !== null && alvo !== "") {
            evento.preventDefault();
            aoAbrirLink(alvo, true);
            return true;
          }
          return false;
        }
        // (b) Clique esquerdo em wikilink ou embed renderizado pelo live preview.
        if (evento.button === 0 && alvoRenderizado) {
          evento.preventDefault();
          aoAbrirLink(alvoRenderizado, false);
          return true;
        }
        // (c) Ctrl ou Cmd + clique sobre texto bruto (modo Fonte).
        if (evento.button === 0 && (evento.ctrlKey || evento.metaKey)) {
          const pos = visao.posAtCoords({ x: evento.clientX, y: evento.clientY });
          if (pos !== null) {
            const linha = visao.state.doc.lineAt(pos);
            const alvo = alvoDoWikilinkEm(linha.text, pos - linha.from);
            if (alvo !== null) {
              evento.preventDefault();
              aoAbrirLink(alvo, false);
              return true;
            }
          }
        }
        return false;
      },
    }),
  ];
}
