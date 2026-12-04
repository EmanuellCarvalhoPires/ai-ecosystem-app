import { syntaxTree } from "@codemirror/language";
import { Facet, StateEffect, StateField } from "@codemirror/state";
import type { EditorState, Extension, Range } from "@codemirror/state";
import { Decoration, EditorView, WidgetType } from "@codemirror/view";
import type { DecorationSet } from "@codemirror/view";
import type { SyntaxNode } from "@lezer/common";
import { criarIconeAtualizar } from "../editor/iconesWidget";
import { facetaModo } from "../editor/livePreview";
import { textoInternoDoBloco } from "../editor/regrasPreview";
import type { ResultadoConsulta, ValorSaida } from "./apiConsultas";
import {
  chaveDeCache,
  compararValoresSaida,
  ehInformacaoDeConsulta,
  linhaDoErro,
  pecasDoValor,
  resumoDaConsulta,
  textoDoErro,
  traduzirAvisoBase,
} from "./valoresConsulta";
import type { DirecaoOrdem, PecaValor } from "./valoresConsulta";

/*
 * Consultas Dataview renderizadas no editor: cada bloco ```dataview fechado e
 * fora da seleção vira o resultado da consulta (lista ou tabela), só no modo
 * preview. Decorações de bloco só podem vir de campo de estado.
 */

/** O que o editor precisa para executar as consultas. */
export interface OpcoesConsultas {
  /** Caminho da nota aberta (origem das consultas). */
  origem: () => string;
  executar: (consulta: string, origem: string) => Promise<ResultadoConsulta>;
}

/** Opções das consultas; a última fornecida vence. */
export const facetaConsultas = Facet.define<OpcoesConsultas, OpcoesConsultas | null>({
  combine: (v) => v[v.length - 1] ?? null,
});

/** Efeito que descarta os resultados e executa as consultas de novo. */
export const efeitoInvalidarConsultas = StateEffect.define<null>();

/** Seletor do wikilink que o handler de clique de wikilinks.ts abre (igual ao do TabelaWidget). */
const SELETOR_WIKILINK = ".cm-aie-wikilink[data-alvo]";

/** Acima deste tamanho de documento nenhuma consulta é renderizada. */
const LIMITE_DOC_CONSULTAS = 2_000_000;

/** Máximo de resultados guardados no cache. */
const LIMITE_CACHE = 200;

/** Altura estimada padrão do widget, em px. */
const ALTURA_ESTIMADA = 120;

/** Altura medida mais recente por chave (origem + consulta), para evitar saltos de rolagem. */
const alturasMedidas = new Map<string, number>();

/** Último número de versão distribuído; é do módulo para valer entre editores. */
let ultimaVersao = 0;

/**
 * Versão das consultas: cada invalidação recebe um número novo, o que força nova
 * execução. O número vem de um contador do módulo (e não de valor + 1) para que
 * um editor recém-aberto nunca reaproveite resultados antigos do cache.
 */
const campoVersao = StateField.define<number>({
  create: () => ++ultimaVersao,
  update(valor, tr) {
    return tr.effects.some((e) => e.is(efeitoInvalidarConsultas)) ? ++ultimaVersao : valor;
  },
});

/** Resultados por (origem, consulta, versão); o mais antigo sai ao passar do limite. */
const cache = new Map<string, Promise<ResultadoConsulta>>();

function resultadoDaConsulta(
  opcoes: OpcoesConsultas,
  consulta: string,
  origem: string,
  versao: number,
): Promise<ResultadoConsulta> {
  const chave = chaveDeCache(origem, consulta, versao);
  const existente = cache.get(chave);
  if (existente) return existente;
  // O construtor da promessa captura uma falha síncrona do executor.
  const promessa = new Promise<ResultadoConsulta>((resolver) => {
    resolver(opcoes.executar(consulta, origem));
  });
  cache.set(chave, promessa);
  while (cache.size > LIMITE_CACHE) {
    const maisAntiga = cache.keys().next();
    if (maisAntiga.done) break;
    cache.delete(maisAntiga.value);
  }
  return promessa;
}

/** Escreve as peças de um valor dentro de `pai`. */
function escreverPecas(pai: HTMLElement, pecas: PecaValor[]): void {
  for (const peca of pecas) {
    if (peca.tipo === "texto") {
      pai.appendChild(document.createTextNode(peca.texto));
    } else if (peca.tipo === "link") {
      const link = document.createElement("span");
      link.className = "cm-aie-wikilink";
      link.setAttribute("data-alvo", peca.alvo);
      link.setAttribute("role", "link");
      link.tabIndex = 0;
      link.textContent = peca.texto;
      link.addEventListener("keydown", (evento) => {
        if (evento.key === "Enter" || evento.key === " ") {
          evento.preventDefault();
          link.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
        }
      });
      pai.appendChild(link);
    } else {
      const lista = document.createElement("ul");
      lista.className = "cm-aie-consulta-lista-interna";
      for (const item of peca.itens) {
        const li = document.createElement("li");
        escreverPecas(li, item);
        lista.appendChild(li);
      }
      pai.appendChild(lista);
    }
  }
}

function criarParagrafo(classe: string, texto: string, alerta = false): HTMLElement {
  const p = document.createElement("p");
  p.className = classe;
  p.textContent = texto;
  if (alerta) p.setAttribute("role", "alert");
  return p;
}

function ordenarLinhasTabela(
  linhas: ValorSaida[][],
  indiceColuna: number,
  direcao: DirecaoOrdem,
): ValorSaida[][] {
  const fator = direcao === "asc" ? 1 : -1;
  return linhas
    .map((linha, indiceOriginal) => ({ linha, indiceOriginal }))
    .sort((a, b) => {
      const va = a.linha[indiceColuna] ?? { tipo: "nulo" as const };
      const vb = b.linha[indiceColuna] ?? { tipo: "nulo" as const };
      if (va.tipo === "nulo" && vb.tipo === "nulo") return a.indiceOriginal - b.indiceOriginal;
      if (va.tipo === "nulo") return 1;
      if (vb.tipo === "nulo") return -1;
      const cmp = compararValoresSaida(va, vb) * fator;
      return cmp !== 0 ? cmp : a.indiceOriginal - b.indiceOriginal;
    })
    .map((item) => item.linha);
}

/** Preenche o corpo do widget com o resultado da consulta. */
function mostrarResultado(
  corpo: HTMLElement,
  consulta: string,
  resultado: ResultadoConsulta,
): void {
  const filhos: HTMLElement[] = [];
  const resumo = resumoDaConsulta(consulta, resultado);
  if (resultado.tipo === "erro") {
    const classe = resumo.naoSuportada ? "cm-aie-consulta-aviso" : "cm-aie-consulta-erro";
    filhos.push(criarParagrafo(classe, textoDoErro(resultado), !resumo.naoSuportada));
    const trecho = linhaDoErro(consulta, resultado.posicao);
    if (trecho !== null) {
      const codigo = document.createElement("code");
      codigo.className = "cm-aie-consulta-codigo-erro";
      codigo.textContent = trecho;
      filhos.push(codigo);
    }
  } else {
    for (const aviso of resultado.avisos) {
      filhos.push(criarParagrafo("cm-aie-consulta-aviso", traduzirAvisoBase(aviso)));
    }
    if (resultado.tipo === "lista") {
      if (resultado.itens.length === 0) {
        filhos.push(
          criarParagrafo(
            "cm-aie-consulta-vazia",
            resumo.fonte || resumo.filtros.length > 0
              ? "Nenhuma nota corresponde aos critérios desta consulta."
              : "A consulta não trouxe resultados.",
          ),
        );
      } else {
        const ul = document.createElement("ul");
        ul.className = "cm-aie-consulta-lista";
        for (const item of resultado.itens) {
          const li = document.createElement("li");
          escreverPecas(li, pecasDoValor(item.valor));
          if (item.extra) {
            li.appendChild(document.createTextNode(": "));
            escreverPecas(li, pecasDoValor(item.extra));
          }
          ul.appendChild(li);
        }
        filhos.push(ul);
      }
    } else if (resultado.linhas.length === 0) {
      filhos.push(
        criarParagrafo(
          "cm-aie-consulta-vazia",
          resumo.fonte || resumo.filtros.length > 0
            ? "Nenhuma nota corresponde aos critérios desta consulta."
            : "A consulta não trouxe resultados.",
        ),
      );
    } else {
      const tabela = document.createElement("table");
      tabela.className = "cm-aie-consulta-tabela";
      const cabeca = document.createElement("thead");
      const linhaCabeca = document.createElement("tr");
      const corpoTabela = document.createElement("tbody");

      let ordemAtual: { coluna: number; direcao: DirecaoOrdem } | null = null;

      const desenharCorpo = () => {
        const linhas =
          ordemAtual === null
            ? resultado.linhas
            : ordenarLinhasTabela(resultado.linhas, ordemAtual.coluna, ordemAtual.direcao);
        const trs: HTMLElement[] = [];
        for (const linha of linhas) {
          const tr = document.createElement("tr");
          for (const valor of linha) {
            const td = document.createElement("td");
            escreverPecas(td, pecasDoValor(valor));
            tr.appendChild(td);
          }
          trs.push(tr);
        }
        corpoTabela.replaceChildren(...trs);
      };

      const ths: HTMLTableCellElement[] = [];
      resultado.colunas.forEach((coluna, indiceColuna) => {
        const th = document.createElement("th");
        th.setAttribute("aria-sort", "none");
        const botao = document.createElement("button");
        botao.type = "button";
        botao.className = "cm-aie-consulta-ordenar";
        botao.textContent = coluna;
        botao.title = `Ordenar por ${coluna}`;
        botao.addEventListener("click", (evento) => {
          evento.preventDefault();
          evento.stopPropagation();
          if (ordemAtual === null || ordemAtual.coluna !== indiceColuna) {
            ordemAtual = { coluna: indiceColuna, direcao: "asc" };
          } else if (ordemAtual.direcao === "asc") {
            ordemAtual = { coluna: indiceColuna, direcao: "desc" };
          } else {
            ordemAtual = null;
          }
          ths.forEach((celula, idx) => {
            if (ordemAtual !== null && ordemAtual.coluna === idx) {
              celula.setAttribute(
                "aria-sort",
                ordemAtual.direcao === "asc" ? "ascending" : "descending",
              );
            } else {
              celula.setAttribute("aria-sort", "none");
            }
          });
          desenharCorpo();
        });
        th.appendChild(botao);
        ths.push(th);
        linhaCabeca.appendChild(th);
      });

      cabeca.appendChild(linhaCabeca);
      tabela.appendChild(cabeca);
      desenharCorpo();
      tabela.appendChild(corpoTabela);
      filhos.push(tabela);
    }
  }
  corpo.replaceChildren(...filhos);
}

/** Widget de bloco com o resultado de uma consulta Dataview. */
class ConsultaWidget extends WidgetType {
  constructor(
    readonly consulta: string,
    readonly origem: string,
    readonly versao: number,
    readonly inicioBloco = 0,
  ) {
    super();
  }

  eq(outro: ConsultaWidget): boolean {
    return (
      outro.consulta === this.consulta &&
      outro.origem === this.origem &&
      outro.versao === this.versao &&
      outro.inicioBloco === this.inicioBloco
    );
  }

  private chaveAltura(): string {
    return `${this.origem}::${this.consulta}`;
  }

  get estimatedHeight(): number {
    return alturasMedidas.get(this.chaveAltura()) ?? ALTURA_ESTIMADA;
  }

  toDOM(view: EditorView): HTMLElement {
    const envoltorio = document.createElement("div");
    envoltorio.className = "cm-aie-consulta-widget";

    const resumoInicial = resumoDaConsulta(this.consulta);

    const cabeca = document.createElement("div");
    cabeca.className = "cm-aie-consulta-cabeca";

    const info = document.createElement("div");
    info.className = "cm-aie-consulta-identidade";

    const tipo = document.createElement("span");
    tipo.className = "cm-aie-consulta-tipo";
    tipo.textContent = resumoInicial.tipo;
    info.appendChild(tipo);

    const partesContexto: string[] = [];
    if (resumoInicial.fonte) partesContexto.push(`de ${resumoInicial.fonte}`);
    if (resumoInicial.filtros.length > 0) {
      partesContexto.push(`filtro: ${resumoInicial.filtros.join(" · ")}`);
    }
    if (partesContexto.length > 0) {
      const fonte = document.createElement("span");
      fonte.className = "cm-aie-consulta-fonte";
      fonte.textContent = partesContexto.join(" · ");
      fonte.title = partesContexto.join(" · ");
      info.appendChild(fonte);
    }

    const contagem = document.createElement("span");
    contagem.className = "cm-aie-consulta-contagem";
    info.appendChild(contagem);

    const acoes = document.createElement("div");
    acoes.className = "cm-aie-consulta-acoes";

    const entrarNaEdicao = () => {
      const pos = Math.min(this.inicioBloco, view.state.doc.length);
      view.dispatch({
        selection: { anchor: pos },
        scrollIntoView: true,
      });
      view.focus();
    };

    const editar = document.createElement("button");
    editar.type = "button";
    editar.className = "cm-aie-consulta-editar";
    editar.setAttribute("aria-label", "Editar código da consulta");
    editar.title = "Editar consulta";
    editar.textContent = "Ver o código";
    editar.addEventListener("click", (evento) => {
      evento.preventDefault();
      evento.stopPropagation();
      entrarNaEdicao();
    });

    const atualizar = document.createElement("button");
    atualizar.type = "button";
    atualizar.className = "cm-aie-consulta-atualizar";
    atualizar.setAttribute("aria-label", "Atualizar consulta");
    atualizar.title = "Atualizar consulta";
    atualizar.appendChild(criarIconeAtualizar());
    atualizar.addEventListener("click", (evento) => {
      evento.preventDefault();
      invalidarConsultas(view);
    });

    acoes.append(editar, atualizar);
    cabeca.append(info, acoes);
    cabeca.addEventListener("dblclick", (evento) => {
      evento.preventDefault();
      entrarNaEdicao();
    });

    const corpo = document.createElement("div");
    corpo.className = "cm-aie-consulta-corpo";
    corpo.appendChild(criarParagrafo("cm-aie-consulta-vazia", "Carregando consulta..."));
    envoltorio.append(cabeca, corpo);

    // O mesmo tratamento de eventos do TabelaWidget: o mousedown comum não move o
    // cursor do editor, mas o que cai num wikilink segue para o handler de wikilinks.ts.
    envoltorio.addEventListener("mousedown", (evento) => {
      if (evento.button !== 0) return;
      const alvo = evento.target;
      if (alvo instanceof Element && alvo.closest(SELETOR_WIKILINK)) return;
      if (alvo instanceof Element && alvo.closest("button")) return;
      evento.preventDefault();
      view.focus();
    });
    envoltorio.addEventListener("click", (evento) => {
      const alvo = evento.target;
      if (alvo instanceof Element && alvo.closest("a")) evento.preventDefault();
    });

    const opcoes = view.state.facet(facetaConsultas);
    if (!opcoes) return envoltorio;
    resultadoDaConsulta(opcoes, this.consulta, this.origem, this.versao).then(
      (resultado) => {
        if (!corpo.isConnected) return;
        const resumoFinal = resumoDaConsulta(this.consulta, resultado);
        contagem.textContent = resumoFinal.contagem ?? "";
        mostrarResultado(corpo, this.consulta, resultado);
        if (envoltorio.offsetHeight > 0) {
          alturasMedidas.set(this.chaveAltura(), envoltorio.offsetHeight);
        }
      },
      (erro: unknown) => {
        if (!corpo.isConnected) return;
        corpo.replaceChildren(criarParagrafo("cm-aie-consulta-erro", String(erro), true));
      },
    );
    return envoltorio;
  }

  /**
   * false (o editor processa) só para o mousedown do botão principal sobre um
   * wikilink, que o handler de wikilinks.ts trata; os demais eventos são do widget.
   */
  ignoreEvent(evento: Event): boolean {
    if (evento.type !== "mousedown" || !(evento instanceof MouseEvent) || evento.button !== 0) {
      return true;
    }
    const alvo = evento.target;
    return !(alvo instanceof Element && alvo.closest(SELETOR_WIKILINK));
  }
}

/** Filhos diretos de um nó. */
function filhosDe(no: SyntaxNode): SyntaxNode[] {
  const lista: SyntaxNode[] = [];
  for (let f = no.firstChild; f; f = f.nextSibling) lista.push(f);
  return lista;
}

/**
 * Decorações de bloco das consultas (só no modo preview). Só bloco cercado
 * fechado, com a informação "dataview", vira widget; se a seleção toca o bloco
 * (bordas incluídas) ele fica bruto para edição.
 */
function decorarConsultas(state: EditorState): DecorationSet {
  const opcoes = state.facet(facetaConsultas);
  if (!opcoes || state.facet(facetaModo) !== "preview") return Decoration.none;
  const doc = state.doc;
  if (doc.length > LIMITE_DOC_CONSULTAS) return Decoration.none;
  const versao = state.field(campoVersao, false) ?? 0;
  const decoracoes: Range<Decoration>[] = [];
  syntaxTree(state).iterate({
    enter(no) {
      if (no.name !== "FencedCode") return;
      const filhos = filhosDe(no.node);
      const info = filhos.find((f) => f.name === "CodeInfo");
      const cercas = filhos.filter((f) => f.name === "CodeMark");
      // Duas cercas: o bloco está fechado.
      if (!info || cercas.length < 2) return false;
      if (!ehInformacaoDeConsulta(doc.sliceString(info.from, info.to))) return false;
      const de = doc.lineAt(no.from).from;
      const ate = doc.lineAt(cercas[cercas.length - 1].from).to;
      if (state.selection.ranges.some((r) => r.from <= ate && r.to >= de)) return false;
      const consulta = textoInternoDoBloco(doc, no.node);
      decoracoes.push(
        Decoration.replace({
          block: true,
          widget: new ConsultaWidget(consulta, opcoes.origem(), versao, de),
        }).range(de, ate),
      );
      return false;
    },
  });
  return Decoration.set(decoracoes, true);
}

/** Campo com as consultas renderizadas. */
export const campoConsultas = StateField.define<DecorationSet>({
  create: (state) => decorarConsultas(state),
  update(valor, tr) {
    const mudouModo = tr.state.facet(facetaModo) !== tr.startState.facet(facetaModo);
    const mudouArvore = syntaxTree(tr.state) !== syntaxTree(tr.startState);
    const invalidou = tr.effects.some((e) => e.is(efeitoInvalidarConsultas));
    if (tr.docChanged || tr.selection !== undefined || mudouModo || mudouArvore || invalidou) {
      return decorarConsultas(tr.state);
    }
    return valor;
  },
  provide: (campo) => EditorView.decorations.from(campo),
});

/** Extensões das consultas renderizadas. */
export function extensaoConsultas(opcoes: OpcoesConsultas): Extension[] {
  return [facetaConsultas.of(opcoes), campoVersao, campoConsultas];
}

/** Descarta os resultados e executa as consultas da nota de novo. */
export function invalidarConsultas(view: EditorView): void {
  view.dispatch({ effects: efeitoInvalidarConsultas.of(null) });
}
