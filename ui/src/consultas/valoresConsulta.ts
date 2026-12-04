// Valores das consultas e das bases em peças simples de texto, links e listas,
// ordenação de colunas e tradução de mensagens para português claro, sem depender do DOM nem do React.
import type { ColunaBase, LinhaBase, ResultadoConsulta, ValorSaida } from "./apiConsultas";

/** Pedaço de um valor já formatado para a tela. */
export type PecaValor =
  | { tipo: "texto"; texto: string }
  | { tipo: "link"; texto: string; alvo: string }
  | { tipo: "lista"; itens: PecaValor[][] };

export type DirecaoOrdem = "asc" | "desc";

const REGEX_DATA = /^(\d{4})-(\d{2})-(\d{2})$/;
const REGEX_DATA_HORA = /^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2})/;

/** "2026-11-14" vira "14/11/2026"; texto inválido volta como está. */
export function formatarData(iso: string): string {
  const m = REGEX_DATA.exec(iso.trim());
  return m ? `${m[3]}/${m[2]}/${m[1]}` : iso;
}

/**
 * RFC 3339 vira "dd/MM/aaaa HH:mm" no fuso escrito no próprio texto: os números
 * são lidos do texto, sem converter para o fuso da máquina. Inválido volta como está.
 */
export function formatarDataHora(iso: string): string {
  const m = REGEX_DATA_HORA.exec(iso.trim());
  return m ? `${m[3]}/${m[2]}/${m[1]} ${m[4]}:${m[5]}` : iso;
}

/** Texto de um valor dentro de um objeto ("chave: valor"). */
function textoSimples(v: ValorSaida): string {
  return pecasDoValor(v)
    .map((p) => {
      if (p.tipo === "texto" || p.tipo === "link") return p.texto;
      return p.itens.map((item) => item.map((q) => (q.tipo === "lista" ? "" : q.texto)).join("")).join(", ");
    })
    .join("");
}

/** Converte um valor em peças para mostrar: texto, link ou lista. */
export function pecasDoValor(v: ValorSaida): PecaValor[] {
  switch (v.tipo) {
    case "nulo":
      return [];
    case "booleano":
      return [{ tipo: "texto", texto: v.valor ? "Sim" : "Não" }];
    case "numero":
      return [{ tipo: "texto", texto: v.valor.toLocaleString("pt-BR") }];
    case "texto":
      return [{ tipo: "texto", texto: v.valor }];
    case "data":
      return [{ tipo: "texto", texto: formatarData(v.valor) }];
    case "data_hora":
      return [{ tipo: "texto", texto: formatarDataHora(v.valor) }];
    case "link":
      return [{ tipo: "link", texto: v.valor.exibicao, alvo: v.valor.caminho ?? v.valor.alvo }];
    case "lista":
      return [{ tipo: "lista", itens: v.valor.map((item) => pecasDoValor(item)) }];
    case "objeto":
      return [
        {
          tipo: "texto",
          texto: v.valor.map((par) => `${par.chave}: ${textoSimples(par.valor)}`).join(", "),
        },
      ];
  }
}

/** Compara dois valores não nulos de uma célula para ordenação na interface. */
export function compararValoresSaida(a: ValorSaida, b: ValorSaida): number {
  if (a.tipo === "nulo" && b.tipo === "nulo") return 0;
  if (a.tipo === "nulo") return 1;
  if (b.tipo === "nulo") return -1;
  if (a.tipo === "numero" && b.tipo === "numero") return a.valor - b.valor;
  if (a.tipo === "booleano" && b.tipo === "booleano") return Number(a.valor) - Number(b.valor);
  if ((a.tipo === "data" || a.tipo === "data_hora") && (b.tipo === "data" || b.tipo === "data_hora")) {
    return a.valor.localeCompare(b.valor);
  }
  const ta = textoSimples(a);
  const tb = textoSimples(b);
  return ta.localeCompare(tb, "pt-BR", { numeric: true, sensitivity: "base" });
}

/** Ordena as linhas de uma Base pela coluna escolhida, mantendo nulos no fim. */
export function ordenarLinhasBase(
  linhas: LinhaBase[],
  indiceColuna: number,
  direcao: DirecaoOrdem,
): LinhaBase[] {
  const fator = direcao === "asc" ? 1 : -1;
  return linhas
    .map((linha, indiceOriginal) => ({ linha, indiceOriginal }))
    .sort((x, y) => {
      const va = x.linha.valores[indiceColuna] ?? { tipo: "nulo" as const };
      const vb = y.linha.valores[indiceColuna] ?? { tipo: "nulo" as const };
      if (va.tipo === "nulo" && vb.tipo === "nulo") return x.indiceOriginal - y.indiceOriginal;
      if (va.tipo === "nulo") return 1;
      if (vb.tipo === "nulo") return -1;
      const cmp = compararValoresSaida(va, vb) * fator;
      return cmp !== 0 ? cmp : x.indiceOriginal - y.indiceOriginal;
    })
    .map((item) => item.linha);
}

/** Rótulo amigável de uma coluna da Base (remove o prefixo técnico `formula.`). */
export function rotuloColunaBase(coluna: ColunaBase): { rotulo: string; ehFormula: boolean } {
  const ehFormula = coluna.id.startsWith("formula.");
  const rotulo =
    ehFormula && coluna.rotulo.startsWith("formula.")
      ? coluna.rotulo.slice("formula.".length)
      : coluna.rotulo;
  return { rotulo, ehFormula };
}

/** Traduz avisos técnicos do motor da Base para português claro sem jargão. */
export function traduzirAvisoBase(aviso: string): string {
  const mVisao = /^A visão do tipo (\S+) aparece como tabela no app\.$/i.exec(aviso.trim());
  if (mVisao) {
    const tipo = mVisao[1].toLowerCase();
    const nome = tipo === "cards" ? "cartões" : tipo === "list" ? "lista" : tipo;
    return `Esta visão usa o formato de ${nome} no Obsidian e é exibida como tabela no app.`;
  }
  const mRecurso = /^Recurso da base ainda não suportado no app:\s*(.+)\.$/i.exec(aviso.trim());
  if (mRecurso) {
    const rec = mRecurso[1].trim();
    if (rec === "groupBy") {
      return "Esta visão agrupa linhas por propriedade; no app, os arquivos aparecem em lista simples.";
    }
    if (rec === "summaries") {
      return "Esta visão define resumos de coluna que ainda não são calculados pelo app.";
    }
    return `A opção "${rec}" desta base ainda não é aplicada pelo app.`;
  }
  const mFormula = /^Fórmulas ainda não são suportadas no app:\s*(.+)\.$/i.exec(aviso.trim());
  if (mFormula) {
    return `A coluna "${mFormula[1].trim()}" usa uma fórmula e aparece em branco porque o app ainda não calcula fórmulas.`;
  }
  return aviso;
}

/** Traduz erros de leitura de arquivo `.base` (YAML inválido) para linguagem clara. */
export function traduzirErroBase(erro: string): { resumo: string; detalhe: string | null } {
  const mLinha = /at line (\d+) column (\d+)/i.exec(erro);
  if (mLinha) {
    return {
      resumo: `O arquivo .base tem um erro de formato na linha ${mLinha[1]}, coluna ${mLinha[2]}.`,
      detalhe: erro,
    };
  }
  if (erro.startsWith("Não consegui ler a base:")) {
    return {
      resumo: "Não foi possível ler a configuração desta base (.base). Verifique o formato do arquivo.",
      detalhe: erro,
    };
  }
  return { resumo: erro, detalhe: null };
}

/** Resumo extraído do texto de uma consulta Dataview e do resultado dela. */
export interface ResumoConsulta {
  tipo: "TABLE" | "LIST" | "TASK" | "CALENDAR" | "Consulta";
  fonte: string | null;
  filtros: string[];
  contagem: string | null;
  naoSuportada: boolean;
}

/** Extrai o tipo (TABLE/LIST/TASK/CALENDAR), a fonte (FROM) e os filtros (WHERE) da consulta. */
export function resumoDaConsulta(consulta: string, resultado?: ResultadoConsulta): ResumoConsulta {
  const limpo = consulta.trim();
  const mTipo = /^(table|list|task|calendar)\b/i.exec(limpo);
  const tipo = mTipo ? (mTipo[1].toUpperCase() as ResumoConsulta["tipo"]) : "Consulta";

  const mFrom = /\bfrom\s+([^\n]+?)(?=\s+\b(?:where|sort|group|flatten|limit)\b|\n|$)/i.exec(limpo);
  let fonte = mFrom ? mFrom[1].trim() : null;
  if (fonte === '""' || fonte === "''") fonte = "todo o cofre";
  else if (fonte === "[[]]") fonte = "links para esta nota";

  const filtros: string[] = [];
  const regexWhere = /\bwhere\s+([^\n]+?)(?=\s+\b(?:where|sort|group|flatten|limit)\b|\n|$)/gi;
  let mWhere: RegExpExecArray | null;
  while ((mWhere = regexWhere.exec(limpo)) !== null) {
    const f = mWhere[1].trim();
    if (f !== "") filtros.push(f);
  }

  let contagem: string | null = null;
  let naoSuportada = tipo === "TASK" || tipo === "CALENDAR";
  if (resultado) {
    if (resultado.tipo === "lista") {
      const n = resultado.itens.length;
      contagem = n === 1 ? "1 resultado" : `${n} resultados`;
    } else if (resultado.tipo === "tabela") {
      const n = resultado.linhas.length;
      contagem = n === 1 ? "1 resultado" : `${n} resultados`;
    } else if (/ainda não é suportado no app/i.test(resultado.mensagem)) {
      naoSuportada = true;
    }
  }

  return { tipo, fonte, filtros, contagem, naoSuportada };
}

/** Extrai a linha do código da consulta onde ocorreu o erro, quando a posição é conhecida. */
export function linhaDoErro(
  consulta: string,
  posicao: { linha: number; coluna: number } | null,
): string | null {
  if (!posicao || posicao.linha < 1) return null;
  const linhas = consulta.replace(/\r\n?/g, "\n").split("\n");
  const alvo = linhas[posicao.linha - 1];
  return alvo !== undefined && alvo.trim() !== "" ? alvo : null;
}

/** Diz se a informação (CodeInfo) de um bloco cercado é a de uma consulta Dataview. */
export function ehInformacaoDeConsulta(info: string | null): boolean {
  return info?.trim().toLowerCase() === "dataview";
}

/** Texto do erro de uma consulta, com a posição quando existe, em português claro. */
export function textoDoErro(r: {
  mensagem: string;
  posicao: { linha: number; coluna: number } | null;
}): string {
  const mNaoSuportado = /^(TASK|CALENDAR) ainda não é suportado no app\.$/i.exec(r.mensagem.trim());
  if (mNaoSuportado) {
    return `Consultas ${mNaoSuportado[1].toUpperCase()} ainda não são exibidas no app (apenas LIST e TABLE são suportadas).`;
  }
  return r.posicao
    ? `Erro na consulta (linha ${r.posicao.linha}, coluna ${r.posicao.coluna}): ${r.mensagem}`
    : `Erro na consulta: ${r.mensagem}`;
}

/** Chave do cache de resultados: muda com a nota de origem, o texto e a versão. */
export function chaveDeCache(origem: string, consulta: string, versao: number): string {
  return JSON.stringify([origem, versao, consulta]);
}
