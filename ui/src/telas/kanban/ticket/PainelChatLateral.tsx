import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { createPortal } from "react-dom";
import {
  Archive,
  ArrowLeft,
  Check,
  ChevronDown,
  ChevronRight,
  CircleCheck,
  CirclePause,
  CornerUpRight,
  Loader2,
  MessagesSquare,
  Send,
  Sparkles,
  Square,
  Timer,
} from "lucide-react";
import type { DestinoNota } from "../../../editor/registroEditores";
import { mensagemDeErro } from "../../../api";
import { AgentBadge } from "../../../componentes/AgentBadge";
import { avisar } from "../../comum/avisos";
import {
  kanbanChatCancelar,
  kanbanChatConfirmarSugestao,
  kanbanChatDefinirAtivo,
  kanbanChatDefinirMotor,
  kanbanChatDescartarSugestao,
  kanbanChatEncerrarConversa,
  kanbanChatObterEstado,
  kanbanChatPerguntar,
  type ConversaEncerradaChat,
  type MensagemChatLateral,
  type MotorChatLateral,
  type RespostaEstadoChatLateral,
  type SugestaoAgentePrincipal,
} from "../apiKanban";
import { marcarChatEmAndamento, useChatEmAndamento } from "../chatEmAndamento";
import { MarkdownComentario } from "./MarkdownComentario";

const PRAZO_INATIVIDADE_MS = 30 * 60 * 1000;
const INTERVALO_POLL_INBOX_MS = 5_000;
/** Enquanto a IA responde, reconfere o estado no backend (resposta pronta, parada ou erro). */
const INTERVALO_POLL_PERGUNTA_MS = 3_000;
const MARGEM_POPOVER_PX = 8;

interface OpcaoModeloChat {
  id: string;
  nome: string;
  resumo: string;
}

const MODELOS_POR_MOTOR: Record<MotorChatLateral, readonly OpcaoModeloChat[]> = {
  claude: [
    { id: "opus", nome: "Opus", resumo: "Mais capaz" },
    { id: "sonnet", nome: "Sonnet", resumo: "Equilibrado" },
    { id: "haiku", nome: "Haiku", resumo: "Rápido" },
  ],
  antigravity: [
    { id: "neon", nome: "Neon", resumo: "Mais capaz" },
    { id: "flash", nome: "Flash", resumo: "Equilibrado" },
    { id: "hydrogen", nome: "Hydrogen", resumo: "Rápido" },
  ],
};

const ESFORCOS_POR_MOTOR: Record<MotorChatLateral, readonly string[]> = {
  claude: ["low", "medium", "high", "xhigh", "max"],
  antigravity: ["low", "medium", "high", "xhigh"],
};

function nomeModeloBonito(motor: MotorChatLateral, modelo: string): string {
  const encontrado = MODELOS_POR_MOTOR[motor].find((m) => m.id === modelo);
  if (encontrado) return encontrado.nome;
  return modelo ? modelo.charAt(0).toUpperCase() + modelo.slice(1) : motor === "claude" ? "Haiku" : "Hydrogen";
}

function rotuloMotorCurto(motor: MotorChatLateral, modelo?: string, esforco?: string): string {
  const mod = nomeModeloBonito(motor, modelo ?? (motor === "claude" ? "haiku" : "hydrogen"));
  const esf = esforco ?? (motor === "claude" ? "high" : "medium");
  return `${mod} · ${esf}`;
}

function rotuloAutorIa(motor: MotorChatLateral | null | undefined): string {
  return motor === "antigravity" ? "Antigravity · Hydrogen" : "Claude · Haiku";
}

function formatarDuracaoSegundos(ms: number | null | undefined): string {
  if (!ms || ms <= 0) return "";
  return `${(ms / 1000).toFixed(1).replace(".", ",")}s`;
}

function formatarHoraCurta(ms: number): string {
  try {
    return new Date(ms).toLocaleTimeString("pt-BR", {
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return "";
  }
}

/** Estado e ações do chat lateral de um ticket (AIE-74). */
export function useChatLateralTicket(ticketCaminho: string) {
  const [dados, setDados] = useState<RespostaEstadoChatLateral | null>(null);
  // AIE-82: a pergunta roda no backend; "perguntando" vem do registro do módulo (sobrevive a sair
  // da tela do ticket) e o texto pendente, do backend ou da pergunta que acabou de ser enviada.
  const perguntando = useChatEmAndamento(ticketCaminho);
  const [perguntaLocal, setPerguntaLocal] = useState<string | null>(null);
  const perguntaPendente = dados?.pergunta_em_andamento?.pergunta ?? perguntaLocal;
  const [encerrando, setEncerrando] = useState(false);
  const [confirmandoId, setConfirmandoId] = useState<string | null>(null);
  const [cardsAbertos, setCardsAbertos] = useState<ReadonlySet<string>>(() => new Set());
  const [cardRecemCriado, setCardRecemCriado] = useState<string | null>(null);
  const ticketAtualRef = useRef(ticketCaminho);

  const carregar = useCallback(async () => {
    try {
      const resp = await kanbanChatObterEstado(ticketCaminho);
      // O backend é a fonte da verdade sobre haver pergunta rodando (inclusive a de outra montagem).
      marcarChatEmAndamento(ticketCaminho, Boolean(resp.pergunta_em_andamento));
      if (ticketAtualRef.current === ticketCaminho) {
        setDados(resp);
      }
    } catch {
      // Falha silenciosa na carga inicial para não atrapalhar comentários normais.
    }
  }, [ticketCaminho]);

  useEffect(() => {
    ticketAtualRef.current = ticketCaminho;
    setDados(null);
    setPerguntaLocal(null);
    setEncerrando(false);
    setConfirmandoId(null);
    setCardsAbertos(new Set());
    setCardRecemCriado(null);
    void carregar();
  }, [ticketCaminho, carregar]);

  // Encerramento automático após 30 minutos de inatividade com o modal aberto.
  const ultimaAtividadeMs = dados?.estado.conversa_ativa?.ultima_atividade_em_ms ?? null;
  useEffect(() => {
    if (!ultimaAtividadeMs || encerrando || perguntando) return;
    const restante = ultimaAtividadeMs + PRAZO_INATIVIDADE_MS - Date.now();
    const atraso = Math.max(1_000, restante);
    const id = window.setTimeout(() => {
      void (async () => {
        setEncerrando(true);
        try {
          const resp = await kanbanChatEncerrarConversa(ticketCaminho, "inatividade");
          if (ticketAtualRef.current === ticketCaminho) {
            setDados(resp);
            const primeiro = resp.estado.conversas_encerradas[0]?.id ?? null;
            if (primeiro) {
              setCardRecemCriado(primeiro);
              window.setTimeout(() => setCardRecemCriado(null), 1_400);
            }
          }
        } catch {
          // Mantém conversa intacta se falhar.
        } finally {
          if (ticketAtualRef.current === ticketCaminho) {
            setEncerrando(false);
          }
        }
      })();
    }, atraso);
    return () => window.clearTimeout(id);
  }, [ultimaAtividadeMs, encerrando, perguntando, ticketCaminho]);

  // AIE-82: ao voltar para o ticket com a IA ainda rodando, acompanha até a resposta ficar salva.
  useEffect(() => {
    if (!perguntando) return;
    const id = window.setInterval(() => {
      void carregar();
    }, INTERVALO_POLL_PERGUNTA_MS);
    return () => window.clearInterval(id);
  }, [perguntando, carregar]);

  // Quando a pergunta termina (evento do backend), recarrega o estado com a resposta.
  const perguntandoAnteriorRef = useRef(perguntando);
  useEffect(() => {
    if (perguntandoAnteriorRef.current && !perguntando) void carregar();
    perguntandoAnteriorRef.current = perguntando;
  }, [perguntando, carregar]);

  // Atualiza status de entrega do hook enquanto houver sugestão pendente na fila.
  const temEntregaPendente = useMemo(() => {
    const msgs = dados?.estado.conversa_ativa?.mensagens ?? [];
    return msgs.some(
      (m) =>
        m.sugestao_agente?.status === "na_fila" ||
        m.sugestao_agente?.status === "sessao_ociosa",
    );
  }, [dados]);

  useEffect(() => {
    if (!temEntregaPendente) return;
    const id = window.setInterval(() => {
      void carregar();
    }, INTERVALO_POLL_INBOX_MS);
    return () => window.clearInterval(id);
  }, [temEntregaPendente, carregar]);

  const alternarAtivo = useCallback(async () => {
    const proximo = !(dados?.estado.ativo ?? false);
    try {
      const resp = await kanbanChatDefinirAtivo(ticketCaminho, proximo);
      setDados(resp);
    } catch (err) {
      avisar(`Não foi possível alternar o Chat IA: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }, [dados?.estado.ativo, ticketCaminho]);

  const alterarMotor = useCallback(
    async (
      motor: MotorChatLateral | null,
      modelo?: string | null,
      esforco?: string | null,
    ) => {
      try {
        const resp = await kanbanChatDefinirMotor(ticketCaminho, motor, modelo, esforco);
        setDados(resp);
      } catch (err) {
        avisar(`Não foi possível alterar o motor: ${mensagemDeErro(err)}`, { tipo: "erro" });
      }
    },
    [ticketCaminho],
  );

  const perguntar = useCallback(
    async (texto: string) => {
      const limpo = texto.trim();
      if (!limpo || perguntando) return false;
      setPerguntaLocal(limpo);
      marcarChatEmAndamento(ticketCaminho, true);
      try {
        const resp = await kanbanChatPerguntar(ticketCaminho, limpo);
        marcarChatEmAndamento(ticketCaminho, false);
        if (ticketAtualRef.current === ticketCaminho) {
          setDados(resp);
        }
        return true;
      } catch (err) {
        const msg = mensagemDeErro(err);
        if (!msg.toLowerCase().includes("cancelada")) {
          avisar(`Chat IA: ${msg}`, { tipo: "erro" });
        }
        // Reconfere no backend: pode haver outra pergunta ainda rodando neste ticket.
        await carregar();
        return false;
      } finally {
        if (ticketAtualRef.current === ticketCaminho) {
          setPerguntaLocal(null);
        }
      }
    },
    [carregar, perguntando, ticketCaminho],
  );

  const cancelar = useCallback(async () => {
    try {
      await kanbanChatCancelar(ticketCaminho);
    } catch {
      // Ignora erro ao cancelar.
    }
  }, [ticketCaminho]);

  const confirmarSugestao = useCallback(
    async (sugestaoId: string) => {
      setConfirmandoId(sugestaoId);
      try {
        const resp = await kanbanChatConfirmarSugestao(ticketCaminho, sugestaoId);
        if (ticketAtualRef.current === ticketCaminho) {
          setDados(resp);
        }
      } catch (err) {
        avisar(`Não foi possível enviar ao agente principal: ${mensagemDeErro(err)}`, {
          tipo: "erro",
        });
      } finally {
        if (ticketAtualRef.current === ticketCaminho) {
          setConfirmandoId(null);
        }
      }
    },
    [ticketCaminho],
  );

  const descartarSugestao = useCallback(
    async (sugestaoId: string) => {
      try {
        const resp = await kanbanChatDescartarSugestao(ticketCaminho, sugestaoId);
        if (ticketAtualRef.current === ticketCaminho) {
          setDados(resp);
        }
      } catch (err) {
        avisar(`Não foi possível descartar sugestão: ${mensagemDeErro(err)}`, { tipo: "erro" });
      }
    },
    [ticketCaminho],
  );

  const encerrarConversa = useCallback(async () => {
    if (encerrando || perguntando) return;
    setEncerrando(true);
    try {
      const resp = await kanbanChatEncerrarConversa(ticketCaminho, "manual");
      if (ticketAtualRef.current === ticketCaminho) {
        setDados(resp);
        const primeiro = resp.estado.conversas_encerradas[0]?.id ?? null;
        if (primeiro) {
          setCardRecemCriado(primeiro);
          window.setTimeout(() => setCardRecemCriado(null), 1_400);
        }
      }
    } catch (err) {
      avisar(`Não foi possível encerrar a conversa: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      if (ticketAtualRef.current === ticketCaminho) {
        setEncerrando(false);
      }
    }
  }, [encerrando, perguntando, ticketCaminho]);

  const alternarCardEncerrado = useCallback((id: string) => {
    setCardsAbertos((atual) => {
      const proximo = new Set(atual);
      if (proximo.has(id)) proximo.delete(id);
      else proximo.add(id);
      return proximo;
    });
  }, []);

  return {
    dados,
    ativo: dados?.estado.ativo ?? false,
    motorEfetivo: dados?.motor_efetivo ?? "claude",
    modeloEfetivo: dados?.modelo_efetivo ?? "haiku",
    esforcoEfetivo: dados?.esforco_efetivo ?? "high",
    motorAutomatico: dados?.motor_automatico ?? true,
    motorEscolhido: dados?.estado.motor_escolhido ?? null,
    conversaAtiva: dados?.estado.conversa_ativa ?? null,
    conversasEncerradas: dados?.estado.conversas_encerradas ?? [],
    perguntando,
    perguntaPendente,
    encerrando,
    confirmandoId,
    cardsAbertos,
    cardRecemCriado,
    alternarAtivo,
    alterarMotor,
    perguntar,
    cancelar,
    confirmarSugestao,
    descartarSugestao,
    encerrarConversa,
    alternarCardEncerrado,
  };
}

interface PropsBarraChat {
  ativo: boolean;
  motorEfetivo: MotorChatLateral;
  modeloEfetivo: string;
  esforcoEfetivo: string;
  motorAutomatico: boolean;
  qtdMensagensAtivas: number;
  encerrando: boolean;
  perguntando: boolean;
  animacoesAtivas?: boolean;
  aoAlternarAtivo: () => void;
  aoAlterarMotor: (
    motor: MotorChatLateral | null,
    modelo?: string | null,
    esforco?: string | null,
  ) => void;
  aoEncerrar: () => void;
}

/** Popover em duas etapas (Agente -> Modelo e Esforço), no mesmo padrão visual do botão Agents. */
function PopoverMotorChat({
  botaoRef,
  motorAtual,
  modeloAtual,
  esforcoAtual,
  motorAutomatico,
  aoAplicar,
  aoFechar,
}: {
  botaoRef: React.RefObject<HTMLButtonElement | null>;
  motorAtual: MotorChatLateral;
  modeloAtual: string;
  esforcoAtual: string;
  motorAutomatico: boolean;
  aoAplicar: (
    motor: MotorChatLateral | null,
    modelo?: string | null,
    esforco?: string | null,
  ) => void;
  aoFechar: () => void;
}) {
  const [etapa, setEtapa] = useState<"agente" | "config">("agente");
  const [motorSel, setMotorSel] = useState<MotorChatLateral>(motorAtual);
  const [modeloSel, setModeloSel] = useState<string>(modeloAtual);
  const [esforcoSel, setEsforcoSel] = useState<string>(esforcoAtual);
  const [coords, setCoords] = useState<{ left: number; top: number }>({
    left: MARGEM_POPOVER_PX,
    top: MARGEM_POPOVER_PX,
  });
  const popRef = useRef<HTMLDivElement>(null);

  const reposicionar = useCallback(() => {
    const btn = botaoRef.current;
    const pop = popRef.current;
    if (!btn) return;
    const rect = btn.getBoundingClientRect();
    let x = rect.right - (pop?.offsetWidth ?? 280);
    let y = rect.bottom + 6;
    if (pop) {
      const maxX = Math.max(MARGEM_POPOVER_PX, window.innerWidth - pop.offsetWidth - MARGEM_POPOVER_PX);
      const maxY = Math.max(MARGEM_POPOVER_PX, window.innerHeight - pop.offsetHeight - MARGEM_POPOVER_PX);
      x = Math.min(Math.max(MARGEM_POPOVER_PX, x), maxX);
      y = Math.min(Math.max(MARGEM_POPOVER_PX, y), maxY);
    }
    setCoords({ left: x, top: y });
  }, [botaoRef]);

  useLayoutEffect(() => {
    reposicionar();
  }, [etapa, motorSel, reposicionar]);

  useEffect(() => {
    function aoClicarFora(e: PointerEvent) {
      const alvo = e.target as Node | null;
      if (!alvo) return;
      if (popRef.current?.contains(alvo)) return;
      if (botaoRef.current?.contains(alvo)) return;
      aoFechar();
    }
    function aoTeclar(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        if (etapa === "config") setEtapa("agente");
        else aoFechar();
      }
    }
    document.addEventListener("pointerdown", aoClicarFora, true);
    document.addEventListener("keydown", aoTeclar, true);
    window.addEventListener("resize", reposicionar);
    return () => {
      document.removeEventListener("pointerdown", aoClicarFora, true);
      document.removeEventListener("keydown", aoTeclar, true);
      window.removeEventListener("resize", reposicionar);
    };
  }, [aoFechar, botaoRef, etapa, reposicionar]);

  function abrirConfigMotor(m: MotorChatLateral) {
    setMotorSel(m);
    const modelos = MODELOS_POR_MOTOR[m];
    const padraoMod = m === "claude" ? "haiku" : "hydrogen";
    const padraoEsf = m === "claude" ? "high" : "medium";
    setModeloSel(
      m === motorAtual && modelos.some((x) => x.id === modeloAtual) ? modeloAtual : padraoMod,
    );
    const esforcos = ESFORCOS_POR_MOTOR[m];
    setEsforcoSel(m === motorAtual && esforcos.includes(esforcoAtual) ? esforcoAtual : padraoEsf);
    setEtapa("config");
  }

  const estilo: CSSProperties = { left: `${coords.left}px`, top: `${coords.top}px` };
  const modelosAtivos = MODELOS_POR_MOTOR[motorSel];
  const esforcosAtivos = ESFORCOS_POR_MOTOR[motorSel];

  return createPortal(
    <div
      ref={popRef}
      className={
        etapa === "config"
          ? "menu-suspenso ai-kanban-agents-pop is-config"
          : "menu-suspenso ai-kanban-agents-pop"
      }
      role="dialog"
      aria-label="Configurar agente do Chat IA"
      style={estilo}
      onClick={(e) => e.stopPropagation()}
    >
      {etapa === "agente" ? (
        <>
          <div className="menu-suspenso-rotulo" role="presentation">
            Agente do Chat IA
          </div>
          <button
            type="button"
            className="menu-suspenso-item ai-kanban-agents-item"
            onClick={() => {
              aoAplicar(null, null, null);
              aoFechar();
            }}
          >
            <span className="menu-suspenso-icone" aria-hidden>
              <Sparkles size={15} strokeWidth={1.75} />
            </span>
            <span className="menu-suspenso-texto">Automático (pelo log)</span>
            {motorAutomatico && <Check size={13} strokeWidth={2.25} aria-hidden />}
          </button>
          <button
            type="button"
            className="menu-suspenso-item ai-kanban-agents-item"
            onClick={() => abrirConfigMotor("claude")}
          >
            <span className="menu-suspenso-icone" aria-hidden>
              <AgentBadge agente="claude" tamanho={16} decorativo />
            </span>
            <span className="menu-suspenso-texto">Claude Code</span>
            <span className="ai-kanban-agents-item-arrow" aria-hidden>
              <ChevronRight size={13} strokeWidth={1.75} />
            </span>
          </button>
          <button
            type="button"
            className="menu-suspenso-item ai-kanban-agents-item"
            onClick={() => abrirConfigMotor("antigravity")}
          >
            <span className="menu-suspenso-icone" aria-hidden>
              <AgentBadge agente="antigravity" tamanho={16} decorativo />
            </span>
            <span className="menu-suspenso-texto">Antigravity</span>
            <span className="ai-kanban-agents-item-arrow" aria-hidden>
              <ChevronRight size={13} strokeWidth={1.75} />
            </span>
          </button>
        </>
      ) : (
        <div className="ai-kanban-agents-config">
          <div className="ai-kanban-agents-pop-head">
            <button
              type="button"
              className="ai-kanban-agents-back"
              aria-label="Voltar para escolha de agente"
              onClick={() => setEtapa("agente")}
            >
              <ArrowLeft size={14} strokeWidth={1.75} />
            </button>
            <div className="ai-kanban-agents-pop-title">
              <AgentBadge agente={motorSel} tamanho={16} decorativo />
              <span>{motorSel === "claude" ? "Claude Code" : "Antigravity"}</span>
            </div>
          </div>

          <div className="ai-kanban-agents-sec">
            <div className="ai-kanban-agents-sec-head">
              <span className="ai-kanban-agents-sec-label">Modelo</span>
              <span className="ai-kanban-agents-sec-val">
                {nomeModeloBonito(motorSel, modeloSel)}
              </span>
            </div>
            <div className="ai-kanban-agents-modelos" role="radiogroup" aria-label="Modelo">
              {modelosAtivos.map((item) => {
                const ativo = item.id === modeloSel;
                return (
                  <button
                    key={item.id}
                    type="button"
                    role="radio"
                    aria-checked={ativo}
                    className={
                      ativo ? "ai-kanban-agents-modelo is-active" : "ai-kanban-agents-modelo"
                    }
                    onClick={() => setModeloSel(item.id)}
                  >
                    <span className="ai-kanban-agents-modelo-topo">
                      <span className="ai-kanban-agents-modelo-nome">{item.nome}</span>
                      {ativo && (
                        <Check
                          size={12}
                          strokeWidth={2.25}
                          className="ai-kanban-agents-modelo-check"
                          aria-hidden
                        />
                      )}
                    </span>
                    <span className="ai-kanban-agents-modelo-resumo">{item.resumo}</span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="ai-kanban-agents-sec">
            <div className="ai-kanban-agents-sec-head">
              <span className="ai-kanban-agents-sec-label">Esforço</span>
              <span className="ai-kanban-agents-sec-val">{esforcoSel}</span>
            </div>
            <div className="ai-kanban-agents-esforcos" role="radiogroup" aria-label="Esforço">
              {esforcosAtivos.map((nivel) => {
                const ativo = nivel === esforcoSel;
                return (
                  <button
                    key={nivel}
                    type="button"
                    role="radio"
                    aria-checked={ativo}
                    className={
                      ativo ? "ai-kanban-agents-esforco is-active" : "ai-kanban-agents-esforco"
                    }
                    onClick={() => setEsforcoSel(nivel)}
                  >
                    {nivel}
                  </button>
                );
              })}
            </div>
          </div>

          <button
            type="button"
            className="ai-kanban-agents-submit"
            onClick={() => {
              aoAplicar(motorSel, modeloSel, esforcoSel);
              aoFechar();
            }}
          >
            <Check size={14} strokeWidth={2} />
            <span>
              Usar {nomeModeloBonito(motorSel, modeloSel)} · {esforcoSel}
            </span>
          </button>
        </div>
      )}
    </div>,
    document.body,
  );
}

/** Barra de controle do modo Chat IA no topo da aba Comentários. */
export function BarraChatLateral({
  ativo,
  motorEfetivo,
  modeloEfetivo,
  esforcoEfetivo,
  motorAutomatico,
  qtdMensagensAtivas,
  encerrando,
  perguntando,
  animacoesAtivas = true,
  aoAlternarAtivo,
  aoAlterarMotor,
  aoEncerrar,
}: PropsBarraChat) {
  const [popoverAberto, setPopoverAberto] = useState(false);
  const btnMotorRef = useRef<HTMLButtonElement>(null);

  return (
    <div
      className={`ai-kanban-chat-bar${ativo ? " is-ativo" : ""}${perguntando ? " is-trabalhando" : ""}${
        !animacoesAtivas ? " is-sem-animacoes" : ""
      }`}
    >
      <div className="ai-kanban-chat-bar-row">
        <button
          type="button"
          role="switch"
          aria-checked={ativo}
          className={`ai-kanban-chat-toggle${ativo ? " is-on" : ""}`}
          onClick={aoAlternarAtivo}
          title="Ativar ou pausar o chat lateral com IA (Alt+I)"
        >
          <span className="ai-kanban-chat-switch-track" aria-hidden>
            <span className="ai-kanban-chat-switch-thumb" />
          </span>
          <Sparkles size={14} strokeWidth={1.75} className="ai-kanban-chat-spark-icon" />
          <span className="ai-kanban-chat-toggle-label">Chat IA</span>
        </button>

        {ativo ? (
          <>
            <button
              ref={btnMotorRef}
              type="button"
              className="ai-kanban-chat-motor-wrap ai-kanban-chat-motor-btn"
              aria-haspopup="dialog"
              aria-expanded={popoverAberto}
              onClick={() => setPopoverAberto((v) => !v)}
            >
              <span
                className={`ai-kanban-chat-motor-dot is-${motorEfetivo}`}
                aria-hidden
              />
              <span className="ai-kanban-chat-motor-label">
                {rotuloMotorCurto(motorEfetivo, modeloEfetivo, esforcoEfetivo)}
              </span>
              {motorAutomatico && <span className="ai-kanban-chat-auto-tag">auto</span>}
              <ChevronDown size={12} strokeWidth={1.75} aria-hidden />
            </button>
            {popoverAberto && (
              <PopoverMotorChat
                botaoRef={btnMotorRef}
                motorAtual={motorEfetivo}
                modeloAtual={modeloEfetivo}
                esforcoAtual={esforcoEfetivo}
                motorAutomatico={motorAutomatico}
                aoAplicar={aoAlterarMotor}
                aoFechar={() => setPopoverAberto(false)}
              />
            )}
          </>
        ) : (
          <span className="ai-kanban-chat-off-hint">Desligado</span>
        )}
      </div>

      {ativo && (qtdMensagensAtivas > 0 || encerrando || perguntando) && (
        <div className="ai-kanban-chat-thread-strip">
          <span className="ai-kanban-chat-thread-meta">
            <span className="ai-kanban-chat-live-dot" aria-hidden />
            {encerrando ? (
              <span>Gerando título e resumo…</span>
            ) : perguntando ? (
              <span>IA respondendo em segundo plano…</span>
            ) : (
              <span>
                Conversa ativa · {qtdMensagensAtivas}{" "}
                {qtdMensagensAtivas === 1 ? "msg" : "msgs"} · 30m
              </span>
            )}
          </span>
          <button
            type="button"
            className="ai-kanban-chat-end-btn"
            disabled={encerrando || perguntando}
            onClick={aoEncerrar}
          >
            {encerrando ? (
              <Loader2 size={12} strokeWidth={1.75} className="ai-kanban-chat-spin" />
            ) : (
              <Archive size={12} strokeWidth={1.75} />
            )}
            <span>Encerrar conversa</span>
          </button>
        </div>
      )}
    </div>
  );
}

function BlocoSugestaoAgente({
  sugestao,
  motor,
  confirmando,
  aoConfirmar,
  aoDescartar,
}: {
  sugestao: SugestaoAgentePrincipal;
  motor: MotorChatLateral;
  confirmando: boolean;
  aoConfirmar: (id: string) => void;
  aoDescartar: (id: string) => void;
}) {
  if (sugestao.status === "descartada") {
    return null;
  }

  if (sugestao.status === "entregue") {
    return (
      <div className="ai-kanban-chat-delivery is-entregue" role="status">
        <CircleCheck size={14} strokeWidth={1.75} />
        <div className="ai-kanban-chat-delivery-text">
          <strong>Entregue ao agente principal</strong>
          <span>
            Recebida via hook
            {sugestao.entregue_em_ms ? ` · ${formatarHoraCurta(sugestao.entregue_em_ms)}` : ""}
          </span>
        </div>
      </div>
    );
  }

  if (sugestao.status === "na_fila" || sugestao.status === "sessao_ociosa") {
    const ociosa = sugestao.status === "sessao_ociosa";
    return (
      <div
        className={`ai-kanban-chat-delivery ${ociosa ? "is-ociosa" : "is-na-fila"}`}
        role="status"
      >
        {ociosa ? (
          <CirclePause size={14} strokeWidth={1.75} />
        ) : (
          <Timer size={14} strokeWidth={1.75} />
        )}
        <div className="ai-kanban-chat-delivery-text">
          <strong>
            {ociosa ? "Pendente · sessão ociosa" : "Na fila · aguardando próxima tool"}
          </strong>
          <span>
            {ociosa
              ? "Será entregue no próximo turno do agente principal"
              : "Será injetada via additionalContext no próximo hook"}
          </span>
        </div>
      </div>
    );
  }

  return (
    <div className={`ai-kanban-chat-suggest is-${motor}`}>
      <div className="ai-kanban-chat-suggest-head">
        <span className="ai-kanban-chat-suggest-title">
          <Send size={12} strokeWidth={1.75} />
          <span>Sugestão para o agente principal</span>
        </span>
        <span className="ai-kanban-chat-suggest-wait">aguardando confirmação</span>
      </div>
      <blockquote className="ai-kanban-chat-suggest-quote">{sugestao.texto}</blockquote>
      <div className="ai-kanban-chat-suggest-actions">
        <button
          type="button"
          className="ai-kanban-chat-confirm-btn"
          disabled={confirmando}
          onClick={() => aoConfirmar(sugestao.id)}
        >
          {confirmando ? (
            <Loader2 size={12} strokeWidth={1.75} className="ai-kanban-chat-spin" />
          ) : (
            <CornerUpRight size={12} strokeWidth={1.75} />
          )}
          <span>Enviar ao agente principal</span>
        </button>
        <button
          type="button"
          className="ai-kanban-chat-discard-btn"
          disabled={confirmando}
          onClick={() => aoDescartar(sugestao.id)}
        >
          Descartar
        </button>
      </div>
    </div>
  );
}

interface PropsConversaAtiva {
  caminhoTicket: string;
  mensagens: MensagemChatLateral[];
  motorEfetivo: MotorChatLateral;
  perguntando: boolean;
  perguntaPendente: string | null;
  confirmandoId: string | null;
  animacoesAtivas?: boolean;
  aoAbrirNota?: (caminhoNota: string, destino?: DestinoNota) => void;
  aoConfirmarSugestao: (id: string) => void;
  aoDescartarSugestao: (id: string) => void;
  aoCancelar: () => void;
}

/** Feed da conversa ativa com IA, incluindo estado pensando e leitura somente-leitura. */
export function ConversaAtivaChatLateral({
  caminhoTicket,
  mensagens,
  motorEfetivo,
  perguntando,
  perguntaPendente,
  confirmandoId,
  animacoesAtivas = true,
  aoAbrirNota,
  aoConfirmarSugestao,
  aoDescartarSugestao,
  aoCancelar,
}: PropsConversaAtiva) {
  if (mensagens.length === 0 && !perguntando) {
    return (
      <div className="ai-kanban-chat-empty">
        <Sparkles size={15} strokeWidth={1.75} />
        <span>
          Pergunte qualquer detalhe sobre este ticket em modo somente-leitura ({rotuloMotorCurto(motorEfetivo)}).
        </span>
      </div>
    );
  }

  return (
    <div
      className={`ai-kanban-chat-thread${!animacoesAtivas ? " is-sem-animacoes" : ""}`}
      aria-live="polite"
    >
      {mensagens.map((m) => {
        if (m.autor === "usuario") {
          return (
            <div key={m.id} className="ai-kanban-chat-row is-user">
              <div className="ai-kanban-chat-bubble is-user">
                <div className="ai-kanban-chat-bubble-body">{m.texto}</div>
                <span className="ai-kanban-chat-bubble-time">
                  Você · {formatarHoraCurta(m.criada_em_ms)}
                </span>
              </div>
            </div>
          );
        }

        const motorMsg = m.motor ?? motorEfetivo;
        return (
          <div key={m.id} className={`ai-kanban-chat-row is-ia is-${motorMsg}`}>
            <div className={`ai-kanban-chat-bubble is-ia is-${motorMsg}`}>
              <div className="ai-kanban-chat-ia-head">
                <span className="ai-kanban-chat-ia-author">
                  <span className={`ai-kanban-chat-ia-avatar is-${motorMsg}`} aria-hidden>
                    <Sparkles size={11} strokeWidth={1.75} />
                  </span>
                  <strong>{rotuloAutorIa(motorMsg)}</strong>
                  <span className="ai-kanban-chat-ro-pill">somente-leitura</span>
                </span>
                {m.duracao_ms ? (
                  <span className="ai-kanban-chat-ia-time">
                    {formatarDuracaoSegundos(m.duracao_ms)}
                  </span>
                ) : null}
              </div>

              <div className="ai-kanban-chat-ia-body markdown-rendered">
                <MarkdownComentario
                  texto={m.texto}
                  caminhoTicket={caminhoTicket}
                  aoAbrirNota={aoAbrirNota}
                />
              </div>

              {m.sugestao_agente && (
                <BlocoSugestaoAgente
                  sugestao={m.sugestao_agente}
                  motor={motorMsg}
                  confirmando={confirmandoId === m.sugestao_agente.id}
                  aoConfirmar={aoConfirmarSugestao}
                  aoDescartar={aoDescartarSugestao}
                />
              )}
            </div>
          </div>
        );
      })}

      {perguntando && (
        <>
          {perguntaPendente && (
            <div className="ai-kanban-chat-row is-user">
              <div className="ai-kanban-chat-bubble is-user">
                <div className="ai-kanban-chat-bubble-body">{perguntaPendente}</div>
                <span className="ai-kanban-chat-bubble-time">Você · agora</span>
              </div>
            </div>
          )}

          <div
            className={`ai-kanban-chat-thinking is-${motorEfetivo}`}
            role="status"
            aria-label="IA analisando pergunta"
          >
            <div className="ai-kanban-chat-thinking-head">
              <span className="ai-kanban-chat-thinking-author">
                <span className={`ai-kanban-chat-halo is-${motorEfetivo}`} aria-hidden>
                  <span className={`ai-kanban-chat-halo-core is-${motorEfetivo}`}>
                    <Sparkles size={11} strokeWidth={1.75} />
                  </span>
                </span>
                <span className="ai-kanban-chat-thinking-labels">
                  <strong>{rotuloAutorIa(motorEfetivo)} está analisando…</strong>
                  <span>Consultando contexto e arquivos em somente-leitura</span>
                </span>
              </span>
              <button
                type="button"
                className="ai-kanban-chat-stop-btn"
                onClick={aoCancelar}
              >
                <Square size={11} strokeWidth={1.75} />
                <span>Parar</span>
              </button>
            </div>

            <div className="ai-kanban-chat-skeleton" aria-hidden>
              <span className="ai-kanban-chat-shimmer is-w100" />
              <span className="ai-kanban-chat-shimmer is-w80" />
              <span className="ai-kanban-chat-shimmer is-w55" />
            </div>
          </div>
        </>
      )}
    </div>
  );
}

/** Lista de conversas encerradas, renderizadas como cards com título, resumo e dropdown. */
export function ListaConversasEncerradas({
  caminhoTicket,
  conversas,
  cardsAbertos,
  cardRecemCriado,
  animacoesAtivas = true,
  aoAbrirNota,
  aoAlternarCard,
}: {
  caminhoTicket: string;
  conversas: ConversaEncerradaChat[];
  cardsAbertos: ReadonlySet<string>;
  cardRecemCriado: string | null;
  animacoesAtivas?: boolean;
  aoAbrirNota?: (caminhoNota: string, destino?: DestinoNota) => void;
  aoAlternarCard: (id: string) => void;
}) {
  if (conversas.length === 0) return null;

  return (
    <div
      className={`ai-kanban-chat-archived-list${!animacoesAtivas ? " is-sem-animacoes" : ""}`}
    >
      {conversas.map((conv) => {
        const aberto = cardsAbertos.has(conv.id);
        const recemCriado = animacoesAtivas && cardRecemCriado === conv.id;
        return (
          <div
            key={conv.id}
            className={`ai-kanban-chat-summary-card${aberto ? " is-aberto" : ""}${
              recemCriado ? " is-recem-criado" : ""
            }`}
          >
            <button
              type="button"
              className="ai-kanban-chat-summary-head"
              aria-expanded={aberto}
              onClick={() => aoAlternarCard(conv.id)}
            >
              <div className="ai-kanban-chat-summary-top">
                <span className="ai-kanban-chat-summary-title">
                  <MessagesSquare
                    size={13}
                    strokeWidth={1.75}
                    className={`ai-kanban-chat-summary-ico is-${conv.motor}`}
                  />
                  <span>{conv.titulo}</span>
                </span>
                <ChevronDown
                  size={14}
                  strokeWidth={1.75}
                  className={`ai-kanban-chat-summary-chev${aberto ? " is-aberto" : ""}`}
                />
              </div>

              <p className="ai-kanban-chat-summary-desc">{conv.resumo}</p>

              <div className="ai-kanban-chat-summary-meta">
                <span className={`ai-kanban-chat-motor-pill is-${conv.motor}`}>
                  <span className={`ai-kanban-chat-motor-dot is-${conv.motor}`} aria-hidden />
                  {conv.motor === "claude" ? "Haiku" : "Hydrogen"}
                </span>
                <span>
                  {conv.mensagens.length} {conv.mensagens.length === 1 ? "msg" : "msgs"}
                  {conv.mensagens_enviadas_agente > 0
                    ? ` · ${conv.mensagens_enviadas_agente} enviada ao agente`
                    : ""}
                </span>
                <span className="ai-kanban-chat-summary-reason">
                  {conv.motivo_encerramento === "inatividade"
                    ? "inatividade (30m)"
                    : formatarHoraCurta(conv.encerrada_em_ms)}
                </span>
              </div>
            </button>

            <div className={`ai-kanban-chat-dropdown${aberto ? " is-aberto" : ""}`}>
              <div className="ai-kanban-chat-dropdown-inner">
                <div className="ai-kanban-chat-dropdown-msgs">
                  {conv.mensagens.map((m) => (
                    <div
                      key={m.id}
                      className={`ai-kanban-chat-dropdown-msg is-${m.autor}${
                        m.motor ? ` is-${m.motor}` : ""
                      }`}
                    >
                      <div className="ai-kanban-chat-dropdown-msg-author">
                        {m.autor === "usuario"
                          ? `Você · ${formatarHoraCurta(m.criada_em_ms)}`
                          : `${rotuloAutorIa(m.motor ?? conv.motor)} · ${formatarHoraCurta(m.criada_em_ms)}`}
                      </div>
                      <div className="ai-kanban-chat-dropdown-msg-body markdown-rendered">
                        <MarkdownComentario
                          texto={m.texto}
                          caminhoTicket={caminhoTicket}
                          aoAbrirNota={aoAbrirNota}
                        />
                      </div>
                      {m.sugestao_agente && m.sugestao_agente.status === "entregue" && (
                        <span className="ai-kanban-chat-dropdown-sent">
                          <Check size={10} strokeWidth={1.75} />
                          Enviada e entregue ao agente principal
                        </span>
                      )}
                    </div>
                  ))}
                </div>
                <div className="ai-kanban-chat-dropdown-foot">
                  <span>
                    {conv.motivo_encerramento === "inatividade"
                      ? "Encerrada por inatividade (30m)"
                      : `Encerrada manualmente · ${formatarHoraCurta(conv.encerrada_em_ms)}`}
                  </span>
                  <button
                    type="button"
                    className="ai-kanban-chat-collapse-btn"
                    onClick={() => aoAlternarCard(conv.id)}
                  >
                    Recolher conversa
                  </button>
                </div>
              </div>
            </div>
          </div>
        );
      })}
    </div>
  );
}
