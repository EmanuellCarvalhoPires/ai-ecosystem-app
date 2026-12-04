import type { CSSProperties } from "react";
import antigravityLogo from "../assets/agentes/antigravity.svg";
import claudeLogo from "../assets/agentes/claude.svg";
import geminiLogo from "../assets/agentes/gemini.svg";
import { IconeIaLocal } from "./IconeIaLocal";

export type TamanhoAgentBadge = 16 | 24 | 32;

export type FamiliaAgente = "claude" | "gemini" | "antigravity" | "grok" | "ia-local" | "outro";

const LOGOS_OFICIAIS: Record<"claude" | "gemini" | "antigravity", string> = {
  claude: claudeLogo,
  gemini: geminiLogo,
  antigravity: antigravityLogo,
};

/** Identifica a família de IA a partir de um id ou nome de agente/provedor. */
export function familiaDoAgente(agente: string | null | undefined): FamiliaAgente {
  if (!agente) return "outro";
  const norm = agente.trim().toLowerCase();
  if (norm === "ia-local" || norm === "ia local") return "ia-local";
  if (norm.includes("claude") || norm.includes("anthropic")) return "claude";
  if (norm.includes("antigravity")) return "antigravity";
  if (norm.includes("gemini")) return "gemini";
  if (norm.includes("grok")) return "grok";
  return "outro";
}

/** Rótulo legível padrão da família de agente. */
export function nomeDaFamiliaAgente(agente: string | null | undefined): string {
  switch (familiaDoAgente(agente)) {
    case "claude":
      return "Claude";
    case "gemini":
      return "Gemini";
    case "antigravity":
      return "Antigravity";
    case "grok":
      return "Grok Build";
    case "ia-local":
      return "IA local";
    default:
      return agente?.trim() || "Agente";
  }
}

/** Iniciais usadas como reserva quando o agente não tem marca conhecida. */
function iniciaisDoAgente(agente: string | null | undefined): string {
  const limpo = (agente ?? "").trim();
  if (!limpo || limpo.toLowerCase() === "outro" || limpo.toLowerCase() === "other") {
    return "IA";
  }
  const partes = limpo.split(/[\s_-]+/).filter(Boolean);
  if (partes.length >= 2) {
    return `${partes[0][0]}${partes[1][0]}`.toUpperCase();
  }
  return limpo.slice(0, 2).toUpperCase();
}

/**
 * Selo circular de identificação da IA (componente AgentBadge do Design System).
 * Renderiza o logo oficial da marca como `<img>` dentro de um disco `surface` com borda `border`,
 * evitando colisões de IDs de filtros, máscaras e gradientes quando há vários selos na tela.
 */
export function AgentBadge({
  agente,
  tamanho = 24,
  rotulo,
  decorativo = false,
  classeExtra,
}: {
  agente: string | null | undefined;
  tamanho?: TamanhoAgentBadge;
  rotulo?: string;
  /** True quando o nome do agente já aparece em texto ao lado do selo. */
  decorativo?: boolean;
  classeExtra?: string;
}) {
  const familia = familiaDoAgente(agente);
  const nome = rotulo ?? nomeDaFamiliaAgente(agente);
  const tamanhoLogo = Math.max(10, tamanho - 6);
  const estilo = { "--agent-badge-size": `${tamanho}px` } as CSSProperties;
  const logo =
    familia === "outro" || familia === "ia-local" || familia === "grok" ? null : LOGOS_OFICIAIS[familia];

  return (
    <span
      className={classeExtra ? `agent-badge ${classeExtra}` : "agent-badge"}
      style={estilo}
      data-agente={familia}
      data-tamanho={tamanho}
      role={decorativo ? undefined : "img"}
      aria-label={decorativo ? undefined : nome}
      aria-hidden={decorativo ? true : undefined}
      title={decorativo ? undefined : nome}
    >
      {logo ? (
        <img
          className="agent-badge-img"
          src={logo}
          width={tamanhoLogo}
          height={tamanhoLogo}
          alt=""
          draggable={false}
        />
      ) : familia === "ia-local" ? (
        <IconeIaLocal size={tamanhoLogo} className="agent-badge-ia-local" />
      ) : (
        <span className="agent-badge-iniciais">{familia === "grok" ? "G" : iniciaisDoAgente(agente)}</span>
      )}
    </span>
  );
}
