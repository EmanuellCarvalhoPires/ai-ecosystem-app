// Ações sobre as notas adesivas usadas pelo mural, pelo cabeçalho da nota e pelo menu ⋯:
// destacar em janela, cor, arquivar (com Desfazer) e excluir (com confirmação).
// O toast e o pedido de exclusão ficam em armazéns para a tela do módulo desenhá-los uma vez só.
import { useSyncExternalStore } from "react";
import { mensagemDeErro } from "../../api";
import { avisar } from "../comum/avisos";
import {
  janelaNotaAbrir,
  stickyArquivar,
  stickyDefinirCor,
  stickyExcluir,
  type CorNota,
  type NotaAdesiva,
} from "./apiSticky";
import { criarArmazem } from "./armazem";
import { abrirMural, lerSticky } from "./estadoSticky";

/** Tempo, em ms, que o toast com Desfazer fica na tela. */
export const DURACAO_TOAST_MS = 8000;

export interface ToastSticky {
  id: number;
  texto: string;
  /** Rótulo do botão de desfazer; sem ele o toast só informa. */
  desfazer?: { rotulo: string; executar: () => void };
}

const armazemToast = criarArmazem<ToastSticky | null>(null, () => () => undefined);
let sequenciaToast = 0;
let temporizadorToast: number | undefined;

export function mostrarToast(texto: string, desfazer?: ToastSticky["desfazer"]): void {
  window.clearTimeout(temporizadorToast);
  sequenciaToast += 1;
  armazemToast.definir(() => ({ id: sequenciaToast, texto, desfazer }));
  temporizadorToast = window.setTimeout(fecharToast, DURACAO_TOAST_MS);
}

export function fecharToast(): void {
  window.clearTimeout(temporizadorToast);
  armazemToast.definir(() => null);
}

export function useToastSticky(): ToastSticky | null {
  return useSyncExternalStore(armazemToast.assinar, armazemToast.ler);
}

const armazemExclusao = criarArmazem<NotaAdesiva | null>(null, () => () => undefined);

/** Abre o modal "Excluir nota?" para a nota. */
export function pedirExclusao(nota: NotaAdesiva): void {
  armazemExclusao.definir(() => nota);
}

export function cancelarExclusao(): void {
  armazemExclusao.definir(() => null);
}

export function usePedidoExclusao(): NotaAdesiva | null {
  return useSyncExternalStore(armazemExclusao.assinar, armazemExclusao.ler);
}

function falhou(acao: string, e: unknown): void {
  avisar(`${acao} ${mensagemDeErro(e)}`, { tipo: "erro", duracaoMs: 8000 });
}

/** Abre a nota numa janela flutuante (se já está aberta, o backend a traz para a frente). */
export async function destacarNota(id: string): Promise<void> {
  try {
    await janelaNotaAbrir(id);
  } catch (e) {
    falhou("Não consegui abrir a janela da nota.", e);
  }
}

export async function mudarCorNota(id: string, cor: CorNota): Promise<void> {
  try {
    await stickyDefinirCor(id, cor);
  } catch (e) {
    falhou("Não consegui mudar a cor.", e);
  }
}

/** Arquiva ou desarquiva; o toast oferece Desfazer. */
export async function arquivarNota(id: string, arquivada: boolean): Promise<void> {
  try {
    await stickyArquivar(id, arquivada);
    mostrarToast(arquivada ? "Nota arquivada" : "Nota desarquivada", {
      rotulo: "Desfazer",
      executar: () => {
        fecharToast();
        void arquivarNota(id, !arquivada);
      },
    });
  } catch (e) {
    falhou(arquivada ? "Não consegui arquivar a nota." : "Não consegui desarquivar a nota.", e);
  }
}

/** Exclui (vai para a lixeira do app) e volta ao mural se a nota estava aberta. */
export async function excluirNota(id: string): Promise<boolean> {
  try {
    await stickyExcluir(id);
    const ui = lerSticky();
    if (ui.visao === "nota" && ui.notaId === id) abrirMural();
    mostrarToast("Nota movida para a lixeira");
    return true;
  } catch (e) {
    falhou("Não consegui excluir a nota.", e);
    return false;
  }
}
