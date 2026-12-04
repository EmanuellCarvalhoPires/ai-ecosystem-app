import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Check, CircleAlert } from "lucide-react";

/** Tempo, em ms, que a mensagem de sucesso fica na tela antes de sumir sozinha. */
export const DURACAO_SUCESSO_MS = 6000;

/** Retorno padronizado das ações: sucesso (some sozinho) e erro (fica até a próxima ação). */
export interface EstadoRetorno {
  sucesso: string | null;
  erro: string | null;
  mostrarSucesso: (texto: string) => void;
  mostrarErro: (texto: string) => void;
  limpar: () => void;
}

export function useRetorno(duracaoMs: number = DURACAO_SUCESSO_MS): EstadoRetorno {
  const [sucesso, setSucesso] = useState<string | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const temporizador = useRef<number | undefined>(undefined);

  const parar = useCallback(() => {
    if (temporizador.current !== undefined) {
      window.clearTimeout(temporizador.current);
      temporizador.current = undefined;
    }
  }, []);

  const limpar = useCallback(() => {
    parar();
    setSucesso(null);
    setErro(null);
  }, [parar]);

  const mostrarSucesso = useCallback(
    (texto: string) => {
      parar();
      setErro(null);
      setSucesso(texto);
      temporizador.current = window.setTimeout(() => setSucesso(null), duracaoMs);
    },
    [parar, duracaoMs],
  );

  const mostrarErro = useCallback(
    (texto: string) => {
      parar();
      setSucesso(null);
      setErro(texto);
    },
    [parar],
  );

  useEffect(() => parar, [parar]);

  return useMemo(
    () => ({ sucesso, erro, mostrarSucesso, mostrarErro, limpar }),
    [sucesso, erro, mostrarSucesso, mostrarErro, limpar],
  );
}

/**
 * Mostra o retorno de uma ação. A região de status fica sempre no DOM (vazia quando não há
 * mensagem), para o leitor de tela anunciar o sucesso; o erro usa role="alert".
 */
export function Retorno({ retorno, className }: { retorno: EstadoRetorno; className?: string }) {
  return (
    <div className={className ? `retorno ${className}` : "retorno"}>
      <p className="retorno-sucesso" role="status" aria-live="polite">
        {retorno.sucesso !== null && (
          <>
            <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
            <span>{retorno.sucesso}</span>
          </>
        )}
      </p>
      {retorno.erro !== null && (
        <p className="retorno-erro" role="alert">
          <CircleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
          <span>{retorno.erro}</span>
        </p>
      )}
    </div>
  );
}
