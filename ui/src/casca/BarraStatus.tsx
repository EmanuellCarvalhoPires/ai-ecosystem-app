import type { EstadoServico } from "../api";
import { IndicadorStatusGit } from "../git/IndicadorStatusGit";

/** Barra de status no rodapé (zona 8): serviço, estado dos segredos, indicador Git e aprovações pendentes. */
export function BarraStatus({
  estado,
  pendentes,
  aoClicarSegredos,
  aoClicarGit,
  aoClicarAprovacoes,
}: {
  estado: EstadoServico;
  pendentes: number;
  aoClicarSegredos?: () => void;
  aoClicarGit?: () => void;
  aoClicarAprovacoes?: () => void;
}) {
  const liberados = estado.segredos_destravados;
  return (
    <footer className="barra-status">
      <span className="linha-status" title={`Servidor local dos agentes, na porta ${estado.porta ?? "?"}`}>
        <span className={estado.destravado ? "ponto ponto-ok" : "ponto ponto-alerta"} />
        {estado.destravado ? "Serviço ativo" : "Serviço parado"}
      </span>
      <button
        type="button"
        className="barra-status-botao linha-status"
        title={
          liberados
            ? "Segredos do Environment Keys liberados. Clique para abrir Segredos."
            : "Segredos do Environment Keys travados. Clique para liberar com sua senha."
        }
        onClick={aoClicarSegredos}
      >
        <span className={liberados ? "ponto ponto-ok" : "ponto ponto-alerta"} />
        {liberados ? "Segredos liberados" : "Segredos travados"}
      </button>
      {aoClicarGit && <IndicadorStatusGit aoAbrirGit={aoClicarGit} />}
      <span className="barra-status-espaco" />
      {pendentes > 0 && (
        <button
          type="button"
          className="barra-status-botao linha-status"
          onClick={aoClicarAprovacoes}
        >
          {pendentes === 1 ? "1 aprovação pendente" : `${pendentes} aprovações pendentes`}
        </button>
      )}
    </footer>
  );
}
