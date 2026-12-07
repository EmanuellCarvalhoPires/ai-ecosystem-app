import { HighlightStyle, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { getChunks } from "@codemirror/merge";
import { Compartment, Facet, Prec, StateEffect, StateField } from "@codemirror/state";
import type { EditorState, Extension, Range } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, WidgetType, keymap } from "@codemirror/view";
import type { DecorationSet, ViewUpdate } from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { tags } from "@lezer/highlight";
import { createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { temVisualizadorInterno } from "../casca/menuAbrirNota";
import { formatarBytes } from "../formatos";
import { abrirLinkExternoComAviso } from "../links/apiLinksExternos";
import { criarChipLinkDom } from "../links/chipDom";
import {
  criarIconeAbrirExterno,
  criarIconeAppPadrao,
  criarIconeCallout,
  criarIconeCategoriaAnexo,
  criarIconeCheck,
  criarIconeChevronBaixo,
  criarIconeChevronDireita,
  criarIconeCopiar,
  criarIconeImagemAusente,
  criarIconeNota,
} from "./iconesWidget";
import type { EstadoLightboxEditor } from "./LightboxImagem";
import { NotaEmbutida } from "./NotaEmbutida";
import { calcularMarcas, tabelaDeveFicarBruta, textoInternoDoBloco } from "./regrasPreview";
import type { Faixa, MarcaPreview, ModoEditor } from "./regrasPreview";
import { analisarTabela } from "./tabelaMarkdown";
import { TabelaWidget, focarCelula } from "./tabelaWidget";
import { classificarEmbed, nomeDoAlvo, rotuloTipoAnexo } from "./tiposEmbed";

/*
 * Adaptador do live preview para o CodeMirror: converte as marcas das regras
 * puras (regrasPreview.ts) em decorações e define os widgets.
 */

/** Modo do editor; o último valor fornecido vence. */
export const facetaModo = Facet.define<ModoEditor, ModoEditor>({
  combine: (v) => v[v.length - 1] ?? "preview",
});

/** Compartimento para trocar o modo sem recriar o editor. */
export const compartimentoModo = new Compartment();

export function extensaoDoModo(modo: ModoEditor): Extension {
  return facetaModo.of(modo);
}

/** Efeito que pede o recálculo das decorações (ex.: resolução de wikilink terminou). */
export const efeitoRecalcular = StateEffect.define<null>();

export interface OpcoesLivePreview {
  resolvido: (alvo: string) => boolean | undefined;
  origem?: () => string;
  resolverCaminho?: (alvo: string, origem: string) => Promise<string | null>;
  lerBinario?: (caminho: string) => Promise<ArrayBuffer>;
  lerNotaTexto?: (caminho: string) => Promise<string>;
  obterTamanho?: (caminho: string) => Promise<number | null>;
  aoAbrirArquivo?: (alvo: string, novaAba?: boolean) => void;
  aoAbrirNoAppPadrao?: (caminho: string) => Promise<void>;
  aoAbrirLightbox?: (estado: EstadoLightboxEditor) => void;
  aoAvisar?: (mensagem: string) => void;
}

/** Margem, em caracteres, somada às faixas visíveis. */
const MARGEM_VISIVEL = 1000;

/** Caixa de seleção de tarefa; o clique alterna "[ ]" e "[x]" no texto. */
class CaixaTarefaWidget extends WidgetType {
  constructor(
    readonly marcada: boolean,
    readonly rotulo?: string,
  ) {
    super();
  }

  eq(outro: CaixaTarefaWidget): boolean {
    return outro.marcada === this.marcada && outro.rotulo === this.rotulo;
  }

  toDOM(view: EditorView): HTMLElement {
    const caixa = document.createElement("input");
    caixa.type = "checkbox";
    caixa.className = "cm-aie-caixa";
    caixa.checked = this.marcada;
    caixa.tabIndex = -1;
    caixa.setAttribute("aria-label", this.rotulo ? `Tarefa: ${this.rotulo}` : "Tarefa");
    caixa.addEventListener("mousedown", (evento) => {
      evento.preventDefault();
      const pos = view.posAtDOM(caixa);
      const atual = view.state.sliceDoc(pos, pos + 3);
      if (atual !== "[ ]" && atual !== "[x]" && atual !== "[X]") return;
      view.dispatch({
        changes: { from: pos + 1, to: pos + 2, insert: atual === "[ ]" ? "x" : " " },
        userEvent: "input.tarefa",
      });
    });
    return caixa;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

/** Bolinha que substitui o marcador de lista. */
class MarcadorWidget extends WidgetType {
  eq(outro: MarcadorWidget): boolean {
    return outro instanceof MarcadorWidget;
  }

  toDOM(): HTMLElement {
    const bolinha = document.createElement("span");
    bolinha.className = "cm-aie-bolinha";
    bolinha.setAttribute("aria-hidden", "true");
    bolinha.textContent = "•";
    return bolinha;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

/** Mini card inline de uma URL solta (AIE-41); o clique abre no navegador padrão. */
class ChipLinkWidget extends WidgetType {
  constructor(readonly url: string) {
    super();
  }

  eq(outro: ChipLinkWidget): boolean {
    return outro.url === this.url;
  }

  toDOM(): HTMLElement {
    const chip = criarChipLinkDom(this.url);
    // O mousedown não pode mover o cursor para dentro da URL (o que mostraria o texto bruto).
    chip.addEventListener("mousedown", (evento) => {
      if (evento.button !== 0 && evento.button !== 1) return;
      evento.preventDefault();
    });
    chip.addEventListener("click", (evento) => {
      evento.preventDefault();
      abrirLinkExternoComAviso(this.url);
    });
    chip.addEventListener("auxclick", (evento) => {
      if (evento.button !== 1) return;
      evento.preventDefault();
      abrirLinkExternoComAviso(this.url);
    });
    return chip;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

/** Linha horizontal que substitui a régua Markdown. */
class ReguaWidget extends WidgetType {
  eq(outro: ReguaWidget): boolean {
    return outro instanceof ReguaWidget;
  }

  toDOM(): HTMLElement {
    const regua = document.createElement("span");
    regua.className = "cm-aie-regua";
    regua.setAttribute("aria-hidden", "true");
    return regua;
  }

  ignoreEvent(): boolean {
    return false;
  }
}

/** Bloco vazio (altura zero) no lugar do frontmatter. */
class FrontmatterOcultoWidget extends WidgetType {
  eq(outro: FrontmatterOcultoWidget): boolean {
    return outro instanceof FrontmatterOcultoWidget;
  }

  toDOM(): HTMLElement {
    const bloco = document.createElement("div");
    bloco.className = "cm-aie-frontmatter-oculto";
    bloco.setAttribute("aria-hidden", "true");
    return bloco;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

/** Tempo, em ms, que o ícone de "copiado" fica à mostra. */
const DURACAO_CONFIRMACAO_MS = 1500;

/** Temporizadores de confirmação por elemento (o widget pode ser trocado, o DOM não). */
const confirmacoes = new WeakMap<HTMLElement, ReturnType<typeof setTimeout>>();

/** Texto interno do bloco de código cercado que contém a posição, ou null. */
function textoDoBlocoEm(view: EditorView, posicao: number): string | null {
  for (
    let no: SyntaxNode | null = syntaxTree(view.state).resolveInner(posicao, 1);
    no;
    no = no.parent
  ) {
    if (no.name === "FencedCode") return textoInternoDoBloco(view.state.doc, no);
  }
  return null;
}

/** Copia por um textarea temporário (plano B quando navigator.clipboard não existe). */
function copiarComTextarea(texto: string): boolean {
  const anterior = document.activeElement;
  const area = document.createElement("textarea");
  area.value = texto;
  area.setAttribute("readonly", "");
  area.setAttribute("aria-hidden", "true");
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.appendChild(area);
  try {
    area.select();
    return document.execCommand("copy");
  } catch {
    return false;
  } finally {
    area.remove();
    if (anterior instanceof HTMLElement) anterior.focus();
  }
}

/** Copia o texto para a área de transferência; devolve se conseguiu. */
async function copiarTexto(texto: string): Promise<boolean> {
  try {
    if (navigator.clipboard) {
      await navigator.clipboard.writeText(texto);
      return true;
    }
  } catch {
    // Sem permissão ou sem foco: tenta o plano B.
  }
  return copiarComTextarea(texto);
}

/**
 * Botão de copiar do bloco de código, ancorado em `posicao` (início de uma linha
 * visível do bloco). O CSS o posiciona no canto superior direito do bloco e o
 * widget é absoluto, então não aumenta a altura da linha. Ao clicar, o bloco é
 * recalculado pela árvore e o conteúdo atual do documento é copiado.
 */
class CopiarCodigoWidget extends WidgetType {
  constructor(
    readonly posicao: number,
    readonly linguagem: string | null,
  ) {
    super();
  }

  eq(outro: CopiarCodigoWidget): boolean {
    return outro.posicao === this.posicao && outro.linguagem === this.linguagem;
  }

  toDOM(view: EditorView): HTMLElement {
    const envoltorio = document.createElement("span");
    envoltorio.className = "cm-aie-copiar-codigo";
    if (this.linguagem) {
      const rotulo = document.createElement("span");
      rotulo.className = "cm-aie-copiar-linguagem";
      rotulo.textContent = this.linguagem;
      envoltorio.appendChild(rotulo);
    }
    const botao = document.createElement("button");
    botao.type = "button";
    botao.className = "cm-aie-copiar-botao";
    botao.setAttribute("aria-label", "Copiar código");
    botao.title = "Copiar código";
    botao.appendChild(criarIconeCopiar());
    envoltorio.appendChild(botao);

    // O mousedown não pode mover o cursor nem tirar o foco do editor.
    botao.addEventListener("mousedown", (evento) => {
      evento.preventDefault();
      evento.stopPropagation();
    });
    botao.addEventListener("click", (evento) => {
      evento.preventDefault();
      evento.stopPropagation();
      const texto = textoDoBlocoEm(view, view.posAtDOM(envoltorio));
      if (texto === null) return;
      void copiarTexto(texto).then((copiou) => {
        if (!copiou || !botao.isConnected) return;
        const pendente = confirmacoes.get(envoltorio);
        if (pendente !== undefined) clearTimeout(pendente);
        botao.replaceChildren(criarIconeCheck());
        confirmacoes.set(
          envoltorio,
          setTimeout(() => {
            confirmacoes.delete(envoltorio);
            botao.replaceChildren(criarIconeCopiar());
          }, DURACAO_CONFIRMACAO_MS),
        );
      });
    });
    return envoltorio;
  }

  destroy(dom: HTMLElement): void {
    const pendente = confirmacoes.get(dom);
    if (pendente !== undefined) clearTimeout(pendente);
    confirmacoes.delete(dom);
  }

  ignoreEvent(): boolean {
    return true;
  }
}

/** Resolve um caminho relativo simples a partir da pasta da nota de origem. */
function resolverRelativo(alvo: string, origem: string): string {
  const limpo = decodeURIComponent(alvo).replace(/\\/g, "/").replace(/^\.\//, "");
  if (limpo.startsWith("/")) return limpo.slice(1);
  const barra = origem.lastIndexOf("/");
  if (barra < 0) return limpo;
  return `${origem.slice(0, barra)}/${limpo}`;
}

/**
 * Cabeçalho de callout: desenha o ícone Lucide do tipo, o título padrão (quando o
 * usuário não escreveu título após `[!tipo]`) e o botão de recolher/expandir (`+`/`-`).
 */
class CalloutCabecalhoWidget extends WidgetType {
  constructor(
    readonly tipoCallout: string,
    readonly tituloPadrao: string | null,
    readonly colapso: "aberto" | "fechado" | null,
    readonly posicaoSinal: number | null,
  ) {
    super();
  }

  eq(outro: CalloutCabecalhoWidget): boolean {
    return (
      outro.tipoCallout === this.tipoCallout &&
      outro.tituloPadrao === this.tituloPadrao &&
      outro.colapso === this.colapso &&
      outro.posicaoSinal === this.posicaoSinal
    );
  }

  toDOM(view: EditorView): HTMLElement {
    const span = document.createElement("span");
    span.className = "cm-aie-callout-cabecalho";
    const icone = criarIconeCallout(this.tipoCallout);
    icone.classList.add("cm-aie-callout-icone");
    span.appendChild(icone);

    if (this.tituloPadrao !== null) {
      const rotulo = document.createElement("span");
      rotulo.className = "cm-aie-callout-rotulo";
      rotulo.textContent = this.tituloPadrao;
      span.appendChild(rotulo);
    }

    if (this.colapso !== null && this.posicaoSinal !== null) {
      const posSinal = this.posicaoSinal;
      const botao = document.createElement("button");
      botao.type = "button";
      botao.className = "cm-aie-callout-dobrar";
      botao.tabIndex = -1;
      const fechado = this.colapso === "fechado";
      botao.setAttribute("aria-expanded", fechado ? "false" : "true");
      botao.setAttribute(
        "aria-label",
        fechado ? "Expandir callout" : "Recolher callout",
      );
      botao.title = fechado ? "Expandir callout" : "Recolher callout";
      botao.appendChild(fechado ? criarIconeChevronDireita() : criarIconeChevronBaixo());
      botao.addEventListener("mousedown", (evento) => {
        evento.preventDefault();
        evento.stopPropagation();
        if (posSinal < 0 || posSinal >= view.state.doc.length) return;
        const atual = view.state.sliceDoc(posSinal, posSinal + 1);
        if (atual !== "+" && atual !== "-") return;
        view.dispatch({
          changes: { from: posSinal, to: posSinal + 1, insert: atual === "-" ? "+" : "-" },
          userEvent: "input.callout",
        });
      });
      span.appendChild(botao);
    }
    return span;
  }

  ignoreEvent(evento: Event): boolean {
    return evento.target instanceof Element && Boolean(evento.target.closest(".cm-aie-callout-dobrar"));
  }
}

/**
 * Widget que renderiza embeds ricos (`![[...]]`, `![alt](caminho)`) no modo preview:
 * imagens (com lightbox), PDF inline, áudio/vídeo com player nativo, notas .md
 * formatadas e expansíveis, e card redesenhado para DOCX/XLSX/outros anexos.
 */
class EmbedMidiaWidget extends WidgetType {
  private urlBlob: string | null = null;
  private raizReact: Root | null = null;
  private observadorResize: ResizeObserver | null = null;

  constructor(
    readonly alvo: string,
    readonly legenda: string | null,
    readonly larguraPx: number | null,
    readonly ehImagemMarkdown: boolean,
    readonly opcoes: OpcoesLivePreview,
  ) {
    super();
  }

  eq(outro: EmbedMidiaWidget): boolean {
    return (
      outro.alvo === this.alvo &&
      outro.legenda === this.legenda &&
      outro.larguraPx === this.larguraPx &&
      outro.ehImagemMarkdown === this.ehImagemMarkdown
    );
  }

  toDOM(view: EditorView): HTMLElement {
    const caixa = document.createElement("span");
    caixa.className = "cm-aie-embed-bloco";
    if (typeof ResizeObserver !== "undefined") {
      this.observadorResize?.disconnect();
      this.observadorResize = new ResizeObserver(() => view.requestMeasure());
      this.observadorResize.observe(caixa);
    }

    const alvoSemSecao = this.alvo.split("#")[0].trim();
    const classificacaoInicial = classificarEmbed(alvoSemSecao);
    const origem = this.opcoes.origem?.() ?? "";

    // URL externa (http/https) não é carregada por política local: mostra aviso discreto.
    if (/^https?:\/\//i.test(alvoSemSecao)) {
      return this.montarAvisoAusente(caixa, `Mídia externa (${alvoSemSecao})`);
    }

    const resolver = async (): Promise<string | null> => {
      if (this.opcoes.resolverCaminho) {
        const achado = await this.opcoes.resolverCaminho(alvoSemSecao, origem);
        if (achado) return achado;
      }
      if (this.ehImagemMarkdown || classificacaoInicial.mime !== null) {
        return resolverRelativo(alvoSemSecao, origem);
      }
      return null;
    };

    void resolver()
      .then(async (caminhoResolvido) => {
        if (!caixa.isConnected) return;
        if (!caminhoResolvido) {
          if (this.ehImagemMarkdown || classificacaoInicial.categoria === "imagem") {
            this.montarAvisoAusente(caixa, `Imagem não encontrada: ${alvoSemSecao}`);
          } else if (classificacaoInicial.mime !== null) {
            this.montarAvisoAusente(caixa, `Arquivo não encontrado: ${alvoSemSecao}`);
          } else {
            this.montarCartaoNotaSimples(caixa, this.alvo, null);
          }
          return;
        }

        const classificacao = classificarEmbed(caminhoResolvido);
        const categoria =
          classificacao.categoria === "outro" && classificacaoInicial.categoria !== "outro"
            ? classificacaoInicial.categoria
            : classificacao.categoria;
        const mime = classificacao.mime ?? classificacaoInicial.mime;

        if (categoria === "imagem" && mime !== null) {
          await this.carregarImagem(caixa, caminhoResolvido, mime, alvoSemSecao);
          return;
        }

        const tamanho = this.opcoes.obterTamanho
          ? await this.opcoes.obterTamanho(caminhoResolvido).catch(() => null)
          : null;
        if (!caixa.isConnected) return;

        if (categoria === "pdf") {
          await this.carregarPdf(caixa, caminhoResolvido, tamanho);
          return;
        }

        if ((categoria === "audio" || categoria === "video") && mime !== null) {
          await this.carregarAudioOuVideo(caixa, caminhoResolvido, categoria, mime, tamanho);
          return;
        }

        if (categoria === "nota" && this.opcoes.lerNotaTexto) {
          await this.carregarNotaEmbutida(caixa, caminhoResolvido);
          return;
        }

        this.montarCartaoAnexo(caixa, caminhoResolvido, tamanho);
      })
      .catch(() => {
        if (caixa.isConnected) {
          this.montarAvisoAusente(caixa, `Não foi possível carregar: ${alvoSemSecao}`);
        }
      });

    return caixa;
  }

  private async carregarBlob(caminho: string, mime: string): Promise<string> {
    if (!this.opcoes.lerBinario) {
      throw new Error("Leitura binária indisponível.");
    }
    const bytes = await this.opcoes.lerBinario(caminho);
    const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
    if (this.urlBlob !== null) URL.revokeObjectURL(this.urlBlob);
    this.urlBlob = url;
    return url;
  }

  private async carregarImagem(
    caixa: HTMLElement,
    caminhoResolvido: string,
    mime: string,
    alvoSemSecao: string,
  ): Promise<void> {
    if (!this.opcoes.lerBinario) {
      this.montarAvisoAusente(caixa, caminhoResolvido);
      return;
    }
    try {
      const url = await this.carregarBlob(caminhoResolvido, mime);
      if (!caixa.isConnected) return;
      this.montarImagem(caixa, url, this.legenda ?? (nomeDoAlvo(caminhoResolvido) || alvoSemSecao), caminhoResolvido);
    } catch {
      if (!caixa.isConnected) return;
      this.montarAvisoAusente(caixa, `Imagem não encontrada: ${alvoSemSecao}`);
    }
  }

  private async carregarPdf(
    caixa: HTMLElement,
    caminhoResolvido: string,
    tamanho: number | null,
  ): Promise<void> {
    try {
      const url = await this.carregarBlob(caminhoResolvido, "application/pdf");
      if (!caixa.isConnected) return;
      this.montarPdf(caixa, caminhoResolvido, url, tamanho);
    } catch (erro) {
      if (!caixa.isConnected) return;
      const detalhe = erro instanceof Error ? erro.message : "Não foi possível abrir a prévia do PDF.";
      this.montarCartaoAnexo(caixa, caminhoResolvido, tamanho, detalhe);
    }
  }

  private async carregarAudioOuVideo(
    caixa: HTMLElement,
    caminhoResolvido: string,
    categoria: "audio" | "video",
    mime: string,
    tamanho: number | null,
  ): Promise<void> {
    try {
      const url = await this.carregarBlob(caminhoResolvido, mime);
      if (!caixa.isConnected) return;
      this.montarMidiaPlayer(caixa, caminhoResolvido, categoria, url, tamanho);
    } catch (erro) {
      if (!caixa.isConnected) return;
      const detalhe = erro instanceof Error ? erro.message : "Não foi possível reproduzir o arquivo.";
      this.montarCartaoAnexo(caixa, caminhoResolvido, tamanho, detalhe);
    }
  }

  private async carregarNotaEmbutida(caixa: HTMLElement, caminhoResolvido: string): Promise<void> {
    try {
      const texto = await this.opcoes.lerNotaTexto!(caminhoResolvido);
      if (!caixa.isConnected) return;
      const host = document.createElement("div");
      host.className = "cm-aie-embed-nota-host";
      caixa.replaceChildren(host);
      this.desmontarReact();
      const raiz = createRoot(host);
      this.raizReact = raiz;
      const titulo = this.legenda ?? (nomeDoAlvo(caminhoResolvido).replace(/\.md$/i, "") || this.alvo);
      raiz.render(
        createElement(NotaEmbutida, {
          alvo: this.alvo,
          titulo,
          textoNota: texto,
          aoAbrir: (novaAba: boolean) => this.opcoes.aoAbrirArquivo?.(this.alvo, novaAba),
          aoAbrirLinkInterno: (alvoLink: string, novaAba: boolean) =>
            this.opcoes.aoAbrirArquivo?.(alvoLink, novaAba),
        }),
      );
    } catch {
      if (!caixa.isConnected) return;
      this.montarCartaoNotaSimples(caixa, this.alvo, null);
    }
  }

  private criarBotaoAcao(
    rotulo: string,
    icone: SVGElement,
    aoClicar: (evento: MouseEvent) => void,
    comTexto = false,
  ): HTMLButtonElement {
    const botao = document.createElement("button");
    botao.type = "button";
    botao.className = comTexto ? "cm-aie-embed-acao" : "cm-aie-embed-acao-icone";
    botao.setAttribute("aria-label", rotulo);
    botao.title = rotulo;
    botao.appendChild(icone);
    if (comTexto) {
      const span = document.createElement("span");
      span.textContent = rotulo;
      botao.appendChild(span);
    }
    botao.addEventListener("mousedown", (evento) => {
      if (evento.button === 1) evento.preventDefault();
      evento.stopPropagation();
    });
    botao.addEventListener("click", (evento) => {
      evento.preventDefault();
      evento.stopPropagation();
      aoClicar(evento);
    });
    return botao;
  }

  private montarAcoesAnexo(caminhoResolvido: string, nome: string, rotuloAbrir = "Abrir"): HTMLElement {
    const acoes = document.createElement("div");
    acoes.className = "cm-aie-embed-acoes";

    const temInterno = temVisualizadorInterno(caminhoResolvido);
    const abrirPadrao = this.opcoes.aoAbrirNoAppPadrao;
    const acionarPadrao = () => {
      if (!abrirPadrao) return;
      void abrirPadrao(caminhoResolvido).catch((erro) => {
        const msg = erro instanceof Error ? erro.message : String(erro);
        this.opcoes.aoAvisar?.(msg);
      });
    };

    const botaoAbrir = this.criarBotaoAcao(
      rotuloAbrir,
      criarIconeAbrirExterno(),
      (evento) => {
        if (!temInterno && abrirPadrao) {
          acionarPadrao();
          return;
        }
        this.opcoes.aoAbrirArquivo?.(caminhoResolvido, evento.ctrlKey || evento.metaKey);
      },
      true,
    );
    botaoAbrir.setAttribute("aria-label", `${rotuloAbrir} ${nome}`);
    botaoAbrir.addEventListener("auxclick", (evento) => {
      if (evento.button === 1) {
        evento.preventDefault();
        evento.stopPropagation();
        this.opcoes.aoAbrirArquivo?.(caminhoResolvido, true);
      }
    });
    acoes.appendChild(botaoAbrir);

    if (abrirPadrao) {
      const botaoPadrao = this.criarBotaoAcao(
        "Abrir no app padrão",
        criarIconeAppPadrao(),
        acionarPadrao,
        false,
      );
      acoes.appendChild(botaoPadrao);
    }

    const botaoCopiar = this.criarBotaoAcao(
      "Copiar caminho",
      criarIconeCopiar(),
      () => {
        void copiarTexto(caminhoResolvido).then((copiou) => {
          if (!copiou || !botaoCopiar.isConnected) return;
          const pendente = confirmacoes.get(botaoCopiar);
          if (pendente !== undefined) clearTimeout(pendente);
          botaoCopiar.replaceChildren(criarIconeCheck());
          confirmacoes.set(
            botaoCopiar,
            setTimeout(() => {
              confirmacoes.delete(botaoCopiar);
              botaoCopiar.replaceChildren(criarIconeCopiar());
            }, DURACAO_CONFIRMACAO_MS),
          );
        });
      },
      false,
    );
    acoes.appendChild(botaoCopiar);
    return acoes;
  }

  private montarCabecalhoArquivo(
    caminhoResolvido: string,
    categoria: ReturnType<typeof classificarEmbed>["categoria"],
    tamanho: number | null,
    botaoToggle?: HTMLButtonElement,
  ): HTMLElement {
    const cabecalho = document.createElement("div");
    cabecalho.className = "cm-aie-embed-cartao-cabecalho";
    if (botaoToggle) cabecalho.appendChild(botaoToggle);

    const nome = nomeDoAlvo(caminhoResolvido) || this.alvo;
    const caixaIcone = document.createElement("span");
    caixaIcone.className = `cm-aie-embed-anexo-icone cm-aie-embed-anexo-icone-${categoria}`;
    caixaIcone.appendChild(criarIconeCategoriaAnexo(categoria));
    cabecalho.appendChild(caixaIcone);

    const info = document.createElement("div");
    info.className = "cm-aie-embed-anexo-info";
    const titulo = document.createElement("span");
    titulo.className = "cm-aie-embed-anexo-nome";
    titulo.textContent = this.legenda ?? nome;
    titulo.title = caminhoResolvido;
    info.appendChild(titulo);

    const meta = document.createElement("span");
    meta.className = "cm-aie-embed-anexo-meta";
    const partesMeta = [rotuloTipoAnexo(caminhoResolvido)];
    if (tamanho !== null) partesMeta.push(formatarBytes(tamanho));
    if (caminhoResolvido !== nome) partesMeta.push(caminhoResolvido);
    meta.textContent = partesMeta.join(" · ");
    info.appendChild(meta);
    cabecalho.appendChild(info);

    cabecalho.appendChild(this.montarAcoesAnexo(caminhoResolvido, nome));
    return cabecalho;
  }

  private montarPdf(
    caixa: HTMLElement,
    caminhoResolvido: string,
    url: string,
    tamanho: number | null,
  ): void {
    const cartao = document.createElement("div");
    cartao.className = "cm-aie-embed-cartao cm-aie-embed-pdf";

    let expandido = true;
    const quadro = document.createElement("iframe");
    quadro.className = "cm-aie-embed-pdf-quadro";
    quadro.src = url;
    quadro.title = `PDF ${nomeDoAlvo(caminhoResolvido) || this.alvo}`;

    const botaoToggle = document.createElement("button");
    botaoToggle.type = "button";
    botaoToggle.className = "cm-aie-embed-acao-icone";
    botaoToggle.setAttribute("aria-expanded", "true");
    botaoToggle.setAttribute("aria-label", "Recolher prévia do PDF");
    botaoToggle.title = "Recolher prévia do PDF";
    botaoToggle.appendChild(criarIconeChevronBaixo());
    botaoToggle.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
    });
    botaoToggle.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      expandido = !expandido;
      quadro.hidden = !expandido;
      botaoToggle.setAttribute("aria-expanded", expandido ? "true" : "false");
      botaoToggle.setAttribute(
        "aria-label",
        expandido ? "Recolher prévia do PDF" : "Expandir prévia do PDF",
      );
      botaoToggle.title = expandido ? "Recolher prévia do PDF" : "Expandir prévia do PDF";
      botaoToggle.replaceChildren(
        expandido ? criarIconeChevronBaixo() : criarIconeChevronDireita(),
      );
    });

    cartao.appendChild(this.montarCabecalhoArquivo(caminhoResolvido, "pdf", tamanho, botaoToggle));
    cartao.appendChild(quadro);
    caixa.replaceChildren(cartao);
  }

  private montarMidiaPlayer(
    caixa: HTMLElement,
    caminhoResolvido: string,
    categoria: "audio" | "video",
    url: string,
    tamanho: number | null,
  ): void {
    const cartao = document.createElement("div");
    cartao.className = `cm-aie-embed-cartao cm-aie-embed-${categoria}`;
    cartao.appendChild(this.montarCabecalhoArquivo(caminhoResolvido, categoria, tamanho));

    const corpo = document.createElement("div");
    corpo.className = "cm-aie-embed-midia-corpo";
    if (categoria === "audio") {
      const audio = document.createElement("audio");
      audio.className = "cm-aie-audio-player";
      audio.controls = true;
      audio.preload = "metadata";
      audio.src = url;
      corpo.appendChild(audio);
    } else {
      const video = document.createElement("video");
      video.className = "cm-aie-video-player";
      video.controls = true;
      video.preload = "metadata";
      video.src = url;
      if (this.larguraPx !== null && this.larguraPx >= 120 && this.larguraPx <= 2400) {
        video.style.maxWidth = `${this.larguraPx}px`;
      }
      corpo.appendChild(video);
    }
    cartao.appendChild(corpo);
    caixa.replaceChildren(cartao);
  }

  private montarCartaoAnexo(
    caixa: HTMLElement,
    caminhoResolvido: string,
    tamanho: number | null,
    avisoExtra?: string,
  ): void {
    const { categoria } = classificarEmbed(caminhoResolvido);
    const cartao = document.createElement("div");
    cartao.className = "cm-aie-embed-cartao cm-aie-embed-anexo";
    cartao.appendChild(this.montarCabecalhoArquivo(caminhoResolvido, categoria, tamanho));

    if (avisoExtra) {
      const nota = document.createElement("p");
      nota.className = "cm-aie-embed-anexo-aviso";
      nota.textContent = avisoExtra;
      cartao.appendChild(nota);
    }
    caixa.replaceChildren(cartao);
  }

  private montarImagem(caixa: HTMLElement, url: string, alt: string, caminhoResolvido: string): void {
    const figura = document.createElement("span");
    figura.className = "cm-aie-imagem-figura";
    const nome = nomeDoAlvo(caminhoResolvido) || alt;

    const botao = document.createElement("button");
    botao.type = "button";
    botao.className = "cm-aie-imagem-botao";
    botao.setAttribute("aria-label", `Ampliar imagem: ${nome}`);
    botao.title = "Clique para ampliar";

    const img = document.createElement("img");
    img.className = "cm-aie-imagem-render";
    img.src = url;
    img.alt = alt;
    if (this.larguraPx !== null && this.larguraPx >= 24 && this.larguraPx <= 2400) {
      img.style.maxWidth = `${this.larguraPx}px`;
    }
    botao.appendChild(img);
    botao.addEventListener("mousedown", (evento) => {
      evento.stopPropagation();
    });
    botao.addEventListener("click", (evento) => {
      evento.preventDefault();
      evento.stopPropagation();
      this.opcoes.aoAbrirLightbox?.({
        src: url,
        nome,
        legenda: this.legenda,
        abridor: botao,
      });
    });

    figura.appendChild(botao);
    if (this.legenda) {
      const cap = document.createElement("span");
      cap.className = "cm-aie-imagem-legenda";
      cap.textContent = this.legenda;
      figura.appendChild(cap);
    }
    caixa.replaceChildren(figura);
  }

  private montarAvisoAusente(caixa: HTMLElement, mensagem: string): HTMLElement {
    const aviso = document.createElement("span");
    aviso.className = "cm-aie-imagem-ausente";
    aviso.appendChild(criarIconeImagemAusente());
    const texto = document.createElement("span");
    texto.textContent = mensagem;
    aviso.appendChild(texto);
    caixa.replaceChildren(aviso);
    return caixa;
  }

  private montarCartaoNotaSimples(caixa: HTMLElement, alvo: string, trecho: string | null): void {
    const cartao = document.createElement("span");
    cartao.className = "cm-aie-embed-nota-cartao cm-aie-embed";
    cartao.setAttribute("data-alvo", alvo);

    const cabecalho = document.createElement("span");
    cabecalho.className = "cm-aie-embed-nota-cabecalho";
    cabecalho.appendChild(criarIconeNota());
    const titulo = document.createElement("span");
    titulo.className = "cm-aie-embed-nota-titulo";
    titulo.textContent = this.legenda ?? alvo.replace(/\.md$/i, "");
    cabecalho.appendChild(titulo);
    cartao.appendChild(cabecalho);

    if (trecho !== null) {
      const corpo = document.createElement("span");
      corpo.className = "cm-aie-embed-nota-trecho";
      corpo.textContent = trecho;
      cartao.appendChild(corpo);
    }
    caixa.replaceChildren(cartao);
  }

  private desmontarReact(): void {
    if (this.raizReact !== null) {
      const raiz = this.raizReact;
      this.raizReact = null;
      queueMicrotask(() => raiz.unmount());
    }
  }

  destroy(): void {
    this.observadorResize?.disconnect();
    this.observadorResize = null;
    this.desmontarReact();
    if (this.urlBlob !== null) {
      URL.revokeObjectURL(this.urlBlob);
      this.urlBlob = null;
    }
  }

  ignoreEvent(evento: Event): boolean {
    if (evento.type === "mousedown" && evento instanceof MouseEvent && evento.button === 0) {
      const alvo = evento.target;
      if (alvo instanceof Element && alvo.closest(".cm-aie-embed[data-alvo]")) {
        return false;
      }
    }
    return true;
  }
}

const decoracaoOculta = Decoration.replace({});

/** Converte uma marca em decoração; null para marcas vazias ou tratadas em outro lugar. */
function paraDecoracao(marca: MarcaPreview, opcoes: OpcoesLivePreview): Range<Decoration> | null {
  if (marca.tipo === "linha") {
    return Decoration.line({ class: marca.classe, attributes: marca.atributos }).range(
      marca.posicao,
    );
  }
  if (marca.tipo === "copiar") {
    // Widget de inline de largura zero no fluxo (o CSS o tira do fluxo com position:absolute).
    return Decoration.widget({
      widget: new CopiarCodigoWidget(marca.posicao, marca.linguagem),
      side: -1,
    }).range(marca.posicao);
  }
  if (marca.tipo === "embedMidia") {
    return Decoration.widget({
      widget: new EmbedMidiaWidget(
        marca.alvo,
        marca.legenda,
        marca.larguraPx,
        marca.ehImagemMarkdown,
        opcoes,
      ),
      side: 1,
    }).range(marca.posicao);
  }
  if (marca.de >= marca.ate) return null;
  switch (marca.tipo) {
    case "ocultar":
      return decoracaoOculta.range(marca.de, marca.ate);
    case "classe":
      return Decoration.mark({ class: marca.classe, attributes: marca.atributos }).range(
        marca.de,
        marca.ate,
      );
    case "tarefa":
      return Decoration.replace({
        widget: new CaixaTarefaWidget(marca.marcada, marca.rotulo),
      }).range(marca.de, marca.ate);
    case "marcador":
      return Decoration.replace({ widget: new MarcadorWidget() }).range(marca.de, marca.ate);
    case "regua":
      return Decoration.replace({ widget: new ReguaWidget() }).range(marca.de, marca.ate);
    case "chipLink":
      return Decoration.replace({ widget: new ChipLinkWidget(marca.url) }).range(
        marca.de,
        marca.ate,
      );
    case "calloutCabecalho":
      return Decoration.replace({
        widget: new CalloutCabecalhoWidget(
          marca.tipoCallout,
          marca.tituloPadrao,
          marca.colapso,
          marca.posicaoSinal,
        ),
      }).range(marca.de, marca.ate);
    case "frontmatter":
      // Bloco: feito pelo campo de estado (plugins não podem criar decorações de bloco).
      return null;
  }
}

/** Faixas visíveis expandidas pela margem e fundidas quando se sobrepõem. */
function faixasVisiveis(view: EditorView): Faixa[] {
  const tamanho = view.state.doc.length;
  const faixas: Faixa[] = [];
  for (const { from, to } of view.visibleRanges) {
    const faixa = {
      from: Math.max(0, from - MARGEM_VISIVEL),
      to: Math.min(tamanho, to + MARGEM_VISIVEL),
    };
    const ultima = faixas[faixas.length - 1];
    if (ultima && faixa.from <= ultima.to) ultima.to = Math.max(ultima.to, faixa.to);
    else faixas.push(faixa);
  }
  return faixas;
}

interface ConjuntosPreview {
  /** Todas as decorações do preview. */
  todas: DecorationSet;
  /** Só as substituições, usadas como faixas atômicas. */
  atomicas: DecorationSet;
}

function construirDecoracoes(view: EditorView, opcoes: OpcoesLivePreview): ConjuntosPreview {
  const state = view.state;
  const arvore = syntaxTree(state);
  const selecoes = state.selection.ranges.map((r) => ({ from: r.from, to: r.to }));
  const modo = state.facet(facetaModo);
  const decoracoes: Range<Decoration>[] = [];
  const atomicas: Range<Decoration>[] = [];
  const vistas = new Set<string>();
  for (const faixa of faixasVisiveis(view)) {
    const marcas = calcularMarcas(state.doc, arvore, selecoes, faixa, {
      modo,
      resolvido: opcoes.resolvido,
    });
    for (const marca of marcas) {
      // Nós que cruzam duas faixas geram a mesma marca duas vezes.
      const chave = JSON.stringify(marca);
      if (vistas.has(chave)) continue;
      vistas.add(chave);
      const decoracao = paraDecoracao(marca, opcoes);
      if (!decoracao) continue;
      decoracoes.push(decoracao);
      // O botão de copiar, o widget de mídia e a régua ficam de fora das faixas atômicas
      // para não prender o cursor nem fazê-lo saltar ao clicar na linha.
      if (
        marca.tipo !== "linha" &&
        marca.tipo !== "classe" &&
        marca.tipo !== "copiar" &&
        marca.tipo !== "embedMidia" &&
        marca.tipo !== "regua"
      ) {
        atomicas.push(decoracao);
      }
    }
  }
  return {
    todas: Decoration.set(decoracoes, true),
    atomicas: Decoration.set(atomicas, true),
  };
}

/** Diz se a atualização exige recalcular as decorações. */
function precisaRecalcular(update: ViewUpdate): boolean {
  return (
    update.docChanged ||
    update.viewportChanged ||
    update.selectionSet ||
    update.state.facet(facetaModo) !== update.startState.facet(facetaModo) ||
    syntaxTree(update.state) !== syntaxTree(update.startState) ||
    update.transactions.some((tr) => tr.effects.some((e) => e.is(efeitoRecalcular)))
  );
}

/** Decoração de bloco que esconde o frontmatter no modo preview. */
function decorarFrontmatter(state: EditorState): DecorationSet {
  if (state.facet(facetaModo) !== "preview") return Decoration.none;
  const primeiro = syntaxTree(state).topNode.firstChild;
  if (primeiro?.name !== "Frontmatter" || primeiro.to <= 0) return Decoration.none;
  return Decoration.set([
    Decoration.replace({ block: true, widget: new FrontmatterOcultoWidget() }).range(
      0,
      primeiro.to,
    ),
  ]);
}

/** Campo com o frontmatter oculto (bloco). */
const campoFrontmatter = StateField.define<DecorationSet>({
  create: (state) => decorarFrontmatter(state),
  update(valor, tr) {
    const mudouModo = tr.state.facet(facetaModo) !== tr.startState.facet(facetaModo);
    // A árvore pode terminar de ser analisada depois da edição: compara também.
    const mudouArvore = syntaxTree(tr.state) !== syntaxTree(tr.startState);
    if (tr.docChanged || mudouModo || mudouArvore) return decorarFrontmatter(tr.state);
    return valor;
  },
  provide: (campo) => [
    EditorView.decorations.from(campo),
    EditorView.atomicRanges.of((view) => view.state.field(campo, false) ?? Decoration.none),
  ],
});

/* ---------- Tabelas renderizadas ---------- */

/** Acima deste tamanho de documento nenhuma tabela é renderizada (fica bruta). */
const LIMITE_DOC_TABELAS = 2_000_000;

/** Tabelas com mais linhas que isto ficam brutas. */
const LIMITE_LINHAS_TABELA = 200;

/** Faixas (no documento atual) dos trechos pendentes da proposta, ou vazio fora do diff. */
export function faixasDaProposta(state: EditorState): Faixa[] {
  const info = getChunks(state);
  if (!info || info.chunks.length === 0) return [];
  const tamanho = state.doc.length;
  return info.chunks.map((chunk) => ({
    from: Math.min(chunk.fromB, tamanho),
    to: Math.min(chunk.endB, tamanho),
  }));
}

/**
 * Decorações de bloco das tabelas renderizadas (só no modo preview).
 *
 * Só tabelas no nível do documento viram widget; dentro de citação, lista ou
 * outro bloco ficam brutas. A tabela continua renderizada mesmo com o cursor ou
 * uma seleção por perto: a edição é feita nas células (tabelaWidget.ts). Quando
 * uma proposta de edição toca a tabela, ela fica bruta para expor o bloco de
 * diff (linhas removidas/adicionadas e botões Aceitar/Recusar). Tabelas que a
 * análise não aceita, com mais de LIMITE_LINHAS_TABELA linhas ou num documento
 * grande demais ficam brutas.
 */
function decorarTabelas(state: EditorState): DecorationSet {
  if (state.facet(facetaModo) !== "preview") return Decoration.none;
  const doc = state.doc;
  if (doc.length > LIMITE_DOC_TABELAS) return Decoration.none;
  const propostas = faixasDaProposta(state);
  const decoracoes: Range<Decoration>[] = [];
  // Os filhos diretos do Document vêm em ordem crescente de posição.
  for (let no = syntaxTree(state).topNode.firstChild; no; no = no.nextSibling) {
    if (no.name !== "Table") continue;
    const primeira = doc.lineAt(no.from);
    // O nó Table não inclui o "\n" final: o bloco vai até o fim da última linha.
    const ultima = doc.lineAt(no.to);
    const de = primeira.from;
    const ate = ultima.to;
    if (ultima.number - primeira.number + 1 > LIMITE_LINHAS_TABELA) continue;
    if (tabelaDeveFicarBruta({ from: de, to: ate }, propostas)) continue;
    const texto = doc.sliceString(de, ate);
    const tabela = analisarTabela(texto);
    if (!tabela) continue;
    decoracoes.push(
      Decoration.replace({ block: true, widget: new TabelaWidget(texto, de, tabela) }).range(de, ate),
    );
  }
  return Decoration.set(decoracoes, true);
}

/**
 * Campo com as tabelas renderizadas (decorações de bloco só podem vir de campo).
 *
 * A seleção não entra no cálculo: a tabela só é recalculada quando o texto, o
 * modo, a árvore ou os trechos da proposta mudam. O cursor do editor não pousa
 * dentro do bloco (atomicRanges); o teclado entra nas células pelo mapa de
 * teclas abaixo e o mouse edita direto na célula (ver tabelaWidget.ts). As
 * decorações de linha e as marcas do plugin que caem dentro do bloco
 * substituído são descartadas pelo próprio CodeMirror ao montar a vista.
 */
export const campoTabelas = StateField.define<DecorationSet>({
  create: (state) => decorarTabelas(state),
  update(valor, tr) {
    const mudouModo = tr.state.facet(facetaModo) !== tr.startState.facet(facetaModo);
    const mudouArvore = syntaxTree(tr.state) !== syntaxTree(tr.startState);
    const mudouProposta =
      (getChunks(tr.state)?.chunks ?? null) !== (getChunks(tr.startState)?.chunks ?? null);
    if (tr.docChanged || mudouModo || mudouArvore || mudouProposta) return decorarTabelas(tr.state);
    return valor;
  },
  provide: (campo) => [
    EditorView.decorations.from(campo),
    EditorView.atomicRanges.of((view) => view.state.field(campo, false) ?? Decoration.none),
  ],
});

/** Tabela renderizada cujo bloco começa em `de` e termina em `ate`. */
function tabelaNaFaixa(
  state: EditorState,
  predicado: (de: number, ate: number) => boolean,
): { de: number; ate: number; linhas: number } | null {
  let achada: { de: number; ate: number; linhas: number } | null = null;
  state.field(campoTabelas).between(0, state.doc.length, (de, ate, decoracao) => {
    const widget = decoracao.spec.widget;
    if (achada || !(widget instanceof TabelaWidget) || !predicado(de, ate)) return;
    achada = { de, ate, linhas: widget.tabela.linhas.length };
  });
  return achada;
}

/**
 * Seta que vai do texto para dentro de uma tabela vizinha: para baixo (ou
 * direita no fim da linha) entra na primeira célula; para cima (ou esquerda no
 * começo da linha) entra na última linha.
 */
function entrarNaTabela(view: EditorView, direcao: "baixo" | "cima" | "direita" | "esquerda"): boolean {
  const { state } = view;
  const selecao = state.selection.main;
  if (!selecao.empty || state.facet(facetaModo) !== "preview") return false;
  const linha = state.doc.lineAt(selecao.head);
  if (direcao === "baixo" || direcao === "direita") {
    if (direcao === "direita" && selecao.head !== linha.to) return false;
    const tabela = tabelaNaFaixa(state, (de) => de === linha.to + 1);
    return tabela ? focarCelula(view, tabela.de, 0, 0) : false;
  }
  if (direcao === "esquerda" && selecao.head !== linha.from) return false;
  const tabela = tabelaNaFaixa(state, (_de, ate) => ate + 1 === linha.from);
  return tabela ? focarCelula(view, tabela.de, tabela.linhas, 0, direcao === "esquerda") : false;
}

/** Teclas que levam o cursor do editor para dentro da tabela renderizada vizinha. */
const teclasDaTabela: Extension = Prec.high(
  keymap.of([
    { key: "ArrowDown", run: (view) => entrarNaTabela(view, "baixo") },
    { key: "ArrowRight", run: (view) => entrarNaTabela(view, "direita") },
    { key: "ArrowUp", run: (view) => entrarNaTabela(view, "cima") },
    { key: "ArrowLeft", run: (view) => entrarNaTabela(view, "esquerda") },
  ]),
);

/** Realce de sintaxe por classes (as cores vêm do CSS do tema). */
export const estiloDeSintaxe: Extension = syntaxHighlighting(
  HighlightStyle.define([
    { tag: tags.heading, class: "cm-aie-tok-titulo" },
    { tag: tags.strong, class: "cm-aie-tok-negrito" },
    { tag: tags.emphasis, class: "cm-aie-tok-italico" },
    { tag: tags.processingInstruction, class: "cm-aie-tok-marca" },
    { tag: [tags.link, tags.url], class: "cm-aie-tok-link" },
    { tag: tags.monospace, class: "cm-aie-tok-codigo" },
    { tag: tags.quote, class: "cm-aie-tok-citacao" },
    { tag: tags.comment, class: "cm-aie-tok-comentario" },
    { tag: tags.labelName, class: "cm-aie-tok-etiqueta" },
    { tag: tags.meta, class: "cm-aie-tok-meta" },
  ]),
);

/**
 * Controla o adiamento do recálculo de decorações enquanto o botão principal do
 * mouse está pressionado, evitando que linhas recolham ou expandam durante o
 * clique/arraste e desloquem o texto sob o ponteiro para a linha de baixo.
 */
export class ControlePonteiroPreview {
  private pressionado = false;
  private recalculoAdiado = false;

  aoPressionar(botao: number): void {
    if (botao !== 0) return;
    this.pressionado = true;
    this.recalculoAdiado = false;
  }

  /** Encerra o estado pressionado e informa se há recálculo pendente a aplicar. */
  aoSoltar(): boolean {
    if (!this.pressionado && !this.recalculoAdiado) return false;
    const tinhaAdiado = this.recalculoAdiado;
    this.pressionado = false;
    this.recalculoAdiado = false;
    return tinhaAdiado;
  }

  /** Marca que a atualização de seleção deve aguardar o fim da interação do ponteiro. */
  deveAdiar(entrada: {
    selectionSet: boolean;
    docChanged: boolean;
    viewportChanged: boolean;
    mudouModo: boolean;
    mudouArvore: boolean;
    forcou: boolean;
  }): boolean {
    if (
      this.pressionado &&
      entrada.selectionSet &&
      !entrada.docChanged &&
      !entrada.viewportChanged &&
      !entrada.mudouModo &&
      !entrada.mudouArvore &&
      !entrada.forcou
    ) {
      this.recalculoAdiado = true;
      return true;
    }
    this.recalculoAdiado = false;
    return false;
  }

  estaPressionado(): boolean {
    return this.pressionado;
  }
}

/** Extensões do live preview (sem lineWrapping: o componente decide). */
export function extensoesLivePreview(opcoes: OpcoesLivePreview): Extension[] {
  const plugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      atomicas: DecorationSet;
      private readonly ponteiro = new ControlePonteiroPreview();
      private readonly aoPressionar: (evento: MouseEvent) => void;
      private readonly aoSoltar: () => void;

      constructor(readonly view: EditorView) {
        const conjuntos = construirDecoracoes(view, opcoes);
        this.decorations = conjuntos.todas;
        this.atomicas = conjuntos.atomicas;

        this.aoPressionar = (evento: MouseEvent) => {
          this.ponteiro.aoPressionar(evento.button);
        };

        this.aoSoltar = () => {
          this.liberar();
        };

        // Fase de captura roda antes do CodeMirror mover a seleção no mousedown,
        // mantendo as linhas paradas até o mouseup para não deslocar o alvo do clique/arraste.
        view.contentDOM.addEventListener("mousedown", this.aoPressionar, true);
        view.contentDOM.addEventListener("dragstart", this.aoSoltar);
        window.addEventListener("mouseup", this.aoSoltar);
        window.addEventListener("blur", this.aoSoltar);
      }

      private liberar() {
        if (this.ponteiro.aoSoltar()) {
          this.view.dispatch({ effects: efeitoRecalcular.of(null) });
        }
      }

      update(update: ViewUpdate) {
        if (!precisaRecalcular(update)) return;
        const forcou = update.transactions.some((tr) =>
          tr.effects.some((e) => e.is(efeitoRecalcular)),
        );
        const mudouModo =
          update.state.facet(facetaModo) !== update.startState.facet(facetaModo);
        const mudouArvore = syntaxTree(update.state) !== syntaxTree(update.startState);
        if (
          this.ponteiro.deveAdiar({
            selectionSet: update.selectionSet,
            docChanged: update.docChanged,
            viewportChanged: update.viewportChanged,
            mudouModo,
            mudouArvore,
            forcou,
          })
        ) {
          this.decorations = this.decorations.map(update.changes);
          this.atomicas = this.atomicas.map(update.changes);
          return;
        }
        const conjuntos = construirDecoracoes(update.view, opcoes);
        this.decorations = conjuntos.todas;
        this.atomicas = conjuntos.atomicas;
      }

      destroy() {
        this.view.contentDOM.removeEventListener("mousedown", this.aoPressionar, true);
        this.view.contentDOM.removeEventListener("dragstart", this.aoSoltar);
        window.removeEventListener("mouseup", this.aoSoltar);
        window.removeEventListener("blur", this.aoSoltar);
      }
    },
    {
      provide: (p) => [
        // Facet.from só aceita StateField; para plugin, a forma equivalente é .of(view => ...).
        EditorView.decorations.of((view) => view.plugin(p)?.decorations ?? Decoration.none),
        // Só as substituições são atômicas: as classes não podem prender o cursor.
        EditorView.atomicRanges.of((view) => view.plugin(p)?.atomicas ?? Decoration.none),
      ],
    },
  );
  return [plugin, campoFrontmatter, campoTabelas, teclasDaTabela, estiloDeSintaxe];
}
