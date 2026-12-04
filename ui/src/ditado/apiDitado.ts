// Comandos do ditado por voz (AIE-67). O Handy e o ditado do Windows rodam no computador da
// pessoa e colam o texto no campo com o foco; nada passa pela rede nem pelo app.
import { invoke } from "@tauri-apps/api/core";

export interface EstadoDitado {
  /** Mostra os botões de ditado nos campos de texto. */
  botoes_visiveis: boolean;
  /** Caminho do handy.exe escolhido pela pessoa (vazio: procura nos lugares usuais). */
  handy_caminho_configurado: string | null;
  /** Onde o handy.exe foi achado, se foi. */
  handy_encontrado: string | null;
  /** O ditado do sistema só existe no Windows. */
  sistema_disponivel: boolean;
}

export type AcaoHandy = "alternar" | "cancelar";

export function ditadoEstado(): Promise<EstadoDitado> {
  return invoke<EstadoDitado>("ditado_estado");
}

/** Muda o interruptor dos botões e/ou o caminho do handy.exe (texto vazio volta a procurar). */
export function ditadoDefinir(mudanca: { botoesVisiveis?: boolean; handyCaminho?: string }): Promise<EstadoDitado> {
  return invoke<EstadoDitado>("ditado_definir", {
    botoesVisiveis: mudanca.botoesVisiveis ?? null,
    handyCaminho: mudanca.handyCaminho ?? null,
  });
}

/** Abre o seletor de arquivos; `null` quando a pessoa cancela. */
export function ditadoEscolherHandy(): Promise<string | null> {
  return invoke<string | null>("ditado_escolher_handy");
}

/** `alternar` inicia a gravação (ou para e transcreve); `cancelar` descarta. */
export function ditadoHandy(acao: AcaoHandy): Promise<void> {
  return invoke<void>("ditado_handy", { acao });
}

export function ditadoAbrirHandy(): Promise<void> {
  return invoke<void>("ditado_abrir_handy");
}

/** Liga ou desliga o ditado do Windows (Win+H). */
export function ditadoSistema(): Promise<void> {
  return invoke<void>("ditado_sistema");
}

/** Evento da janela que avisa as telas de que as preferências do ditado mudaram. */
export const EVENTO_DITADO_MUDOU = "ai-ditado-mudou";
