import type { CSSProperties } from "react";
import { avaliarForcaSenha } from "../telas/entrada";

/** Indicador visual e textual de força/comprimento para campos de criação ou redefinição de senha. */
export function IndicadorForcaSenha({
  senha,
  idTexto,
}: {
  senha: string;
  idTexto?: string;
}) {
  const forca = avaliarForcaSenha(senha);
  return (
    <div className="forca-senha" data-nivel={forca.nivel}>
      <div className="forca-senha-trilha" aria-hidden="true">
        <span
          className="forca-senha-preenchimento"
          style={{ "--forca-escala": forca.proporcao } as CSSProperties}
        />
      </div>
      <p id={idTexto} className="legenda forca-senha-texto">
        {forca.texto}
      </p>
    </div>
  );
}
