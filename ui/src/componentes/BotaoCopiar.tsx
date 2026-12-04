import { useEffect, useRef, useState } from "react";
import { Check, Copy } from "lucide-react";

/** Tempo que o botão mostra "Copiado" antes de voltar ao normal. */
const DURACAO_AVISO_MS = 2000;

/** Botão que copia um texto para a área de transferência e avisa (também a leitores de tela). */
export function BotaoCopiar({ texto, rotulo }: { texto: string; rotulo: string }) {
  const [estado, setEstado] = useState<"parado" | "copiado" | "falhou">("parado");
  const temporizador = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (temporizador.current !== null) window.clearTimeout(temporizador.current);
    },
    [],
  );

  async function copiar() {
    let novo: "copiado" | "falhou" = "copiado";
    try {
      await navigator.clipboard.writeText(texto);
    } catch {
      novo = "falhou";
    }
    setEstado(novo);
    if (temporizador.current !== null) window.clearTimeout(temporizador.current);
    temporizador.current = window.setTimeout(() => setEstado("parado"), DURACAO_AVISO_MS);
  }

  return (
    <>
      <button
        className="botao botao-compacto"
        type="button"
        aria-label={`Copiar ${rotulo}`}
        title={`Copiar ${rotulo}`}
        onClick={() => void copiar()}
      >
        {estado === "copiado" ? (
          <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
        ) : (
          <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
        )}
        {estado === "copiado" ? "Copiado" : estado === "falhou" ? "Não copiou" : "Copiar"}
      </button>
      <span className="visualmente-oculto" role="status">
        {estado === "copiado" ? `${rotulo} copiado.` : estado === "falhou" ? `Não consegui copiar ${rotulo}.` : ""}
      </span>
    </>
  );
}
