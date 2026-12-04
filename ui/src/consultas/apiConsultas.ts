// Cliente dos comandos de consultas, bases e arquivos de texto/binários (src-tauri/src/consultas.rs).
import { invoke } from "@tauri-apps/api/core";

import type {
  FimDeLinha,
  NotaLida,
  ResultadoSalvar,
  VersaoNota,
} from "../editor/apiNotas";

/** Valor de uma célula, serializado pelo Rust como `{ tipo, valor }`. */
export type ValorSaida =
  | { tipo: "nulo" }
  | { tipo: "booleano"; valor: boolean }
  | { tipo: "numero"; valor: number }
  | { tipo: "texto"; valor: string }
  /** AAAA-MM-DD. */
  | { tipo: "data"; valor: string }
  /** RFC 3339, com o fuso. */
  | { tipo: "data_hora"; valor: string }
  | {
      tipo: "link";
      valor: { caminho: string | null; alvo: string; exibicao: string };
    }
  | { tipo: "lista"; valor: ValorSaida[] }
  | { tipo: "objeto"; valor: { chave: string; valor: ValorSaida }[] };

/** Posição de um erro no texto da consulta (linha e coluna a partir de 1). */
export interface Posicao {
  linha: number;
  coluna: number;
}

/** Item de uma consulta LIST: o link (ou a chave do grupo) e o valor extra, se houver. */
export interface ItemLista {
  valor: ValorSaida;
  extra: ValorSaida | null;
}

/** Resultado de uma consulta Dataview. */
export type ResultadoConsulta =
  | { tipo: "lista"; itens: ItemLista[]; avisos: string[] }
  | {
      tipo: "tabela";
      colunas: string[];
      linhas: ValorSaida[][];
      avisos: string[];
    }
  | { tipo: "erro"; mensagem: string; posicao: Posicao | null };

/** Nome e tipo de uma visão da base. */
export interface ResumoVisao {
  nome: string;
  tipo: string;
}

/** Coluna da tabela de uma base. */
export interface ColunaBase {
  id: string;
  rotulo: string;
}

/** Linha da tabela de uma base: o arquivo e o valor de cada coluna. */
export interface LinhaBase {
  caminho: string;
  valores: ValorSaida[];
}

/** Resultado de uma base (.base). */
export interface ResultadoBase {
  visoes: ResumoVisao[];
  visao: string | null;
  colunas: ColunaBase[];
  linhas: LinhaBase[];
  total: number;
  filtros?: string[];
  avisos: string[];
  erro: string | null;
}

/** Executa uma consulta Dataview a partir da nota `origem`. */
export function consultaExecutar(
  consulta: string,
  origem: string,
): Promise<ResultadoConsulta> {
  return invoke<ResultadoConsulta>("consulta_executar", { consulta, origem });
}

/** Executa uma base do cofre, mostrando a visão pedida (ou a primeira). */
export function baseExecutar(
  caminho: string,
  visao?: string | null,
): Promise<ResultadoBase> {
  return invoke<ResultadoBase>("base_executar", {
    caminho,
    visao: visao ?? null,
  });
}

/** Lê um arquivo de texto do cofre que não é Markdown (canvas ou base). */
export function arquivoTextoLer(caminho: string): Promise<NotaLida> {
  return invoke<NotaLida>("arquivo_texto_ler", { caminho });
}

/** Versão atual do arquivo de texto no disco, ou null se ele não existe. */
export function arquivoTextoVersao(
  caminho: string,
): Promise<VersaoNota | null> {
  return invoke<VersaoNota | null>("arquivo_texto_versao", { caminho });
}

/** Salva um arquivo de texto se o disco ainda estiver na versão base. */
export function arquivoTextoSalvar(
  caminho: string,
  texto: string,
  fimDeLinha: FimDeLinha,
  bom: boolean,
  versaoBase: string,
): Promise<ResultadoSalvar> {
  return invoke<ResultadoSalvar>("arquivo_texto_salvar", {
    caminho,
    texto,
    fimDeLinha,
    bom,
    versaoBase,
  });
}

/** Cria um arquivo de texto novo (canvas ou base) com o texto inicial, sem sobrescrever. */
export function arquivoTextoCriar(
  caminho: string,
  textoInicial: string,
): Promise<NotaLida> {
  return invoke<NotaLida>("arquivo_texto_criar", { caminho, textoInicial });
}

/** Lê os bytes de um arquivo do cofre (até 50 MB). */
export function arquivoLerBinario(caminho: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("arquivo_ler_binario", { caminho });
}
