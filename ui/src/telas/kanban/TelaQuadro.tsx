import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import {
  aoMudarConfigAnimacoes,
  aoReceberEventoToolMcp,
  lerConfigAnimacoes,
  mensagemDeErro,
  type ConfigAnimacoes,
  type EventoToolMcp,
} from "../../api";
import type { DestinoNota } from "../../editor/registroEditores";
import type { Situacao } from "../../editor/salvamento";
import { destacarElemento, rolarAteElemento } from "../../interfaceIa/destaque";
import {
  assinarPedidoKanban,
  consumirPedidoKanban,
  lerPedidoKanban,
  pedidoEhDoQuadro,
} from "../../interfaceIa/pedidoKanban";
import { aoMudarCofre, type MudancaCofre } from "../../navegacao/apiNavegacao";
import { avisar } from "../comum/avisos";
import { historicoApp } from "../../historico/historicoAcoes";
import { contextoDoQuadro } from "./acoesKanban";
import { kanbanConfig, kanbanQuadro, type ConfigKanbanTela, type Quadro } from "./apiKanban";
import { VisaoBoard } from "./board/VisaoBoard";
import { ProvedorKanban, type ValorContextoKanban } from "./ContextoKanban";
import { mesclarQuadro } from "./kanban";
import {
  eventoPertenceAoQuadro,
  localizarCardDoEvento,
  modoAnimacaoParaTool,
  nomeExibicaoAgente,
  type EstadoColunaAgente,
} from "./identidadeAgente";
import { resumoDaImportacao, type ResultadoImportacaoJira } from "./jira/jira";
import { ModalImportarJira } from "./jira/ModalImportarJira";
import { normalizarCaminho } from "./quadrosConhecidos";
import { ModalTicket } from "./ticket/ModalTicket";
import { useTratativasIa } from "./useTratativasIa";

/** Atraso para agrupar eventos próximos do cofre antes de recarregar o quadro. */
const ATRASO_RECARGA_MS = 300;
const TIMEOUT_COLUNA_MCP_MS = 18_000;
const TIMEOUT_COLUNA_BOTAO_MS = 45_000;

const CONFIG_ANIMACOES_INICIAL: ConfigAnimacoes = {
  global: true,
  kanban: true,
  busca: true,
  notas: true,
  tool_kanban: true,
  api: true,
  scripts: true,
  outras_tools: true,
};

export interface PropsTelaQuadro {
  caminho: string;
  ativo: boolean;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoAbrirNotaNoEditor: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoMudarSituacao: (caminho: string, situacao: Situacao) => void;
}

/** Indica se uma mudança do cofre afeta o arquivo do quadro ou algum de seus tickets. */
function mudancaAfetaQuadro(mudanca: MudancaCofre, caminhoQuadro: string, quadro: Quadro | null): boolean {
  if (mudanca.tudo) return true;
  if (mudanca.caminhos.length === 0) return false;

  const alvos = new Set<string>([normalizarCaminho(caminhoQuadro)]);
  if (quadro !== null) {
    for (const coluna of quadro.columns) {
      for (const card of coluna.cards) {
        const nota = card.ticketData?.filePath ?? card.notePath;
        if (nota) alvos.add(normalizarCaminho(nota));
      }
    }
    for (const card of quadro.archived) {
      const nota = card.ticketData?.filePath ?? card.notePath;
      if (nota) alvos.add(normalizarCaminho(nota));
    }
  }

  return mudanca.caminhos.some((c) => alvos.has(normalizarCaminho(c)));
}

/** Tela de uma aba de quadro Kanban (`quadro:<caminho>`). */
export function TelaQuadro({ caminho, ativo, aoAbrirNota, aoAbrirNotaNoEditor }: PropsTelaQuadro) {
  const [quadro, setQuadro] = useState<Quadro | null>(null);
  const [config, setConfig] = useState<ConfigKanbanTela | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [ticketAberto, setTicketAberto] = useState<string | null>(null);
  const [colunaImportarJira, setColunaImportarJira] = useState<string | null>(null);
  const [configAnimacoes, setConfigAnimacoes] = useState<ConfigAnimacoes>(CONFIG_ANIMACOES_INICIAL);
  const [colunaAgenteAtiva, setColunaAgenteAtiva] = useState<EstadoColunaAgente | null>(null);

  const montadoRef = useRef(true);
  const ativoRef = useRef(ativo);
  ativoRef.current = ativo;
  const pedidoRef = useRef(0);
  const quadroRef = useRef<Quadro | null>(null);
  quadroRef.current = quadro;
  const raizRef = useRef<HTMLDivElement>(null);
  const abridorCampoRef = useRef<((nome: string) => void) | null>(null);
  const rolarParaFimRef = useRef<((coluna: string) => void) | null>(null);
  const timerColunaRef = useRef<number | undefined>(undefined);

  const animacoesKanbanAtivas = configAnimacoes.global && configAnimacoes.kanban;
  const animacoesAtivasRef = useRef(animacoesKanbanAtivas);
  animacoesAtivasRef.current = animacoesKanbanAtivas;

  // AIE-48: o realce do card dura enquanto o log vinculado ao ticket estiver ativo.
  const logsDoCard = useCallback((cardId: string): string[] => {
    for (const col of quadroRef.current?.columns ?? []) {
      const card = col.cards.find((c) => c.id === cardId);
      if (card) {
        return (card.ticketData?.logs ?? []).map((l) => l.path ?? l.link).filter(Boolean);
      }
    }
    return [];
  }, []);
  const {
    estados: cardsAgenteAtivo,
    registrar: registrarTratativa,
    limpar: limparTratativas,
  } = useTratativasIa({ habilitado: ativo && animacoesKanbanAtivas, logsDoCard });

  const limparTimersAnimacao = useCallback(() => {
    window.clearTimeout(timerColunaRef.current);
    setColunaAgenteAtiva(null);
    limparTratativas();
  }, [limparTratativas]);

  const ativarColunaAgente = useCallback((coluna: string, agente: string, timeoutMs: number) => {
    if (!ativoRef.current || !animacoesAtivasRef.current) return;
    window.clearTimeout(timerColunaRef.current);
    setColunaAgenteAtiva({
      coluna,
      agente,
      rotulo: `${nomeExibicaoAgente(agente)} executando demandas`,
    });
    timerColunaRef.current = window.setTimeout(() => {
      setColunaAgenteAtiva(null);
    }, timeoutMs);
  }, []);

  useEffect(() => {
    if (!ativo || !animacoesKanbanAtivas) {
      limparTimersAnimacao();
    }
  }, [ativo, animacoesKanbanAtivas, limparTimersAnimacao]);

  const recarregar = useCallback(async () => {
    const pedido = ++pedidoRef.current;
    setErro(null);
    try {
      const [novoQuadro, novaConfig] = await Promise.all([kanbanQuadro(caminho), kanbanConfig()]);
      if (!montadoRef.current || pedido !== pedidoRef.current) return;
      setQuadro((atual) => (atual ? mesclarQuadro(atual, novoQuadro) : novoQuadro));
      setConfig(novaConfig);
    } catch (e) {
      if (!montadoRef.current || pedido !== pedidoRef.current) return;
      setErro(mensagemDeErro(e));
    }
  }, [caminho]);

  useEffect(() => {
    let ativoCfg = true;
    const removers: Array<() => void> = [];

    lerConfigAnimacoes()
      .then((cfg) => {
        if (ativoCfg) setConfigAnimacoes(cfg);
      })
      .catch(() => undefined);

    aoMudarConfigAnimacoes((cfg) => {
      if (ativoCfg) setConfigAnimacoes(cfg);
    })
      .then((un) => {
        if (ativoCfg) removers.push(un);
        else un();
      })
      .catch(() => undefined);

    aoReceberEventoToolMcp((evento: EventoToolMcp) => {
      if (!ativoCfg || !ativoRef.current || !animacoesAtivasRef.current) return;
      const quadroAtual = quadroRef.current;
      if (!eventoPertenceAoQuadro(evento, caminho, quadroAtual)) return;

      if (evento.tool === "kanban_get_column" && evento.coluna) {
        ativarColunaAgente(evento.coluna, evento.agente || evento.agenteId, TIMEOUT_COLUNA_MCP_MS);
        return;
      }

      const modo = modoAnimacaoParaTool(evento.tool);
      const encontrado = localizarCardDoEvento(evento, quadroAtual);
      const agenteNome = evento.agente || evento.agenteId;

      if (encontrado) {
        registrarTratativa(encontrado.cardId, {
          tool: evento.tool,
          fase: evento.fase,
          agente: agenteNome,
          modo,
        });
      }

      if (evento.fase === "inicio") {
        if (encontrado && modo) {
          setColunaAgenteAtiva((colAtual) => {
            if (
              colAtual &&
              colAtual.coluna.trim().toLowerCase() === encontrado.coluna.trim().toLowerCase()
            ) {
              ativarColunaAgente(colAtual.coluna, agenteNome, TIMEOUT_COLUNA_MCP_MS);
            }
            return colAtual;
          });
        }
        return;
      }

      if (modo && modo !== "destaque") {
        void recarregar();
      }
    })
      .then((un) => {
        if (ativoCfg) removers.push(un);
        else un();
      })
      .catch(() => undefined);

    return () => {
      ativoCfg = false;
      for (const un of removers) un();
      limparTimersAnimacao();
    };
  }, [caminho, recarregar, ativarColunaAgente, registrarTratativa, limparTimersAnimacao]);

  useEffect(() => {
    montadoRef.current = true;
    setTicketAberto(null);
    setColunaImportarJira(null);
    void recarregar();
    return () => {
      montadoRef.current = false;
    };
  }, [recarregar]);

  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;
    let espera: number | undefined;

    function agendar() {
      window.clearTimeout(espera);
      espera = window.setTimeout(() => {
        if (ativo) void recarregar();
      }, ATRASO_RECARGA_MS);
    }

    aoMudarCofre((mudanca) => {
      if (!ativo) return;
      if (mudancaAfetaQuadro(mudanca, caminho, quadroRef.current)) {
        agendar();
      }
    })
      .then((p) => {
        if (ativo) parar = p;
        else p();
      })
      .catch(() => undefined);

    return () => {
      ativo = false;
      window.clearTimeout(espera);
      parar?.();
    };
  }, [caminho, recarregar]);

  const aplicarQuadro = useCallback((novo: Quadro) => {
    setQuadro((atual) => (atual ? mesclarQuadro(atual, novo) : novo));
  }, []);

  // Histórico de ações (Ctrl+Z): só o quadro da aba visível responde ao atalho, e o
  // quadro é relido depois de cada desfazer ou refazer.
  useEffect(() => {
    const contexto = contextoDoQuadro(caminho);
    if (ativo) historicoApp.ativarContexto(contexto);
    return () => historicoApp.desativarContexto(contexto);
  }, [caminho, ativo]);

  useEffect(() => {
    const contexto = contextoDoQuadro(caminho);
    return historicoApp.inscrever((resultado) => {
      if (resultado.contexto === contexto) void recarregar();
    });
  }, [caminho, recarregar]);

  const abrirTicket = useCallback((caminhoTicket: string) => {
    setTicketAberto(caminhoTicket);
  }, []);

  const fecharTicket = useCallback(() => {
    setTicketAberto(null);
  }, []);

  // AIE-72: a IA pediu para abrir um ticket ou mostrar uma coluna deste quadro. O pedido espera o
  // quadro carregar e a aba ficar ativa; depois de atendido, é consumido (reabrir a aba não repete).
  const pedidoIa = useSyncExternalStore(assinarPedidoKanban, lerPedidoKanban);
  useEffect(() => {
    if (!pedidoEhDoQuadro(pedidoIa, caminho) || !ativo || quadro === null) return;
    consumirPedidoKanban(pedidoIa.n);
    if (pedidoIa.ticket !== null) setTicketAberto(pedidoIa.ticket);
    if (pedidoIa.coluna !== null) {
      const alvo = pedidoIa.coluna.trim().toLowerCase();
      const coluna = Array.from(
        raizRef.current?.querySelectorAll<HTMLElement>(".ai-kanban-column[data-column-name]") ?? [],
      ).find((el) => (el.dataset.columnName ?? "").trim().toLowerCase() === alvo);
      if (coluna !== undefined) {
        rolarAteElemento(coluna, "horizontal");
        destacarElemento(coluna, false);
      }
    }
  }, [pedidoIa, caminho, ativo, quadro]);

  const abrirCampo = useCallback((nome: string) => {
    abridorCampoRef.current?.(nome);
  }, []);

  const registrarAbrirCampo = useCallback((fn: ((nome: string) => void) | null) => {
    abridorCampoRef.current = fn;
  }, []);

  const registrarRolarParaFim = useCallback((fn: ((coluna: string) => void) | null) => {
    rolarParaFimRef.current = fn;
  }, []);

  const abrirImportarJira = useCallback(
    (coluna: string) => {
      if (!config?.editavel) return;
      setColunaImportarJira(coluna);
    },
    [config?.editavel],
  );

  const aoAposImportarJira = useCallback(
    async (coluna: string, resultado: ResultadoImportacaoJira) => {
      if (resultado.created.length > 0) {
        rolarParaFimRef.current?.(coluna);
      }
      await recarregar();
      const resumo = resumoDaImportacao(resultado);
      if (resumo.mensagem) {
        avisar(resumo.mensagem, { tipo: resumo.tipo });
      }
      if (resumo.abrirTicketCaminho) {
        abrirTicket(resumo.abrirTicketCaminho);
      }
    },
    [recarregar, abrirTicket],
  );

  const aoAcionarAgenteColuna = useCallback(
    (coluna: string, agente: string) => {
      ativarColunaAgente(coluna, agente, TIMEOUT_COLUNA_BOTAO_MS);
    },
    [ativarColunaAgente],
  );

  const valorContexto = useMemo<ValorContextoKanban | null>(() => {
    if (quadro === null || config === null) return null;
    return {
      quadro,
      config,
      editavel: config.editavel,
      caminho,
      aplicarQuadro,
      recarregar,
      abrirTicket,
      fecharTicket,
      ticketAberto,
      abrirCampo,
      abrirImportarJira,
      aoAbrirNota,
      aoAbrirNotaNoEditor,
      animacoesKanbanAtivas,
      colunaAgenteAtiva,
      cardsAgenteAtivo,
      aoAcionarAgenteColuna,
    };
  }, [
    quadro,
    config,
    caminho,
    aplicarQuadro,
    recarregar,
    abrirTicket,
    fecharTicket,
    ticketAberto,
    abrirCampo,
    abrirImportarJira,
    aoAbrirNota,
    aoAbrirNotaNoEditor,
    animacoesKanbanAtivas,
    colunaAgenteAtiva,
    cardsAgenteAtivo,
    aoAcionarAgenteColuna,
  ]);

  if (erro !== null && quadro === null) {
    return (
      <div className="ai-kanban-raiz">
        <div className="ai-kanban-error" role="alert">
          <div className="ai-kanban-error-title">Erro ao carregar o quadro Kanban</div>
          <p>{erro}</p>
          <button type="button" className="botao" onClick={() => void recarregar()}>
            Tentar de novo
          </button>
        </div>
      </div>
    );
  }

  if (valorContexto === null) {
    return (
      <div className="ai-kanban-raiz">
        <div className="ai-kanban-carregando">
          <p className="legenda">Carregando quadro...</p>
        </div>
      </div>
    );
  }

  return (
    <ProvedorKanban valor={valorContexto}>
      <div className="ai-kanban-raiz" ref={raizRef}>
        <VisaoBoard aoRegistrarRolarParaFim={registrarRolarParaFim} />
        {ticketAberto !== null && (
          <ModalTicket aoRegistrarAbrirCampo={registrarAbrirCampo} />
        )}
        {colunaImportarJira !== null && (
          <ModalImportarJira
            coluna={colunaImportarJira}
            aoImportado={(resultado) => aoAposImportarJira(colunaImportarJira, resultado)}
            aoFechar={() => setColunaImportarJira(null)}
          />
        )}
      </div>
    </ProvedorKanban>
  );
}
