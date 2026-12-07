import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { emit } from "@tauri-apps/api/event";
import {
  Activity,
  AlertCircle,
  AlertTriangle,
  ArrowUp,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Copy,
  KeyRound,
  Pause,
  Play,
  RefreshCw,
  Search,
  SearchX,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import {
  EVENTO_NAVEGAR,
  limparChamadasInspector,
  listarChamadas,
  mensagemDeErro,
  resumoUso,
  type ChamadaRegistrada,
  type FiltroChamadas,
  type ResumoUso,
} from "../api";
import { confirmar } from "../componentes/DialogoConfirmacao";
import { ScreenHeader } from "../componentes/ScreenHeader";
import "../estilos/inspector.css";
import {
  formatarBytes,
  formatarInteiro,
  formatarMomento,
  formatarTokens,
  resumirSessao,
  rotuloDestino,
} from "../formatos";
import { navegarPorSetas } from "./comum/navegacaoLista";

const LIMITE = 200;
const INTERVALO_MS = 3000;
const DEBOUNCE_BUSCA_MS = 250;
const ITENS_POR_PAGINA = 20;
const LIMIAR_SCROLL_TOPO = 24;

export type StatusChamada = "ok" | "erro" | "bloqueado";
export type FiltroStatusInspector = "todos" | StatusChamada;
export type PeriodoInspector = "todos" | "1h" | "24h" | "7d";

export interface ContagemStatusInspector {
  todos: number;
  ok: number;
  erro: number;
  bloqueado: number;
}

export interface EntradaArgumentoInspector {
  chave: string;
  valor: string;
  mascarado: boolean;
}

export interface ArgumentosMascaradosInspector {
  entradas: EntradaArgumentoInspector[] | null;
  texto: string;
}

export interface ResultadoCombinacaoChamadas {
  chamadas: ChamadaRegistrada[];
  pendentes: ChamadaRegistrada[];
}

const PADRAO_CHAVE_SENSIVEL =
  /(token|secret|segredo|password|senha|auth|authorization|api[-_]?key|cookie|credential|credencial|bearer|basic|private[-_]?key)/i;
const PADRAO_PLACEHOLDER_SEGREDO = /\{\{(secret|basic|bearer|mascarado):[^}]+\}\}/i;
const PADRAO_SEGREDO_TEXTO =
  /(Bearer\s+[A-Za-z0-9._~+/=-]{6,}|Basic\s+[A-Za-z0-9+/=]{6,}|sk-[A-Za-z0-9_-]{8,}|gh[pousr]_[A-Za-z0-9]{10,}|ATATT[A-Za-z0-9_-]{10,})/g;

/** Classifica o status operacional de uma chamada registrada. */
export function classificarStatusChamada(
  chamada: Pick<ChamadaRegistrada, "destino" | "erro">,
): StatusChamada {
  if (chamada.destino === "politica") return "bloqueado";
  if (chamada.erro && chamada.erro.trim().length > 0) return "erro";
  return "ok";
}

/** Rótulo amigável do status da chamada. */
export function rotuloStatusChamada(status: StatusChamada): string {
  if (status === "erro") return "Erro";
  if (status === "bloqueado") return "Bloqueado";
  return "OK";
}

/** Infere o módulo de origem a partir do nome da tool. */
export function inferirModuloTool(tool: string): string {
  const nome = tool.toLowerCase();
  if (
    nome === "search_notes" ||
    nome === "get_section" ||
    nome === "find" ||
    nome === "search" ||
    nome === "list_files" ||
    nome === "list_folders" ||
    nome === "read_table" ||
    nome.startsWith("vault_")
  ) {
    return "Vault Search";
  }
  if (
    nome === "http_request" ||
    nome.startsWith("jira_") ||
    nome.startsWith("bitbucket_") ||
    nome.startsWith("confluence_") ||
    nome.includes("secret") ||
    nome.startsWith("env_")
  ) {
    return "Environment Keys";
  }
  if (nome.startsWith("git_")) return "AI Git Tools";
  if (nome.startsWith("kanban_")) return "Kanban";
  if (
    nome.startsWith("ecosystem_run_script") ||
    nome.startsWith("ecosystem_list_scripts") ||
    nome.startsWith("run_ai_script") ||
    nome.startsWith("script_")
  ) {
    return "AI Scripts";
  }
  if (nome.includes("template")) return "AI Templates";
  if (nome.startsWith("code_")) return "Graphify";
  if (nome.startsWith("tools_") || nome.startsWith("ecosystem_")) return "Núcleo MCP";
  if (nome.startsWith("app_")) return "App";
  return "MCP";
}

/** Conta chamadas por status (Todos / OK / Erro / Bloqueado). */
export function contarPorStatus(
  chamadas: readonly Pick<ChamadaRegistrada, "destino" | "erro">[],
): ContagemStatusInspector {
  const contagem: ContagemStatusInspector = {
    todos: chamadas.length,
    ok: 0,
    erro: 0,
    bloqueado: 0,
  };
  for (const c of chamadas) {
    contagem[classificarStatusChamada(c)] += 1;
  }
  return contagem;
}

const JANELA_PERIODO_MS: Record<Exclude<PeriodoInspector, "todos">, number> = {
  "1h": 60 * 60 * 1000,
  "24h": 24 * 60 * 60 * 1000,
  "7d": 7 * 24 * 60 * 60 * 1000,
};

/** Aplica filtros locais de status e período sobre as chamadas já carregadas. */
export function filtrarChamadasInspector<
  T extends Pick<ChamadaRegistrada, "momento" | "destino" | "erro">,
>(
  chamadas: readonly T[],
  opcoes: {
    status: FiltroStatusInspector;
    periodo: PeriodoInspector;
    agoraMs?: number;
  },
): T[] {
  const agora = opcoes.agoraMs ?? Date.now();
  const limiteTempo =
    opcoes.periodo === "todos" ? null : agora - JANELA_PERIODO_MS[opcoes.periodo];

  return chamadas.filter((c) => {
    if (opcoes.status !== "todos" && classificarStatusChamada(c) !== opcoes.status) {
      return false;
    }
    if (limiteTempo !== null) {
      const ts = Date.parse(c.momento);
      if (!Number.isNaN(ts) && ts < limiteTempo) {
        return false;
      }
    }
    return true;
  });
}

/**
 * Mescla novas chamadas recebidas pelo polling sem pular o scroll ou a página atual.
 * Quando `congelarTopo` é verdadeiro, as chamadas mais novas ficam retidas em `pendentes`.
 */
export function combinarNovasChamadas(
  atuais: readonly ChamadaRegistrada[],
  recebidas: readonly ChamadaRegistrada[],
  congelarTopo: boolean,
  pendentesAnteriores: readonly ChamadaRegistrada[] = [],
): ResultadoCombinacaoChamadas {
  if (atuais.length === 0) {
    return { chamadas: [...recebidas], pendentes: [] };
  }

  if (congelarTopo) {
    const idsAtuais = new Set(atuais.map((c) => c.id));
    const maiorAtual = Math.max(...atuais.map((c) => c.id));
    const novas = recebidas.filter((c) => c.id > maiorAtual && !idsAtuais.has(c.id));
    if (novas.length === 0) {
      return { chamadas: [...atuais], pendentes: [...pendentesAnteriores] };
    }
    const mapa = new Map<number, ChamadaRegistrada>();
    for (const c of [...novas, ...pendentesAnteriores]) {
      if (!idsAtuais.has(c.id)) mapa.set(c.id, c);
    }
    const pendentes = Array.from(mapa.values()).sort((a, b) => b.id - a.id);
    return { chamadas: [...atuais], pendentes };
  }

  const mapa = new Map<number, ChamadaRegistrada>();
  for (const c of recebidas) mapa.set(c.id, c);
  for (const c of atuais) {
    if (!mapa.has(c.id)) mapa.set(c.id, c);
  }
  const mescladas = Array.from(mapa.values()).sort((a, b) => b.id - a.id);
  return { chamadas: mescladas, pendentes: [] };
}

/** Mascara padrões de tokens em texto livre. */
export function mascararTextoLivre(texto: string): { texto: string; mascarado: boolean } {
  let alterou = false;
  const resultado = texto.replace(PADRAO_SEGREDO_TEXTO, (trecho) => {
    alterou = true;
    const espaco = trecho.indexOf(" ");
    if (espaco > 0) return `${trecho.slice(0, espaco)} ••••••`;
    return "••••••";
  });
  return { texto: resultado, mascarado: alterou };
}

/** Mascara recursivamente um valor JSON para nunca expor tokens no Inspector. */
function mascararValorJson(chave: string, valor: unknown): { valor: unknown; mascarado: boolean } {
  const chaveSensivel = PADRAO_CHAVE_SENSIVEL.test(chave);

  if (typeof valor === "string") {
    if (PADRAO_PLACEHOLDER_SEGREDO.test(valor)) {
      return { valor, mascarado: true };
    }
    const livre = mascararTextoLivre(valor);
    if (chaveSensivel || livre.mascarado) {
      return { valor: chaveSensivel ? "••••••" : livre.texto, mascarado: true };
    }
    return { valor, mascarado: false };
  }

  if (chaveSensivel && valor !== null && valor !== undefined) {
    return { valor: "••••••", mascarado: true };
  }

  if (Array.isArray(valor)) {
    let algum = false;
    const itens = valor.map((item) => {
      const r = mascararValorJson("", item);
      if (r.mascarado) algum = true;
      return r.valor;
    });
    return { valor: itens, mascarado: algum };
  }

  if (valor !== null && typeof valor === "object") {
    let algum = false;
    const saida: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(valor as Record<string, unknown>)) {
      const r = mascararValorJson(k, v);
      if (r.mascarado) algum = true;
      saida[k] = r.valor;
    }
    return { valor: saida, mascarado: algum };
  }

  return { valor, mascarado: false };
}

/**
 * Mascara argumentos da chamada de forma defensiva (nunca expõe tokens ou segredos)
 * e produz entradas estruturadas para exibição no painel de detalhe.
 */
export function mascararArgumentosInspector(
  args: string | null | undefined,
): ArgumentosMascaradosInspector | null {
  if (!args) return null;
  const limpo = args.trim();
  if (limpo.length === 0) return null;

  try {
    const analisado: unknown = JSON.parse(limpo);
    if (analisado !== null && typeof analisado === "object" && !Array.isArray(analisado)) {
      const entradas: EntradaArgumentoInspector[] = [];
      const objetoSeguro: Record<string, unknown> = {};
      for (const [chave, valor] of Object.entries(analisado as Record<string, unknown>)) {
        const { valor: seguro, mascarado } = mascararValorJson(chave, valor);
        objetoSeguro[chave] = seguro;
        entradas.push({
          chave,
          valor: typeof seguro === "string" ? `"${seguro}"` : JSON.stringify(seguro),
          mascarado,
        });
      }
      return {
        entradas,
        texto: JSON.stringify(objetoSeguro, null, 2),
      };
    }
    const { valor: seguro } = mascararValorJson("", analisado);
    return {
      entradas: null,
      texto: JSON.stringify(seguro, null, 2),
    };
  } catch {
    const { texto } = mascararTextoLivre(limpo);
    return { entradas: null, texto };
  }
}

/**
 * Formata o resumo de argumentos registrados em JSON legível quando válido,
 * sempre aplicando mascaramento defensivo de segredos.
 */
export function formatarArgsInspector(args: string | null | undefined): string | null {
  return mascararArgumentosInspector(args)?.texto ?? null;
}

/** Identifica se o erro sugere falha de credencial, token ou acesso ao cofre de segredos. */
export function ehErroCredencial(erro: string | null | undefined): boolean {
  if (!erro) return false;
  return /(401|403|unauthorized|forbidden|token|credencial|segredo|cofre|auth)/i.test(erro);
}

/** Proporção normalizada (0.08..1) para a barra visual de duração (GPU scaleX). */
export function proporcaoDuracao(duracaoMs: number, maxDuracaoMs: number): number {
  if (maxDuracaoMs <= 0) return 0.08;
  return Math.max(0.08, Math.min(1, duracaoMs / maxDuracaoMs));
}

/** Formata apenas HH:MM:SS para leitura rápida na tabela operacional. */
function formatarHoraCurta(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const dois = (n: number) => String(n).padStart(2, "0");
  return `${dois(d.getHours())}:${dois(d.getMinutes())}:${dois(d.getSeconds())}`;
}

/** Tom visual do ponto da tag de destino. */
function tomDestino(destino: string): "ok" | "bloqueado" | "accent" | "info" {
  if (destino === "servico") return "ok";
  if (destino === "politica" || destino === "indisponivel") return "bloqueado";
  if (destino === "porteiro") return "accent";
  return "info";
}

/** Tamanho da resposta com a estimativa de tokens (bytes / 4, aproximada). */
export function tamanhoComTokens(
  chamada: Pick<ChamadaRegistrada, "bytes_resposta" | "tokens_estimados">,
): string {
  return `${formatarBytes(chamada.bytes_resposta)} (${formatarTokens(chamada.tokens_estimados)})`;
}

/** Monta o texto de tamanho da resposta e erro para cópia no detalhe da chamada. */
export function resumoRespostaErro(
  chamada: Pick<ChamadaRegistrada, "bytes_resposta" | "tokens_estimados" | "erro">,
): string {
  const tamanho = tamanhoComTokens(chamada);
  return chamada.erro
    ? `${tamanho} — Erro: ${mascararTextoLivre(chamada.erro).texto}`
    : `${tamanho} — Sem erro`;
}

interface EstadoListaInspector {
  chamadas: ChamadaRegistrada[];
  novasPendentes: ChamadaRegistrada[];
}

export function Inspector() {
  const [agente, setAgente] = useState("");
  const [texto, setTexto] = useState("");
  const [textoBusca, setTextoBusca] = useState("");
  const [destino, setDestino] = useState("");
  const [statusFiltro, setStatusFiltro] = useState<FiltroStatusInspector>("todos");
  const [periodo, setPeriodo] = useState<PeriodoInspector>("todos");
  const [pausado, setPausado] = useState(false);

  const [estadoLista, setEstadoLista] = useState<EstadoListaInspector>({
    chamadas: [],
    novasPendentes: [],
  });
  const { chamadas, novasPendentes } = estadoLista;
  const [resumo, setResumo] = useState<ResumoUso | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [carregando, setCarregando] = useState(true);
  const [maisPendente, setMaisPendente] = useState(false);

  const [pagina, setPagina] = useState(1);
  const [selecionada, setSelecionada] = useState<number | null>(null);
  const [guardada, setGuardada] = useState<ChamadaRegistrada | null>(null);
  const [argsAbertos, setArgsAbertos] = useState(true);
  const [avisoCopia, setAvisoCopia] = useState<string | null>(null);

  const montado = useRef(true);
  const paginasExtras = useRef(false);
  const rolagemRef = useRef<HTMLDivElement | null>(null);
  const roladoParaBaixo = useRef(false);
  const paginaRef = useRef(1);
  const buscaSeqRef = useRef(0);

  useEffect(() => {
    paginaRef.current = pagina;
  }, [pagina]);

  useEffect(() => {
    montado.current = true;
    return () => {
      montado.current = false;
    };
  }, []);

  // Debounce de 250ms para busca textual enviada ao backend.
  useEffect(() => {
    const id = setTimeout(() => {
      setTextoBusca(texto);
    }, DEBOUNCE_BUSCA_MS);
    return () => clearTimeout(id);
  }, [texto]);

  const montarFiltro = useCallback(
    (antesDeId?: number): FiltroChamadas => ({
      agente: agente || null,
      sessao: null,
      tool: null,
      texto: textoBusca.trim() || null,
      destino: destino || null,
      so_erros: false,
      limite: LIMITE,
      antes_de_id: antesDeId ?? null,
    }),
    [agente, textoBusca, destino],
  );

  const buscar = useCallback(
    async (opcoes?: { silencioso?: boolean; forcarTopo?: boolean }) => {
      const seq = ++buscaSeqRef.current;
      const silencioso = opcoes?.silencioso ?? false;
      const forcarTopo = opcoes?.forcarTopo ?? false;
      if (!silencioso) {
        setCarregando(true);
      }
      try {
        const [lista, uso] = await Promise.all([listarChamadas(montarFiltro()), resumoUso()]);
        if (!montado.current || seq < buscaSeqRef.current) return;

        const congelarTopo =
          silencioso && !forcarTopo && (paginaRef.current > 1 || roladoParaBaixo.current);

        setEstadoLista((atual) => {
          if (!silencioso && !paginasExtras.current) {
            return { chamadas: lista, novasPendentes: [] };
          }
          const resultado = combinarNovasChamadas(
            atual.chamadas,
            lista,
            congelarTopo,
            congelarTopo ? atual.novasPendentes : [],
          );
          return {
            chamadas: resultado.chamadas,
            novasPendentes: congelarTopo ? resultado.pendentes : [],
          };
        });

        if (!paginasExtras.current) {
          setMaisPendente(lista.length >= LIMITE);
        }
        setResumo(uso);
        setErro(null);
      } catch (e) {
        if (montado.current && seq === buscaSeqRef.current) setErro(mensagemDeErro(e));
      } finally {
        if (montado.current && seq === buscaSeqRef.current) setCarregando(false);
      }
    },
    [montarFiltro],
  );

  // Recarrega quando filtros enviados ao backend mudam.
  useEffect(() => {
    paginasExtras.current = false;
    setPagina(1);
    setEstadoLista((atual) =>
      atual.novasPendentes.length === 0 ? atual : { ...atual, novasPendentes: [] },
    );
    void buscar({ forcarTopo: true });
  }, [buscar]);

  // Polling não destrutivo a cada 3s quando Ao vivo está ativo.
  useEffect(() => {
    if (pausado) return;
    const id = setInterval(() => void buscar({ silencioso: true }), INTERVALO_MS);
    return () => clearInterval(id);
  }, [buscar, pausado]);

  // Volta à página 1 quando filtros locais mudam.
  useEffect(() => {
    setPagina(1);
  }, [statusFiltro, periodo]);

  const chamadasNoPeriodo = useMemo(
    () => filtrarChamadasInspector(chamadas, { status: "todos", periodo }),
    [chamadas, periodo],
  );

  const contagens = useMemo(() => contarPorStatus(chamadasNoPeriodo), [chamadasNoPeriodo]);

  const chamadasFiltradas = useMemo(
    () => filtrarChamadasInspector(chamadasNoPeriodo, { status: statusFiltro, periodo: "todos" }),
    [chamadasNoPeriodo, statusFiltro],
  );

  const totalPaginas = Math.max(1, Math.ceil(chamadasFiltradas.length / ITENS_POR_PAGINA));
  const paginaAtual = Math.min(pagina, totalPaginas);
  const inicioIndice = (paginaAtual - 1) * ITENS_POR_PAGINA;
  const chamadasPagina = useMemo(
    () => chamadasFiltradas.slice(inicioIndice, inicioIndice + ITENS_POR_PAGINA),
    [chamadasFiltradas, inicioIndice],
  );

  const maxDuracaoPagina = useMemo(
    () => chamadasPagina.reduce((maior, c) => Math.max(maior, c.duracao_ms), 0),
    [chamadasPagina],
  );

  const filtroAtivo =
    agente !== "" ||
    texto.trim() !== "" ||
    destino !== "" ||
    statusFiltro !== "todos" ||
    periodo !== "todos";

  function limparFiltros() {
    setAgente("");
    setTexto("");
    setTextoBusca("");
    setDestino("");
    setStatusFiltro("todos");
    setPeriodo("todos");
    setPagina(1);
  }

  function mostrarNovasNoTopo() {
    if (novasPendentes.length === 0) return;
    setEstadoLista((atual) => {
      if (atual.novasPendentes.length === 0) return atual;
      return {
        chamadas: combinarNovasChamadas(atual.chamadas, atual.novasPendentes, false).chamadas,
        novasPendentes: [],
      };
    });
    setPagina(1);
    roladoParaBaixo.current = false;
    rolagemRef.current?.scrollTo({ top: 0 });
  }

  async function carregarMaisLote() {
    if (chamadas.length === 0) return;
    const menor = Math.min(...chamadas.map((c) => c.id));
    try {
      const mais = await listarChamadas(montarFiltro(menor));
      if (!montado.current) return;
      paginasExtras.current = true;
      setEstadoLista((atual) => ({
        ...atual,
        chamadas: combinarNovasChamadas(atual.chamadas, mais, false).chamadas,
      }));
      setMaisPendente(mais.length >= LIMITE);
      setErro(null);
    } catch (e) {
      if (montado.current) setErro(mensagemDeErro(e));
    }
  }

  async function limparHistorico() {
    const confirmado = await confirmar({
      titulo: "Limpar histórico do Inspector",
      mensagem:
        "Apagar todas as chamadas registradas no Inspector? Esta ação não pode ser desfeita.",
      rotuloConfirmar: "Limpar histórico",
      perigosa: true,
    });
    if (!confirmado) return;
    try {
      await limparChamadasInspector();
      if (!montado.current) return;
      paginasExtras.current = false;
      setEstadoLista({ chamadas: [], novasPendentes: [] });
      setPagina(1);
      setSelecionada(null);
      setGuardada(null);
      setAvisoCopia(null);
      await buscar({ forcarTopo: true });
    } catch (e) {
      if (montado.current) setErro(mensagemDeErro(e));
    }
  }

  function selecionar(chamada: ChamadaRegistrada) {
    setSelecionada(chamada.id);
    setGuardada(chamada);
    setAvisoCopia(null);
  }

  function fecharDetalhe() {
    setSelecionada(null);
    setGuardada(null);
    setAvisoCopia(null);
  }

  const detalhe =
    selecionada === null ? null : (chamadas.find((c) => c.id === selecionada) ?? guardada);
  const statusDetalhe = detalhe ? classificarStatusChamada(detalhe) : null;
  const argsMascarados = useMemo(
    () => (detalhe ? mascararArgumentosInspector(detalhe.args) : null),
    [detalhe],
  );

  // Esc fecha o detalhe em qualquer ponto da tela, menos durante a edição de um campo.
  useEffect(() => {
    if (selecionada === null) return;
    function aoTeclar(e: KeyboardEvent) {
      if (e.key !== "Escape") return;
      const alvo = e.target;
      if (alvo instanceof HTMLElement && alvo.matches("input, textarea, select")) return;
      setSelecionada(null);
      setGuardada(null);
      setAvisoCopia(null);
    }
    document.addEventListener("keydown", aoTeclar);
    return () => document.removeEventListener("keydown", aoTeclar);
  }, [selecionada]);

  function copiarTexto(conteudo: string, aviso: string) {
    void navigator.clipboard
      ?.writeText(conteudo)
      .then(() => {
        if (montado.current) setAvisoCopia(aviso);
      })
      .catch(() => undefined);
  }

  async function abrirSegredos() {
    try {
      await emit(EVENTO_NAVEGAR, "segredos");
    } catch {
      // Fora do runtime Tauri (ex.: testes), ignora silenciosamente.
    }
  }

  const totalExibido = chamadasFiltradas.length;
  const primeiroVisivel = totalExibido === 0 ? 0 : inicioIndice + 1;
  const ultimoVisivel = Math.min(inicioIndice + ITENS_POR_PAGINA, totalExibido);

  const acoesCabecalho = (
    <>
      <button
        type="button"
        className="insp-btn-aovivo"
        data-ativo={String(!pausado)}
        aria-pressed={!pausado}
        onClick={() => setPausado((atual) => !atual)}
      >
        <span className="insp-ponto-vivo" aria-hidden="true" />
        <span>{pausado ? "Pausado" : "Ao vivo · 3s"}</span>
        {pausado ? (
          <Play className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
        ) : (
          <Pause className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
        )}
      </button>

      <button
        type="button"
        className="insp-btn-acao"
        onClick={() => void buscar({ forcarTopo: true })}
      >
        <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
        <span>Atualizar</span>
      </button>

      <button
        type="button"
        className="insp-btn-acao insp-btn-perigo"
        aria-label="Limpar histórico do Inspector"
        disabled={(resumo?.total ?? 0) === 0 && chamadas.length === 0}
        onClick={() => void limparHistorico()}
      >
        <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
        <span>Limpar</span>
      </button>
    </>
  );

  return (
    <div className="tela-estrutura-fixa">
      <ScreenHeader
        titulo="Live Request Inspector"
        meta="Trilha de chamadas de tools em tempo real, da mais recente para a mais antiga."
        acoes={acoesCabecalho}
      />

      <div className="insp-corpo">
        {/* Barra única de busca, chips de status e seletores */}
        <div className="insp-filtros" role="region" aria-label="Filtros do Inspector">
          <div className="insp-busca-wrap">
            <span className="insp-busca-icone" aria-hidden="true">
              <Search className="icone-sm" strokeWidth={1.75} />
            </span>
            <input
              className="insp-busca-campo"
              type="search"
              value={texto}
              aria-label="Buscar tool, agente, erro ou argumento"
              placeholder="Buscar tool, agente, erro ou argumento..."
              onChange={(e) => setTexto(e.target.value)}
            />
          </div>

          <div className="insp-chips" role="group" aria-label="Filtrar por status">
            <button
              type="button"
              className="insp-chip"
              aria-pressed={statusFiltro === "todos"}
              onClick={() => setStatusFiltro("todos")}
            >
              Todos ({formatarInteiro(contagens.todos)})
            </button>
            <button
              type="button"
              className="insp-chip"
              data-tom="ok"
              aria-pressed={statusFiltro === "ok"}
              onClick={() => setStatusFiltro("ok")}
            >
              <span className="insp-ponto" data-tom="ok" aria-hidden="true" />
              OK ({formatarInteiro(contagens.ok)})
            </button>
            <button
              type="button"
              className="insp-chip"
              data-tom="erro"
              aria-pressed={statusFiltro === "erro"}
              onClick={() => setStatusFiltro("erro")}
            >
              <span className="insp-ponto" data-tom="erro" aria-hidden="true" />
              Erro ({formatarInteiro(contagens.erro)})
            </button>
            <button
              type="button"
              className="insp-chip"
              data-tom="bloqueado"
              aria-pressed={statusFiltro === "bloqueado"}
              onClick={() => setStatusFiltro("bloqueado")}
            >
              <span className="insp-ponto" data-tom="bloqueado" aria-hidden="true" />
              Bloqueado ({formatarInteiro(contagens.bloqueado)})
            </button>
          </div>

          <div className="insp-selects">
            <label className="insp-select-wrap">
              <span className="insp-select-rotulo">Agente:</span>
              <select
                className="insp-select"
                aria-label="Filtrar por agente"
                value={agente}
                onChange={(e) => setAgente(e.target.value)}
              >
                <option value="">Todos</option>
                {(resumo?.agentes ?? []).map((a) => (
                  <option key={a} value={a}>
                    {a}
                  </option>
                ))}
              </select>
            </label>

            <label className="insp-select-wrap">
              <span className="insp-select-rotulo">Destino:</span>
              <select
                className="insp-select"
                aria-label="Filtrar por destino"
                value={destino}
                onChange={(e) => setDestino(e.target.value)}
              >
                <option value="">Todos</option>
                {(resumo?.destinos ?? []).map((d) => (
                  <option key={d} value={d}>
                    {rotuloDestino(d)}
                  </option>
                ))}
              </select>
            </label>

            <label className="insp-select-wrap">
              <select
                className="insp-select"
                aria-label="Filtrar por período"
                value={periodo}
                onChange={(e) => setPeriodo(e.target.value as PeriodoInspector)}
              >
                <option value="todos">Todo o período</option>
                <option value="1h">Última 1h</option>
                <option value="24h">Últimas 24h</option>
                <option value="7d">Últimos 7d</option>
              </select>
            </label>
          </div>
        </div>

        {/* Faixa de status da consulta + pill de novas chamadas */}
        <div className="insp-faixa-status">
          <p className="insp-status-texto" role="status" aria-live="polite">
            {totalExibido > 0
              ? `Mostrando ${formatarInteiro(primeiroVisivel)}–${formatarInteiro(ultimoVisivel)} de ${formatarInteiro(totalExibido)} chamadas · ${formatarInteiro(contagens.erro)} com erro · ${formatarInteiro(contagens.bloqueado)} bloqueadas · Ordem: mais recente`
              : resumo
                ? `${formatarInteiro(resumo.total)} chamadas registradas · ${pausado ? "Atualização pausada" : "Ao vivo (a cada 3 s)"}`
                : "Carregando histórico de chamadas..."}
          </p>

          {novasPendentes.length > 0 && (
            <button
              type="button"
              className="insp-pill-novas"
              onClick={mostrarNovasNoTopo}
            >
              <ArrowUp className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
              <span>
                {formatarInteiro(novasPendentes.length)}{" "}
                {novasPendentes.length === 1 ? "nova chamada" : "novas chamadas"} · Mostrar no topo
              </span>
            </button>
          )}
        </div>

        {/* Estado: Loading inicial (skeleton) */}
        {carregando && chamadas.length === 0 && !erro && (
          <div className="insp-skeleton-lista" role="status" aria-label="Carregando chamadas">
            <div className="insp-skeleton-linha" />
            <div className="insp-skeleton-linha" />
            <div className="insp-skeleton-linha" />
            <div className="insp-skeleton-linha" />
            <div className="insp-skeleton-linha" />
            <div className="insp-skeleton-linha" />
          </div>
        )}

        {/* Estado: Erro de carregamento */}
        {erro && chamadas.length === 0 && (
          <div className="insp-estado" data-tom="erro" role="alert">
            <span className="insp-estado-icone" aria-hidden="true">
              <AlertTriangle className="icone-lg" strokeWidth={1.75} />
            </span>
            <h2 className="insp-estado-titulo">Não foi possível carregar o Inspector</h2>
            <p className="insp-estado-texto">{erro}</p>
            <button
              type="button"
              className="insp-btn-acao"
              onClick={() => void buscar({ forcarTopo: true })}
            >
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
              <span>Tentar de novo</span>
            </button>
          </div>
        )}

        {/* Estado: Vazio inicial */}
        {!carregando && !erro && chamadas.length === 0 && !filtroAtivo && (
          <div className="insp-estado">
            <span className="insp-estado-icone" aria-hidden="true">
              <Activity className="icone-lg" strokeWidth={1.75} />
            </span>
            <h2 className="insp-estado-titulo">Nenhuma chamada registrada ainda</h2>
            <p className="insp-estado-texto">
              Quando um agente usar uma tool via MCP, a execução aparecerá aqui em tempo real com
              status, duração e argumentos mascarados.
            </p>
          </div>
        )}

        {/* Estado: Filtrado sem resultados */}
        {!carregando && !erro && chamadasFiltradas.length === 0 && filtroAtivo && (
          <div className="insp-estado">
            <span className="insp-estado-icone" aria-hidden="true">
              <SearchX className="icone-lg" strokeWidth={1.75} />
            </span>
            <h2 className="insp-estado-titulo">Nenhuma chamada corresponde aos filtros</h2>
            <p className="insp-estado-texto">
              Ajuste os critérios de busca, status, agente, destino ou período para visualizar o
              histórico.
            </p>
            <button type="button" className="insp-btn-acao" onClick={limparFiltros}>
              Limpar filtros
            </button>
          </div>
        )}

        {/* Split Operacional: Tabela + Painel lateral de detalhe */}
        {(chamadasFiltradas.length > 0 || detalhe) && (
          <div className="insp-split" data-com-detalhe={String(Boolean(detalhe))}>
            {chamadasFiltradas.length > 0 && (
              <section className="insp-tabela-cartao" aria-label="Lista de chamadas">
                {erro && (
                  <div className="insp-erro-card" role="alert">
                    <div className="insp-erro-cabecalho">
                      <AlertTriangle className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                      <span>{erro}</span>
                    </div>
                  </div>
                )}

                <div
                  ref={rolagemRef}
                  className="insp-tabela-rolagem"
                  onScroll={(e) => {
                    roladoParaBaixo.current = e.currentTarget.scrollTop > LIMIAR_SCROLL_TOPO;
                  }}
                >
                  <table className="insp-tabela">
                    <thead>
                      <tr>
                        <th className="insp-col-status">Status</th>
                        <th className="insp-col-hora">Hora</th>
                        <th className="insp-col-tool">Tool / Módulo</th>
                        <th className="insp-col-agente">Agente</th>
                        <th className="insp-col-destino">Destino</th>
                        <th className="insp-col-duracao">Duração</th>
                      </tr>
                    </thead>
                    <tbody onKeyDown={(e) => navegarPorSetas(e, "tr.insp-linha")}>
                      {chamadasPagina.map((c) => {
                        const status = classificarStatusChamada(c);
                        const selecionadaAtual = c.id === selecionada;
                        const alertaDuracao = status === "erro" || c.duracao_ms >= 1500;
                        const escala = proporcaoDuracao(c.duracao_ms, maxDuracaoPagina);
                        return (
                          <tr
                            key={c.id}
                            className="insp-linha"
                            data-status={status}
                            tabIndex={0}
                            aria-current={selecionadaAtual ? "true" : undefined}
                            onClick={() => selecionar(c)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter" || e.key === " ") {
                                e.preventDefault();
                                selecionar(c);
                              }
                            }}
                          >
                            <td>
                              <span className="insp-badge" data-status={status}>
                                <span className="insp-ponto" data-tom={status} aria-hidden="true" />
                                {rotuloStatusChamada(status)}
                              </span>
                            </td>
                            <td className="insp-hora" title={formatarMomento(c.momento)}>
                              {formatarHoraCurta(c.momento)}
                            </td>
                            <td>
                              <div className="insp-tool-celula">
                                <span className="insp-tool-nome" title={c.tool}>
                                  {c.tool}
                                </span>
                                <span className="insp-tool-modulo">{inferirModuloTool(c.tool)}</span>
                              </div>
                            </td>
                            <td className="insp-col-agente insp-agente-celula" title={c.agente ?? undefined}>
                              {c.agente ?? "—"}
                            </td>
                            <td className="insp-col-destino">
                              <span className="insp-tag-destino">
                                <span
                                  className="insp-ponto"
                                  data-tom={tomDestino(c.destino)}
                                  aria-hidden="true"
                                />
                                {rotuloDestino(c.destino)}
                              </span>
                            </td>
                            <td>
                              <div className="insp-duracao-celula">
                                <span
                                  className="insp-duracao-valor"
                                  data-alerta={String(alertaDuracao)}
                                >
                                  {formatarInteiro(c.duracao_ms)} ms
                                </span>
                                <span className="insp-duracao-trilha" aria-hidden="true">
                                  <span
                                    className="insp-duracao-barra"
                                    data-alerta={String(alertaDuracao)}
                                    style={{ transform: `scaleX(${escala})` }}
                                  />
                                </span>
                              </div>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>

                <footer className="insp-tabela-rodape">
                  <span className="insp-retencao">
                    Retenção local configurável · Polling preserva página e posição do scroll
                  </span>
                  <div className="insp-paginacao">
                    {maisPendente && paginaAtual === totalPaginas && (
                      <button
                        type="button"
                        className="insp-btn-acao"
                        onClick={() => void carregarMaisLote()}
                      >
                        Carregar mais
                      </button>
                    )}
                    <span className="insp-paginacao-texto">
                      Página {formatarInteiro(paginaAtual)} de {formatarInteiro(totalPaginas)}
                    </span>
                    <button
                      type="button"
                      className="insp-btn-pag"
                      aria-label="Página anterior"
                      disabled={paginaAtual <= 1}
                      onClick={() => setPagina((p) => Math.max(1, p - 1))}
                    >
                      <ChevronLeft className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      className="insp-btn-pag"
                      aria-label="Próxima página"
                      disabled={paginaAtual >= totalPaginas}
                      onClick={() => setPagina((p) => Math.min(totalPaginas, p + 1))}
                    >
                      <ChevronRight className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                    </button>
                  </div>
                </footer>
              </section>
            )}

            {detalhe && statusDetalhe && (
              <aside className="insp-detalhe" aria-label="Detalhe da chamada">
                <div className="insp-detalhe-topo">
                  <div className="insp-detalhe-topo-esq">
                    <span className="insp-badge" data-status={statusDetalhe}>
                      <span className="insp-ponto" data-tom={statusDetalhe} aria-hidden="true" />
                      {rotuloStatusChamada(statusDetalhe)}
                    </span>
                    <h2 className="insp-detalhe-titulo">Detalhe da chamada</h2>
                  </div>
                  <div className="insp-detalhe-topo-acoes">
                    <button
                      type="button"
                      className="insp-btn-icone"
                      aria-label="Copiar resumo da chamada"
                      title="Copiar resumo da chamada"
                      onClick={() =>
                        copiarTexto(
                          `${detalhe.tool} (${rotuloDestino(detalhe.destino)}) · ${formatarInteiro(detalhe.duracao_ms)} ms · ${resumoRespostaErro(detalhe)}`,
                          "Resumo da chamada copiado.",
                        )
                      }
                    >
                      <Copy className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                    </button>
                    <button
                      type="button"
                      className="insp-btn-icone"
                      aria-label="Fechar detalhe"
                      title="Fechar detalhe (Esc)"
                      onClick={fecharDetalhe}
                    >
                      <X className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                    </button>
                  </div>
                </div>

                <div className="insp-detalhe-corpo">
                  <div className="insp-detalhe-identidade">
                    <h3 className="insp-detalhe-tool">{detalhe.tool}</h3>
                    <p className="insp-detalhe-meta">
                      Módulo: {inferirModuloTool(detalhe.tool)} · Destino:{" "}
                      {rotuloDestino(detalhe.destino)} · {formatarMomento(detalhe.momento)}
                    </p>
                  </div>

                  <div className="insp-meta-grade">
                    <div className="insp-meta-card">
                      <span className="insp-meta-rotulo">Origem / Agente</span>
                      <span className="insp-meta-valor" title={detalhe.agente ?? undefined}>
                        {detalhe.agente ?? "—"}
                      </span>
                    </div>
                    <div className="insp-meta-card">
                      <span className="insp-meta-rotulo">Duração</span>
                      <span className="insp-meta-valor insp-meta-valor-mono">
                        {formatarInteiro(detalhe.duracao_ms)} ms
                      </span>
                    </div>
                    <div className="insp-meta-card">
                      <span className="insp-meta-rotulo">Resposta (est.)</span>
                      <span className="insp-meta-valor" title={tamanhoComTokens(detalhe)}>
                        {formatarBytes(detalhe.bytes_resposta)} ·{" "}
                        {formatarTokens(detalhe.tokens_estimados)}
                      </span>
                    </div>
                    <div className="insp-meta-card">
                      <span className="insp-meta-rotulo">Sessão</span>
                      <div className="insp-meta-sessao-linha">
                        <span
                          className="insp-meta-valor insp-meta-valor-mono"
                          title={detalhe.sessao ?? undefined}
                        >
                          {resumirSessao(detalhe.sessao)}
                        </span>
                        {detalhe.sessao && (
                          <button
                            type="button"
                            className="insp-btn-icone"
                            aria-label="Copiar sessão"
                            title="Copiar sessão"
                            onClick={() => copiarTexto(detalhe.sessao ?? "", "Sessão copiada.")}
                          >
                            <Copy className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                          </button>
                        )}
                      </div>
                    </div>
                  </div>

                  {detalhe.erro && (
                    <div
                      className="insp-erro-card"
                      data-tom={statusDetalhe === "bloqueado" ? "bloqueado" : "erro"}
                    >
                      <div className="insp-erro-cabecalho">
                        {statusDetalhe === "bloqueado" ? (
                          <ShieldAlert className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                        ) : (
                          <AlertCircle className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                        )}
                        <span>{mascararTextoLivre(detalhe.erro).texto}</span>
                      </div>
                      <p className="insp-erro-dica">
                        {statusDetalhe === "bloqueado"
                          ? "Execução interrompida por política de segurança ou aprovação recusada."
                          : ehErroCredencial(detalhe.erro)
                            ? "Credencial recusada ou indisponível. Confira se o token expirou ou se o cofre está destravado em Segredos."
                            : "Verifique os argumentos mascarados abaixo ou tente executar a chamada novamente."}
                      </p>
                      <div className="insp-erro-acoes">
                        {ehErroCredencial(detalhe.erro) && (
                          <button
                            type="button"
                            className="insp-btn-acao"
                            onClick={() => void abrirSegredos()}
                          >
                            <KeyRound className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                            <span>Verificar em Segredos</span>
                          </button>
                        )}
                        <button
                          type="button"
                          className="insp-btn-acao"
                          onClick={() =>
                            copiarTexto(resumoRespostaErro(detalhe), "Resposta/erro copiados.")
                          }
                        >
                          <Copy className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                          <span>Copiar erro</span>
                        </button>
                      </div>
                    </div>
                  )}

                  <div className="insp-args-card" data-aberto={String(argsAbertos)}>
                    <div className="insp-args-topo">
                      <button
                        type="button"
                        className="insp-args-toggle"
                        aria-expanded={argsAbertos}
                        onClick={() => setArgsAbertos((v) => !v)}
                      >
                        {argsAbertos ? (
                          <ChevronDown className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                        ) : (
                          <ChevronRight className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                        )}
                        <span>Argumentos (mascarados)</span>
                      </button>
                      {argsMascarados && (
                        <button
                          type="button"
                          className="insp-args-copiar"
                          aria-label="Copiar argumentos mascarados"
                          onClick={() =>
                            copiarTexto(argsMascarados.texto, "Argumentos mascarados copiados.")
                          }
                        >
                          <Copy className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                          <span>Copiar</span>
                        </button>
                      )}
                    </div>

                    {argsAbertos && (
                      <div className="insp-args-conteudo">
                        {argsMascarados ? (
                          argsMascarados.entradas ? (
                            argsMascarados.entradas.map((entrada) => (
                              <div key={entrada.chave} className="insp-arg-linha">
                                <span className="insp-arg-chave">{entrada.chave}:</span>
                                <span className="insp-arg-valor">{entrada.valor}</span>
                                {entrada.mascarado && (
                                  <span className="insp-arg-mascarado-pill">mascarado</span>
                                )}
                              </div>
                            ))
                          ) : (
                            <pre className="insp-args-pre">{argsMascarados.texto}</pre>
                          )
                        ) : (
                          <span className="insp-status-texto">
                            Sem argumentos registrados para esta chamada.
                          </span>
                        )}
                      </div>
                    )}
                  </div>

                  <p className="insp-aviso-copia" role="status" aria-live="polite">
                    {avisoCopia ?? ""}
                  </p>
                </div>

                <footer className="insp-detalhe-rodape">
                  <ShieldCheck className="icone-sm" strokeWidth={1.75} aria-hidden="true" />
                  <span>
                    Segredos são mascarados antes de gravar; corpo bruto não fica em disco.
                  </span>
                </footer>
              </aside>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
