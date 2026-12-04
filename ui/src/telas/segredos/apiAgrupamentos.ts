// Chamadas IPC de Agrupamentos e Tipos de Agrupamento. Contrato espelha `src-tauri/src/agrupamentos.rs`.
import { invoke } from "@tauri-apps/api/core";
import type { TipoValor } from "../../api";

export type { TipoValor };

export type Sensibilidade = "token" | "dado_pessoal" | "visivel";

export interface CampoTipo {
  chave: string;
  rotulo: string;
  tipo_valor: TipoValor;
  sensibilidade_padrao: Sensibilidade;
  obrigatorio: boolean;
  descricao: string;
}

export interface DefinicaoTipo {
  id: string;
  nome: string;
  descricao: string;
  predefinido: boolean;
  campos: CampoTipo[];
}

export interface NovoTipoAgrupamento {
  id: string;
  nome: string;
  descricao: string;
  campos: CampoTipo[];
}

export interface NovoCampoAgrupamento {
  chave: string;
  rotulo: string;
  tipo_valor: TipoValor;
  sensibilidade: Sensibilidade;
  valor: string;
  descricao: string;
}

export interface AlteracaoCampoAgrupamento {
  chave: string;
  rotulo: string;
  tipo_valor: TipoValor;
  sensibilidade: Sensibilidade;
  valor: string | null;
  descricao: string;
}

export interface NovoAgrupamento {
  nome: string;
  tipo_id: string;
  descricao: string;
  campos: NovoCampoAgrupamento[];
}

export interface AlteracaoAgrupamento {
  nome?: string | null;
  tipo_id?: string | null;
  descricao?: string | null;
  campos?: AlteracaoCampoAgrupamento[] | null;
}

export interface CampoResumo {
  chave: string;
  rotulo: string;
  tipo_valor: TipoValor;
  sensibilidade: Sensibilidade;
  preenchido: boolean;
  valor_visivel: string | null;
  descricao: string;
}

export interface AgrupamentoResumo {
  id: string;
  nome: string;
  tipo_id: string;
  descricao: string;
  campos: CampoResumo[];
  criado_em: string;
  atualizado_em: string;
}

export function listarTiposAgrupamento(): Promise<DefinicaoTipo[]> {
  return invoke<DefinicaoTipo[]>("listar_tipos_agrupamento");
}

export function criarTipoAgrupamento(novo: NovoTipoAgrupamento): Promise<DefinicaoTipo> {
  return invoke<DefinicaoTipo>("criar_tipo_agrupamento", { novo });
}

export function removerTipoAgrupamento(id: string): Promise<boolean> {
  return invoke<boolean>("remover_tipo_agrupamento", { id });
}

export function listarAgrupamentos(): Promise<AgrupamentoResumo[]> {
  return invoke<AgrupamentoResumo[]>("listar_agrupamentos");
}

export function criarAgrupamento(novo: NovoAgrupamento): Promise<AgrupamentoResumo> {
  return invoke<AgrupamentoResumo>("criar_agrupamento", { novo });
}

export function editarAgrupamento(
  id: string,
  alteracao: AlteracaoAgrupamento,
): Promise<AgrupamentoResumo> {
  return invoke<AgrupamentoResumo>("editar_agrupamento", { id, alteracao });
}

export function removerAgrupamento(id: string): Promise<boolean> {
  return invoke<boolean>("remover_agrupamento", { id });
}
