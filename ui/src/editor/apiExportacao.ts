// Chamadas IPC da prévia visual, exportação de nota e preenchimento de modelos (AIE-70).
// Contrato espelha `src-tauri/src/agrupamentos.rs`, `crates/vault/src/exportacao.rs` e
// `crates/vault/src/substituicao.rs`.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Sensibilidade } from "../telas/segredos/apiAgrupamentos";
import type { FormatoExportacao } from "./variaveisNota";

export const EVENTO_DOCUMENTO_GERADO = "documento-gerado";

export interface ReferenciaDaNota {
  referencia: string;
  chave: string | null;
  sensibilidade: Sensibilidade | null;
  com_valor: boolean;
  motivo: string | null;
  ocorrencias: number;
}

export interface ItemPrevia {
  referencia: string;
  /** Valor para exibir na tela; null se o tipo não foi escolhido ou a referência não resolve. */
  valor: string | null;
  motivo: string | null;
}

export interface PedidoExportacao {
  texto: string;
  nome_base: string;
  formato: FormatoExportacao;
  tipos: Sensibilidade[];
  pasta_destino: string;
  senha: string | null;
}

export interface ResultadoExportacao {
  caminho: string;
  formato: FormatoExportacao;
  protegido: boolean;
  trocadas: number;
  mantidas: number;
  chaves_usadas: string[];
}

export interface ResultadoPreviaPdf {
  bytes: number[];
  trocadas: number;
  mantidas: number;
}

export function analisarReferenciasNota(texto: string): Promise<ReferenciaDaNota[]> {
  return invoke<ReferenciaDaNota[]>("analisar_referencias_nota", { textoNota: texto });
}

export function previaReferenciasNota(referencias: string[], tipos: Sensibilidade[]): Promise<ItemPrevia[]> {
  return invoke<ItemPrevia[]>("previa_referencias_nota", { referencias, tipos });
}

export function previaPdfNota(texto: string, tipos: Sensibilidade[]): Promise<ResultadoPreviaPdf> {
  return invoke<ResultadoPreviaPdf>("previa_pdf_nota", { textoNota: texto, tipos });
}

export function gerarSenhaExportacao(): Promise<string> {
  return invoke<string>("gerar_senha_exportacao");
}

export function exportarNotaComValores(pedido: PedidoExportacao): Promise<ResultadoExportacao> {
  return invoke<ResultadoExportacao>("exportar_nota_com_valores", { pedido });
}

export interface EntregaDocumento {
  id: string;
  caminho_7z: string;
  nome_arquivo: string;
  formato: string;
  trocadas: number;
  chaves_usadas: string[];
  criado_em: string;
  senha: string;
}

export interface ProblemaSubstituicao {
  referencia: string;
  motivo: string;
}

export interface PedidoValidacaoModelo {
  origem: string;
  formato_saida: string | null;
}

export interface ResultadoValidacaoModelo {
  valido: boolean;
  formato: string;
  chaves_usadas: string[];
  total_referencias: number;
  problemas: ProblemaSubstituicao[];
  mensagem: string | null;
}

export interface PedidoPreenchimentoUi {
  origem: string;
  pasta_destino: string;
  nome_arquivo: string | null;
  formato_saida: string | null;
  sobrescrever: boolean;
  proteger: boolean;
}

export interface ResultadoPreenchimento {
  dry_run: boolean;
  caminho: string | null;
  formato: string;
  protegido: boolean;
  trocadas: number;
  chaves_usadas: string[];
  total_referencias: number;
}

export function listarEntregasDocumentos(): Promise<EntregaDocumento[]> {
  return invoke<EntregaDocumento[]>("listar_entregas_documentos");
}

export function descartarEntregaDocumento(id: string): Promise<boolean> {
  return invoke<boolean>("descartar_entrega_documento", { id });
}

export function validarModeloDocumento(pedido: PedidoValidacaoModelo): Promise<ResultadoValidacaoModelo> {
  return invoke<ResultadoValidacaoModelo>("validar_modelo_documento", { pedido });
}

export function preencherDocumentoUi(pedido: PedidoPreenchimentoUi): Promise<ResultadoPreenchimento> {
  return invoke<ResultadoPreenchimento>("preencher_documento_ui", { pedido });
}

export function abrirPastaDocumento(caminho: string): Promise<void> {
  return invoke<void>("abrir_pasta_documento", { caminho });
}

export function aoGerarDocumento(callback: (entrega: EntregaDocumento) => void): Promise<UnlistenFn> {
  return listen<EntregaDocumento>(EVENTO_DOCUMENTO_GERADO, (evento) => callback(evento.payload));
}
