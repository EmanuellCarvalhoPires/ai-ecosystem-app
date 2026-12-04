import { validarJson } from "../arquivos/validacaoTexto";

// Leitura e escrita de arquivos .canvas (JSON Canvas do Obsidian) preservando
// o texto byte a byte: cada item guarda o trecho original do arquivo e só é
// reescrito quando os dados mudam, no mesmo estilo (uma linha ou bloco).

/** Como o item está escrito no arquivo: tudo numa linha ou uma chave por linha. */
export type EstiloItem = "linha" | "bloco";

/** Nó ou ligação do arquivo. */
export interface ItemCanvas {
  /** Objeto do item, na ordem original das chaves. */
  dados: Record<string, unknown>;
  /** Texto exato do item no arquivo, sem a vírgula e sem a quebra entre itens. */
  original: string | null;
  /** JSON.stringify dos dados como lidos; diferente do atual => item alterado. */
  assinatura: string | null;
  estilo: EstiloItem;
}

/** Arquivo .canvas analisado. */
export interface ArquivoCanvas {
  /** "obsidian": leiaute do Obsidian reproduzido exatamente; "generico": JSON.stringify. */
  modo: "obsidian" | "generico";
  /** Unidade de indentação: "\t" ou os espaços detectados. */
  indentacao: string;
  finalComQuebra: boolean;
  /** Chaves de topo, na ordem do arquivo. */
  chavesTopo: string[];
  nos: ItemCanvas[];
  ligacoes: ItemCanvas[];
  /** Valores das chaves de topo que não são nodes nem edges (ex.: metadata). */
  outros: Record<string, unknown>;
}

/** Erro de leitura do canvas, com mensagem pronta para o usuário. */
export class ErroCanvas extends Error {
  constructor(mensagem: string) {
    super(mensagem);
    this.name = "ErroCanvas";
  }
}

/** Indica se o valor é um objeto JSON (não nulo e não lista). */
function ehObjeto(valor: unknown): valor is Record<string, unknown> {
  return typeof valor === "object" && valor !== null && !Array.isArray(valor);
}

// ---- Varredor do texto ----

/** Pula espaços, tabs e quebras de linha. */
function pularEspacos(t: string, i: number): number {
  while (i < t.length) {
    const c = t[i];
    if (c !== " " && c !== "\t" && c !== "\n" && c !== "\r") break;
    i++;
  }
  return i;
}

/** Posição logo depois do fecho da string que abre em `i` (t[i] é a aspa). */
function fimDaString(t: string, i: number): number {
  i++;
  while (i < t.length) {
    const c = t[i];
    if (c === "\\") {
      i += 2;
      continue;
    }
    if (c === '"') return i + 1;
    i++;
  }
  throw new Error("string sem fecho");
}

/** Posição logo depois do valor JSON que começa em `i`. */
function fimDoValor(t: string, i: number): number {
  const c = t[i];
  if (c === '"') return fimDaString(t, i);
  if (c === "{" || c === "[") {
    let profundidade = 0;
    while (i < t.length) {
      const d = t[i];
      if (d === '"') {
        i = fimDaString(t, i);
        continue;
      }
      if (d === "{" || d === "[") profundidade++;
      else if (d === "}" || d === "]") {
        profundidade--;
        if (profundidade === 0) return i + 1;
      }
      i++;
    }
    throw new Error("valor sem fecho");
  }
  // Número, true, false ou null.
  while (i < t.length && !/[\s,}\]]/.test(t[i])) i++;
  return i;
}

/**
 * Texto original de cada elemento dos arrays de topo "nodes" e "edges".
 * O trecho começa no início da linha do elemento (com a indentação) quando ele
 * está sozinho na linha. Devolve null se o texto fugir do esperado.
 */
function varrerItens(t: string): Map<string, string[]> | null {
  try {
    const resultado = new Map<string, string[]>();
    let i = pularEspacos(t, 0);
    if (t[i] !== "{") return null;
    i++;
    for (;;) {
      i = pularEspacos(t, i);
      if (t[i] === "}") break;
      if (t[i] !== '"') return null;
      const fimChave = fimDaString(t, i);
      const chave = JSON.parse(t.slice(i, fimChave)) as string;
      i = pularEspacos(t, fimChave);
      if (t[i] !== ":") return null;
      i = pularEspacos(t, i + 1);
      if ((chave === "nodes" || chave === "edges") && t[i] === "[") {
        const itens: string[] = [];
        i++;
        for (;;) {
          const antes = i;
          i = pularEspacos(t, i);
          if (t[i] === "]") {
            i++;
            break;
          }
          const quebra = t.slice(antes, i).lastIndexOf("\n");
          const inicio = quebra >= 0 ? antes + quebra + 1 : i;
          const fim = fimDoValor(t, i);
          itens.push(t.slice(inicio, fim));
          i = pularEspacos(t, fim);
          if (t[i] === ",") {
            i++;
            continue;
          }
          if (t[i] === "]") {
            i++;
            break;
          }
          return null;
        }
        // Chave repetida: vale a última, como no JSON.parse.
        resultado.set(chave, itens);
      } else {
        i = fimDoValor(t, i);
      }
      i = pularEspacos(t, i);
      if (t[i] === ",") {
        i++;
        continue;
      }
      if (t[i] === "}") break;
      return null;
    }
    return resultado;
  } catch {
    return null;
  }
}

/** Unidade de indentação pela primeira linha indentada; sem nenhuma, "\t". */
function detectarIndentacao(texto: string): string {
  const linhas = texto.split("\n");
  for (const linha of linhas) {
    const espacos = /^[ \t]+/.exec(linha);
    if (!espacos) continue;
    const prefixo = espacos[0];
    if (prefixo.startsWith("\t")) return "\t";
    return prefixo.replace(/\t.*$/, "");
  }
  return "\t";
}

/** Monta os itens de uma lista de topo, com os textos originais quando disponíveis. */
function montarItens(
  nome: string,
  valor: unknown,
  originais: string[] | undefined,
): ItemCanvas[] {
  if (valor === undefined) return [];
  if (!Array.isArray(valor)) {
    throw new ErroCanvas(`A chave "${nome}" do canvas precisa ser uma lista.`);
  }
  const casam = originais !== undefined && originais.length === valor.length;
  return valor.map((elemento, indice) => {
    if (!ehObjeto(elemento)) {
      throw new ErroCanvas(`Cada item de "${nome}" do canvas precisa ser um objeto.`);
    }
    const original = casam ? originais[indice] : null;
    return {
      dados: elemento,
      original,
      assinatura: original === null ? null : JSON.stringify(elemento),
      // Sem o texto original não há como saber; "bloco" é o padrão do Obsidian.
      estilo: original === null || original.includes("\n") ? "bloco" : "linha",
    };
  });
}

/** Analisa o texto de um .canvas. Lança ErroCanvas se não for um canvas válido. */
export function analisarArquivoCanvas(texto: string): ArquivoCanvas {
  let raiz: unknown;
  try {
    raiz = JSON.parse(texto);
  } catch {
    const validacao = validarJson(texto);
    if (!validacao.ok) {
      throw new ErroCanvas(
        `O arquivo não é um JSON válido: erro na linha ${validacao.linha}, coluna ${validacao.coluna}.`,
      );
    }
    throw new ErroCanvas("O arquivo não é um JSON válido: o conteúdo está vazio ou incompleto.");
  }
  if (!ehObjeto(raiz)) throw new ErroCanvas("O canvas precisa ser um objeto JSON.");

  const originais = varrerItens(texto);
  const nos = montarItens("nodes", raiz.nodes, originais?.get("nodes"));
  const ligacoes = montarItens("edges", raiz.edges, originais?.get("edges"));

  const outros: Record<string, unknown> = {};
  for (const [chave, valor] of Object.entries(raiz)) {
    if (chave !== "nodes" && chave !== "edges") outros[chave] = valor;
  }

  const arquivo: ArquivoCanvas = {
    modo: "obsidian",
    indentacao: detectarIndentacao(texto),
    finalComQuebra: texto.endsWith("\n"),
    chavesTopo: Object.keys(raiz),
    nos,
    ligacoes,
    outros,
  };
  if (serializarCanvas(arquivo) !== texto) arquivo.modo = "generico";
  return arquivo;
}

// ---- Escrita ----

/** Chaves de topo a escrever: as do arquivo, com nodes e edges no começo se faltarem e tiverem itens. */
function chavesParaEscrever(a: ArquivoCanvas): string[] {
  const faltando: string[] = [];
  if (!a.chavesTopo.includes("nodes") && a.nos.length > 0) faltando.push("nodes");
  if (!a.chavesTopo.includes("edges") && a.ligacoes.length > 0) faltando.push("edges");
  return [...faltando, ...a.chavesTopo];
}

/** Item no leiaute do Obsidian: o original se nada mudou; senão reescrito no estilo dele. */
function escreverItem(item: ItemCanvas, u: string): string {
  if (item.original !== null && JSON.stringify(item.dados) === item.assinatura) {
    return item.original;
  }
  if (item.estilo === "linha") return u + u + JSON.stringify(item.dados);
  const linhas: string[] = [];
  for (const [chave, valor] of Object.entries(item.dados)) {
    if (valor === undefined) continue;
    linhas.push(`${u}${u}${u}${JSON.stringify(chave)}:${JSON.stringify(valor)}`);
  }
  if (linhas.length === 0) return `${u}${u}{}`;
  return `${u}${u}{\n${linhas.join(",\n")}\n${u}${u}}`;
}

/** Serializa o arquivo; sem mudanças, devolve o texto lido. */
export function serializarCanvas(a: ArquivoCanvas): string {
  const chaves = chavesParaEscrever(a);
  const fim = a.finalComQuebra ? "\n" : "";

  if (a.modo === "generico") {
    const objeto: Record<string, unknown> = {};
    for (const chave of chaves) {
      if (chave === "nodes") objeto[chave] = a.nos.map((n) => n.dados);
      else if (chave === "edges") objeto[chave] = a.ligacoes.map((l) => l.dados);
      else objeto[chave] = a.outros[chave];
    }
    return JSON.stringify(objeto, null, a.indentacao) + fim;
  }

  const u = a.indentacao;
  const partes: string[] = [];
  for (const chave of chaves) {
    const nome = JSON.stringify(chave);
    if (chave === "nodes" || chave === "edges") {
      const itens = chave === "nodes" ? a.nos : a.ligacoes;
      if (itens.length === 0) partes.push(`${u}${nome}:[]`);
      else partes.push(`${u}${nome}:[\n${itens.map((i) => escreverItem(i, u)).join(",\n")}\n${u}]`);
      continue;
    }
    const valor = a.outros[chave];
    if (valor === undefined) continue;
    if (ehObjeto(valor)) {
      const entradas: string[] = [];
      for (const [k2, v2] of Object.entries(valor)) {
        if (v2 === undefined) continue;
        entradas.push(`${u}${u}${JSON.stringify(k2)}:${JSON.stringify(v2)}`);
      }
      if (entradas.length === 0) partes.push(`${u}${nome}:{}`);
      else partes.push(`${u}${nome}:{\n${entradas.join(",\n")}\n${u}}`);
      continue;
    }
    partes.push(`${u}${nome}:${JSON.stringify(valor)}`);
  }
  return `{\n${partes.join(",\n")}\n}${fim}`;
}

/** Estilo mais comum entre os itens; empate ou lista vazia => "bloco". */
export function estiloPredominante(itens: ItemCanvas[]): EstiloItem {
  let linhas = 0;
  let blocos = 0;
  for (const item of itens) {
    if (item.estilo === "linha") linhas++;
    else blocos++;
  }
  return linhas > blocos ? "linha" : "bloco";
}

/** Item novo, sem texto original. */
export function novoItem(dados: Record<string, unknown>, estilo: EstiloItem): ItemCanvas {
  return { dados, original: null, assinatura: null, estilo };
}
