// Cliente dos comandos da tela Templates (src-tauri/src/moldes.rs).
import { invoke } from "@tauri-apps/api/core";
import type { SchemaDeMolde } from "./formularioMolde";

/** Resumo de um molde na lista. */
export interface ResumoDeMolde {
  id: string;
  description: string;
}

/** Problema encontrado ao carregar os moldes. */
export interface ProblemaNaLista {
  level: "error" | "warning";
  template_id?: string | null;
  note: string;
  message: string;
}

/** Lista de moldes com os problemas do carregamento. */
export interface ResultadoLista {
  templates: ResumoDeMolde[];
  problems?: ProblemaNaLista[];
}

/** Prévia da nota: Markdown, caminho de destino e avisos. */
export interface ResultadoPreview {
  markdown: string;
  target_path?: string | null;
  warnings: string[];
}

/** Resultado da criação da nota. */
export interface NotaCriada {
  success: boolean;
  file_path: string;
  requested_path: string;
  renamed: boolean;
  overwritten: boolean;
  warnings: string[];
}

export type { SchemaDeMolde };

/** Lista os moldes do cofre. */
export function moldesListar(): Promise<ResultadoLista> {
  return invoke<ResultadoLista>("moldes_listar");
}

/** Schema de um molde. */
export function moldeSchema(id: string): Promise<SchemaDeMolde> {
  return invoke<SchemaDeMolde>("molde_schema", { id });
}

/** Prévia da nota com os dados do formulário. */
export function moldePrevia(id: string, dados: Record<string, unknown>): Promise<ResultadoPreview> {
  return invoke<ResultadoPreview>("molde_previa", { id, dados });
}

/** Cria a nota com os dados do formulário. */
export function moldeCriarNota(id: string, dados: Record<string, unknown>): Promise<NotaCriada> {
  return invoke<NotaCriada>("molde_criar_nota", { id, dados });
}
