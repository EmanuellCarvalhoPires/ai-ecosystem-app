import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  AlertTriangle,
  Bot,
  CheckCircle2,
  CircleDot,
  Clock,
  Cpu,
  Database,
  FileText,
  FolderOpen,
  Gauge,
  GitBranch,
  KeyRound,
  Layers,
  Lock,
  RefreshCw,
  ScrollText,
  Search,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Terminal,
  XCircle,
} from "lucide-react";
import {
  aprovacoesPendentes,
  estadoModulosNativos,
  estadoSegredos,
  lerEstado,
  mensagemDeErro,
  reconstruirIndiceCofre,
  resumoUso,
  saudeAgentes,
  travarSegredos,
  type DetalheVaultSearch,
  type EstadoModuloNativo,
  type EstadoSegredos,
  type EstadoServico,
  type PedidoAprovacao,
  type ResumoUso,
  type SaudeAgente,
} from "../api";
import { gitVerificarAmbiente, type AmbienteGit } from "../git/apiGit";
import { BotaoCopiar } from "../componentes/BotaoCopiar";
import { confirmar } from "../componentes/DialogoConfirmacao";
import { ModalDestravarSegredos } from "../componentes/ModalDestravarSegredos";
import { ScreenHeader } from "../componentes/ScreenHeader";
import { formatarInteiro, formatarMomento } from "../formatos";
import "../estilos/status.css";

/** Intervalo da atualização leve do estado enquanto a tela está aberta. */
const INTERVALO_ATUALIZACAO_MS = 15_000;

/** Mensagem do diálogo de "Travar cofre": diz o efeito antes de agir. */
export const MENSAGEM_TRAVAR =
  "O cofre de segredos do Environment Keys é fechado e a chave AES sai da memória. O restante do app, suas notas e as tools que não usam segredos continuam funcionando normalmente.";

export type TomBadge = "sucesso" | "alerta" | "perigo" | "info" | "neutro";
export type FiltroServicos = "todos" | "alertas";

export interface ItemServicoStatus {
  id: string;
  nome: string;
  subtitulo: string;
  tom: TomBadge;
  rotuloBadge: string;
  metrica: string | null;
  ehAlerta: boolean;
  icone: "cpu" | "search" | "key" | "git" | "logs" | "scripts" | "templates" | "ia" | "modulo";
  acao?: {
    rotulo: string;
    ocupado?: boolean;
    aoClicar: () => void;
  };
}

/** Abrevia o meio de um caminho longo mantendo início e fim legíveis sem break-all. */
export function abreviarCaminhoCentral(caminho: string, maximo = 44): string {
  if (caminho.length <= maximo) return caminho;
  const separador = caminho.includes("\\") ? "\\" : "/";
  const partes = caminho.split(separador).filter(Boolean);
  if (partes.length >= 3) {
    const inicio = partes.slice(0, 2).join(separador);
    const fim = partes[partes.length - 1];
    const candidato = `${inicio}${separador}…${separador}${fim}`;
    if (candidato.length <= maximo) return candidato;
  }
  const metade = Math.max(8, Math.floor((maximo - 1) / 2));
  return `${caminho.slice(0, metade)}…${caminho.slice(caminho.length - metade)}`;
}

/** Retorna o número se for finito; caso contrário, `null`. */
function numeroFinito(valor: unknown): number | null {
  return typeof valor === "number" && Number.isFinite(valor) ? valor : null;
}

/** Calcula a taxa de sucesso formatada em PT-BR a partir de total e erros reais. */
export function calcularTaxaSucesso(total: number, erros: number): string {
  if (!Number.isFinite(total) || total <= 0) return "—";
  const errosSeguros = Number.isFinite(erros) ? Math.max(0, erros) : 0;
  const ok = Math.max(0, total - errosSeguros);
  const taxa = (ok / total) * 100;
  if (!Number.isFinite(taxa)) return "—";
  if (Number.isInteger(taxa)) return `${taxa}%`;
  return `${taxa.toFixed(1).replace(".", ",")}%`;
}

function extrairDetalheVault(modulo: EstadoModuloNativo | undefined): DetalheVaultSearch | null {
  if (!modulo || !modulo.detalhe || typeof modulo.detalhe !== "object") return null;
  const d = modulo.detalhe as Partial<DetalheVaultSearch>;
  const notas = numeroFinito(d.notas);
  const arquivos = numeroFinito(d.arquivos);
  if (notas === null && arquivos === null && typeof d.pronto !== "boolean") {
    return null;
  }
  return {
    notas: notas ?? 0,
    arquivos: arquivos ?? 0,
    pronto: Boolean(d.pronto),
    ultima_atualizacao: typeof d.ultima_atualizacao === "string" ? d.ultima_atualizacao : null,
    erro: typeof d.erro === "string" ? d.erro : null,
  };
}

function iconeDoModulo(idModulo: string): ItemServicoStatus["icone"] {
  const chave = idModulo.toLowerCase();
  if (chave.includes("log")) return "logs";
  if (chave.includes("script") || chave.includes("skill")) return "scripts";
  if (chave.includes("template") || chave.includes("molde")) return "templates";
  if (chave.includes("busca") || chave.includes("ia")) return "ia";
  return "modulo";
}

function renderizarIconeServico(tipo: ItemServicoStatus["icone"]): ReactNode {
  switch (tipo) {
    case "cpu":
      return <Cpu className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "search":
      return <Search className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "key":
      return <KeyRound className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "git":
      return <GitBranch className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "logs":
      return <ScrollText className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "scripts":
      return <Terminal className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "templates":
      return <FileText className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "ia":
      return <Sparkles className="icone-md" strokeWidth={1.75} aria-hidden />;
    default:
      return <Layers className="icone-md" strokeWidth={1.75} aria-hidden />;
  }
}

function renderizarIconeBadge(tom: TomBadge): ReactNode {
  switch (tom) {
    case "sucesso":
      return <CheckCircle2 className="icone-sm" strokeWidth={1.75} aria-hidden />;
    case "alerta":
      return <AlertTriangle className="icone-sm" strokeWidth={1.75} aria-hidden />;
    case "perigo":
      return <XCircle className="icone-sm" strokeWidth={1.75} aria-hidden />;
    case "info":
      return <CircleDot className="icone-sm" strokeWidth={1.75} aria-hidden />;
    default:
      return <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />;
  }
}

function BadgeStatus({
  tom,
  rotulo,
  iconeCustom,
}: {
  tom: TomBadge;
  rotulo: string;
  iconeCustom?: ReactNode;
}) {
  return (
    <span className={`st-badge st-badge-${tom}`}>
      {iconeCustom ?? renderizarIconeBadge(tom)}
      <span>{rotulo}</span>
    </span>
  );
}

export interface EntradaServicosStatus {
  estado: EstadoServico;
  modulos: EstadoModuloNativo[];
  segredosInfo: EstadoSegredos | null;
  ambienteGit: AmbienteGit | null;
  reindexando: boolean;
  enviandoTravar: boolean;
  aoAtualizar: () => void;
  aoReindexar: () => void;
  aoTravar: () => void;
  aoAbrirDestravar: () => void;
}

/** Constrói a lista normalizada de serviços e módulos reais para a grade de saúde. */
export function montarServicosStatus({
  estado,
  modulos,
  segredosInfo,
  ambienteGit,
  reindexando,
  enviandoTravar,
  aoAtualizar,
  aoReindexar,
  aoTravar,
  aoAbrirDestravar,
}: EntradaServicosStatus): ItemServicoStatus[] {
  const itens: ItemServicoStatus[] = [];

  // 1. Core MCP
  const portaValida = numeroFinito(estado.porta);
  const mcpOnline = portaValida !== null;
  const totalModulos = modulos.length;
  itens.push({
    id: "core-mcp",
    nome: "Core MCP",
    subtitulo: mcpOnline
      ? totalModulos > 0
        ? `Porteiro HTTP local · ${totalModulos} ${totalModulos === 1 ? "módulo nativo" : "módulos nativos"}`
        : "Porteiro HTTP local ativo neste computador"
      : "Porteiro HTTP indisponível ou aguardando inicialização",
    tom: mcpOnline ? "sucesso" : "perigo",
    rotuloBadge: mcpOnline ? "Operacional" : "Indisponível",
    metrica: portaValida !== null ? `:${portaValida}` : "offline",
    ehAlerta: !mcpOnline,
    icone: "cpu",
    acao: {
      rotulo: "Atualizar",
      aoClicar: aoAtualizar,
    },
  });

  // 2. Vault Search
  const modVault = modulos.find((m) => m.modulo.toLowerCase().includes("vault-search") || m.modulo.toLowerCase().includes("vault_search") || m.modulo.toLowerCase() === "index");
  const detVault = extrairDetalheVault(modVault);
  const erroVault = modVault?.erro ?? detVault?.erro ?? null;
  const vaultPronto = Boolean(modVault?.aberto && (detVault === null || detVault.pronto) && !erroVault);
  itens.push({
    id: "vault-search",
    nome: "Vault Search",
    subtitulo: erroVault
      ? erroVault
      : detVault
        ? `Índice SQLite FTS5 · ${formatarInteiro(detVault.notas)} notas · ${formatarInteiro(detVault.arquivos)} arquivos`
        : modVault
          ? "Índice SQLite FTS5 do cofre"
          : "Verificando índice do cofre",
    tom: erroVault ? "perigo" : vaultPronto ? "sucesso" : "info",
    rotuloBadge: erroVault ? "Com erro" : vaultPronto ? "Indexado" : "Verificando",
    metrica: detVault?.ultima_atualizacao ? formatarMomento(detVault.ultima_atualizacao) : null,
    ehAlerta: Boolean(erroVault) || (modVault !== undefined && !modVault.aberto),
    icone: "search",
    acao: {
      rotulo: reindexando ? "Reindexando..." : "Reindexar",
      ocupado: reindexando,
      aoClicar: aoReindexar,
    },
  });

  // 3. Environment Keys
  const segredosLiberados = estado.segredos_destravados;
  const erroSegredos = segredosInfo?.erro ?? null;
  const segredosQtd = numeroFinito(segredosInfo?.segredos);
  const toolsApiQtd = numeroFinito(segredosInfo?.tools_api);
  const partesSegredos: string[] = [];
  if (segredosQtd !== null) {
    partesSegredos.push(`${formatarInteiro(segredosQtd)} ${segredosQtd === 1 ? "segredo" : "segredos"}`);
  }
  if (toolsApiQtd !== null) {
    partesSegredos.push(
      `${formatarInteiro(toolsApiQtd)} ${toolsApiQtd === 1 ? "tool de API carregada" : "tools de API carregadas"}`,
    );
  }
  itens.push({
    id: "environment-keys",
    nome: "Environment Keys",
    subtitulo: erroSegredos
      ? erroSegredos
      : segredosLiberados
        ? partesSegredos.length > 0
          ? partesSegredos.join(" · ")
          : "Credenciais e placeholders {{secret:...}} disponíveis em memória"
        : "Cofre travado · libere quando precisar usar credenciais de API",
    tom: erroSegredos ? "perigo" : segredosLiberados ? "sucesso" : "alerta",
    rotuloBadge: erroSegredos ? "Com erro" : segredosLiberados ? "Destravado" : "Travado",
    metrica: segredosLiberados ? "em memória" : "fechado",
    ehAlerta: Boolean(erroSegredos) || !segredosLiberados,
    icone: "key",
    acao: segredosLiberados
      ? {
          rotulo: enviandoTravar ? "Travando..." : "Travar",
          ocupado: enviandoTravar,
          aoClicar: aoTravar,
        }
      : {
          rotulo: "Liberar",
          aoClicar: aoAbrirDestravar,
        },
  });

  // 4. Git Nativo
  const gitOk = Boolean(ambienteGit?.disponivel);
  const gitInstalando = Boolean(ambienteGit?.instalando);
  const gitAusente = ambienteGit !== null && !ambienteGit.disponivel && !ambienteGit.instalando;
  itens.push({
    id: "git-nativo",
    nome: "Git Nativo",
    subtitulo:
      ambienteGit === null
        ? "Conferindo a instalação local do Git"
        : gitOk
          ? `${ambienteGit.versao ? `${ambienteGit.versao} · ` : ""}29 tools git_* nativas no app`
          : gitInstalando
            ? "Baixando MinGit portátil automaticamente"
            : (ambienteGit.mensagem ?? "Git não encontrado neste computador"),
    tom: gitOk ? "sucesso" : gitAusente ? "alerta" : "info",
    rotuloBadge: gitOk ? "Ativo" : gitInstalando ? "Instalando" : gitAusente ? "Ausente" : "Verificando",
    metrica: "local",
    ehAlerta: gitAusente,
    icone: "git",
  });

  // 5. Demais módulos nativos reais retornados pelo backend (sem duplicar os 3 acima)
  const idsJaExibidos = new Set([
    modVault?.modulo.toLowerCase() ?? "",
    "environment-keys",
    "environment_keys",
    "vault",
    "ai-git-tools",
    "git",
  ]);

  for (const mod of modulos) {
    const idNorm = mod.modulo.toLowerCase();
    if (idsJaExibidos.has(idNorm)) continue;
    const temErro = Boolean(mod.erro) || !mod.aberto;
    itens.push({
      id: `modulo-${mod.modulo}`,
      nome: mod.nome || mod.modulo,
      subtitulo: mod.erro ?? (mod.aberto ? "Módulo nativo ativo no porteiro MCP" : "Módulo inativo ou fechado"),
      tom: mod.erro ? "perigo" : mod.aberto ? "sucesso" : "alerta",
      rotuloBadge: mod.erro ? "Com erro" : mod.aberto ? "Ativo" : "Inativo",
      metrica: null,
      ehAlerta: temErro,
      icone: iconeDoModulo(mod.modulo),
    });
  }

  return itens;
}

function resumirAgente(agente: SaudeAgente): {
  tom: TomBadge;
  rotulo: string;
  detalhe: string;
} {
  if (agente.erro) {
    return { tom: "perigo", rotulo: "Com erro", detalhe: agente.erro };
  }
  const conectadoAoApp = agente.entradas.some((e) => e.aponta_para === "app");
  if (conectadoAoApp) {
    return {
      tom: "sucesso",
      rotulo: "Conectado",
      detalhe: agente.hook?.instalado ? "HTTP local · Hook ativo" : "HTTP local · Conectado ao app",
    };
  }
  if (agente.config_existe) {
    return {
      tom: "info",
      rotulo: "Pronto",
      detalhe: "Configurado · Aguardando apontamento",
    };
  }
  return {
    tom: "neutro",
    rotulo: "Não detectado",
    detalhe: "Arquivo de configuração não encontrado",
  };
}

export function Status({
  estado,
  aoTravar,
}: {
  estado: EstadoServico;
  aoTravar: (estado: EstadoServico) => void;
}) {
  const [atual, setAtual] = useState(estado);
  const [atualizadoEm, setAtualizadoEm] = useState(() => new Date().toISOString());
  const [erro, setErro] = useState<string | null>(null);
  const [avisoInline, setAvisoInline] = useState<string | null>(null);
  const [enviando, setEnviando] = useState(false);
  const [atualizando, setAtualizando] = useState(false);
  const [reindexando, setReindexando] = useState(false);
  const [modalDestravar, setModalDestravar] = useState(false);
  const [filtro, setFiltro] = useState<FiltroServicos>("todos");

  const [ambienteGit, setAmbienteGit] = useState<AmbienteGit | null>(null);
  const [modulos, setModulos] = useState<EstadoModuloNativo[]>([]);
  const [segredosInfo, setSegredosInfo] = useState<EstadoSegredos | null>(null);
  const [agentes, setAgentes] = useState<SaudeAgente[]>([]);
  const [uso, setUso] = useState<ResumoUso | null>(null);
  const [pendentes, setPendentes] = useState<PedidoAprovacao[]>([]);

  const carregarComplementos = useCallback(async () => {
    const [gitRes, modRes, segRes, agRes, usoRes, aprRes] = await Promise.allSettled([
      gitVerificarAmbiente(),
      estadoModulosNativos(),
      estadoSegredos(),
      saudeAgentes(),
      resumoUso(),
      aprovacoesPendentes(),
    ]);
    if (gitRes.status === "fulfilled") setAmbienteGit(gitRes.value);
    if (modRes.status === "fulfilled" && Array.isArray(modRes.value)) setModulos(modRes.value);
    if (segRes.status === "fulfilled") setSegredosInfo(segRes.value);
    if (agRes.status === "fulfilled" && Array.isArray(agRes.value)) setAgentes(agRes.value);
    if (usoRes.status === "fulfilled") setUso(usoRes.value);
    if (aprRes.status === "fulfilled" && Array.isArray(aprRes.value)) setPendentes(aprRes.value);
  }, []);

  useEffect(() => {
    void carregarComplementos();
  }, [carregarComplementos]);

  // O estado vindo da casca (evento de travar/destravar) tem prioridade.
  useEffect(() => {
    setAtual(estado);
    setAtualizadoEm(new Date().toISOString());
  }, [estado]);

  const atualizar = useCallback(() => {
    setAtualizando(true);
    setErro(null);
    Promise.all([
      lerEstado()
        .then((novo) => {
          setAtual(novo);
          setAtualizadoEm(new Date().toISOString());
        })
        .catch(() => undefined),
      carregarComplementos(),
    ]).finally(() => {
      setAtualizando(false);
    });
  }, [carregarComplementos]);

  // Atualização leve: a cada 15 s (só com a janela visível) e ao voltar o foco para a janela.
  useEffect(() => {
    const id = window.setInterval(() => {
      if (document.visibilityState === "visible") atualizar();
    }, INTERVALO_ATUALIZACAO_MS);
    window.addEventListener("focus", atualizar);
    return () => {
      window.clearInterval(id);
      window.removeEventListener("focus", atualizar);
    };
  }, [atualizar]);

  const aoTravarSegredos = useCallback(async () => {
    const confirmado = await confirmar({
      titulo: "Travar cofre de segredos?",
      mensagem: MENSAGEM_TRAVAR,
      rotuloConfirmar: "Travar cofre",
      perigosa: true,
    });
    if (!confirmado) return;
    setErro(null);
    setEnviando(true);
    try {
      const novo = await travarSegredos();
      setAtual(novo);
      aoTravar(novo);
      setAvisoInline("Cofre de segredos travado. A chave foi removida da memória.");
      void carregarComplementos();
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setEnviando(false);
    }
  }, [aoTravar, carregarComplementos]);

  const aoReindexar = useCallback(async () => {
    setErro(null);
    setReindexando(true);
    try {
      const atualizados = await reconstruirIndiceCofre();
      if (Array.isArray(atualizados)) setModulos(atualizados);
      setAtualizadoEm(new Date().toISOString());
      setAvisoInline("Índice do cofre reconstruído.");
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setReindexando(false);
    }
  }, []);

  const portaAtual = numeroFinito(atual.porta);
  const url = portaAtual === null ? null : `http://127.0.0.1:${portaAtual}/mcp`;
  const pasta = atual.pasta_cofre;
  const segredosLiberados = atual.segredos_destravados;
  const segredosKpi = numeroFinito(segredosInfo?.segredos);
  const usoTotal = numeroFinito(uso?.total);
  const usoErros = numeroFinito(uso?.erros);

  const servicos = useMemo(
    () =>
      montarServicosStatus({
        estado: atual,
        modulos,
        segredosInfo,
        ambienteGit,
        reindexando,
        enviandoTravar: enviando,
        aoAtualizar: atualizar,
        aoReindexar: () => void aoReindexar(),
        aoTravar: () => void aoTravarSegredos(),
        aoAbrirDestravar: () => setModalDestravar(true),
      }),
    [atual, modulos, segredosInfo, ambienteGit, reindexando, enviando, atualizar, aoReindexar, aoTravarSegredos],
  );

  const totalServicos = servicos.length;
  const totalAlertas = servicos.filter((s) => s.ehAlerta).length;
  const totalOperacionais = totalServicos - totalAlertas;
  const servicosFiltrados = filtro === "alertas" ? servicos.filter((s) => s.ehAlerta) : servicos;

  const tomGeral: TomBadge =
    atual.porta === null ? "perigo" : totalAlertas > 0 ? "alerta" : "sucesso";
  const rotuloGeral = `${totalOperacionais} de ${totalServicos} serviços operacionais`;

  const modVault = modulos.find(
    (m) =>
      m.modulo.toLowerCase().includes("vault-search") ||
      m.modulo.toLowerCase().includes("vault_search") ||
      m.modulo.toLowerCase() === "index",
  );
  const detVault = extrairDetalheVault(modVault);
  const erroVault = modVault?.erro ?? detVault?.erro ?? null;

  const conectados = agentes.filter((a) => !a.erro && a.entradas.some((e) => e.aponta_para === "app")).length;

  return (
    <div className="tela-estrutura-fixa st-tela">
      <ScreenHeader
        titulo="Status do Ecossistema"
        icone={
          <span className="st-header-icone">
            <Gauge className="icone-md" strokeWidth={1.75} aria-hidden />
          </span>
        }
        selo={<BadgeStatus tom={tomGeral} rotulo={rotuloGeral} />}
        meta={`Atualizado em ${formatarMomento(atualizadoEm)} · automático a cada 15 s`}
        acoes={
          <>
            <button
              className="botao"
              type="button"
              disabled={atualizando}
              onClick={atualizar}
            >
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              {atualizando ? "Atualizando..." : "Atualizar"}
            </button>
            {segredosLiberados ? (
              <button
                className="botao st-botao-perigo"
                type="button"
                disabled={enviando}
                onClick={() => void aoTravarSegredos()}
              >
                <Lock className="icone-sm" strokeWidth={1.75} aria-hidden />
                {enviando ? "Travando..." : "Travar cofre"}
              </button>
            ) : (
              <button
                className="botao botao-primario"
                type="button"
                onClick={() => setModalDestravar(true)}
              >
                <ShieldCheck className="icone-sm" strokeWidth={1.75} aria-hidden />
                Liberar segredos
              </button>
            )}
          </>
        }
      />

      <div className="tela-estrutura-corpo-grade">
        <div className="st-corpo">
          {erro && (
            <p className="erro status-erro" role="alert">
              {erro}
            </p>
          )}
          {avisoInline && (
            <div className="st-feedback-inline" role="status" aria-live="polite">
              <CheckCircle2 className="icone-sm" strokeWidth={1.75} aria-hidden />
              <span>{avisoInline}</span>
            </div>
          )}

          {/* Faixa de 4 KPIs reais */}
          <section className="st-kpis" aria-label="Indicadores principais">
            <article className="st-kpi">
              <div className="st-kpi-topo">
                <span className="st-kpi-rotulo">Servidor MCP</span>
                <BadgeStatus
                  tom={atual.porta !== null ? "sucesso" : "perigo"}
                  rotulo={atual.porta !== null ? "Ativo" : "Indisponível"}
                />
              </div>
              <div className="st-kpi-valor" title={url ?? undefined}>
                {portaAtual !== null ? `127.0.0.1:${portaAtual}` : "Indisponível"}
              </div>
              <div className="st-kpi-rodape">
                <span className="st-kpi-legenda">
                  {portaAtual !== null ? "HTTP local · Bandeja ativa" : "Serviço fora do ar"}
                </span>
                {url !== null && <BotaoCopiar texto={url} rotulo="o endereço do servidor MCP" />}
              </div>
            </article>

            <article className="st-kpi">
              <div className="st-kpi-topo">
                <span className="st-kpi-rotulo">Índice do Cofre</span>
                <BadgeStatus
                  tom={erroVault ? "perigo" : detVault?.pronto ? "sucesso" : "info"}
                  rotulo={erroVault ? "Com erro" : detVault?.pronto ? "Sincronizado" : "Verificando"}
                  iconeCustom={<Database className="icone-sm" strokeWidth={1.75} aria-hidden />}
                />
              </div>
              <div className="st-kpi-valor">
                {detVault && Number.isFinite(detVault.notas) ? `${formatarInteiro(detVault.notas)} notas` : "—"}
              </div>
              <div className="st-kpi-rodape">
                <span className="st-kpi-legenda">
                  {detVault && Number.isFinite(detVault.arquivos)
                    ? `${formatarInteiro(detVault.arquivos)} arquivos${detVault.ultima_atualizacao ? ` · ${formatarMomento(detVault.ultima_atualizacao)}` : ""}`
                    : "Índice SQLite FTS5"}
                </span>
              </div>
            </article>

            <article className="st-kpi">
              <div className="st-kpi-topo">
                <span className="st-kpi-rotulo">Cofre de Segredos</span>
                <BadgeStatus
                  tom={segredosLiberados ? "sucesso" : "alerta"}
                  rotulo={segredosLiberados ? "Destravado" : "Travado"}
                  iconeCustom={
                    segredosLiberados ? (
                      <ShieldCheck className="icone-sm" strokeWidth={1.75} aria-hidden />
                    ) : (
                      <Lock className="icone-sm" strokeWidth={1.75} aria-hidden />
                    )
                  }
                />
              </div>
              <div className="st-kpi-valor">
                {segredosLiberados
                  ? segredosKpi !== null
                    ? `${formatarInteiro(segredosKpi)} ${segredosKpi === 1 ? "credencial" : "credenciais"}`
                    : "—"
                  : "Travado"}
              </div>
              <div className="st-kpi-rodape">
                <span className="st-kpi-legenda">
                  {segredosLiberados
                    ? "Environment Keys em memória · AES-256"
                    : "Libere para usar {{secret:...}} nas requisições"}
                </span>
              </div>
            </article>

            <article className="st-kpi">
              <div className="st-kpi-topo">
                <span className="st-kpi-rotulo">Aprovações / Uso registrado</span>
                <BadgeStatus
                  tom={pendentes.length > 0 ? "alerta" : "sucesso"}
                  rotulo={
                    pendentes.length > 0
                      ? `${formatarInteiro(pendentes.length)} ${pendentes.length === 1 ? "pendente" : "pendentes"}`
                      : "Em dia"
                  }
                />
              </div>
              <div className="st-kpi-valor">
                {usoTotal !== null ? `${formatarInteiro(usoTotal)} chamadas` : "—"}
              </div>
              <div className="st-kpi-rodape">
                <span className="st-kpi-legenda">
                  {usoTotal !== null
                    ? usoTotal > 0
                      ? `${calcularTaxaSucesso(usoTotal, usoErros ?? 0)} sucesso · ${usoErros !== null ? `${formatarInteiro(usoErros)} ${usoErros === 1 ? "erro" : "erros"}` : "—"}`
                      : "Nenhuma chamada registrada"
                    : "—"}
                </span>
              </div>
            </article>
          </section>

          {/* Grade principal: Serviços à esquerda + Agentes e Cofre à direita */}
          <div className="st-grade-principal">
            <section className="st-painel" aria-labelledby="st-titulo-servicos">
              <div className="st-painel-cabecalho">
                <div className="st-painel-titulo-wrap">
                  <Layers className="icone-md st-painel-icone" strokeWidth={1.75} aria-hidden />
                  <h2 id="st-titulo-servicos" className="st-painel-titulo">
                    Saúde dos Serviços e Módulos
                  </h2>
                  <span className="st-painel-resumo">
                    {totalOperacionais} ativos · {totalAlertas} {totalAlertas === 1 ? "alerta" : "alertas"}
                  </span>
                </div>

                <div className="st-filtros" role="group" aria-label="Filtrar serviços">
                  <button
                    type="button"
                    className="st-filtro-btn"
                    aria-pressed={filtro === "todos"}
                    onClick={() => setFiltro("todos")}
                  >
                    Todos ({totalServicos})
                  </button>
                  <button
                    type="button"
                    className="st-filtro-btn"
                    aria-pressed={filtro === "alertas"}
                    onClick={() => setFiltro("alertas")}
                  >
                    Alertas ({totalAlertas})
                  </button>
                </div>
              </div>

              {servicosFiltrados.length === 0 ? (
                <div className="st-vazio" role="status">
                  <CheckCircle2 className="icone-md" strokeWidth={1.75} aria-hidden />
                  <span>Nenhum alerta ativo. Todos os serviços monitorados estão saudáveis.</span>
                </div>
              ) : (
                <ul className="st-lista-servicos">
                  {servicosFiltrados.map((item) => (
                    <li key={item.id} className="st-servico-item">
                      <div className="st-servico-esquerda">
                        <span className="st-servico-icone">{renderizarIconeServico(item.icone)}</span>
                        <div className="st-servico-info">
                          <span className="st-servico-nome">{item.nome}</span>
                          <span className="st-servico-subtitulo" title={item.subtitulo}>
                            {item.subtitulo}
                          </span>
                        </div>
                      </div>
                      <div className="st-servico-direita">
                        <BadgeStatus tom={item.tom} rotulo={item.rotuloBadge} />
                        {item.metrica && <span className="st-servico-metrica">{item.metrica}</span>}
                        {item.acao && (
                          <button
                            type="button"
                            className="botao st-acao-compacta"
                            disabled={item.acao.ocupado}
                            onClick={item.acao.aoClicar}
                          >
                            {item.acao.rotulo}
                          </button>
                        )}
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </section>

            <aside className="st-coluna-direita" aria-label="Agentes e configuração do cofre">
              <section className="st-painel" aria-labelledby="st-titulo-agentes">
                <div className="st-painel-cabecalho">
                  <div className="st-painel-titulo-wrap">
                    <Bot className="icone-md st-painel-icone" strokeWidth={1.75} aria-hidden />
                    <h2 id="st-titulo-agentes" className="st-painel-titulo">
                      Agentes Conectados
                    </h2>
                  </div>
                  <span className="st-painel-resumo">
                    {agentes.length > 0 ? `${conectados}/${agentes.length}` : "—"}
                  </span>
                </div>

                {agentes.length === 0 ? (
                  <div className="st-vazio">
                    <Bot className="icone-sm" strokeWidth={1.75} aria-hidden />
                    <span>Nenhum agente detectado neste computador.</span>
                  </div>
                ) : (
                  <ul className="st-lista-agentes">
                    {agentes.map((ag) => {
                      const info = resumirAgente(ag);
                      return (
                        <li key={ag.agente} className="st-agente-item">
                          <div className="st-agente-info">
                            <span className="st-agente-nome">{ag.nome}</span>
                            <span className="st-agente-detalhe" title={info.detalhe}>
                              {info.detalhe}
                            </span>
                          </div>
                          <BadgeStatus tom={info.tom} rotulo={info.rotulo} />
                        </li>
                      );
                    })}
                  </ul>
                )}
              </section>

              <section className="st-painel" aria-labelledby="st-titulo-cofre">
                <div className="st-painel-cabecalho">
                  <div className="st-painel-titulo-wrap">
                    <FolderOpen className="icone-md st-painel-icone" strokeWidth={1.75} aria-hidden />
                    <h2 id="st-titulo-cofre" className="st-painel-titulo">
                      Cofre e Porteiro MCP
                    </h2>
                  </div>
                </div>

                <div className="st-campo-copiavel">
                  <div className="st-campo-texto">
                    <span className="st-campo-rotulo">Pasta do cofre</span>
                    <span className="st-campo-valor" title={pasta ?? undefined}>
                      {pasta !== null ? abreviarCaminhoCentral(pasta) : "Não definido"}
                    </span>
                  </div>
                  {pasta !== null && <BotaoCopiar texto={pasta} rotulo="o caminho do cofre" />}
                </div>

                <div className="st-campo-copiavel">
                  <div className="st-campo-texto">
                    <span className="st-campo-rotulo">Endereço do porteiro MCP</span>
                    <span className="st-campo-valor" title={url ?? undefined}>
                      {url ?? "Indisponível"}
                    </span>
                  </div>
                  {url !== null && <BotaoCopiar texto={url} rotulo="o endereço do porteiro MCP" />}
                </div>

                <p className="legenda">
                  Atende apenas este computador. Ao fechar a janela, o serviço continua na bandeja.
                </p>
              </section>

              <section
                className={
                  pendentes.length > 0 ? "st-aviso-card st-aviso-card-alerta" : "st-aviso-card"
                }
                aria-live="polite"
              >
                <div className="st-aviso-topo">
                  <ShieldAlert className="icone-md" strokeWidth={1.75} aria-hidden />
                  <span>
                    {pendentes.length > 0
                      ? `${formatarInteiro(pendentes.length)} ${pendentes.length === 1 ? "aprovação aguardando decisão" : "aprovações aguardando decisão"}`
                      : "Proteção do cofre de segredos"}
                  </span>
                </div>
                <p className="st-aviso-texto">
                  Travar o cofre exige confirmação e remove a chave AES da memória sem fechar suas notas.
                </p>
              </section>
            </aside>
          </div>
        </div>
      </div>

      {modalDestravar && (
        <ModalDestravarSegredos
          aoDestravar={(novo) => {
            aoTravar(novo);
            setAtual(novo);
            setAvisoInline("Cofre de segredos liberado.");
            void carregarComplementos();
          }}
          aoFechar={() => setModalDestravar(false)}
        />
      )}
    </div>
  );
}
