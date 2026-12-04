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

/** Contagem regressiva e barra do prazo. O leitor de tela só ouve os avisos de 60, 30, 10 e 0 segundos. */
export function PrazoAprovacao({ restante }: { restante: number }) {
  const limite = limiteDeAnuncio(restante);
  const urgente = restante <= 30;
  const estilo = { "--prazo-fracao": fracaoRestante(restante) } as CSSProperties;
  return (
    <div className={urgente ? "prazo prazo-urgente" : "prazo"}>
      <p className="prazo-texto">
        <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />
        {restante > 0 ? (
          <span>
            Recusa automática em <strong className="mono">{formatarContagem(restante)}</strong>
          </span>
        ) : (
          <span>Prazo esgotado</span>
        )}
      </p>
      <div className="prazo-barra" style={estilo} aria-hidden="true">
        <span />
      </div>
      <span className="visualmente-oculto" role="status">
        {limite === null ? "" : frasePrazo(limite)}
      </span>
    </div>
  );
}
