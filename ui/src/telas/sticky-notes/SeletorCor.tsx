// Seletor de cor da nota: 7 amostras redondas (padrão e as 6 cores do canvas), componente ColorSwatch.
// Reaproveitável na janela flutuante (use `compacto` para a versão da barra).
import { CORES, NOMES_COR } from "./notasLogica";
import type { CorNota } from "./apiSticky";

/** Classe que define as variáveis de cor da nota (`--nota-fundo`, `--nota-borda`, `--nota-marca`). */
export function classeDaCor(cor: CorNota): string {
  return cor === 0 ? "sn-nota-cor" : `sn-nota-cor sn-nota-c${cor}`;
}

export function SeletorCor({
  valor,
  aoEscolher,
  rotulo = "Cor da nota",
  desabilitado = false,
}: {
  valor: CorNota;
  aoEscolher: (cor: CorNota) => void;
  rotulo?: string;
  desabilitado?: boolean;
}) {
  return (
    <div className="sn-seletor-cor" role="group" aria-label={rotulo}>
      {CORES.map((cor) => (
        <button
          key={cor}
          type="button"
          className={`sn-amostra ${classeDaCor(cor)}`}
          aria-label={NOMES_COR[cor]}
          aria-pressed={valor === cor}
          title={NOMES_COR[cor]}
          disabled={desabilitado}
          onClick={() => aoEscolher(cor)}
        />
      ))}
    </div>
  );
}
