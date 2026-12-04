// Moldura de um card do painel lateral direito (AIE-70): título, ação opcional no cabeçalho e uma
// seta para recolher. Cada card lembra se estava recolhido. Novos cards entram só com este molde.
import { useId, useState, type ReactNode } from "react";
import { ChevronDown } from "lucide-react";

const CHAVE = "aie2.painelLateral.recolhidos";

function lerRecolhidos(): Record<string, boolean> {
  try {
    const bruto = localStorage.getItem(CHAVE);
    const valor: unknown = bruto === null ? {} : JSON.parse(bruto);
    return typeof valor === "object" && valor !== null && !Array.isArray(valor)
      ? (valor as Record<string, boolean>)
      : {};
  } catch {
    return {};
  }
}

function gravarRecolhido(id: string, recolhido: boolean): void {
  try {
    localStorage.setItem(CHAVE, JSON.stringify({ ...lerRecolhidos(), [id]: recolhido }));
  } catch {
    // Sem armazenamento: o estado vale só nesta sessão.
  }
}

export function CardRecolhivel({
  id,
  titulo,
  acao,
  padraoRecolhido = false,
  children,
}: {
  /** Identifica o card para lembrar se está recolhido. */
  id: string;
  titulo: string;
  /** Controle no cabeçalho, à direita do título (ex.: seletor de grupo). */
  acao?: ReactNode;
  padraoRecolhido?: boolean;
  children: ReactNode;
}) {
  const idCorpo = useId();
  const [recolhido, setRecolhido] = useState(() => lerRecolhidos()[id] ?? padraoRecolhido);

  function alternar() {
    setRecolhido((atual) => {
      gravarRecolhido(id, !atual);
      return !atual;
    });
  }

  return (
    <section className="card-nota" data-recolhido={recolhido ? "true" : undefined}>
      <header className="card-nota-cabecalho">
        <button
          type="button"
          className="card-nota-recolher"
          aria-expanded={!recolhido}
          aria-controls={idCorpo}
          onClick={alternar}
        >
          <ChevronDown className="icone-sm card-nota-seta" strokeWidth={1.75} aria-hidden />
          <h3>{titulo}</h3>
        </button>
        {acao !== undefined && !recolhido ? <div className="card-nota-acao">{acao}</div> : null}
      </header>
      {recolhido ? null : (
        <div className="card-nota-corpo" id={idCorpo}>
          {children}
        </div>
      )}
    </section>
  );
}
