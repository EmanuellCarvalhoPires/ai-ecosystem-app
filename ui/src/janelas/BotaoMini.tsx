// Botão de 24 px da barra das janelas flutuantes (componente FloatingWindow do Design System).
import type { ReactNode, Ref } from "react";
import type { LucideIcon } from "lucide-react";

export interface PropsBotaoMini {
  icone: LucideIcon;
  /** Nome acessível do botão. */
  rotulo: string;
  /** Dica do mouse; sem ela, usa o rótulo. */
  titulo?: string;
  /** Para alternadores (Fixar no topo, Proteção de captura). */
  pressionado?: boolean;
  desabilitado?: boolean;
  expandido?: boolean;
  temPopover?: boolean;
  classe?: string;
  ref?: Ref<HTMLButtonElement>;
  aoClicar?: () => void;
  filhos?: ReactNode;
}

export function BotaoMini({
  icone: Icone,
  rotulo,
  titulo,
  pressionado,
  desabilitado,
  expandido,
  temPopover,
  classe,
  ref,
  aoClicar,
  filhos,
}: PropsBotaoMini) {
  return (
    <button
      ref={ref}
      type="button"
      className={classe ? `fl-mini ${classe}` : "fl-mini"}
      aria-label={rotulo}
      title={titulo ?? rotulo}
      aria-pressed={pressionado}
      aria-expanded={expandido}
      aria-haspopup={temPopover ? "dialog" : undefined}
      disabled={desabilitado}
      onClick={aoClicar}
    >
      <Icone strokeWidth={1.75} aria-hidden />
      {filhos}
    </button>
  );
}
