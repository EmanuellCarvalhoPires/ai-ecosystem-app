import { useEffect, useRef } from "react";
import { aoMudarEstado } from "../../api";

/** Texto de "carregando" anunciado aos leitores de tela. */
export function Carregando({ texto = "Carregando..." }: { texto?: string }) {
  return (
    <p className="legenda carregando" role="status">
      {texto}
    </p>
  );
}

/** Explica, em linguagem simples, o que cada destino de rota significa. */
export const EXPLICACAO_DESTINO: Record<string, string> = {
  plugin: "Rota legada desativada.",
  sombra: "Modo de comparação (não grava no cofre).",
  servico: "O app responde diretamente pelo serviço local.",
};

/** Frase de estado de um módulo conforme a rota, com a causa e o que fazer. */
export function frasePorRota(rota: string | null, modulo: string): string {
  if (rota === null) return `O ${modulo} ainda não abriu: ele abre quando o app é destravado.`;
  if (rota === "plugin") {
    return `O ${modulo} está em uma rota legada. Mude para Serviço em Configurações para o app assumir.`;
  }
  if (rota === "sombra") {
    return `O app está acompanhando o ${modulo} em modo de teste (sombra), sem escrever no cofre.`;
  }
  if (rota === "servico") return `O app gerencia o ${modulo} diretamente.`;
  return `Rota: ${rota}.`;
}

/** Roda `aoMudar` toda vez que o núcleo avisa que o estado mudou (a função pode mudar sem reinscrever). */
export function useAoMudarEstado(aoMudar: () => void): void {
  const ref = useRef(aoMudar);
  useEffect(() => {
    ref.current = aoMudar;
  });
  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;
    aoMudarEstado(() => {
      if (ativo) ref.current();
    })
      .then((p) => {
        if (ativo) parar = p;
        else p();
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
      parar?.();
    };
  }, []);
}
