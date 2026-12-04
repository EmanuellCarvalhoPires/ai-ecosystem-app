import { invoke } from "@tauri-apps/api/core";
import { AppWindow, ExternalLink, FilePlus, FolderOpen } from "lucide-react";
import type { MouseEvent } from "react";
import { mensagemDeErro } from "../api";
import { avisar } from "../telas/comum/avisos";
import type { ItemMenu } from "./MenuContexto";

/** Extensões que possuem editor ou visualizador próprio dentro do app. */
export const EXTENSOES_COM_VISUALIZADOR_INTERNO: ReadonlySet<string> = new Set([
  "md",
  "base",
  "canvas",
  "graphify",
  "docx",
  "xlsx",
  "pdf",
  "txt",
  "csv",
  "json",
  "jsonl",
  "html",
  "htm",
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "svg",
  "bmp",
]);

/** Extrai a extensão minúscula de um caminho de arquivo, ou "" se não houver. */
export function extensaoDoCaminho(caminho: string): string {
  const corte = Math.max(caminho.lastIndexOf("/"), caminho.lastIndexOf("\\"));
  const segmento = corte >= 0 ? caminho.slice(corte + 1) : caminho;
  const ponto = segmento.lastIndexOf(".");
  if (ponto <= 0 || ponto === segmento.length - 1) return "";
  return segmento.slice(ponto + 1).toLowerCase();
}

/** Indica se o arquivo possui editor ou visualizador próprio no app. */
export function temVisualizadorInterno(caminho: string): boolean {
  const ext = extensaoDoCaminho(caminho);
  return ext !== "" && EXTENSOES_COM_VISUALIZADOR_INTERNO.has(ext);
}

/** Abre um arquivo do cofre no aplicativo padrão do sistema operacional. */
export function arquivoAbrirNoSistema(caminho: string): Promise<void> {
  return invoke<void>("arquivo_abrir_no_sistema", { caminho });
}

/** Abre o gerenciador de arquivos do sistema operacional selecionando o arquivo ou pasta do cofre. */
export function arquivoAbrirNoExplorer(caminho: string): Promise<void> {
  return invoke<void>("arquivo_abrir_no_explorer", { caminho });
}

export interface OpcoesMenuAbrirNota {
  /** Caminho relativo do arquivo no cofre; habilita "Abrir no app padrão", "Abrir no Explorer" e o fallback em extensões sem visualizador. */
  caminho?: string;
  /** Sobrescreve a abertura no app padrão (útil em testes). */
  aoAbrirNoAppPadrao?: (caminho: string) => void | Promise<void>;
  /** Sobrescreve a abertura no gerenciador de arquivos (útil em testes). */
  aoAbrirNoExplorer?: (caminho: string) => void | Promise<void>;
  /** Trata erros ao abrir no app padrão ou Explorer; sem ela, exibe um aviso na fila global. */
  aoErro?: (mensagem: string) => void;
}

/** Executa uma ação externa encaminhando eventuais falhas para o callback ou fila global. */
export function executarAcaoExterna(
  acao: () => void | Promise<void>,
  aoErro?: (mensagem: string) => void,
): void {
  const reportar = (erro: unknown) => {
    const mensagem = mensagemDeErro(erro);
    if (aoErro) aoErro(mensagem);
    else avisar(mensagem, { tipo: "erro" });
  };
  try {
    Promise.resolve(acao()).catch(reportar);
  } catch (erro: unknown) {
    reportar(erro);
  }
}

/** Monta os itens padrão do menu de contexto de um link ou item de nota/arquivo. */
export function itensMenuAbrirNota(
  aoAbrir: () => void,
  aoAbrirNovaAba: () => void,
  opcoes?: OpcoesMenuAbrirNota,
): ItemMenu[] {
  const caminho = opcoes?.caminho;
  if (caminho === undefined) {
    return [
      { id: "abrir", rotulo: "Abrir", icone: ExternalLink, acao: aoAbrir },
      { id: "abrir-nova-aba", rotulo: "Abrir em uma nova aba", icone: FilePlus, acao: aoAbrirNovaAba },
    ];
  }

  const abrirNoSistema = () => {
    const executar = opcoes?.aoAbrirNoAppPadrao ?? arquivoAbrirNoSistema;
    executarAcaoExterna(() => executar(caminho), opcoes?.aoErro);
  };

  const abrirNoExplorer = () => {
    const executar = opcoes?.aoAbrirNoExplorer ?? arquivoAbrirNoExplorer;
    executarAcaoExterna(() => executar(caminho), opcoes?.aoErro);
  };

  const abrirInterno = temVisualizadorInterno(caminho);
  return [
    {
      id: "abrir",
      rotulo: "Abrir",
      icone: ExternalLink,
      acao: abrirInterno ? aoAbrir : abrirNoSistema,
    },
    { id: "abrir-nova-aba", rotulo: "Abrir em uma nova aba", icone: FilePlus, acao: aoAbrirNovaAba },
    { id: "abrir-app-padrao", rotulo: "Abrir no app padrão", icone: AppWindow, acao: abrirNoSistema },
    { id: "abrir-explorer", rotulo: "Abrir no Explorer", icone: FolderOpen, acao: abrirNoExplorer },
  ];
}

/**
 * Handlers de clique, clique do meio e menu de contexto para itens que abrem
 * uma nota/arquivo na aba ativa ou em uma nova aba.
 */
export function propsAberturaItem(
  aoAbrir: (novaAba: boolean) => void,
  aoAbrirMenu: (x: number, y: number) => void,
) {
  return {
    onClick: () => aoAbrir(false),
    onMouseDown: (evento: MouseEvent) => {
      if (evento.button === 1) evento.preventDefault();
    },
    onAuxClick: (evento: MouseEvent) => {
      if (evento.button === 1) {
        evento.preventDefault();
        aoAbrir(true);
      }
    },
    onContextMenu: (evento: MouseEvent) => {
      evento.preventDefault();
      evento.stopPropagation();
      aoAbrirMenu(evento.clientX, evento.clientY);
    },
  };
}
