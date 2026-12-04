import { useCallback, useRef, useState } from "react";
import { BotMessageSquare, ChevronDown } from "lucide-react";
import { AgentBadge } from "../../componentes/AgentBadge";
import type { IdEsforcoAgente, IdModeloAgente, ProvedorAgente } from "./agentesKanban";
import { PopoverAgentes, type MotivoFechamentoAgentes } from "./PopoverAgentes";

export type VarianteBotaoAgents = "board" | "ticket" | "coluna";

export interface PropsBotaoAgents {
  variante: VarianteBotaoAgents;
  /** Monta o texto no clique; pode ser assíncrono para ler os textos personalizados das Configurações. */
  obterPrompt: () => string | Promise<string>;
  /** Modelo pré-selecionado vindo dos campos do ticket (quando definido). */
  modeloInicial?: IdModeloAgente | null;
  /** Esforço pré-selecionado vindo dos campos do ticket (quando definido). */
  esforcoInicial?: IdEsforcoAgente | null;
  rotuloAcessivel?: string;
  tituloTooltip?: string;
  /** Chamado imediatamente após o disparo bem-sucedido do agente (ex.: acender borda da coluna). */
  aoDisparar?: (agenteId: string) => void;
}

const FOLGA_ABAIXO_BOTAO_PX = 4;

/**
 * Botão "Agents" com fluxo em duas etapas dentro do dropdown (`PopoverAgentes`):
 * 1) escolha do provedor; 2) seleção explícita de modelo e esforço antes de enviar.
 */
export function BotaoAgents({
  variante,
  obterPrompt,
  modeloInicial,
  esforcoInicial,
  rotuloAcessivel,
  tituloTooltip,
  aoDisparar,
}: PropsBotaoAgents) {
  const [menuAberto, setMenuAberto] = useState(false);
  const [provedorSelecionado, setProvedorSelecionado] = useState<ProvedorAgente | null>(null);
  const [disparando, setDisparando] = useState(false);

  const botaoRef = useRef<HTMLButtonElement>(null);

  const fecharMenu = useCallback((motivo?: MotivoFechamentoAgentes) => {
    setMenuAberto(false);
    setProvedorSelecionado(null);
    if (motivo === "escape" && botaoRef.current?.isConnected) {
      botaoRef.current.focus();
    }
  }, []);

  const obterAncora = useCallback(() => {
    const rect = botaoRef.current?.getBoundingClientRect();
    return rect ? { x: rect.left, y: rect.bottom + FOLGA_ABAIXO_BOTAO_PX } : { x: 0, y: 0 };
  }, []);

  const classes = ["ai-kanban-agents-btn", `ai-kanban-agents-${variante}`];
  if (variante === "board") {
    classes.unshift("ai-kanban-header-btn");
  }
  if (menuAberto) classes.push("is-open");
  if (disparando) classes.push("is-busy");

  const compacto = variante === "coluna";
  const label = rotuloAcessivel ?? (compacto ? "Enviar coluna para Agents" : "Agents");
  const tooltip = tituloTooltip ?? (compacto ? "Enviar coluna para Agents" : "Enviar demanda para Agents");

  return (
    <>
      <button
        ref={botaoRef}
        type="button"
        className={classes.join(" ")}
        aria-label={label}
        aria-haspopup="dialog"
        aria-expanded={menuAberto}
        title={tooltip}
        disabled={disparando}
        onClick={(e) => {
          e.stopPropagation();
          if (menuAberto) fecharMenu();
          else setMenuAberto(true);
        }}
      >
        <span className="ai-kanban-agents-icon" aria-hidden>
          {provedorSelecionado ? (
            <AgentBadge agente={provedorSelecionado.id} tamanho={16} decorativo />
          ) : (
            <BotMessageSquare size={14} strokeWidth={1.75} />
          )}
        </span>
        {!compacto && (
          <>
            <span className="ai-kanban-agents-label">Agents</span>
            <span className="ai-kanban-agents-chevron" aria-hidden>
              <ChevronDown size={13} strokeWidth={1.75} />
            </span>
          </>
        )}
      </button>

      {menuAberto && (
        <PopoverAgentes
          obterAncora={obterAncora}
          ignorarCliqueEm={botaoRef}
          obterPrompt={obterPrompt}
          modeloInicial={modeloInicial}
          esforcoInicial={esforcoInicial}
          rotuloAcessivel={label}
          aoFechar={fecharMenu}
          aoDisparar={aoDisparar}
          aoMudarProvedor={setProvedorSelecionado}
          aoMudarOcupado={setDisparando}
        />
      )}
    </>
  );
}
