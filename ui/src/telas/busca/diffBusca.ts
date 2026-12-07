// Comparação linha a linha para o cartão de ação (AIE-61): "o que muda" numa edição de arquivo.
// Pura, sem React.
import type { AcaoProposta, TipoAcao } from "./apiBusca";

export type TipoLinhaDiff = "igual" | "removida" | "adicionada";

export interface LinhaDiff {
  tipo: TipoLinhaDiff;
  texto: string;
}

/** Trecho mostrado no cartão: uma linha do diff ou o aviso de que linhas iguais ficaram de fora. */
export type TrechoDiff = (LinhaDiff & { separador?: false }) | { separador: true; ocultas: number };

/** Acima disso (linhas do meio x linhas do meio) o diff fino é trocado por "tudo saiu, tudo entrou". */
const LIMITE_CELULAS = 250_000;

function linhasDe(texto: string): string[] {
  if (texto === "") return [];
  return texto.replace(/\r\n/g, "\n").split("\n");
}

/** Diferença por linha entre o texto atual e o novo (maior subsequência comum). */
export function diffLinhas(atual: string, novo: string): LinhaDiff[] {
  const a = linhasDe(atual);
  const b = linhasDe(novo);
  let inicio = 0;
  while (inicio < a.length && inicio < b.length && a[inicio] === b[inicio]) inicio += 1;
  let fimA = a.length;
  let fimB = b.length;
  while (fimA > inicio && fimB > inicio && a[fimA - 1] === b[fimB - 1]) {
    fimA -= 1;
    fimB -= 1;
  }
  const saida: LinhaDiff[] = a.slice(0, inicio).map((texto) => ({ tipo: "igual", texto }));
  const meioA = a.slice(inicio, fimA);
  const meioB = b.slice(inicio, fimB);

  if (meioA.length * meioB.length > LIMITE_CELULAS) {
    for (const texto of meioA) saida.push({ tipo: "removida", texto });
    for (const texto of meioB) saida.push({ tipo: "adicionada", texto });
  } else {
    // Tabela da maior subsequência comum, de trás para frente.
    const colunas = meioB.length + 1;
    const tabela = new Uint32Array((meioA.length + 1) * colunas);
    for (let i = meioA.length - 1; i >= 0; i -= 1) {
      for (let j = meioB.length - 1; j >= 0; j -= 1) {
        tabela[i * colunas + j] =
          meioA[i] === meioB[j]
            ? (tabela[(i + 1) * colunas + j + 1] as number) + 1
            : Math.max(tabela[(i + 1) * colunas + j] as number, tabela[i * colunas + j + 1] as number);
      }
    }
    let i = 0;
    let j = 0;
    while (i < meioA.length && j < meioB.length) {
      if (meioA[i] === meioB[j]) {
        saida.push({ tipo: "igual", texto: meioA[i] as string });
        i += 1;
        j += 1;
      } else if ((tabela[(i + 1) * colunas + j] as number) >= (tabela[i * colunas + j + 1] as number)) {
        saida.push({ tipo: "removida", texto: meioA[i] as string });
        i += 1;
      } else {
        saida.push({ tipo: "adicionada", texto: meioB[j] as string });
        j += 1;
      }
    }
    for (; i < meioA.length; i += 1) saida.push({ tipo: "removida", texto: meioA[i] as string });
    for (; j < meioB.length; j += 1) saida.push({ tipo: "adicionada", texto: meioB[j] as string });
  }
  for (const texto of a.slice(fimA)) saida.push({ tipo: "igual", texto });
  return saida;
}

/** Só as linhas que mudaram, com `contexto` linhas iguais em volta e um separador no lugar do resto. */
export function recortarDiff(linhas: readonly LinhaDiff[], contexto = 2): TrechoDiff[] {
  const manter = new Array<boolean>(linhas.length).fill(false);
  linhas.forEach((l, i) => {
    if (l.tipo === "igual") return;
    for (let k = Math.max(0, i - contexto); k <= Math.min(linhas.length - 1, i + contexto); k += 1) manter[k] = true;
  });
  const saida: TrechoDiff[] = [];
  let ocultas = 0;
  linhas.forEach((l, i) => {
    if (manter[i]) {
      if (ocultas > 0) {
        saida.push({ separador: true, ocultas });
        ocultas = 0;
      }
      saida.push(l);
    } else {
      ocultas += 1;
    }
  });
  if (ocultas > 0) saida.push({ separador: true, ocultas });
  return saida;
}

/** Quantas linhas entram e saem, para o resumo "+12 -3". */
export function contarMudancas(linhas: readonly LinhaDiff[]): { adicionadas: number; removidas: number } {
  let adicionadas = 0;
  let removidas = 0;
  for (const l of linhas) {
    if (l.tipo === "adicionada") adicionadas += 1;
    if (l.tipo === "removida") removidas += 1;
  }
  return { adicionadas, removidas };
}

/**
 * Texto puro a copiar do cartão de ação (AIE-172): só o conteúdo proposto, comando ou caminho,
 * sem rótulos visuais/de leitor de tela ("Adicionada:", "Removida:", "+", "-").
 */
export function textoParaCopiarAcao(
  acao: Pick<AcaoProposta, "tipo" | "conteudo" | "comando" | "caminho">,
): string | null {
  switch (acao.tipo) {
    case "criar_arquivo":
    case "editar_arquivo":
      if (acao.conteudo !== null && acao.conteudo.length > 0) return acao.conteudo;
      return acao.caminho !== null && acao.caminho.length > 0 ? acao.caminho : null;
    case "executar_comando":
      return acao.comando !== null && acao.comando.length > 0 ? acao.comando : null;
    case "apagar":
    case "abrir_programa":
      return acao.caminho !== null && acao.caminho.length > 0 ? acao.caminho : null;
  }
}

/** Rótulo acessível do botão "Copiar" de acordo com o tipo da ação proposta. */
export function rotuloCopiaAcao(tipo: TipoAcao): string {
  switch (tipo) {
    case "criar_arquivo":
    case "editar_arquivo":
      return "o conteúdo proposto";
    case "executar_comando":
      return "o comando";
    case "apagar":
    case "abrir_programa":
      return "o caminho";
  }
}

/** Reconstrói o texto proposto a partir de trechos de diff, sem separadores nem linhas removidas. */
export function textoNovoDoDiff(trechos: readonly TrechoDiff[]): string {
  return trechos
    .filter((t): t is LinhaDiff => t.separador !== true && t.tipo !== "removida")
    .map((t) => t.texto)
    .join("\n");
}
