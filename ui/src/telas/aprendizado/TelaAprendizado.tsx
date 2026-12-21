import { useState } from "react";
import { Brain } from "lucide-react";
import "../../estilos/aprendizado.css";
import { ScreenHeader } from "../../componentes/ScreenHeader";
import { AbaHistorico } from "./AbaHistorico";
import { AbaMemoria } from "./AbaMemoria";
import { AbaSkills } from "./AbaSkills";
import { AbaWorker } from "./AbaWorker";

/** Abas da tela Aprendizado (AIE-250: Memória e Histórico & Rollback; AIE-252: Skills & Curador e Worker & Contas). */
export const ABAS_APRENDIZADO = [
  { id: "memoria", rotulo: "Memória" },
  { id: "skills", rotulo: "Skills & Curador" },
  { id: "historico", rotulo: "Histórico & Rollback" },
  { id: "worker", rotulo: "Worker & Contas" },
] as const;

export type IdAbaAprendizado = (typeof ABAS_APRENDIZADO)[number]["id"];

const META: Record<IdAbaAprendizado, string> = {
  memoria: "Memória curada compartilhada por Claude Code, Antigravity, Codex e Grok Build.",
  skills: "Skills aprendidas globais e do Repositório, com o Curador que poda e consolida.",
  historico: "Tudo o que mudou na Memória curada e nas Skills aprendidas, com desfazer.",
  worker: "Revisor em segundo plano e a fila de contas das CLIs.",
};

/** Tela Aprendizado: casca com as quatro abas. */
export function TelaAprendizado() {
  const [aba, setAba] = useState<IdAbaAprendizado>("memoria");
  return (
    <div className="tela-estrutura-fixa tela-aprendizado">
      <ScreenHeader
        titulo="Aprendizado"
        icone={<Brain className="icone-lg" strokeWidth={1.75} aria-hidden />}
        meta={META[aba]}
        visoes={ABAS_APRENDIZADO}
        visaoAtiva={aba}
        aoMudarVisao={(id) => setAba(id as IdAbaAprendizado)}
      />
      <div className="tela-estrutura-corpo-grade" role="tabpanel" aria-label={ABAS_APRENDIZADO.find((a) => a.id === aba)?.rotulo}>
        {aba === "memoria" ? <AbaMemoria /> : null}
        {aba === "historico" ? <AbaHistorico /> : null}
        {aba === "skills" ? <AbaSkills /> : null}
        {aba === "worker" ? <AbaWorker /> : null}
      </div>
    </div>
  );
}
