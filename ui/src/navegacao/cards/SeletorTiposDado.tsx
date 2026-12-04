// Escolha dos tipos de dado que a prévia e a exportação trocam pelo valor (AIE-70). Todos
// marcados, menos token. Mostra só nomes de variáveis, nunca valores.
import { useId } from "react";
import type { Sensibilidade } from "../../telas/segredos/apiAgrupamentos";
import { TIPOS_DE_DADO, descreverVariaveis } from "../../editor/variaveisNota";

export function SeletorTiposDado({
  escolhidos,
  variaveis,
  aoMudar,
  desabilitado = false,
}: {
  escolhidos: readonly Sensibilidade[];
  /** Nomes das variáveis da nota em cada tipo. */
  variaveis: Record<Sensibilidade, string[]>;
  aoMudar: (novos: Sensibilidade[]) => void;
  desabilitado?: boolean;
}) {
  const idBase = useId();
  function alternar(tipo: Sensibilidade, marcado: boolean) {
    aoMudar(
      marcado
        ? TIPOS_DE_DADO.map((t) => t.id).filter((id) => id === tipo || escolhidos.includes(id))
        : escolhidos.filter((id) => id !== tipo),
    );
  }
  return (
    <fieldset className="tipos-dado" disabled={desabilitado}>
      <legend className="rotulo">Tipos de dado a substituir</legend>
      <ul className="tipos-dado-lista">
        {TIPOS_DE_DADO.map((t) => {
          const marcado = escolhidos.includes(t.id);
          const sufixo = t.id === "token" && !marcado ? ". Fica de fora por padrão." : "";
          return (
            <li key={t.id}>
              <label className="tipos-dado-linha" htmlFor={`${idBase}-${t.id}`}>
                <input
                  id={`${idBase}-${t.id}`}
                  type="checkbox"
                  checked={marcado}
                  onChange={(e) => alternar(t.id, e.target.checked)}
                />
                <span className="tipos-dado-texto">
                  <span className="tipos-dado-nome">{t.rotulo}</span>
                  <span className="legenda">{descreverVariaveis(variaveis[t.id], sufixo)}</span>
                </span>
              </label>
            </li>
          );
        })}
      </ul>
    </fieldset>
  );
}
