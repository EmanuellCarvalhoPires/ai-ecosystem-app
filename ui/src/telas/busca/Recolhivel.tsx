import type { ReactNode } from "react";

/**
 * Corpo de um disclosure (o botão que abre fica com quem usa, com `aria-expanded` e
 * `aria-controls={id}`). Abre e fecha com a altura animada; fechado, o conteúdo sai da ordem de
 * foco e da leitura de tela (`visibility: hidden` no CSS).
 */
export function Recolhivel({ id, aberto, children }: { id: string; aberto: boolean; children: ReactNode }) {
  return (
    <div id={id} className={aberto ? "busca-recolhivel is-aberto" : "busca-recolhivel"}>
      <div className="busca-recolhivel-interno">{children}</div>
    </div>
  );
}
