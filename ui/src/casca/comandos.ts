import { normalizarBusca, pontuarAproximado } from "./buscaAproximada";

/** Um comando da paleta. */
export interface Comando {
  id: string;
  rotulo: string;
  /** Atalho de teclado mostrado como dica (ex.: "Ctrl+O"). */
  atalho?: string;
  /** Grupo mostrado ao lado do rótulo e usado na ordem da lista (ex.: "Arquivo", "Aparência"). */
  grupo?: string;
  /** Outras palavras que também acham o comando (ex.: "tema" para "Usar o modo escuro"). */
  sinonimos?: string[];
  executar: () => void;
}

/** Chave do localStorage com os comandos usados por último. */
export const CHAVE_RECENTES_COMANDOS = "aie2.comandos.recentes";
/** Máximo de comandos guardados nos recentes. */
export const LIMITE_RECENTES_COMANDOS = 10;

/** Listas registradas, na ordem do registro. */
const registros: Comando[][] = [];

/** Registra uma lista de comandos; o retorno remove só essa lista. */
export function registrarComandos(lista: Comando[]): () => void {
  const propria = [...lista];
  registros.push(propria);
  return () => {
    const indice = registros.indexOf(propria);
    if (indice !== -1) registros.splice(indice, 1);
  };
}

/** Compara rótulos em ordem alfabética do português do Brasil. */
function compararRotulos(a: Comando, b: Comando): number {
  return a.rotulo.localeCompare(b.rotulo, "pt-BR");
}

/** Compara por grupo (sem grupo por último) e, dentro do grupo, pelo rótulo. */
function compararGrupoERotulo(a: Comando, b: Comando): number {
  if (a.grupo !== b.grupo) {
    if (a.grupo === undefined) return 1;
    if (b.grupo === undefined) return -1;
    return a.grupo.localeCompare(b.grupo, "pt-BR");
  }
  return compararRotulos(a, b);
}

/** Pontuação do comando para a consulta: a melhor entre o rótulo e os sinônimos (que valem 1 ponto a menos). */
function pontuarComando(comando: Comando, consulta: string): number | null {
  let melhor = pontuarAproximado(comando.rotulo, consulta);
  for (const sinonimo of comando.sinonimos ?? []) {
    const pontos = pontuarAproximado(sinonimo, consulta);
    if (pontos !== null && (melhor === null || pontos - 1 > melhor)) melhor = pontos - 1;
  }
  return melhor;
}

/** Comandos registrados, ordenados por grupo e rótulo; id repetido vale o último registrado. */
export function listarComandos(): Comando[] {
  const porId = new Map<string, Comando>();
  for (const lista of registros) {
    for (const comando of lista) porId.set(comando.id, comando);
  }
  return [...porId.values()].sort(compararGrupoERotulo);
}

/** Executa o comando pelo id; devolve false se não existir. */
export function executarComando(id: string): boolean {
  const comando = listarComandos().find((c) => c.id === id);
  if (comando === undefined) return false;
  comando.executar();
  return true;
}

/**
 * Filtra os comandos para a paleta. Sem consulta: os recentes existentes
 * primeiro, na ordem de `recentes`, depois o resto. Com consulta: só os de
 * pontuação não nula, do melhor para o pior, com empate pelo rótulo.
 */
export function filtrarComandos(lista: Comando[], consulta: string, recentes: string[]): Comando[] {
  if (normalizarBusca(consulta).trim() === "") {
    const primeiros: Comando[] = [];
    for (const id of recentes) {
      const achado = lista.find((c) => c.id === id);
      if (achado !== undefined && !primeiros.includes(achado)) primeiros.push(achado);
    }
    return [...primeiros, ...lista.filter((c) => !primeiros.includes(c))];
  }
  const pontuados: { comando: Comando; pontos: number }[] = [];
  for (const comando of lista) {
    const pontos = pontuarComando(comando, consulta);
    if (pontos !== null) pontuados.push({ comando, pontos });
  }
  pontuados.sort((a, b) => b.pontos - a.pontos || compararRotulos(a.comando, b.comando));
  return pontuados.map((p) => p.comando);
}

/** Lê os recentes do texto salvo, descartando o que for inválido. */
export function lerRecentes(texto: string | null): string[] {
  if (texto === null) return [];
  try {
    const bruto: unknown = JSON.parse(texto);
    if (!Array.isArray(bruto)) return [];
    const ids: string[] = [];
    for (const item of bruto) {
      if (ids.length >= LIMITE_RECENTES_COMANDOS) break;
      if (typeof item === "string" && !ids.includes(item)) ids.push(item);
    }
    return ids;
  } catch {
    return [];
  }
}

/** Põe o comando na frente dos recentes, sem repetir, até o limite. */
export function registrarUso(recentes: string[], id: string): string[] {
  return [id, ...recentes.filter((r) => r !== id)].slice(0, LIMITE_RECENTES_COMANDOS);
}
