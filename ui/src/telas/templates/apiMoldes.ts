// Cliente dos comandos da tela Templates via seam único `modulo_ui_comando` (ADR 0030).
import { chamarComando } from "../../transporte/ipc";
import type { SchemaDeMolde } from "./formularioMolde";

const ID_MODULO = "moldes";

/** Resumo de um molde na lista. */
export interface ResumoDeMolde {
  id: string;
  description: string;
  fields_count?: number;
  field_count?: number;
  fields?: unknown[];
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
  return chamarComando<ResultadoLista>("modulo_ui_comando", {
    id: ID_MODULO,
    comando: "moldes_listar",
    argumentos: {},
  });
}

/** Schema de um molde. */
export function moldeSchema(id: string): Promise<SchemaDeMolde> {
  return chamarComando<SchemaDeMolde>("modulo_ui_comando", {
    id: ID_MODULO,
    comando: "molde_schema",
    argumentos: { id },
  });
}

/** Prévia da nota com os dados do formulário. */
export function moldePrevia(id: string, dados: Record<string, unknown>): Promise<ResultadoPreview> {
  return chamarComando<ResultadoPreview>("modulo_ui_comando", {
    id: ID_MODULO,
    comando: "molde_previa",
    argumentos: { id, dados },
  });
}

/** Cria a nota com os dados do formulário. */
export function moldeCriarNota(id: string, dados: Record<string, unknown>): Promise<NotaCriada> {
  return chamarComando<NotaCriada>("modulo_ui_comando", {
    id: ID_MODULO,
    comando: "molde_criar_nota",
    argumentos: { id, dados },
  });
}
