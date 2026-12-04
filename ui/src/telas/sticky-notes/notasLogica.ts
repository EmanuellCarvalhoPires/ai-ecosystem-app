// Lógica pura das notas adesivas no front: título a partir do corpo, busca, filtro
// por cor, contagens, progresso de tarefas, datas e prévia. Sem DOM nem Tauri.
import type { CorNota, NotaAdesiva } from "./apiSticky";

export const CORES: readonly CorNota[] = [0, 1, 2, 3, 4, 5, 6];

export const NOMES_COR: Record<CorNota, string> = {
  0: "Padrão",
  1: "Vermelho",
  2: "Laranja",
  3: "Amarelo",
  4: "Verde",
  5: "Azul",
  6: "Roxo",
};

/** Título mostrado quando o corpo não tem texto. */
export const TITULO_VAZIO = "Nota sem título";

/** Indica se o valor é uma cor de nota válida. */
export function ehCorNota(valor: unknown): valor is CorNota {
  return typeof valor === "number" && Number.isInteger(valor) && valor >= 0 && valor <= 6;
}

/** Título exibido: primeira linha não vazia do corpo, sem os # do início. */
export function tituloDoCorpo(corpo: string): string {
  return separarTitulo(corpo).titulo || TITULO_VAZIO;
}

export interface PartesCorpo {
  /** Marcação que vinha antes do título ("# ", "## "...), preservada ao juntar. */
  prefixo: string;
  /** Primeira linha não vazia, sem a marcação de título. */
  titulo: string;
  /** O que vem depois da linha do título, sem as linhas em branco do começo. */
  resto: string;
}

/** Separa o corpo na linha do título e no resto. */
export function separarTitulo(corpo: string): PartesCorpo {
  const linhas = corpo.replace(/\r\n/g, "\n").split("\n");
  const indice = linhas.findIndex((l) => l.trim() !== "");
  if (indice < 0) return { prefixo: "", titulo: "", resto: "" };
  const bruta = linhas[indice].trim();
  const marcacao = /^(#{1,6})\s+/.exec(bruta);
  const prefixo = marcacao ? `${marcacao[1]} ` : "";
  const titulo = marcacao ? bruta.slice(marcacao[0].length).trim() : bruta;
  const restoLinhas = linhas.slice(indice + 1);
  while (restoLinhas.length > 0 && restoLinhas[0].trim() === "") restoLinhas.shift();
  return { prefixo, titulo, resto: restoLinhas.join("\n") };
}

/** Monta o corpo a partir do título e do resto (o inverso de `separarTitulo`). */
export function juntarTitulo(partes: PartesCorpo): string {
  const titulo = partes.titulo.replace(/\s*\n+\s*/g, " ").trim();
  const resto = partes.resto.replace(/^\n+/, "");
  if (titulo === "" && resto.trim() === "") return "";
  if (titulo === "") return resto;
  const cabeca = `${partes.prefixo}${titulo}`;
  return resto.trim() === "" ? `${cabeca}\n` : `${cabeca}\n\n${resto}`;
}

/** O corpo sem a linha do título (a prévia do cartão mostra só isto). */
export function corpoSemTitulo(corpo: string): string {
  return separarTitulo(corpo).resto;
}

function normalizar(texto: string): string {
  return texto
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
}

/** Palavras da busca (sem acento e sem maiúsculas). */
export function palavrasDaBusca(busca: string): string[] {
  return normalizar(busca)
    .split(/\s+/)
    .filter((p) => p !== "");
}

/** A nota combina com todas as palavras da busca, no título ou no texto. */
export function notaCombinaComBusca(nota: NotaAdesiva, palavras: readonly string[]): boolean {
  if (palavras.length === 0) return true;
  const alvo = normalizar(`${nota.titulo}\n${nota.corpo}`);
  return palavras.every((p) => alvo.includes(p));
}

export interface FiltroNotas {
  busca: string;
  /** Cores marcadas; vazio mostra todas. */
  cores: readonly CorNota[];
}

/** Ordem do mural: a editada mais recentemente primeiro. */
export function ordenarPorAtualizacao(notas: readonly NotaAdesiva[]): NotaAdesiva[] {
  return [...notas].sort((a, b) => {
    const ta = Date.parse(a.atualizada_em);
    const tb = Date.parse(b.atualizada_em);
    if (Number.isNaN(ta) || Number.isNaN(tb) || ta === tb) return a.titulo.localeCompare(b.titulo, "pt-BR");
    return tb - ta;
  });
}

/** Notas que aparecem no mural (não arquivadas), mais recentes primeiro. */
export function notasAtivas(notas: readonly NotaAdesiva[]): NotaAdesiva[] {
  return ordenarPorAtualizacao(notas.filter((n) => !n.arquivada));
}

/** Notas arquivadas, mais recentes primeiro. */
export function notasArquivadas(notas: readonly NotaAdesiva[]): NotaAdesiva[] {
  return ordenarPorAtualizacao(notas.filter((n) => n.arquivada));
}

/** Aplica a busca e o filtro de cor a uma lista de notas. */
export function filtrarNotas(notas: readonly NotaAdesiva[], filtro: FiltroNotas): NotaAdesiva[] {
  const palavras = palavrasDaBusca(filtro.busca);
  return notas.filter(
    (n) => (filtro.cores.length === 0 || filtro.cores.includes(n.cor)) && notaCombinaComBusca(n, palavras),
  );
}

/** Quantas notas há de cada cor (só as que recebe). */
export function contarPorCor(notas: readonly NotaAdesiva[]): Record<CorNota, number> {
  const contagem: Record<CorNota, number> = { 0: 0, 1: 0, 2: 0, 3: 0, 4: 0, 5: 0, 6: 0 };
  for (const n of notas) contagem[n.cor] += 1;
  return contagem;
}

/** Marca ou desmarca uma cor no filtro, mantendo a ordem das cores. */
export function alternarCorNoFiltro(cores: readonly CorNota[], cor: CorNota): CorNota[] {
  const proximo = cores.includes(cor) ? cores.filter((c) => c !== cor) : [...cores, cor];
  return CORES.filter((c) => proximo.includes(c));
}

/** Lê o filtro guardado (texto JSON); qualquer coisa inválida vira "sem filtro". */
export function lerFiltroGuardado(texto: string | null): CorNota[] {
  if (texto === null) return [];
  try {
    const dado: unknown = JSON.parse(texto);
    if (!Array.isArray(dado)) return [];
    return CORES.filter((c) => dado.includes(c));
  } catch {
    return [];
  }
}

export interface ResumoTarefas {
  total: number;
  feitas: number;
}

/** Conta as tarefas ("- [ ]" e "- [x]") de um texto Markdown. */
export function resumoTarefas(texto: string): ResumoTarefas {
  let total = 0;
  let feitas = 0;
  let dentroDeCodigo = false;
  for (const linha of texto.split("\n")) {
    if (/^\s*(```|~~~)/.test(linha)) {
      dentroDeCodigo = !dentroDeCodigo;
      continue;
    }
    if (dentroDeCodigo) continue;
    const m = /^\s*(?:[-*+]|\d+[.)])\s+\[([ xX])\]\s/.exec(`${linha} `);
    if (!m) continue;
    total += 1;
    if (m[1] !== " ") feitas += 1;
  }
  return { total, feitas };
}

/** Liga ou desliga a caixa de tarefa da linha (índice a partir de 0); devolve o texto novo. */
export function alternarTarefaNaLinha(texto: string, linha: number): string {
  const linhas = texto.split("\n");
  const atual = linhas[linha];
  if (atual === undefined) return texto;
  const m = /^(\s*(?:[-*+]|\d+[.)])\s+\[)([ xX])(\])/.exec(atual);
  if (!m) return texto;
  linhas[linha] = `${m[1]}${m[2] === " " ? "x" : " "}${m[3]}${atual.slice(m[0].length)}`;
  return linhas.join("\n");
}

const MESES = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];

function doisDigitos(n: number): string {
  return String(n).padStart(2, "0");
}

/** Hora local "10:42" de um instante ISO; texto inválido devolve "". */
export function horaLocal(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return `${doisDigitos(d.getHours())}:${doisDigitos(d.getMinutes())}`;
}

/** Data e hora locais "26 nov 2026, 10:42"; texto inválido devolve "". */
export function dataHoraLocal(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return `${d.getDate()} ${MESES[d.getMonth()]} ${d.getFullYear()}, ${doisDigitos(d.getHours())}:${doisDigitos(d.getMinutes())}`;
}

/** Data completa para dica: "26/11/2026 às 10:52". */
export function dataCompletaLocal(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return `${doisDigitos(d.getDate())}/${doisDigitos(d.getMonth() + 1)}/${d.getFullYear()} às ${horaLocal(iso)}`;
}

function inicioDoDia(d: Date): number {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** "editada há 5 min", "editada ontem", "editada há 3 semanas"... */
export function textoEditada(iso: string, agoraMs: number): string {
  const instante = new Date(iso);
  if (Number.isNaN(instante.getTime())) return "";
  const agora = new Date(agoraMs);
  const minutos = Math.floor((agoraMs - instante.getTime()) / 60_000);
  if (minutos < 1) return "editada agora";
  if (minutos < 60) return `editada há ${minutos} min`;
  const dias = Math.round((inicioDoDia(agora) - inicioDoDia(instante)) / 86_400_000);
  if (dias <= 0) return `editada há ${Math.floor(minutos / 60)} h`;
  if (dias === 1) return "editada ontem";
  if (dias < 7) return `editada há ${dias} dias`;
  if (dias < 30) {
    const semanas = Math.floor(dias / 7);
    return `editada há ${semanas} ${semanas === 1 ? "semana" : "semanas"}`;
  }
  return `editada em ${doisDigitos(instante.getDate())}/${doisDigitos(instante.getMonth() + 1)}/${instante.getFullYear()}`;
}

/**
 * Prepara o Markdown da prévia do cartão: [[nota]] e [[nota|texto]] viram links
 * com o esquema "wikilink:", que a prévia desenha como texto de link (sem abrir).
 */
export function prepararPrevia(markdown: string): string {
  return markdown.replace(/\[\[([^\]|\n]+?)(?:\|([^\]\n]+?))?\]\]/g, (_inteiro, alvo: string, texto?: string) => {
    const rotulo = (texto ?? alvo).replace(/[[\]]/g, "");
    return `[${rotulo}](wikilink:${encodeURIComponent(alvo.trim())})`;
  });
}

/** Indica se a prévia precisa do degradê de corte (texto longo). */
export function previaEhLonga(markdown: string): boolean {
  const linhas = markdown.split("\n").filter((l) => l.trim() !== "");
  return linhas.length > 6 || markdown.length > 320;
}

/**
 * Caminho relativo ao cofre de uma pasta escolhida no sistema, com "/" e sem barra no fim.
 * Devolve null se a pasta não está dentro do cofre (ou é o próprio cofre).
 */
export function caminhoRelativoAoCofre(absoluto: string, cofre: string): string | null {
  const limpar = (c: string) => c.replace(/\\/g, "/").replace(/\/+$/, "");
  const a = limpar(absoluto);
  const base = limpar(cofre);
  if (base === "" || a.toLowerCase() === base.toLowerCase()) return null;
  if (!a.toLowerCase().startsWith(`${base.toLowerCase()}/`)) return null;
  return a.slice(base.length + 1);
}

/** Plural simples: `contar(1, "nota", "notas")` -> "1 nota". */
export function contar(n: number, singular: string, plural: string): string {
  return `${n} ${n === 1 ? singular : plural}`;
}

/** Coloca a nota na lista (troca se já existe, senão acrescenta) ou tira a excluída. */
export function aplicarMudancaNota(
  notas: readonly NotaAdesiva[],
  mudanca: { nota: NotaAdesiva } | { excluida: string },
): NotaAdesiva[] {
  if ("excluida" in mudanca) return notas.filter((n) => n.id !== mudanca.excluida);
  const existe = notas.some((n) => n.id === mudanca.nota.id);
  return existe ? notas.map((n) => (n.id === mudanca.nota.id ? mudanca.nota : n)) : [...notas, mudanca.nota];
}

/** O caminho (relativo ao cofre, com "/") está dentro da pasta das notas. */
export function caminhoNaPasta(caminho: string, pasta: string): boolean {
  const limpo = (c: string) => c.replace(/\\/g, "/").replace(/^\/+|\/+$/g, "").toLowerCase();
  const base = limpo(pasta);
  const alvo = limpo(caminho);
  if (base === "") return false;
  return alvo === base || alvo.startsWith(`${base}/`);
}

/** Alguma das mudanças do cofre toca a pasta das notas (ou não se sabe o que mudou). */
export function mudancaAfetaPasta(mudanca: { caminhos: readonly string[]; tudo: boolean }, pasta: string): boolean {
  return mudanca.tudo || mudanca.caminhos.some((c) => caminhoNaPasta(c, pasta));
}
