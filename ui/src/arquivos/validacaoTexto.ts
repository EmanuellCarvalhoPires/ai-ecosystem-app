// Funções puras do editor de texto: linguagem pelo nome do arquivo e validação
// de JSON e JSONL. A validação só informa; nunca impede salvar.

/** Linguagem de realce do editor. */
export type Linguagem = "json" | "html" | "texto";

/** Resultado da validação de um JSON inteiro. */
export type ResultadoJson =
  | { ok: true }
  | { ok: false; mensagem: string; linha: number; coluna: number };

/** Problema numa linha de um JSONL. */
export interface ProblemaJsonl {
  linha: number;
  mensagem: string;
}

/** Resultado da validação de um JSONL; `mais` avisa que havia outros problemas. */
export interface ResultadoJsonl {
  problemas: ProblemaJsonl[];
  mais: boolean;
}

/** Máximo de problemas listados na validação de um JSONL. */
export const MAXIMO_PROBLEMAS_JSONL = 20;

/** Acima deste tamanho o erro sem posição na mensagem não é localizado (linha 1, coluna 1). */
const LIMITE_BUSCA_POSICAO = 20000;

/** Extensão do arquivo em minúsculas, sem o ponto ("" se não houver). */
function extensaoDe(caminho: string): string {
  const nome = caminho.slice(Math.max(caminho.lastIndexOf("/"), caminho.lastIndexOf("\\")) + 1);
  const ponto = nome.lastIndexOf(".");
  return ponto <= 0 ? "" : nome.slice(ponto + 1).toLowerCase();
}

/** Linguagem do editor pelo nome do arquivo (sem diferenciar maiúsculas). */
export function linguagemDoArquivo(caminho: string): Linguagem {
  const extensao = extensaoDe(caminho);
  if (extensao === "json" || extensao === "jsonl") return "json";
  if (extensao === "html" || extensao === "htm") return "html";
  return "texto";
}

/** O arquivo é um csv. */
export function ehCsv(caminho: string): boolean {
  return extensaoDe(caminho) === "csv";
}

/** O arquivo é um jsonl. */
export function ehJsonl(caminho: string): boolean {
  return extensaoDe(caminho) === "jsonl";
}

/** Linha e coluna (a partir de 1) de um índice do texto; o índice é limitado ao texto. */
export function posicaoLinhaColuna(texto: string, indice: number): { linha: number; coluna: number } {
  const limite = Math.max(0, Math.min(Math.floor(indice), texto.length));
  let linha = 1;
  let inicioDaLinha = 0;
  for (let i = 0; i < limite; i++) {
    if (texto.charCodeAt(i) === 10) {
      linha++;
      inicioDaLinha = i + 1;
    }
  }
  return { linha, coluna: limite - inicioDaLinha + 1 };
}

/** O erro do JSON.parse diz só que o texto acabou antes da hora. */
function terminouCedo(mensagem: string): boolean {
  return /end of JSON input|unterminated string|unexpected end/i.test(mensagem);
}

/** Texto da mensagem do erro, seja qual for o tipo lançado. */
function mensagemDoErro(erro: unknown): string {
  return erro instanceof Error ? erro.message : String(erro);
}

/**
 * Índice do primeiro caractere que o JSON.parse recusa: o menor prefixo que
 * falha por outro motivo que não "o texto acabou" termina no caractere ruim.
 * Custa quadrático; por isso só roda em texto curto. Devolve null se não achar.
 */
function indiceDoErroPorPrefixo(texto: string): number | null {
  if (texto.length > LIMITE_BUSCA_POSICAO) return null;
  for (let n = 1; n <= texto.length; n++) {
    try {
      JSON.parse(texto.slice(0, n));
    } catch (erro) {
      const mensagem = mensagemDoErro(erro);
      if (terminouCedo(mensagem)) continue;
      // Erro apontado para o fim do prefixo: o texto acabou antes da hora.
      const posicao = /position (\d+)/i.exec(mensagem);
      if (posicao && Number(posicao[1]) >= n) continue;
      return n - 1;
    }
  }
  return null;
}

/** Índice do erro, pela mensagem do JSON.parse e, na falta dela, pelo texto. */
function indiceDoErro(texto: string, mensagem: string): number {
  const linhaColuna = /line (\d+) column (\d+)/i.exec(mensagem);
  if (linhaColuna) {
    const alvoLinha = Number(linhaColuna[1]);
    const alvoColuna = Number(linhaColuna[2]);
    let linha = 1;
    let inicioDaLinha = 0;
    for (let i = 0; i < texto.length && linha < alvoLinha; i++) {
      if (texto.charCodeAt(i) === 10) {
        linha++;
        inicioDaLinha = i + 1;
      }
    }
    return inicioDaLinha + alvoColuna - 1;
  }
  const posicao = /position (\d+)/i.exec(mensagem);
  if (posicao) return Number(posicao[1]);
  if (/end of JSON input/i.test(mensagem)) return texto.length;
  return indiceDoErroPorPrefixo(texto) ?? 0;
}

/** Valida um JSON inteiro; texto só com espaços é aceito. */
export function validarJson(texto: string): ResultadoJson {
  if (texto.trim() === "") return { ok: true };
  try {
    JSON.parse(texto);
    return { ok: true };
  } catch (erro) {
    const mensagem = mensagemDoErro(erro);
    const { linha, coluna } = posicaoLinhaColuna(texto, indiceDoErro(texto, mensagem));
    return { ok: false, mensagem, linha, coluna };
  }
}

/** Valida um JSONL linha a linha (linha vazia é aceita); lista no máximo 20 problemas. */
export function validarJsonl(texto: string): ResultadoJsonl {
  const problemas: ProblemaJsonl[] = [];
  let mais = false;
  const linhas = texto.split(/\r?\n/);
  for (let i = 0; i < linhas.length; i++) {
    if (linhas[i].trim() === "") continue;
    try {
      JSON.parse(linhas[i]);
    } catch (erro) {
      if (problemas.length >= MAXIMO_PROBLEMAS_JSONL) {
        mais = true;
        break;
      }
      problemas.push({ linha: i + 1, mensagem: mensagemDoErro(erro) });
    }
  }
  return { problemas, mais };
}
