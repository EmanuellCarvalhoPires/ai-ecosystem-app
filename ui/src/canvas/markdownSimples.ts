// Markdown simples dos cartões do canvas: títulos, parágrafos, listas (com
// tarefas e níveis), citações, código cercado e regras. O inline vem de
// converterSimples; nada vira HTML aqui, só estruturas para elementos React.
import { extrairFrontmatter } from "../editor/frontmatter";
import { converterSimples } from "../editor/tabelaMarkdown";
import type { Segmento } from "../editor/tabelaMarkdown";

export type { Segmento } from "../editor/tabelaMarkdown";

export interface ItemListaMd {
  segmentos: Segmento[];
  /** true/false para "[x]"/"[ ]"; null se não for tarefa. */
  tarefa: boolean | null;
  /** 0 no primeiro nível. */
  nivel: number;
}

export type BlocoMd =
  | { tipo: "titulo"; nivel: number; segmentos: Segmento[] }
  | { tipo: "paragrafo"; linhas: Segmento[][] }
  | { tipo: "lista"; ordenada: boolean; itens: ItemListaMd[] }
  | { tipo: "citacao"; blocos: BlocoMd[] }
  | { tipo: "codigo"; texto: string }
  | { tipo: "regra" };

/** Citações dentro de citações além deste nível viram texto. */
const PROFUNDIDADE_MAXIMA_CITACAO = 2;

const REGEX_CERCA = /^ {0,3}(`{3,}|~{3,})/;
const REGEX_REGRA = /^ {0,3}([-*_])[ \t]*(?:\1[ \t]*){2,}$/;
const REGEX_TITULO = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/;
const REGEX_CITACAO = /^ {0,3}>[ ]?(.*)$/;
const REGEX_LISTA = /^([ \t]*)([-*+]|\d{1,9}[.)])[ \t]+(.*)$/;
const REGEX_TAREFA = /^\[([ xX])\](?:[ \t]+(.*))?$/;

function emBranco(linha: string): boolean {
  return linha.trim() === "";
}

/** Nível da lista pela indentação: 1 tab ou 2 espaços por nível. */
function nivelDaIndentacao(indentacao: string): number {
  let colunas = 0;
  for (const c of indentacao) colunas += c === "\t" ? 2 : 1;
  return Math.floor(colunas / 2);
}

/** Converte linhas em blocos. */
function analisarLinhas(linhas: string[], profundidade: number): BlocoMd[] {
  const blocos: BlocoMd[] = [];
  let paragrafo: Segmento[][] = [];

  const fecharParagrafo = (): void => {
    if (paragrafo.length > 0) blocos.push({ tipo: "paragrafo", linhas: paragrafo });
    paragrafo = [];
  };

  let i = 0;
  while (i < linhas.length) {
    const linha = linhas[i];

    if (emBranco(linha)) {
      fecharParagrafo();
      i++;
      continue;
    }

    const cerca = REGEX_CERCA.exec(linha);
    if (cerca) {
      fecharParagrafo();
      const marca = cerca[1];
      const conteudo: string[] = [];
      i++;
      while (i < linhas.length) {
        const fecho = linhas[i].trim();
        if (fecho.startsWith(marca[0].repeat(marca.length)) && /^(`+|~+)$/.test(fecho)) break;
        conteudo.push(linhas[i]);
        i++;
      }
      i++; // Pula o fecho (ou o fim do texto).
      blocos.push({ tipo: "codigo", texto: conteudo.join("\n") });
      continue;
    }

    if (REGEX_REGRA.test(linha)) {
      fecharParagrafo();
      blocos.push({ tipo: "regra" });
      i++;
      continue;
    }

    const titulo = REGEX_TITULO.exec(linha);
    if (titulo) {
      fecharParagrafo();
      blocos.push({
        tipo: "titulo",
        nivel: titulo[1].length,
        segmentos: converterSimples(titulo[2] ?? ""),
      });
      i++;
      continue;
    }

    if (profundidade < PROFUNDIDADE_MAXIMA_CITACAO && REGEX_CITACAO.test(linha)) {
      fecharParagrafo();
      const internas: string[] = [];
      while (i < linhas.length) {
        const m = REGEX_CITACAO.exec(linhas[i]);
        if (!m) break;
        internas.push(m[1]);
        i++;
      }
      blocos.push({ tipo: "citacao", blocos: analisarLinhas(internas, profundidade + 1) });
      continue;
    }

    const primeiro = REGEX_LISTA.exec(linha);
    if (primeiro) {
      fecharParagrafo();
      const ordenada = /\d/.test(primeiro[2]);
      const itens: ItemListaMd[] = [];
      while (i < linhas.length) {
        const atual = linhas[i];
        if (emBranco(atual)) break;
        const m = REGEX_LISTA.exec(atual);
        if (m) {
          const nivel = nivelDaIndentacao(m[1]);
          // No primeiro nível, trocar de marcador (numerado ou não) começa outra lista.
          if (nivel === 0 && /\d/.test(m[2]) !== ordenada) break;
          const tarefa = REGEX_TAREFA.exec(m[3]);
          itens.push({
            segmentos: converterSimples(tarefa ? (tarefa[2] ?? "") : m[3]),
            tarefa: tarefa ? tarefa[1] !== " " : null,
            nivel,
          });
          i++;
          continue;
        }
        // Linha indentada sem marcador continua o item anterior.
        if (/^[ \t]+\S/.test(atual) && itens.length > 0) {
          const anterior = itens[itens.length - 1];
          anterior.segmentos = [
            ...anterior.segmentos,
            { tipo: "texto", texto: " " },
            ...converterSimples(atual.trim()),
          ];
          i++;
          continue;
        }
        break;
      }
      blocos.push({ tipo: "lista", ordenada, itens });
      continue;
    }

    paragrafo.push(converterSimples(linha.trim()));
    i++;
  }
  fecharParagrafo();
  return blocos;
}

/** Blocos do Markdown do texto, sem o frontmatter. */
export function blocosMarkdown(texto: string): BlocoMd[] {
  const frontmatter = extrairFrontmatter(texto);
  const corpo = frontmatter ? texto.slice(frontmatter.fim) : texto;
  return analisarLinhas(corpo.replace(/\r\n?/g, "\n").split("\n"), 0);
}
