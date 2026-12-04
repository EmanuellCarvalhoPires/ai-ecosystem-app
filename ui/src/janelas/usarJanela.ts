// Ganchos comuns das janelas flutuantes: rótulo da janela, estado vindo do backend e gravação do
// que está pendente quando o app pede para sair ou a janela perde o foco.
import { useEffect, useMemo } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { mensagemDeErro } from "../api";
import { aoPedirSaida } from "../casca/apiSaida";
import { salvarTodos } from "../editor/registroEditores";
import type { EstadoJanela } from "../telas/sticky-notes/apiSticky";
import { useJanelas } from "../telas/sticky-notes/estadoSticky";

/** Rótulo da janela do Tauri em que a interface roda; `null` fora do app (navegador de desenvolvimento). */
export function rotuloAtual(): string | null {
  try {
    return getCurrentWindow().label;
  } catch {
    return null;
  }
}

/** Estado da janela (fixada, protegida, bolinha...) ao vivo, pelo rótulo. */
export function useEstadoJanela(rotulo: string | null): { estado: EstadoJanela | undefined; carregada: boolean } {
  const { janelas, carregada } = useJanelas();
  const estado = useMemo(() => (rotulo === null ? undefined : janelas.find((j) => j.rotulo === rotulo)), [janelas, rotulo]);
  return { estado, carregada };
}

/** Quando o app vai sair, grava as notas desta janela (a janela principal decide se sai). */
export function useSalvarAntesDeSair(): void {
  useEffect(() => {
    let ativo = true;
    let desfazer: (() => void) | null = null;
    aoPedirSaida(() => void salvarTodos())
      .then((fn) => {
        if (ativo) desfazer = fn;
        else fn();
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
      desfazer?.();
    };
  }, []);
}

/** Grava assim que a janela perde o foco ou é escondida (cobre fechar por Alt+F4 com texto pendente). */
export function useSalvarAoPerderFoco(salvar: () => Promise<boolean>): void {
  useEffect(() => {
    function aoSair() {
      void salvar();
    }
    window.addEventListener("blur", aoSair);
    window.addEventListener("pagehide", aoSair);
    return () => {
      window.removeEventListener("blur", aoSair);
      window.removeEventListener("pagehide", aoSair);
    };
  }, [salvar]);
}

/** Texto de erro para o aviso da janela: "Não consegui fixar a janela. <motivo>". */
export function textoDeErro(acao: string, erro: unknown): string {
  return `${acao} ${mensagemDeErro(erro)}`;
}
