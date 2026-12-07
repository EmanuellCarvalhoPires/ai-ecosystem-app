import { useEffect, useState, type CSSProperties } from "react";
import { Clock } from "lucide-react";
import { formatarContagem, fracaoRestante, frasePrazo, limiteDeAnuncio, segundosRestantes } from "./pedidoAprovacao";

/** Segundos que faltam para a recusa automática do pedido, atualizados a cada segundo. */
export function usePrazoAprovacao(criadoEm: string): number {
  const [agora, setAgora] = useState(() => Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setAgora(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, []);
  return segundosRestantes(criadoEm, agora);
}

/** Contador regressivo inline em tabular-nums para o topo do cartão ou modal. */
export function TextoPrazo({ restante }: { restante: number }) {
  const urgente = restante <= 30;
  return (
    <span className={urgente ? "prazo-texto prazo-texto-urgente" : "prazo-texto"}>
      <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />
      {restante > 0 ? (
        <span>
          Recusa automática em <strong className="mono prazo-numero">{formatarContagem(restante)}</strong>
        </span>
      ) : (
        <span>Prazo esgotado</span>
      )}
    </span>
  );
}

/** Barra de progresso GPU-only (transform: scaleX) do prazo restante. */
export function BarraPrazo({
  restante,
  destrutivo = false,
}: {
  restante: number;
  destrutivo?: boolean;
}) {
  const limite = limiteDeAnuncio(restante);
  const urgente = restante <= 30 || destrutivo;
  const estilo = { "--prazo-fracao": fracaoRestante(restante) } as CSSProperties;
  return (
    <div className={urgente ? "prazo-barra-envolve prazo-urgente" : "prazo-barra-envolve"}>
      <div className="prazo-barra" style={estilo} aria-hidden="true">
        <span />
      </div>
      <span className="visualmente-oculto" role="status" aria-live="polite">
        {limite === null ? "" : frasePrazo(limite)}
      </span>
    </div>
  );
}

/** Contagem regressiva e barra do prazo. O leitor de tela só ouve os avisos de 60, 30, 10 e 0 segundos. */
export function PrazoAprovacao({ restante }: { restante: number }) {
  const urgente = restante <= 30;
  return (
    <div className={urgente ? "prazo prazo-urgente" : "prazo"}>
      <TextoPrazo restante={restante} />
      <BarraPrazo restante={restante} />
    </div>
  );
}
