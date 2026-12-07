// Árvore de arquivos do cofre: funções puras (sem DOM) que montam a árvore a
// partir da lista plana do backend, calculam as linhas visíveis e validam nomes
// e destinos de renomear e mover.
import type { EntradaArvore } from "../navegacao/apiNavegacao";

/** Pasta ou arquivo da árvore. */
export interface NoArvore {
  /** Caminho relativo ao cofre, com "/". */
  caminho: string;
  /** Texto mostrado na linha: nota sem ".md", demais arquivos com a extensão. */
  rotulo: string;
  ehPasta: boolean;
  /** Extensão minúscula, sem ponto ("" para pastas). */
  extensao: string;
  filhos: NoArvore[];
}

/** Linha visível da árvore, com o nível de recuo (0 na raiz). */
export interface LinhaArvore {
  no: NoArvore;
  nivel: number;
}

/** Chave do localStorage com as pastas expandidas. */
export const CHAVE_EXPANDIDAS = "aie2.arvore.expandidas";
/** Máximo de pastas expandidas guardadas. */
export const LIMITE_EXPANDIDAS = 500;

/** Último segmento de um caminho. */
function ultimoSegmento(caminho: string): string {
  const partes = caminho.split("/");
  return partes[partes.length - 1] ?? caminho;
}

/** Ordem natural, sem diferenciar maiúsculas nem acentos. */
function comparar(a: NoArvore, b: NoArvore): number {
  const porRotulo = a.rotulo.localeCompare(b.rotulo, "pt-BR", { sensitivity: "base", numeric: true });
  if (porRotulo !== 0) return porRotulo;
  return a.caminho < b.caminho ? -1 : a.caminho > b.caminho ? 1 : 0;
}

/** Ordena cada nível: pastas primeiro, depois arquivos, em ordem natural. */
function ordenar(nos: NoArvore[]): void {
  nos.sort((a, b) => {
    if (a.ehPasta !== b.ehPasta) return a.ehPasta ? -1 : 1;
    return comparar(a, b);
  });
  for (const no of nos) {
    if (no.ehPasta) ordenar(no.filhos);
  }
}

/** Rótulo de um arquivo: nota sem extensão; os demais com "." + extensão. */
function rotuloDoArquivo(entrada: EntradaArvore): string {
  const extensao = entrada.extensao.toLowerCase();
  if (extensao === "md" || extensao === "") return entrada.nome;
  return `${entrada.nome}.${extensao}`;
}

/**
 * Monta a árvore a partir da lista plana de entradas. As pastas que faltam na
 * lista são criadas pelo caminho dos filhos.
 */
export function montarArvore(entradas: EntradaArvore[]): NoArvore[] {
  const raiz: NoArvore[] = [];
  const pastas = new Map<string, NoArvore>();

  /** Lista de filhos da pasta (criando a pasta e os pais, se preciso). */
  function filhosDe(caminhoPasta: string): NoArvore[] {
    if (caminhoPasta === "") return raiz;
    return garantirPasta(caminhoPasta).filhos;
  }

  function garantirPasta(caminho: string): NoArvore {
    const existente = pastas.get(caminho);
    if (existente) return existente;
    const no: NoArvore = { caminho, rotulo: ultimoSegmento(caminho), ehPasta: true, extensao: "", filhos: [] };
    pastas.set(caminho, no);
    filhosDe(pastaDe(caminho)).push(no);
    return no;
  }

  const arquivos = new Set<string>();
  for (const entrada of entradas) {
    if (entrada.caminho === "") continue;
    if (entrada.eh_pasta) {
      garantirPasta(entrada.caminho);
      continue;
    }
    if (arquivos.has(entrada.caminho)) continue;
    arquivos.add(entrada.caminho);
    filhosDe(pastaDe(entrada.caminho)).push({
      caminho: entrada.caminho,
      rotulo: rotuloDoArquivo(entrada),
      ehPasta: false,
      extensao: entrada.extensao.toLowerCase(),
      filhos: [],
    });
  }

  ordenar(raiz);
  return raiz;
}

/** Linhas visíveis, em profundidade: os filhos só aparecem nas pastas expandidas. */
export function linhasVisiveis(raiz: NoArvore[], expandidas: ReadonlySet<string>): LinhaArvore[] {
  const linhas: LinhaArvore[] = [];
  function visitar(nos: NoArvore[], nivel: number) {
    for (const no of nos) {
      linhas.push({ no, nivel });
      if (no.ehPasta && expandidas.has(no.caminho)) visitar(no.filhos, nivel + 1);
    }
  }
  visitar(raiz, 0);
  return linhas;
}

/** Pastas que contêm o caminho, da mais externa à mais interna ("a/b/c.md" → ["a", "a/b"]). */
export function ancestrais(caminho: string): string[] {
  const partes = caminho.split("/");
  const resultado: string[] = [];
  for (let i = 1; i < partes.length; i++) resultado.push(partes.slice(0, i).join("/"));
  return resultado;
}

/** Pedido da IA para mostrar um item na árvore (AIE-72); `n` distingue pedidos repetidos. */
export interface PedidoDestaqueArvore {
  caminho: string;
  /** A IA pediu para abrir a pasta (expandir), e não só mostrá-la. */
  abrirPasta: boolean;
  n: number;
}

/**
 * Pastas a expandir para mostrar o item que a IA pediu (AIE-72): as que o contêm e, se a IA pediu
 * para abrir a pasta, ela mesma.
 */
export function pastasParaMostrar(caminho: string, abrirPasta: boolean): string[] {
  return abrirPasta ? [...ancestrais(caminho), caminho] : ancestrais(caminho);
}

/** Diz se o item aparece na árvore sem expandir nada: todas as pastas que o contêm estão abertas. */
export function visivelNaArvore(caminho: string, expandidas: ReadonlySet<string>): boolean {
  return ancestrais(caminho).every((pasta) => expandidas.has(pasta));
}

/** Pasta que contém o caminho ("" na raiz). */
export function pastaDe(caminho: string): string {
  const indice = caminho.lastIndexOf("/");
  return indice === -1 ? "" : caminho.slice(0, indice);
}

/** Junta a pasta e o nome ("" é a raiz). */
function juntar(pasta: string, nome: string): string {
  return pasta === "" ? nome : `${pasta}/${nome}`;
}

/**
 * Caminho novo de `origem` movida para `pastaDestino` ("" é a raiz). Devolve
 * null se a pasta de destino é a pasta atual da origem, a própria origem ou
 * uma pasta dentro dela.
 */
export function destinoDeMover(origem: string, pastaDestino: string): string | null {
  if (pastaDestino === pastaDe(origem)) return null;
  if (pastaDestino === origem || pastaDestino.startsWith(`${origem}/`)) return null;
  return juntar(pastaDestino, ultimoSegmento(origem));
}

/** Mensagem de erro de um nome de arquivo ou pasta, ou null se ele é aceitável. */
export function erroDeNome(nome: string): string | null {
  if (nome.trim() === "") return "O nome não pode ficar vazio.";
  if (/[/\\:*?"<>|]/.test(nome)) return "O nome não pode ter / \\ : * ? \" < > |.";
  if (nome.startsWith(".")) return "O nome não pode começar com ponto.";
  if (nome.endsWith(" ") || nome.endsWith(".")) return "O nome não pode terminar em espaço ou ponto.";
  return null;
}

/**
 * Caminho com o último segmento trocado pelo nome novo. Para nota, acrescenta
 * ".md" se o nome não o tem; para outros arquivos, acrescenta a extensão
 * original se o nome novo não a tem.
 */
export function caminhoRenomeado(caminho: string, novoNome: string, ehPasta: boolean): string {
  const pasta = pastaDe(caminho);
  if (ehPasta) return juntar(pasta, novoNome);
  const atual = ultimoSegmento(caminho);
  const ponto = atual.lastIndexOf(".");
  const extensao = ponto > 0 ? atual.slice(ponto + 1) : "";
  let nome = novoNome;
  if (extensao !== "" && !nome.toLowerCase().endsWith(`.${extensao.toLowerCase()}`)) {
    nome = `${nome}.${extensao.toLowerCase() === "md" ? "md" : extensao}`;
  }
  return juntar(pasta, nome);
}

/**
 * Primeiro nome livre na pasta: base + extensao, depois base + " 1" + extensao
 * e assim por diante. `extensao` vem com o ponto (".md") ou "" para pasta;
 * `existentes` são os nomes da pasta (sem diferenciar maiúsculas).
 */
export function nomeLivre(base: string, extensao: string, existentes: ReadonlySet<string>): string {
  const ocupados = new Set([...existentes].map((nome) => nome.toLowerCase()));
  let candidato = `${base}${extensao}`;
  for (let n = 1; ocupados.has(candidato.toLowerCase()); n++) candidato = `${base} ${n}${extensao}`;
  return candidato;
}

/**
 * Troca `de` por `para` nos caminhos do conjunto (com os de dentro, se é
 * pasta), sem repetir.
 */
export function renomearNoConjunto(
  conjunto: Iterable<string>,
  de: string,
  para: string,
  ehPasta: boolean,
): string[] {
  const resultado: string[] = [];
  for (const caminho of conjunto) {
    let novo = caminho;
    if (caminho === de) novo = para;
    else if (ehPasta && caminho.startsWith(`${de}/`)) novo = para + caminho.slice(de.length);
    if (!resultado.includes(novo)) resultado.push(novo);
  }
  return resultado;
}

/** Lê as pastas expandidas salvas; texto inválido devolve o conjunto vazio. */
export function lerExpandidas(texto: string | null): Set<string> {
  const conjunto = new Set<string>();
  if (texto === null) return conjunto;
  let bruto: unknown;
  try {
    bruto = JSON.parse(texto);
  } catch {
    return conjunto;
  }
  if (!Array.isArray(bruto)) return conjunto;
  for (const item of bruto) {
    if (conjunto.size >= LIMITE_EXPANDIDAS) break;
    if (typeof item === "string" && item !== "") conjunto.add(item);
  }
  return conjunto;
}

/** Texto salvo com a pasta (e as que a contêm) expandidas, para a árvore abrir já nela. */
export function comPastaExpandida(texto: string | null, pasta: string): string {
  const conjunto = lerExpandidas(texto);
  for (const p of [...ancestrais(pasta), pasta]) {
    if (p !== "") conjunto.add(p);
  }
  return serializarExpandidas(conjunto);
}

/** Texto das pastas expandidas para o localStorage, até o limite. */
export function serializarExpandidas(conjunto: Iterable<string>): string {
  return JSON.stringify([...conjunto].slice(0, LIMITE_EXPANDIDAS));
}

/**
 * Monta o caminho absoluto de um arquivo ou pasta a partir da raiz do cofre,
 * normalizando os separadores para Windows quando a pasta do cofre usa estilo Windows.
 */
export function caminhoAbsoluto(pastaCofre: string, caminhoRelativo: string): string {
  const windows = pastaCofre.includes("\\") || /^[A-Za-z]:/.test(pastaCofre);
  const sep = windows ? "\\" : "/";
  const baseLimpa = /^[A-Za-z]:[\\/]+$/.test(pastaCofre)
    ? `${pastaCofre[0]}:\\`
    : pastaCofre === "/"
      ? "/"
      : pastaCofre.replace(/[\\/]+$/, "");
  const baseNormalizada = windows ? baseLimpa.replace(/\//g, "\\") : baseLimpa;
  const relLimpo = caminhoRelativo.replace(/^[\\/]+/, "");
  if (relLimpo === "") return baseNormalizada;
  const relNormalizado = windows ? relLimpo.replace(/\//g, "\\") : relLimpo.replace(/\\/g, "/");
  return baseNormalizada.endsWith("\\") || baseNormalizada.endsWith("/")
    ? `${baseNormalizada}${relNormalizado}`
    : `${baseNormalizada}${sep}${relNormalizado}`;
}

/** Rótulo exibido no modal "Mover para..." para a raiz do cofre. */
export const ROTULO_RAIZ_COFRE = "(raiz do cofre)";

/**
 * Filtra e prioriza as pastas de destino do modal "Mover para...":
 * - sem filtro, a raiz ("") aparece primeiro;
 * - com filtro, as pastas cujo caminho contém o termo (sem diferenciar maiúsculas) vêm
 *   antes da raiz, e a raiz só entra ao final se o termo combinar com "(raiz do cofre)",
 *   para evitar que Enter caia na raiz por engano.
 */
export function filtrarPastasDestino(pastas: readonly string[], filtro: string): string[] {
  const termo = filtro.trim().toLowerCase();
  const filtradas = pastas.filter((p) => termo === "" || p.toLowerCase().includes(termo));
  if (termo === "") return ["", ...filtradas];
  const comRaiz = ROTULO_RAIZ_COFRE.includes(termo);
  return comRaiz ? [...filtradas, ""] : filtradas;
}
