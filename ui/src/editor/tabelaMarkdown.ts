/*
 * Tabelas Markdown (GFM) em funções puras, sem DOM nem @codemirror/view:
 * análise do texto bruto do bloco, geração de tabela vazia e conversão do
 * inline simples das células em segmentos. O widget (livePreview.ts) só
 * transforma o resultado em elementos.
 */

export type Alinhamento = "esquerda" | "centro" | "direita";

export interface TabelaAnalisada {
  cabecalho: string[];
  /** Um por coluna; null = sem alinhamento explícito. */
  alinhamentos: (Alinhamento | null)[];
  /** Linhas do corpo, já com exatamente `colunas` células cada. */
  linhas: string[][];
  colunas: number;
}

/** Trecho do inline simples de uma célula. */
export interface Segmento {
  tipo: "texto" | "negrito" | "italico" | "codigo" | "tachado" | "link" | "wikilink";
  texto: string;
  /** URL do link ou alvo do wikilink (com a seção, se houver). */
  destino?: string;
}

/** Pontuação ASCII que pode ser escapada com "\" no Markdown. */
const PONTUACAO = /^[!-/:-@[-`{-~]$/;

/** Tamanho da sequência de crases que começa em `pos`. */
function crasesEm(texto: string, pos: number): number {
  let n = 0;
  while (texto[pos + n] === "`") n++;
  return n;
}

/**
 * Posição da sequência de exatamente `n` crases que fecha um trecho de código
 * aberto antes de `desde`, ou -1 se não há.
 */
function fechamentoDeCrases(texto: string, desde: number, n: number): number {
  let i = desde;
  while (i < texto.length) {
    if (texto[i] !== "`") {
      i++;
      continue;
    }
    const tamanho = crasesEm(texto, i);
    if (tamanho === n) return i;
    i += tamanho;
  }
  return -1;
}

/**
 * Divide uma linha da tabela nas células brutas (sem trim). A barra escapada
 * (`\|`) e as barras dentro de crases não dividem; a barra inicial e a final,
 * quando existem, são removidas.
 */
function dividirLinha(linha: string): string[] {
  const texto = linha.trim();
  const pedacos: string[] = [];
  let atual = "";
  let terminouEmBarra = false;
  let i = 0;
  while (i < texto.length) {
    const c = texto[i];
    terminouEmBarra = false;
    if (c === "\\" && i + 1 < texto.length) {
      atual += texto.slice(i, i + 2);
      i += 2;
      continue;
    }
    if (c === "`") {
      const n = crasesEm(texto, i);
      const fim = fechamentoDeCrases(texto, i + n, n);
      if (fim >= 0) {
        atual += texto.slice(i, fim + n);
        i = fim + n;
      } else {
        atual += texto.slice(i, i + n);
        i += n;
      }
      continue;
    }
    if (c === "|") {
      pedacos.push(atual);
      atual = "";
      terminouEmBarra = true;
      i++;
      continue;
    }
    atual += c;
    i++;
  }
  pedacos.push(atual);
  if (texto.startsWith("|")) pedacos.shift();
  if (terminouEmBarra && pedacos.length > 0) pedacos.pop();
  return pedacos;
}

/** Células de uma linha, já sem os espaços das pontas. */
function celulasDaLinha(linha: string): string[] {
  return dividirLinha(linha).map((c) => c.trim());
}

/**
 * Alinhamento de uma célula da linha separadora (`---`, `:---`, `---:`,
 * `:---:`); undefined se a célula não é separadora válida.
 */
function alinhamentoDoSeparador(celula: string): Alinhamento | null | undefined {
  const achado = /^(:?)-+(:?)$/.exec(celula.trim());
  if (!achado) return undefined;
  const esquerda = achado[1] === ":";
  const direita = achado[2] === ":";
  if (esquerda && direita) return "centro";
  if (direita) return "direita";
  if (esquerda) return "esquerda";
  return null;
}

/**
 * Analisa o texto bruto de uma tabela (linhas separadas por "\n", sem "\n"
 * final). Devolve null se a segunda linha não é separadora válida ou se o
 * cabeçalho não tem ao menos uma coluna. Linhas curtas são completadas com
 * células vazias e células além do cabeçalho são ignoradas.
 */
export function analisarTabela(texto: string): TabelaAnalisada | null {
  const linhasBrutas = texto.split("\n");
  if (linhasBrutas.length < 2) return null;
  const cabecalho = celulasDaLinha(linhasBrutas[0]);
  const colunas = cabecalho.length;
  if (colunas < 1) return null;
  const separador = celulasDaLinha(linhasBrutas[1]);
  if (separador.length < 1) return null;
  const alinhamentosLidos: (Alinhamento | null)[] = [];
  for (const celula of separador) {
    const alinhamento = alinhamentoDoSeparador(celula);
    if (alinhamento === undefined) return null;
    alinhamentosLidos.push(alinhamento);
  }
  const ajustar = <T>(lista: T[], vazio: T): T[] => {
    const ajustada = lista.slice(0, colunas);
    while (ajustada.length < colunas) ajustada.push(vazio);
    return ajustada;
  };
  return {
    cabecalho,
    alinhamentos: ajustar(alinhamentosLidos, null),
    linhas: linhasBrutas.slice(2).map((l) => ajustar(celulasDaLinha(l), "")),
    colunas,
  };
}

/**
 * Valor de `text-align` da coluna (só valores fixos), ou null quando a coluna
 * não tem alinhamento explícito.
 */
export function alinhamentoDaCelula(
  tabela: TabelaAnalisada,
  coluna: number,
): "left" | "center" | "right" | null {
  switch (tabela.alinhamentos[coluna]) {
    case "esquerda":
      return "left";
    case "centro":
      return "center";
    case "direita":
      return "right";
    default:
      return null;
  }
}

/** Monta uma linha "| a | b |". */
function linhaDeTabela(celulas: string[]): string {
  return `| ${celulas.join(" | ")} |`;
}

/**
 * Prepara o texto digitado numa célula para o Markdown: quebras de linha viram
 * espaço e a barra "|" sem escape (fora de crases) vira `\|`, para não dividir
 * a célula. O resto fica como o usuário escreveu.
 */
export function normalizarCelula(texto: string): string {
  const limpo = texto.replace(/\r\n|\r|\n/g, " ");
  let saida = "";
  let i = 0;
  while (i < limpo.length) {
    const c = limpo[i];
    if (c === "\\" && i + 1 < limpo.length) {
      saida += limpo.slice(i, i + 2);
      i += 2;
    } else if (c === "`") {
      const n = crasesEm(limpo, i);
      const fim = fechamentoDeCrases(limpo, i + n, n);
      const ate = fim >= 0 ? fim + n : i + n;
      saida += limpo.slice(i, ate);
      i = ate;
    } else if (c === "|") {
      saida += "\\|";
      i++;
    } else {
      saida += c;
      i++;
    }
  }
  return saida;
}

/**
 * Devolve a linha da tabela com a célula `coluna` trocada por `texto` (já
 * normalizado aqui). A linha é regravada no formato "| a | b |", completada com
 * células vazias até `colunas`.
 */
export function substituirCelula(linha: string, coluna: number, texto: string, colunas: number): string {
  const celulas = celulasDaLinha(linha).slice(0, colunas);
  while (celulas.length < colunas) celulas.push("");
  if (coluna >= 0 && coluna < colunas) celulas[coluna] = normalizarCelula(texto).trim();
  return linhaDeTabela(celulas);
}

/** Linha de corpo vazia com `colunas` células ("|  |  |"). */
export function linhaVazia(colunas: number): string {
  return linhaDeTabela(Array.from({ length: Math.max(1, colunas) }, () => ""));
}

/**
 * Acrescenta uma coluna no fim de cada linha da tabela. `linhas` são as linhas
 * brutas na ordem do documento (cabeçalho, separador e corpo); `colunas` é a
 * quantidade atual. O cabeçalho ganha "Coluna N", o separador "---" e o corpo
 * uma célula vazia. Linhas curtas são completadas antes.
 */
export function acrescentarColuna(linhas: string[], colunas: number): string[] {
  return linhas.map((linha, i) => {
    const celulas = celulasDaLinha(linha).slice(0, colunas);
    while (celulas.length < colunas) celulas.push(i === 1 ? "---" : "");
    celulas.push(i === 0 ? `Coluna ${colunas + 1}` : i === 1 ? "---" : "");
    return linhaDeTabela(celulas);
  });
}

/**
 * Gera uma tabela vazia: cabeçalho "Coluna 1".., separador "| --- |" e
 * `linhas` linhas vazias. `cursor` é a posição (no texto gerado) do início da
 * primeira célula do cabeçalho.
 */
export function gerarTabela(linhas: number, colunas: number): { texto: string; cursor: number } {
  const nColunas = Math.max(1, Math.floor(colunas) || 1);
  const nLinhas = Math.max(0, Math.floor(linhas) || 0);
  const indices = Array.from({ length: nColunas }, (_, i) => i);
  const partes = [
    linhaDeTabela(indices.map((i) => `Coluna ${i + 1}`)),
    linhaDeTabela(indices.map(() => "---")),
    ...Array.from({ length: nLinhas }, () => linhaDeTabela(indices.map(() => ""))),
  ];
  return { texto: partes.join("\n"), cursor: 2 };
}

/** Troca os escapes de pontuação ("\|", "\*"...) pelo próprio caractere. */
function desescapar(texto: string): string {
  let saida = "";
  for (let i = 0; i < texto.length; i++) {
    const c = texto[i];
    if (c === "\\" && i + 1 < texto.length && PONTUACAO.test(texto[i + 1])) {
      saida += texto[i + 1];
      i++;
    } else {
      saida += c;
    }
  }
  return saida;
}

/** Conteúdo válido de ênfase: não vazio e sem espaço nas pontas. */
function conteudoValido(texto: string): boolean {
  return texto !== "" && texto.trim() === texto;
}

/** Procura o fechamento `marca` a partir de `desde`, pulando escapes. */
function fechamentoDe(texto: string, desde: number, marca: string): number {
  for (let i = desde; i < texto.length; i++) {
    if (texto[i] === "\\") {
      i++;
      continue;
    }
    if (texto.startsWith(marca, i)) {
      // "*" sozinho não fecha no meio de "**".
      if (marca === "*" && (texto[i + 1] === "*" || texto[i - 1] === "*")) continue;
      return i;
    }
  }
  return -1;
}

const REGEX_LINK = /^\[([^\]]*)\]\(([^()\s]*)(?:\s+"[^"]*")?\)/;

/**
 * Converte o inline simples de uma célula em segmentos: `**x**`, `*x*`,
 * `~~x~~`, `` `x` ``, `[t](u)`, `[[alvo|apelido]]` e `[[alvo]]` (também com
 * `\|`, como o Obsidian escreve dentro de tabelas). O restante é texto puro
 * (HTML não é interpretado); `\|` vira `|`.
 */
export function converterSimples(texto: string): Segmento[] {
  const segmentos: Segmento[] = [];
  let pendente = "";

  const empurrarTexto = (): void => {
    if (pendente === "") return;
    segmentos.push({ tipo: "texto", texto: desescapar(pendente) });
    pendente = "";
  };
  const empurrar = (segmento: Segmento): void => {
    empurrarTexto();
    segmentos.push(segmento);
  };

  let i = 0;
  while (i < texto.length) {
    const c = texto[i];
    const resto = texto.slice(i);

    if (c === "\\" && i + 1 < texto.length) {
      pendente += texto.slice(i, i + 2);
      i += 2;
      continue;
    }

    if (c === "`") {
      const n = crasesEm(texto, i);
      const fim = fechamentoDeCrases(texto, i + n, n);
      if (fim >= 0) {
        let codigo = texto.slice(i + n, fim).replace(/\\\|/g, "|");
        if (codigo.length >= 2 && codigo.startsWith(" ") && codigo.endsWith(" ") && codigo.trim() !== "") {
          codigo = codigo.slice(1, -1);
        }
        empurrar({ tipo: "codigo", texto: codigo });
        i = fim + n;
      } else {
        pendente += texto.slice(i, i + n);
        i += n;
      }
      continue;
    }

    if (resto.startsWith("[[")) {
      const fim = resto.indexOf("]]", 2);
      if (fim > 2) {
        const interno = resto.slice(2, fim).replace(/\\\|/g, "|");
        const barra = interno.indexOf("|");
        const alvo = (barra >= 0 ? interno.slice(0, barra) : interno).trim();
        const apelido = barra >= 0 ? interno.slice(barra + 1).trim() : "";
        if (alvo !== "" && !/[[\]\n]/.test(interno)) {
          empurrar({ tipo: "wikilink", texto: apelido !== "" ? apelido : alvo, destino: alvo });
          i += fim + 2;
          continue;
        }
      }
    }

    if (c === "[") {
      const link = REGEX_LINK.exec(resto);
      if (link) {
        empurrar({ tipo: "link", texto: desescapar(link[1]), destino: link[2] });
        i += link[0].length;
        continue;
      }
    }

    const delimitado = (["**", "~~", "*"] as const).find((m) => resto.startsWith(m));
    if (delimitado) {
      const m = delimitado.length;
      const fim = fechamentoDe(texto, i + m, delimitado);
      const conteudo = fim >= 0 ? texto.slice(i + m, fim) : "";
      if (fim >= 0 && conteudoValido(conteudo)) {
        const tipo = delimitado === "**" ? "negrito" : delimitado === "~~" ? "tachado" : "italico";
        empurrar({ tipo, texto: desescapar(conteudo) });
        i = fim + m;
        continue;
      }
      pendente += delimitado;
      i += m;
      continue;
    }

    pendente += c;
    i++;
  }
  empurrarTexto();
  return segmentos;
}
