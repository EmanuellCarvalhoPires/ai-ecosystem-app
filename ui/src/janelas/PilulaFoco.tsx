// A pílula da bolinha do widget de Foco (proposta C aprovada): mini anel de progresso do timer com um
// glifo dentro e, ao lado, o tempo (ou o estado) e o nome da tarefa atual. Só apresenta: o que cada
// situação mostra vem de `visaoPilula` (widgetLogica.ts), e as animações são CSS (janelas-flutuantes.css).
import { useEffect, useState } from "react";
import { Check, CircleAlert, Pause, Play, Plus, type LucideIcon } from "lucide-react";
import type { UsoFoco } from "../telas/sticky-notes/estadoFoco";
import {
  CONCLUSAO_PILULA_MS,
  decidirConclusaoPilula,
  deslocamentoAnel,
  visaoPilula,
  visaoPilulaConcluida,
  type GlifoPilula,
  type VisaoPilula,
} from "./widgetLogica";

const GLIFOS: Record<GlifoPilula, LucideIcon> = {
  check: Check,
  pause: Pause,
  alerta: CircleAlert,
  play: Play,
  mais: Plus,
};

/**
 * Visual da pílula agora. Quando a tarefa atual é concluída, mostra por `CONCLUSAO_PILULA_MS` o anel
 * completo e o "pop" do check, e só então passa para a próxima tarefa (a troca é decidida durante a
 * renderização, sem um quadro com a tarefa nova antes da conclusão).
 */
export function useVisaoPilula(uso: UsoFoco): VisaoPilula {
  const titulo = uso.agora.tarefa?.titulo ?? null;
  const ultimaConcluida = uso.foco?.fila.concluidas[0]?.titulo ?? null;
  const [anterior, setAnterior] = useState(titulo);
  const [concluida, setConcluida] = useState<string | null>(null);
  if (titulo !== anterior) {
    setAnterior(titulo);
    const nome = decidirConclusaoPilula(anterior, titulo, ultimaConcluida);
    if (nome !== null) setConcluida(nome);
  }
  useEffect(() => {
    if (concluida === null) return;
    const id = setTimeout(() => setConcluida(null), CONCLUSAO_PILULA_MS);
    return () => clearTimeout(id);
  }, [concluida]);
  return concluida !== null ? visaoPilulaConcluida(concluida) : visaoPilula(uso.agora);
}

/** Classes do botão da pílula para o estado visual. */
export function classesPilula(visao: VisaoPilula): string {
  return `wf-pilula wf-pilula-${visao.estado}${visao.urgente ? " wf-pilula-urgente" : ""}`;
}

/** Centro do anel: tempo restante quando há timer definido, ou o glifo do estado. */
function CentroAnel({ visao }: { visao: VisaoPilula }) {
  if (visao.tempoCentro !== null) {
    const partes = visao.tempoCentro.split(" ");
    if (partes.length > 1) {
      return (
        <span className="wf-pilula-tempo wf-pilula-tempo-duplo">
          {partes.map((parte, i) => (
            <span key={i}>{parte}</span>
          ))}
        </span>
      );
    }
    return <span className="wf-pilula-tempo">{visao.tempoCentro}</span>;
  }
  const Glifo = GLIFOS[visao.glifo];
  return <Glifo className="wf-pilula-glifo" strokeWidth={1.75} aria-hidden />;
}

/** Conteúdo do botão: anel com tempo restante (ou glifo) e as duas linhas de texto. */
export function ConteudoPilula({ visao }: { visao: VisaoPilula }) {
  return (
    <>
      <span className="wf-pilula-anel" aria-hidden="true">
        {visao.fracao !== null && (
          <svg className="wf-pilula-svg" viewBox="0 0 40 40">
            <circle className="wf-pilula-trilho" cx="20" cy="20" r="18" />
            <circle
              className="wf-pilula-prog"
              cx="20"
              cy="20"
              r="18"
              pathLength="100"
              style={{ ["--off" as string]: deslocamentoAnel(visao.fracao * 100) }}
            />
          </svg>
        )}
        <CentroAnel visao={visao} />
      </span>
      <span className="wf-pilula-texto" aria-hidden="true">
        <span className="wf-pilula-titulo">{visao.titulo}</span>
        <span className="wf-pilula-sub">{visao.subtitulo}</span>
      </span>
    </>
  );
}
