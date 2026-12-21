import { faixaDoUso, type FaixaUso } from "./logicaAprendizado";

const ROTULO_FAIXA: Record<FaixaUso, string> = {
  normal: "",
  alerta: "perto do limite",
  estouro: "acima do orçamento",
};

/** Barra de uso do orçamento de caracteres da Memória curada (role="meter"). */
export function BarraUso({
  caracteres,
  orcamento,
  rotulo,
  compacta = false,
}: {
  caracteres: number;
  orcamento: number;
  rotulo: string;
  compacta?: boolean;
}) {
  const faixa = faixaDoUso(caracteres, orcamento);
  const percentual = orcamento > 0 ? Math.floor((caracteres * 100) / orcamento) : 0;
  const largura = `${Math.min(100, percentual)}%`;
  const texto = `${caracteres.toLocaleString("pt-BR")} de ${orcamento.toLocaleString("pt-BR")} caracteres (${percentual}%)`;
  return (
    <div className={`apr-uso apr-uso-${faixa}${compacta ? " apr-uso-compacta" : ""}`}>
      <div
        className="apr-uso-trilho"
        role="meter"
        aria-label={rotulo}
        aria-valuemin={0}
        aria-valuemax={orcamento}
        aria-valuenow={caracteres}
        aria-valuetext={texto}
      >
        <span className="apr-uso-preenchido" style={{ width: largura }} />
      </div>
      {compacta ? null : (
        <p className="apr-uso-texto">
          {texto}
          {ROTULO_FAIXA[faixa] ? <strong className="apr-uso-faixa"> · {ROTULO_FAIXA[faixa]}</strong> : null}
        </p>
      )}
    </div>
  );
}
