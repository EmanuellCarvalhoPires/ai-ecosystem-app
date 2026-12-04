// Registro de visualizadores de arquivos que não são notas: cada extensão
// aponta para o componente que mostra o arquivo numa aba.
import type { JSX } from "react";
import type { DestinoNota } from "../editor/registroEditores";
import type { Situacao } from "../editor/salvamento";
import { VisualizadorPadrao } from "./VisualizadorPadrao";

/** Destino dentro de uma nota; declarado em registroEditores.ts. */
export type { DestinoNota } from "../editor/registroEditores";

/** O que a casca entrega a um visualizador de arquivo. */
export interface PropsVisualizador {
  /** Caminho relativo ao cofre, com "/". */
  caminho: string;
  /** Indica se a aba do arquivo é a ativa. */
  ativo: boolean;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoAbrirArquivo: (caminho: string, novaAba?: boolean) => void;
  aoMudarSituacao: (caminho: string, situacao: Situacao) => void;
}

/** Componente que mostra um arquivo numa aba. */
export type ComponenteVisualizador = (props: PropsVisualizador) => JSX.Element;

/** Visualizadores por extensão (minúscula, sem ponto). */
const visualizadores = new Map<string, ComponenteVisualizador>();

/** Normaliza a extensão: minúscula e sem o ponto inicial. */
function normalizar(extensao: string): string {
  return extensao.replace(/^\./, "").toLowerCase();
}

/** Registra o componente para as extensões dadas (o último registro vence). */
export function registrarVisualizador(extensoes: string[], componente: ComponenteVisualizador): void {
  for (const extensao of extensoes) {
    const chave = normalizar(extensao);
    if (chave !== "") visualizadores.set(chave, componente);
  }
}

/** Visualizador do arquivo pela extensão; sem registro, o padrão. */
export function visualizadorPara(caminho: string): ComponenteVisualizador {
  const segmento = caminho.slice(caminho.lastIndexOf("/") + 1);
  const ponto = segmento.lastIndexOf(".");
  if (ponto <= 0) return VisualizadorPadrao;
  return visualizadores.get(normalizar(segmento.slice(ponto + 1))) ?? VisualizadorPadrao;
}
