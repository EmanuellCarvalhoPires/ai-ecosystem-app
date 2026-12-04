import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { ArrowLeft, Check, ChevronRight, Info, Send } from "lucide-react";
import { mensagemDeErro } from "../../api";
import { AgentBadge } from "../../componentes/AgentBadge";
import { avisar } from "../comum/avisos";
import {
  ESFORCOS_AGENTE,
  ESFORCO_AGENTE_PADRAO,
  MODELOS_AGENTE,
  MODELO_AGENTE_PADRAO,
  PROVEDORES_AGENTES,
  montarAvisoDisparoAgente,
  montarUriAgente,
  rotuloModeloAgente,
  type IdEsforcoAgente,
  type IdModeloAgente,
  type ProvedorAgente,
} from "./agentesKanban";
import { kanbanAbrirUriAgente, kanbanPastaCofre } from "./apiKanban";

type EtapaPopoverAgentes = "agente" | "config";

/** Motivo pelo qual o popover pede para fechar. */
export type MotivoFechamentoAgentes = "escape" | "fora" | "voltar" | "enviado";

export interface PropsPopoverAgentes {
  /** Ponto da janela (px) onde o canto superior esquerdo do popover quer ficar; lido a cada reposicionamento. */
  obterAncora: () => { x: number; y: number };
  /** Elemento que abriu o popover: cliques nele não contam como "fora". */
  ignorarCliqueEm?: RefObject<HTMLElement | null>;
  /** Monta o texto no envio; pode ser assíncrono para ler os textos personalizados das Configurações. */
  obterPrompt: () => string | Promise<string>;
  modeloInicial?: IdModeloAgente | null;
  esforcoInicial?: IdEsforcoAgente | null;
  /** Nome acessível do diálogo na etapa de escolha do agente. */
  rotuloAcessivel: string;
  aoFechar: (motivo: MotivoFechamentoAgentes) => void;
  /** Chamado após o disparo bem-sucedido do agente. */
  aoDisparar?: (agenteId: string) => void;
  /** Avisa qual provedor está escolhido (null ao voltar para a lista de agentes). */
  aoMudarProvedor?: (provedor: ProvedorAgente | null) => void;
  /** Avisa quando o envio começa (true) ou termina (false). */
  aoMudarOcupado?: (ocupado: boolean) => void;
}

const MARGEM_BORDA_PX = 8;

/**
 * Popover "Agents" em duas etapas: 1) escolha do provedor; 2) seleção explícita de modelo e esforço
 * antes de enviar. Usado pelo botão "Agents" do Kanban e pelo menu de botão direito dos logs.
 */
export function PopoverAgentes({
  obterAncora,
  ignorarCliqueEm,
  obterPrompt,
  modeloInicial,
  esforcoInicial,
  rotuloAcessivel,
  aoFechar,
  aoDisparar,
  aoMudarProvedor,
  aoMudarOcupado,
}: PropsPopoverAgentes) {
  const [etapa, setEtapa] = useState<EtapaPopoverAgentes>("agente");
  const [provedorSelecionado, setProvedorSelecionado] = useState<ProvedorAgente | null>(null);
  const [modelo, setModelo] = useState<IdModeloAgente>(modeloInicial ?? MODELO_AGENTE_PADRAO);
  const [esforco, setEsforco] = useState<IdEsforcoAgente>(esforcoInicial ?? ESFORCO_AGENTE_PADRAO);
  const [disparando, setDisparando] = useState(false);
  const [coords, setCoords] = useState<{ left: number; top: number }>({
    left: MARGEM_BORDA_PX,
    top: MARGEM_BORDA_PX,
  });

  const popoverRef = useRef<HTMLDivElement>(null);

  const escolherProvedor = useCallback(
    (provedor: ProvedorAgente | null) => {
      setProvedorSelecionado(provedor);
      setEtapa(provedor === null ? "agente" : "config");
      aoMudarProvedor?.(provedor);
    },
    [aoMudarProvedor],
  );

  const calcularPosicao = useCallback(() => {
    const pop = popoverRef.current;
    const ancora = obterAncora();
    let x = ancora.x;
    let y = ancora.y;

    if (pop) {
      const largura = pop.offsetWidth;
      const altura = pop.offsetHeight;
      const maxX = Math.max(MARGEM_BORDA_PX, window.innerWidth - largura - MARGEM_BORDA_PX);
      const maxY = Math.max(MARGEM_BORDA_PX, window.innerHeight - altura - MARGEM_BORDA_PX);
      x = Math.min(Math.max(MARGEM_BORDA_PX, x), maxX);
      y = Math.min(Math.max(MARGEM_BORDA_PX, y), maxY);
    }

    setCoords({ left: x, top: y });
  }, [obterAncora]);

  useLayoutEffect(() => {
    calcularPosicao();
  }, [etapa, provedorSelecionado, calcularPosicao]);

  useEffect(() => {
    const pop = popoverRef.current;
    if (pop) {
      const alvoFoco =
        etapa === "config"
          ? pop.querySelector<HTMLButtonElement>("[aria-checked='true']:not(:disabled)") ??
            pop.querySelector<HTMLButtonElement>("button:not(:disabled)")
          : pop.querySelector<HTMLButtonElement>("button.ai-kanban-agents-item:not(:disabled)");
      (alvoFoco ?? pop).focus();
    }

    function aoClicarFora(e: PointerEvent) {
      const alvo = e.target as Node | null;
      if (!alvo) return;
      if (popoverRef.current?.contains(alvo)) return;
      if (ignorarCliqueEm?.current?.contains(alvo)) return;
      if (!disparando) {
        aoFechar("fora");
      }
    }

    function aoTeclarDocumento(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        if (disparando) return;
        aoFechar("escape");
      }
    }

    function aoRedimensionar() {
      calcularPosicao();
    }

    document.addEventListener("pointerdown", aoClicarFora, true);
    document.addEventListener("keydown", aoTeclarDocumento, true);
    window.addEventListener("resize", aoRedimensionar);
    return () => {
      document.removeEventListener("pointerdown", aoClicarFora, true);
      document.removeEventListener("keydown", aoTeclarDocumento, true);
      window.removeEventListener("resize", aoRedimensionar);
    };
  }, [etapa, disparando, aoFechar, calcularPosicao, ignorarCliqueEm]);

  async function executarAgente() {
    if (disparando || !provedorSelecionado) return;
    setDisparando(true);
    aoMudarOcupado?.(true);
    const config = { modelo, esforco };
    try {
      const prompt = await obterPrompt();
      const pastaCofre = await kanbanPastaCofre();
      const uri = montarUriAgente(provedorSelecionado.id, prompt, pastaCofre, config);
      await kanbanAbrirUriAgente(uri);
      aoDisparar?.(provedorSelecionado.id);
      avisar(montarAvisoDisparoAgente(provedorSelecionado.nome, config), {
        duracaoMs: 6500,
      });
      aoFechar("enviado");
    } catch (err) {
      avisar(`Não foi possível abrir o agente: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setDisparando(false);
      aoMudarOcupado?.(false);
    }
  }

  function navegarGrupoRadio<T extends string>(
    e: ReactKeyboardEvent<HTMLDivElement>,
    opcoes: readonly T[],
    atual: T,
    definir: (novo: T) => void,
  ) {
    if (
      e.key !== "ArrowRight" &&
      e.key !== "ArrowDown" &&
      e.key !== "ArrowLeft" &&
      e.key !== "ArrowUp"
    ) {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    const idx = opcoes.indexOf(atual);
    const delta = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : -1;
    const proximo = opcoes[(idx + delta + opcoes.length) % opcoes.length];
    if (proximo) {
      definir(proximo);
      const botoes = Array.from(
        e.currentTarget.querySelectorAll<HTMLButtonElement>("button[role='radio']"),
      );
      const novoIdx = opcoes.indexOf(proximo);
      botoes[novoIdx]?.focus();
    }
  }

  const nomeModeloAtual = rotuloModeloAgente(modelo);

  const estiloPopover: CSSProperties = {
    left: `${coords.left}px`,
    top: `${coords.top}px`,
  };

  return createPortal(
    <div
      ref={popoverRef}
      className={
        etapa === "config"
          ? "menu-suspenso ai-kanban-agents-pop is-config"
          : "menu-suspenso ai-kanban-agents-pop"
      }
      role="dialog"
      aria-label={
        etapa === "config" && provedorSelecionado
          ? `Configurar envio para ${provedorSelecionado.nome}`
          : rotuloAcessivel
      }
      tabIndex={-1}
      style={estiloPopover}
      onClick={(e) => e.stopPropagation()}
    >
      {etapa === "agente" ? (
        <>
          <div className="menu-suspenso-rotulo" role="presentation">
            Enviar demanda para
          </div>
          {PROVEDORES_AGENTES.map((provedor) => (
            <button
              key={provedor.id}
              type="button"
              className="menu-suspenso-item ai-kanban-agents-item"
              disabled={!provedor.disponivel || disparando}
              onClick={() => escolherProvedor(provedor)}
            >
              <span className="menu-suspenso-icone" aria-hidden>
                <AgentBadge agente={provedor.id} tamanho={16} decorativo />
              </span>
              <span className="menu-suspenso-texto">{provedor.nome}</span>
              <span className="ai-kanban-agents-item-arrow" aria-hidden>
                <ChevronRight size={13} strokeWidth={1.75} />
              </span>
            </button>
          ))}
        </>
      ) : (
        <div className="ai-kanban-agents-config">
          <div className="ai-kanban-agents-pop-head">
            <button
              type="button"
              className="ai-kanban-agents-back"
              aria-label="Voltar para escolha de agente"
              title="Voltar para agentes"
              disabled={disparando}
              onClick={() => escolherProvedor(null)}
            >
              <ArrowLeft size={14} strokeWidth={1.75} />
            </button>
            <div className="ai-kanban-agents-pop-title">
              <AgentBadge
                agente={provedorSelecionado?.id ?? "claude"}
                tamanho={16}
                decorativo
              />
              <span>{provedorSelecionado?.nome ?? "Claude Code Desktop"}</span>
            </div>
          </div>

          <div className="ai-kanban-agents-sec">
            <div className="ai-kanban-agents-sec-head">
              <span className="ai-kanban-agents-sec-label">Modelo</span>
              <span className="ai-kanban-agents-sec-val">{nomeModeloAtual}</span>
            </div>
            <div
              className="ai-kanban-agents-modelos"
              role="radiogroup"
              aria-label="Modelo"
              onKeyDown={(e) =>
                navegarGrupoRadio(
                  e,
                  MODELOS_AGENTE.map((m) => m.id),
                  modelo,
                  setModelo,
                )
              }
            >
              {MODELOS_AGENTE.map((item) => {
                const ativo = item.id === modelo;
                return (
                  <button
                    key={item.id}
                    type="button"
                    role="radio"
                    aria-checked={ativo}
                    className={
                      ativo ? "ai-kanban-agents-modelo is-active" : "ai-kanban-agents-modelo"
                    }
                    disabled={disparando}
                    onClick={() => setModelo(item.id)}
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
              <span className="ai-kanban-agents-sec-val">{esforco}</span>
            </div>
            <div
              className="ai-kanban-agents-esforcos"
              role="radiogroup"
              aria-label="Esforço"
              onKeyDown={(e) =>
                navegarGrupoRadio(
                  e,
                  ESFORCOS_AGENTE.map((esf) => esf.id),
                  esforco,
                  setEsforco,
                )
              }
            >
              {ESFORCOS_AGENTE.map((item) => {
                const ativo = item.id === esforco;
                return (
                  <button
                    key={item.id}
                    type="button"
                    role="radio"
                    aria-checked={ativo}
                    className={
                      ativo ? "ai-kanban-agents-esforco is-active" : "ai-kanban-agents-esforco"
                    }
                    disabled={disparando}
                    onClick={() => setEsforco(item.id)}
                  >
                    {item.rotulo}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="ai-kanban-agents-nota">
            <Info size={13} strokeWidth={1.75} className="ai-kanban-agents-nota-icon" aria-hidden />
            <span>
              Ao abrir o Desktop, confirme{" "}
              <strong>
                {nomeModeloAtual} · {esforco}
              </strong>{" "}
              na tela antes de iniciar.
            </span>
          </div>

          <div className="ai-kanban-agents-pop-foot">
            <button
              type="button"
              className="ai-kanban-agents-enviar"
              disabled={disparando}
              onClick={() => {
                void executarAgente();
              }}
            >
              <Send size={13} strokeWidth={1.75} aria-hidden />
              <span>{disparando ? "Abrindo agente..." : "Enviar demanda"}</span>
            </button>
          </div>
        </div>
      )}
    </div>,
    document.body,
  );
}
