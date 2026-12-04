import type { ReactNode } from "react";
import { ChevronRight } from "lucide-react";
import type { LucideIcon } from "lucide-react";

/**
 * Cabeçalho único das seções de uma tela: trilha, ícone, título (h1) e uma frase de descrição.
 * `children` recebe controles extras, como o seletor de seção.
 */
export function CabecalhoSecao({
  trilha,
  icone: Icone,
  titulo,
  descricao,
  children,
}: {
  /** Caminho até a seção, ex.: ["Configurações", "Módulos"]. */
  trilha: readonly string[];
  icone: LucideIcon;
  titulo: string;
  descricao: string;
  children?: ReactNode;
}) {
  return (
    <header className="cabecalho-secao">
      <nav className="trilha-secao" aria-label="Você está em">
        <ol>
          {trilha.map((parte, indice) => (
            <li key={parte} aria-current={indice === trilha.length - 1 ? "location" : undefined}>
              {indice > 0 && <ChevronRight className="icone-trilha" aria-hidden />}
              {parte}
            </li>
          ))}
        </ol>
      </nav>
      <div className="cabecalho-secao-linha">
        <span className="selo-icone">
          <Icone className="icone-lg" strokeWidth={1.75} aria-hidden />
        </span>
        <div className="cabecalho-secao-texto">
          <h1>{titulo}</h1>
          <p className="descricao">{descricao}</p>
        </div>
      </div>
      {children}
    </header>
  );
}
