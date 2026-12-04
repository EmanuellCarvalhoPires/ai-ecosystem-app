import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  aoNavegar,
  aoReceberNotificacaoApp,
  aprovacoesPendentes,
  definirAparencia,
  EVENTO_APROVACAO,
  lerAparencia,
  lerOrdemModulos,
  lerPreferenciasSistema,
  mensagemDeErro,
  salvarOrdemModulos,
  type EstadoServico,
  type ModoTema,
} from "../api";
import { caminhoAbsoluto, type PedidoDestaqueArvore } from "../arquivos/arvore";
import { ouvirAcoesInterface, proximoNumeroDePedido, VISOES_DO_PAINEL, type AcaoInterfaceIa } from "../interfaceIa/apiInterface";
import { pedirKanban } from "../interfaceIa/pedidoKanban";
import "../arquivos/registro";
import { visualizadorPara } from "../arquivos/visualizadores";
import { aoPedirProposta, EVENTO_PROPOSTAS_MUDARAM, notaNova, propostasListar } from "../editor/apiNotas";
import { EditorNota } from "../editor/EditorNota";
import { ContextoTelaCheia, type TelaCheiaDaCasca } from "../editor/barraEdicao";
import { obterEditor, pedirDestino, salvarAntesDeFechar, salvarTodos, type DestinoNota } from "../editor/registroEditores";
import type { Situacao } from "../editor/salvamento";
import { cofreCaminho, favoritosLer, favoritosSalvar, notaDiaria } from "../navegacao/apiNavegacao";
import { alternarFavorito } from "../navegacao/favoritos";
import { ModalHistoricoVersao } from "../git/ModalHistoricoVersao";
import { abrirCommitNoHistoricoGit } from "../git/estadoGit";
import { definirSecao } from "./secoesTela";
import { pacoteVisivel, usePacotesInstalados } from "./pacotesInstalados";
import { TelaGrafo } from "../navegacao/TelaGrafo";
import { TelaGit } from "../git/TelaGit";
import { gitNotificarEdicao } from "../git/apiGit";
import { Aparencia } from "../telas/Aparencia";
import { ContainerAvisos } from "../telas/comum/ContainerAvisos";
import { ProvedorConfirmacao } from "../telas/comum/Modal";
import { Configuracoes } from "../telas/Configuracoes";
import { Inspector } from "../telas/Inspector";
import { kanbanEhQuadro } from "../telas/kanban/apiKanban";
import { ehQuadro, invalidarQuadros, quadroEmCache } from "../telas/kanban/quadrosConhecidos";
import { TelaQuadro } from "../telas/kanban/TelaQuadro";
import { ModalAprovacao } from "../telas/ModalAprovacao";
import { BarraBuscaDom } from "../componentes/BarraBuscaArquivo";
import { AvisoDocumentoGerado } from "../componentes/AvisoDocumentoGerado";
import { ModalDestravarSegredos } from "../componentes/ModalDestravarSegredos";
import { AvisoRelatorio } from "../telas/relatorio/AvisoRelatorio";
import { relatorioRegistrarEvento } from "../telas/relatorio/apiRelatorio";
import { TelaRelatorio } from "../telas/relatorio/TelaRelatorio";
import { ChatBusca } from "../telas/busca/ChatBusca";
import { Segredos } from "../telas/Segredos";
import { PainelResumoExecucao } from "../telas/sessoes/PainelResumoExecucao";
import { TelaSessoes } from "../telas/sessoes/TelaSessoes";
import { TelaSticky } from "../telas/sticky-notes/TelaSticky";
import { Status } from "../telas/Status";
import { TelaAprovacoes } from "../telas/TelaAprovacoes";
import {
  EVENTO_ATUALIZACOES_MUDARAM,
  totalAtualizacoesDisponiveis,
  verificarAtualizacoesOficiais,
} from "../telas/configuracoes/atualizacaoOficial";
import { TelaTemplates } from "../telas/templates/TelaTemplates";
import { AbrirNota } from "./AbrirNota";
import { aoPedirSaida, cancelarSaida, decidirSaida, sairDoApp } from "./apiSaida";
import { BarraAbas } from "./BarraAbas";
import { EVENTO_APROVACOES_MUDARAM } from "../componentes/pedidoAprovacao";
import { BarraModulos } from "./BarraModulos";
import { BarraStatus } from "./BarraStatus";
import { tratarAtalhoHistorico } from "../historico/atalhoHistorico";
import { avisar } from "../telas/comum/avisos";
import { atalhoDoComando, comandoDoEventoTeclado } from "./atalhos";
import { listarComandos, registrarComandos, type Comando } from "./comandos";
import {
  abasParaFecharADireita,
  abasParaFecharOutras,
  abrir,
  abrirEmSegundoPlano,
  abrirOuSubstituir,
  alternarDireita,
  alternarEsquerda,
  alternarFoco as alternarFocoEstado,
  alternarTrabalho as alternarTrabalhoEstado,
  anterior,
  ativar,
  ativarNotas,
  carregar,
  CHAVE_ARMAZENAMENTO,
  fechar,
  LARGURA_MAXIMA,
  LARGURA_MINIMA,
  moverAba,
  mostrarVisaoNoPainel,
  mudarVisaoEsquerda,
  painelDireitoVisivel,
  painelEsquerdoVisivel,
  proxima,
  redimensionar,
  registrarRecente,
  removerCaminho,
  renomearCaminho,
  serializar,
  type EstadoCasca,
  type VisaoPainel,
} from "./estadoCasca";
import {
  caminhoDaAba,
  caminhoDaNota,
  caminhoDeNotaValido,
  caminhoDoArquivo,
  caminhoDoQuadro,
  ehIdArquivo,
  ehIdModulo,
  ehIdNota,
  ehIdQuadro,
  idDaNota,
  idDoArquivo,
  idDoQuadro,
  MODULOS,
  rotuloDaAba,
  type IdAba,
  type IdModulo,
} from "./modulos";
import { BarraNavegacao } from "./BarraNavegacao";
import { larguraEfetivaPaineis } from "./larguraPaineis";
import { ControlesJanela } from "./ControlesJanela";
import { PainelEsquerdo } from "./PainelEsquerdo";
import { PaletaComandos } from "./PaletaComandos";
import { PilulaToolsMcp } from "./PilulaToolsMcp";

/** Intervalo da consulta periódica de aprovações pendentes. */
const INTERVALO_APROVACOES_MS = 30_000;
/** Passo do redimensionamento pelo teclado. */
const PASSO_TECLADO_PX = 16;

type Lado = "esquerda" | "direita";

/** Faixa arrastável que redimensiona um painel lateral (mouse ou setas do teclado). */
function Divisor({
  lado,
  largura,
  aoMudar,
}: {
  lado: Lado;
  largura: number;
  aoMudar: (px: number) => void;
}) {
  const inicio = useRef<{ x: number; largura: number } | null>(null);
  const [arrastando, setArrastando] = useState(false);

  function novaLargura(base: number, dx: number): number {
    return lado === "esquerda" ? base + dx : base - dx;
  }

  function aoPressionar(evento: PointerEvent<HTMLDivElement>) {
    if (evento.button !== 0) return;
    evento.preventDefault();
    evento.currentTarget.setPointerCapture(evento.pointerId);
    inicio.current = { x: evento.clientX, largura };
    setArrastando(true);
  }

  function aoMover(evento: PointerEvent<HTMLDivElement>) {
    if (inicio.current === null) return;
    aoMudar(novaLargura(inicio.current.largura, evento.clientX - inicio.current.x));
  }

  function aoSoltar(evento: PointerEvent<HTMLDivElement>) {
    if (inicio.current === null) return;
    if (evento.currentTarget.hasPointerCapture(evento.pointerId)) {
      evento.currentTarget.releasePointerCapture(evento.pointerId);
    }
    inicio.current = null;
    setArrastando(false);
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>) {
    if (evento.key === "ArrowLeft" || evento.key === "ArrowRight") {
      evento.preventDefault();
      const dx = evento.key === "ArrowRight" ? PASSO_TECLADO_PX : -PASSO_TECLADO_PX;
      aoMudar(novaLargura(largura, dx));
    }
  }

  return (
    <div
      className={arrastando ? "divisor divisor-ativo" : "divisor"}
      role="separator"
      aria-orientation="vertical"
      aria-label={lado === "esquerda" ? "Redimensionar painel esquerdo" : "Redimensionar painel direito"}
      aria-valuenow={largura}
      aria-valuemin={LARGURA_MINIMA}
      aria-valuemax={LARGURA_MAXIMA}
      tabIndex={0}
      onPointerDown={aoPressionar}
      onPointerMove={aoMover}
      onPointerUp={aoSoltar}
      onPointerCancel={aoSoltar}
      onKeyDown={aoTeclar}
    />
  );
}

/** Situações que impedem substituir a aba ativa sem perder ou sobrescrever o estado. */
const SITUACOES_PROTEGIDAS: readonly Situacao[] = ["sujo", "salvando", "conflito", "erro", "apagada"];

/** Indica se a aba ativa é uma nota/arquivo com alterações não salvas ou problema. */
function abaAtivaProtegida(c: EstadoCasca, situacoes: Record<string, Situacao>): boolean {
  if (c.ativa === null) return false;
  const caminho = caminhoDaAba(c.ativa);
  if (caminho === null) return false;
  const situacaoAtual = obterEditor(caminho)?.situacao() ?? situacoes[caminho];
  return situacaoAtual !== undefined && SITUACOES_PROTEGIDAS.includes(situacaoAtual);
}

/** Conteúdo de uma aba: a tela do módulo, o editor da nota ou o visualizador do arquivo. */
function TelaDaAba({
  id,
  ativa,
  estado,
  ultimaNota,
  esquerdaAberta,
  aoMostrarListaSessoes,
  aoMudar,
  aoAbrirNota,
  aoAbrirNotaNoEditor,
  aoAbrirArquivo,
  aoMudarSituacao,
  aoMudarCaminho,
  mostrarPainelLateral,
  aoGerenciarAgrupamentos,
  aoDestravarSegredos,
}: {
  id: IdAba;
  ativa: IdAba | null;
  estado: EstadoServico;
  /** Nota aberta mais recentemente (centro do grafo local). */
  ultimaNota: string | null;
  esquerdaAberta: boolean;
  aoMostrarListaSessoes: () => void;
  aoMudar: (e: EstadoServico) => void;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  /** Abre a nota direto no editor, sem a checagem de quadro Kanban. */
  aoAbrirNotaNoEditor: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoAbrirArquivo: (caminho: string, novaAba?: boolean) => void;
  aoMudarSituacao: (caminho: string, situacao: Situacao) => void;
  aoMudarCaminho: (de: string, para: string) => void;
  mostrarPainelLateral: boolean;
  aoGerenciarAgrupamentos: () => void;
  aoDestravarSegredos: () => void;
}) {
  if (ehIdNota(id)) {
    return (
      <EditorNota
        key={id}
        caminho={caminhoDaNota(id)}
        ativo={id === ativa}
        mostrarPainelLateral={mostrarPainelLateral}
        aoAbrirNota={aoAbrirNota}
        aoAbrirArquivo={aoAbrirArquivo}
        aoGerenciarAgrupamentos={aoGerenciarAgrupamentos}
        aoDestravarSegredos={aoDestravarSegredos}
        aoMudarSituacao={aoMudarSituacao}
        aoMudarCaminho={aoMudarCaminho}
      />
    );
  }
  if (ehIdQuadro(id)) {
    return (
      <TelaQuadro
        key={id}
        caminho={caminhoDoQuadro(id)}
        ativo={id === ativa}
        aoAbrirNota={aoAbrirNota}
        aoAbrirNotaNoEditor={aoAbrirNotaNoEditor}
        aoMudarSituacao={aoMudarSituacao}
      />
    );
  }
  if (ehIdArquivo(id)) {
    const caminho = caminhoDoArquivo(id);
    const Componente = visualizadorPara(caminho);
    return (
      <Componente
        key={id}
        caminho={caminho}
        ativo={id === ativa}
        aoAbrirNota={aoAbrirNota}
        aoAbrirArquivo={aoAbrirArquivo}
        aoMudarSituacao={aoMudarSituacao}
      />
    );
  }
  switch (id) {
    case "status":
      return <Status estado={estado} aoTravar={aoMudar} />;
    case "grafo":
      return (
        <TelaGrafo
          ativo={id === ativa}
          ultimaNota={ultimaNota}
          aoAbrirNota={aoAbrirNota}
          aoAbrirArquivo={aoAbrirArquivo}
        />
      );
    case "git":
      return <TelaGit />;
    case "inspector":
      return <Inspector />;
    case "segredos":
      return <Segredos />;
    case "templates":
      return <TelaTemplates aoAbrirNota={aoAbrirNota} />;
    case "sessoes":
      return (
        <TelaSessoes
          ativo={id === ativa}
          esquerdaAberta={esquerdaAberta}
          aoMostrarLista={aoMostrarListaSessoes}
          aoAbrirNota={aoAbrirNota}
        />
      );
    case "stickynotes":
      return <TelaSticky ativo={id === ativa} aoAbrirNota={aoAbrirNota} />;
    case "relatorio":
      return <TelaRelatorio />;
    case "aprovacoes":
      return <TelaAprovacoes aoRevisarProposta={(caminho) => aoAbrirNotaNoEditor(caminho, undefined, true)} />;
    case "configuracoes":
      return <Configuracoes />;
    case "aparencia":
      return <Aparencia />;
  }
}

/** Abre o painel esquerdo (se fechado) na visão pedida. */
function comPainelNaVisao(c: EstadoCasca, visao: VisaoPainel): EstadoCasca {
  return mudarVisaoEsquerda(c.esquerdaAberta ? c : alternarEsquerda(c), visao);
}

/** Lê o estado salvo da casca; sem armazenamento, usa o inicial. */
function estadoSalvo(): EstadoCasca {
  try {
    return carregar(localStorage.getItem(CHAVE_ARMAZENAMENTO));
  } catch {
    return carregar(null);
  }
}

/** Casca da interface: barra de módulos, painéis, abas, área central e barra de status. */
export function Casca({
  estado,
  aoMudar,
}: {
  estado: EstadoServico;
  aoMudar: (e: EstadoServico) => void;
}) {
  const [casca, setCasca] = useState<EstadoCasca>(estadoSalvo);
  const pacotesInstalados = usePacotesInstalados();
  const [pendentes, setPendentes] = useState(0);
  // Edições propostas por agentes ainda sem aceitar ou recusar (AIE-57): fazem o sino tocar.
  const [propostasPendentes, setPropostasPendentes] = useState(0);
  // Atualizações oficiais do app ou módulos opcionais disponíveis (LANC-10).
  const [atualizacoesPendentes, setAtualizacoesPendentes] = useState(() => totalAtualizacoesDisponiveis());
  // Ordem dos ícones da barra de módulos, guardada nas configurações do app (AIE-50).
  const [ordemModulos, setOrdemModulos] = useState<string[]>([]);
  const ordemModulosRef = useRef<string[]>([]);
  ordemModulosRef.current = ordemModulos;
  // Situação do salvamento de cada nota aberta, pelo caminho.
  const [situacoes, setSituacoes] = useState<Record<string, Situacao>>({});
  const situacoesRef = useRef(situacoes);
  situacoesRef.current = situacoes;
  const [buscandoNota, setBuscandoNota] = useState(false);
  const [erroNota, setErroNota] = useState<string | null>(null);
  const [mostrandoPaleta, setMostrandoPaleta] = useState(false);
  /** AIE-61: chat da busca com IA aberto por cima do app. */
  const [buscaAberta, setBuscaAberta] = useState(false);
  const [destravandoSegredos, setDestravandoSegredos] = useState(false);
  // Contador de pedidos para a árvore revelar o arquivo ativo (menu da aba e
  // comando "Revelar arquivo ativo na árvore").
  const [pedidoRevelar, setPedidoRevelar] = useState(0);
  // Contador de pedidos de foco no campo da Busca (Ctrl+Shift+F e comando).
  const [pedidoFocoBusca, setPedidoFocoBusca] = useState(0);
  // AIE-72: o que a IA pediu para mostrar na árvore e para escrever no campo da Busca.
  const [pedidoDestaque, setPedidoDestaque] = useState<PedidoDestaqueArvore | null>(null);
  const [pedidoConsulta, setPedidoConsulta] = useState<{ texto: string; n: number } | null>(null);
  // Arquivo cujo histórico está aberto no modal; null com o modal fechado.
  const [historicoDe, setHistoricoDe] = useState<string | null>(null);
  // Estado mais recente da casca, para os tratadores assíncronos e de teclado.
  const cascaRef = useRef(casca);
  // Elemento da área central, alvo da tela cheia do modo foco.
  const areaCentralRef = useRef<HTMLElement | null>(null);
  // Histórico de abas visitadas (voltar e avançar). O contador só força a releitura.
  const historicoAbas = useRef<{ pilha: string[]; indice: number }>({ pilha: [], indice: -1 });
  const [, setVersaoHistorico] = useState(0);
  // Largura da janela: com pouca largura os painéis laterais cedem lugar à área central.
  // Abas fechadas por último (a mais recente no fim), para "Reabrir aba fechada".
  const fechadasRef = useRef<IdAba[]>([]);
  const [larguraJanela, setLarguraJanela] = useState(() => window.innerWidth);

  useEffect(() => {
    function aoRedimensionar() {
      setLarguraJanela(window.innerWidth);
    }
    window.addEventListener("resize", aoRedimensionar);
    return () => window.removeEventListener("resize", aoRedimensionar);
  }, []);

  // Registra cada aba que passa a ficar ativa, descartando o "avançar" anterior.
  useEffect(() => {
    const id = casca.ativa;
    if (id === null) return;
    const h = historicoAbas.current;
    if (h.pilha[h.indice] === id) return;
    h.pilha = [...h.pilha.slice(0, h.indice + 1), id].slice(-100);
    h.indice = h.pilha.length - 1;
    setVersaoHistorico((n) => n + 1);
  }, [casca.ativa]);

  // Relatório de uso (AIE-64): conta o módulo ou o tipo de aba que fica ativo (nunca o caminho).
  useEffect(() => {
    const id = casca.ativa;
    if (id === null) return;
    if (ehIdModulo(id)) relatorioRegistrarEvento("modulo", id);
    else if (ehIdQuadro(id)) relatorioRegistrarEvento("aba", "quadro");
    else if (ehIdNota(id)) relatorioRegistrarEvento("aba", "nota");
    else if (ehIdArquivo(id)) relatorioRegistrarEvento("aba", "arquivo");
  }, [casca.ativa]);

  // Minutos com a janela visível e em foco, contados de 5 em 5 (o backend ignora com a coleta desligada).
  useEffect(() => {
    const intervalo = window.setInterval(
      () => {
        if (document.visibilityState === "visible" && document.hasFocus()) {
          relatorioRegistrarEvento("tempo_ativo", "minutos", 5);
        }
      },
      5 * 60 * 1000,
    );
    return () => window.clearInterval(intervalo);
  }, []);

  /** Índice da aba ainda aberta mais próxima na direção `delta` do histórico, ou -1. */
  function destinoDoHistorico(delta: 1 | -1): number {
    const h = historicoAbas.current;
    for (let i = h.indice + delta; i >= 0 && i < h.pilha.length; i += delta) {
      if (casca.abas.includes(h.pilha[i] as IdAba)) return i;
    }
    return -1;
  }

  function irNoHistorico(delta: 1 | -1) {
    const i = destinoDoHistorico(delta);
    if (i < 0) return;
    const h = historicoAbas.current;
    h.indice = i;
    const id = h.pilha[i] as IdAba;
    setCasca((c) => ativar(c, id));
    setVersaoHistorico((n) => n + 1);
  }

  // Aquece a lista de quadros Kanban, para decidir sem esperar ao abrir notas.
  useEffect(() => {
    void ehQuadro("").catch(() => false);
  }, []);

  // Verificação silenciosa de atualizações do app e módulos opcionais alguns segundos após abrir (LANC-10).
  useEffect(() => {
    let ativo = true;
    const aoMudar = () => {
      if (ativo) setAtualizacoesPendentes(totalAtualizacoesDisponiveis());
    };
    window.addEventListener(EVENTO_ATUALIZACOES_MUDARAM, aoMudar);
    const timer = window.setTimeout(() => {
      void lerPreferenciasSistema()
        .then((prefs) => {
          if (ativo && prefs.verificar_atualizacoes_ao_abrir) {
            return verificarAtualizacoesOficiais({ silencioso: true });
          }
          return undefined;
        })
        .catch(() => undefined);
    }, 4000);
    return () => {
      ativo = false;
      window.clearTimeout(timer);
      window.removeEventListener(EVENTO_ATUALIZACOES_MUDARAM, aoMudar);
    };
  }, []);

  // Grava o estado da casca a cada mudança.
  useEffect(() => {
    cascaRef.current = casca;
    try {
      localStorage.setItem(CHAVE_ARMAZENAMENTO, serializar(casca));
    } catch {
      // Sem armazenamento: segue só em memória.
    }
  }, [casca]);

  // Limpa situações de abas que foram fechadas ou substituídas.
  useEffect(() => {
    const abertos = new Set(casca.abas.map(caminhoDaAba).filter((c): c is string => c !== null));
    setSituacoes((s) => {
      const chaves = Object.keys(s);
      if (chaves.every((k) => abertos.has(k))) return s;
      const filtrado: Record<string, Situacao> = {};
      for (const k of chaves) {
        if (abertos.has(k)) filtrado[k] = s[k];
      }
      return filtrado;
    });
  }, [casca.abas]);

  /**
   * Abre (ou ativa) a aba da nota ou arquivo respeitando a substituição da aba
   * ativa de nota/arquivo (quando limpa) e a abertura explícita em nova aba.
   */
  const abrirNotaNoEditor = useCallback((caminho: string, destino?: DestinoNota, novaAba = false) => {
    const id = caminho.toLowerCase().endsWith(".md") ? idDaNota(caminho) : idDoArquivo(caminho);
    setCasca((c) => {
      const base = abrirOuSubstituir(c, id, {
        novaAba,
        protegida: abaAtivaProtegida(c, situacoesRef.current),
      });
      return ehIdNota(id) ? registrarRecente(base, caminho) : base;
    });
    if (destino && ehIdNota(id)) requestAnimationFrame(() => pedirDestino(caminho, destino));
  }, []);

  /** Abre (ou ativa) a aba própria do quadro Kanban e registra nos recentes. */
  const abrirQuadro = useCallback((caminho: string) => {
    setCasca((c) => registrarRecente(abrir(c, idDoQuadro(caminho)), caminho));
  }, []);

  /**
   * Abre a nota: se está no cache de quadros como quadro, abre quadro:; como
   * nota comum, abre nota:; sem cache, consulta kanbanEhQuadro com limite de
   * 400 ms (erro ou demora => nota:).
   */
  const abrirNota = useCallback(
    (caminho: string, destino?: DestinoNota, novaAba = false) => {
      if (!caminho.toLowerCase().endsWith(".md")) {
        abrirNotaNoEditor(caminho, destino, novaAba);
        return;
      }
      let emCache: boolean | null;
      try {
        emCache = quadroEmCache(caminho);
      } catch {
        emCache = null;
      }
      if (emCache === true) {
        abrirQuadro(caminho);
        return;
      }
      if (emCache === false) {
        abrirNotaNoEditor(caminho, destino, novaAba);
        return;
      }
      let decidido = false;
      const relogio = window.setTimeout(() => {
        if (decidido) return;
        decidido = true;
        abrirNotaNoEditor(caminho, destino, novaAba);
      }, 400);
      kanbanEhQuadro(caminho)
        .then((eh) => {
          if (decidido) return;
          decidido = true;
          window.clearTimeout(relogio);
          if (eh) abrirQuadro(caminho);
          else abrirNotaNoEditor(caminho, destino, novaAba);
        })
        .catch(() => {
          if (decidido) return;
          decidido = true;
          window.clearTimeout(relogio);
          abrirNotaNoEditor(caminho, destino, novaAba);
        });
    },
    [abrirNotaNoEditor, abrirQuadro],
  );

  /**
   * Abre um arquivo do cofre: nota (".md", sem diferenciar maiúsculas) no
   * editor; os demais na aba de arquivo, com o visualizador da extensão.
   */
  const abrirArquivo = useCallback(
    (caminho: string, novaAba = false) => {
      if (caminho.toLowerCase().endsWith(".md")) abrirNota(caminho, undefined, novaAba);
      else abrirNotaNoEditor(caminho, undefined, novaAba);
    },
    [abrirNota, abrirNotaNoEditor],
  );

  /** Guarda a situação do salvamento informada pelo editor da nota. */
  const mudarSituacao = useCallback((caminho: string, situacao: Situacao) => {
    setSituacoes((s) => (s[caminho] === situacao ? s : { ...s, [caminho]: situacao }));
    const pendente = situacao === "sujo" || situacao === "salvando";
    void gitNotificarEdicao(caminho, pendente).catch(() => {});
  }, []);

  /** Acompanha uma renomeação feita na árvore: abas, recentes e situações. */
  const aoRenomeado = useCallback((de: string, para: string, ehPasta: boolean) => {
    invalidarQuadros();
    setCasca((c) => renomearCaminho(c, de, para, ehPasta));
    setSituacoes((s) => {
      let mudou = false;
      const novo: Record<string, Situacao> = {};
      for (const [caminho, situacao] of Object.entries(s)) {
        const afetado = caminho === de || (ehPasta && caminho.startsWith(`${de}/`));
        if (afetado) mudou = true;
        novo[afetado ? para + caminho.slice(de.length) : caminho] = situacao;
      }
      return mudou ? novo : s;
    });
  }, []);

  /** Acompanha uma exclusão feita na árvore: fecha as abas e limpa as situações. */
  const aoExcluido = useCallback((caminho: string, ehPasta: boolean) => {
    invalidarQuadros();
    setCasca((c) => removerCaminho(c, caminho, ehPasta));
    setSituacoes((s) => {
      const resto: Record<string, Situacao> = {};
      let mudou = false;
      for (const [chave, situacao] of Object.entries(s)) {
        if (chave === caminho || (ehPasta && chave.startsWith(`${caminho}/`))) mudou = true;
        else resto[chave] = situacao;
      }
      return mudou ? resto : s;
    });
  }, []);

  /**
   * Fecha uma aba. Para uma nota ou arquivo, salva antes; se o salvamento
   * falhar, a aba continua aberta e fica ativa para o usuário ver o problema.
   * Devolve true se a aba foi fechada e false se continua aberta.
   */
  const fecharAba = useCallback(async (id: IdAba): Promise<boolean> => {
    const caminho = caminhoDaAba(id);
    if (caminho !== null) {
      let salvo: boolean;
      try {
        salvo = await salvarAntesDeFechar(caminho);
      } catch {
        salvo = false;
      }
      if (!salvo) {
        setCasca((c) => ativar(c, id));
        return false;
      }
      setSituacoes((s) => {
        if (!(caminho in s)) return s;
        const resto = { ...s };
        delete resto[caminho];
        return resto;
      });
    }
    setCasca((c) => fechar(c, id));
    fechadasRef.current = [...fechadasRef.current.filter((f) => f !== id), id].slice(-20);
    return true;
  }, []);

  /** Reabre a última aba fechada que ainda não está aberta. */
  const reabrirAbaFechada = useCallback(() => {
    while (fechadasRef.current.length > 0) {
      const id = fechadasRef.current.pop();
      if (id !== undefined && !cascaRef.current.abas.includes(id)) {
        setCasca((c) => abrir(c, id));
        return;
      }
    }
  }, []);

  // Carrega a ordem salva dos ícones da barra; se falhar, fica a ordem padrão.
  useEffect(() => {
    let ativo = true;
    lerOrdemModulos()
      .then((ordem) => {
        if (ativo) setOrdemModulos(ordem);
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
    };
  }, []);

  // Notificações nativas enviadas pelos agentes (`app_notificar`, AIE-235).
  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;
    aoReceberNotificacaoApp((n) => {
      if (!ativo) return;
      const texto = n.titulo && n.titulo !== "AI Ecosystem" ? `${n.titulo}: ${n.mensagem}` : n.mensagem;
      const tipo = n.tipo === "sucesso" || n.tipo === "aviso" || n.tipo === "erro" ? n.tipo : "info";
      avisar(texto, { id: n.id, tipo, duracaoMs: 8000 });
    })
      .then((unlisten) => {
        if (ativo) parar = unlisten;
        else unlisten();
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
      parar?.();
    };
  }, []);

  /** Aplica a nova ordem na hora e grava nas configurações; se a gravação falhar, avisa e volta à anterior. */
  const mudarOrdemModulos = useCallback((nova: string[]) => {
    const anterior = ordemModulosRef.current;
    ordemModulosRef.current = nova;
    setOrdemModulos(nova);
    salvarOrdemModulos(nova)
      .then((gravada) => setOrdemModulos(gravada))
      .catch((e: unknown) => {
        setOrdemModulos(anterior);
        avisar(`Não foi possível salvar a ordem dos ícones: ${mensagemDeErro(e)}`);
      });
  }, []);

  /** Troca o modo do tema (claro, escuro ou do sistema) mantendo o tema e os trechos. */
  const mudarModoTema = useCallback((modo: ModoTema) => {
    lerAparencia()
      .then((ativa) => definirAparencia({ ...ativa.aparencia, modo }))
      .catch((e: unknown) => setErroNota(mensagemDeErro(e)));
  }, []);

  /** Fecha as abas uma por vez; se uma continuar aberta, para. */
  const fecharAbas = useCallback(
    async (ids: IdAba[]) => {
      for (const id of ids) {
        if (!(await fecharAba(id))) return;
      }
    },
    [fecharAba],
  );

  /** Fecha todas as abas, menos a informada. */
  const fecharOutras = useCallback(
    (id: IdAba) => {
      void fecharAbas(abasParaFecharOutras(cascaRef.current, id));
    },
    [fecharAbas],
  );

  /** Fecha as abas à direita da informada. */
  const fecharADireita = useCallback(
    (id: IdAba) => {
      void fecharAbas(abasParaFecharADireita(cascaRef.current, id));
    },
    [fecharAbas],
  );

  /** Copia o caminho relativo para a área de transferência. */
  const copiarCaminho = useCallback((caminho: string) => {
    navigator.clipboard.writeText(caminho).catch(() => undefined);
  }, []);

  /** Copia o caminho absoluto normalizado para a área de transferência. */
  const copiarCaminhoAbsoluto = useCallback(
    (caminho: string) => {
      const resolver = estado.pasta_cofre ? Promise.resolve(estado.pasta_cofre) : cofreCaminho();
      resolver
        .then((pasta) => navigator.clipboard.writeText(caminhoAbsoluto(pasta, caminho)))
        .catch((e: unknown) => setErroNota(mensagemDeErro(e)));
    },
    [estado.pasta_cofre],
  );

  /** Mostra o arquivo da aba na árvore: ativa a aba, abre o painel e pede a revelação. */
  const revelarNaArvore = useCallback((caminho: string) => {
    setCasca((c) => {
      const aba = c.abas.find((id) => caminhoDaAba(id) === caminho);
      const base = aba === undefined ? c : ativar(c, aba);
      return comPainelNaVisao(base, "arquivos");
    });
    setPedidoRevelar((n) => n + 1);
  }, []);

  /** Abre o painel esquerdo na busca e pede o foco no campo. */
  const abrirBusca = useCallback(() => {
    setCasca((c) => comPainelNaVisao(c, "busca"));
    setPedidoFocoBusca((n) => n + 1);
  }, []);

  /**
   * AIE-72: executa o que a IA pediu para mostrar na tela (a ação já foi conferida pelo backend).
   * Lê as funções mais recentes por uma ref, porque o ouvinte do evento é registrado uma vez só.
   */
  const tratarAcaoInterfaceRef = useRef<(acao: AcaoInterfaceIa) => void>(() => undefined);
  tratarAcaoInterfaceRef.current = (acao) => {
    const mostrarPainel = (visao: VisaoPainel) =>
      setCasca((c) => mostrarVisaoNoPainel(c, visao, historicoAbas.current.pilha));
    switch (acao.acao) {
      case "destacar":
      case "abrir_pasta":
        mostrarPainel("arquivos");
        setPedidoDestaque({
          caminho: acao.caminho,
          abrirPasta: acao.acao === "abrir_pasta",
          n: proximoNumeroDePedido(),
        });
        break;
      case "abrir_arquivo":
        abrirArquivo(acao.caminho);
        break;
      case "abrir_kanban":
        pedirKanban({ quadro: acao.quadro, ticket: acao.ticket, coluna: acao.coluna });
        abrirQuadro(acao.quadro);
        break;
      case "abrir_tela":
        if ((VISOES_DO_PAINEL as readonly string[]).includes(acao.tela)) mostrarPainel(acao.tela as VisaoPainel);
        else if (ehIdModulo(acao.tela)) abrirModulo(acao.tela);
        break;
      case "preencher_busca":
        mostrarPainel("busca");
        setPedidoConsulta({ texto: acao.texto, n: proximoNumeroDePedido() });
        break;
    }
  };
  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;
    ouvirAcoesInterface((acao) => tratarAcaoInterfaceRef.current(acao))
      .then((p) => {
        if (ativo) parar = p;
        else p();
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
      parar?.();
    };
  }, []);

  /** Cria uma nota "Sem título" na raiz do cofre e a abre em nova aba. */
  const novaNota = useCallback(() => {
    notaNova()
      .then((nota) => abrirNota(nota.caminho, undefined, true))
      .catch((e: unknown) => setErroNota(mensagemDeErro(e)));
  }, [abrirNota]);

  /** Abre a nota diária do dia (o app a cria pelo molde se não existir) em nova aba. */
  const abrirNotaDiaria = useCallback(() => {
    notaDiaria()
      .then((caminho) => abrirNota(caminho, undefined, true))
      .catch((e: unknown) => setErroNota(mensagemDeErro(e)));
  }, [abrirNota]);

  /** Abre o histórico da nota da aba ativa; com outra aba ativa, não faz nada. */
  const verHistoricoDaNotaAtual = useCallback(() => {
    const ativa = cascaRef.current.ativa;
    if (ativa !== null && ehIdNota(ativa)) setHistoricoDe(caminhoDaNota(ativa));
  }, []);

  // Permite ao popover de Blame do editor abrir um commit diretamente no módulo Git.
  useEffect(() => {
    function aoAbrirCommit(ev: Event) {
      const hash = (ev as CustomEvent<{ hash?: string }>).detail?.hash;
      if (!hash) return;
      abrirCommitNoHistoricoGit(hash);
      abrirModulo("git");
    }
    window.addEventListener("aie:git-abrir-commit", aoAbrirCommit);
    return () => window.removeEventListener("aie:git-abrir-commit", aoAbrirCommit);
  }, [abrirModulo]);

  /** Põe a nota ativa nos favoritos ou a tira de lá. */
  const favoritarNotaAtual = useCallback(() => {
    const ativa = cascaRef.current.ativa;
    if (ativa === null || !ehIdNota(ativa)) return;
    const caminho = caminhoDaNota(ativa);
    favoritosLer()
      .then((lista) => favoritosSalvar(alternarFavorito(lista, caminho)))
      .catch((e: unknown) => setErroNota(mensagemDeErro(e)));
  }, []);

  // Navegação pedida pela bandeja: abre ou ativa a aba.
  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;
    aoNavegar((tela) => {
      if (ativo) setCasca((c) => abrir(c, tela));
    })
      .then((p) => {
        if (ativo) {
          parar = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
      parar?.();
    };
  }, []);

  // Proposta de um agente para uma nota (AIE-57): abre a aba da nota em segundo
  // plano, sem tirar o usuário da tela atual, e atualiza o sino de Aprovações.
  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;

    function atualizar() {
      propostasListar()
        .then((lista) => {
          if (ativo) setPropostasPendentes(lista.length);
        })
        .catch(() => undefined);
    }

    atualizar();
    aoPedirProposta((proposta) => {
      if (!ativo) return;
      if (caminhoDeNotaValido(proposta.caminho)) {
        setCasca((c) => abrirEmSegundoPlano(c, idDaNota(proposta.caminho)));
      }
      atualizar();
    })
      .then((p) => {
        if (ativo) {
          parar = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);
    const intervalo = window.setInterval(atualizar, INTERVALO_APROVACOES_MS);
    // Aceitar ou recusar uma proposta para o sino na hora.
    window.addEventListener(EVENTO_PROPOSTAS_MUDARAM, atualizar);
    return () => {
      ativo = false;
      parar?.();
      window.clearInterval(intervalo);
      window.removeEventListener(EVENTO_PROPOSTAS_MUDARAM, atualizar);
    };
  }, []);

  // "Sair" da bandeja: salva todas as notas e só então confirma a saída; se
  // alguma não salvou, cancela a saída e avisa no painel esquerdo.
  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;

    async function salvarESair() {
      let salvouTudo: boolean;
      try {
        salvouTudo = await salvarTodos();
      } catch {
        salvouTudo = false;
      }
      const decisao = decidirSaida(salvouTudo);
      if (decisao.acao === "sair") {
        await sairDoApp().catch(() => undefined);
        return;
      }
      await cancelarSaida().catch(() => undefined);
      if (!ativo) return;
      setErroNota(decisao.mensagem);
      // O aviso fica no painel esquerdo: garante que ele esteja aberto.
      setCasca((c) => (c.esquerdaAberta ? c : alternarEsquerda(c)));
    }

    aoPedirSaida(() => {
      if (ativo) void salvarESair();
    })
      .then((p) => {
        if (ativo) {
          parar = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
      parar?.();
    };
  }, []);

  // Contagem de aprovações pendentes: na montagem, a cada pedido e a cada 30 s.
  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;

    function atualizar() {
      aprovacoesPendentes()
        .then((lista) => {
          if (ativo) setPendentes(lista.length);
        })
        .catch(() => undefined);
    }

    atualizar();
    listen(EVENTO_APROVACAO, () => atualizar())
      .then((p) => {
        if (ativo) {
          parar = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);
    const intervalo = window.setInterval(atualizar, INTERVALO_APROVACOES_MS);
    // Decidir ou adiar um pedido atualiza o selo na hora, sem esperar o próximo ciclo.
    window.addEventListener(EVENTO_APROVACOES_MUDARAM, atualizar);

    return () => {
      ativo = false;
      parar?.();
      window.clearInterval(intervalo);
      window.removeEventListener(EVENTO_APROVACOES_MUDARAM, atualizar);
    };
  }, []);

  // Atalhos globais: despachados a partir do registro compartilhado de comandos.
  useEffect(() => {
    function aoTeclar(evento: globalThis.KeyboardEvent) {
      if (
        (evento.ctrlKey || evento.metaKey) &&
        !evento.shiftKey &&
        !evento.altKey &&
        evento.key.toLowerCase() === "f"
      ) {
        evento.preventDefault();
        window.dispatchEvent(new CustomEvent("aie2:abrir-busca-arquivo", { cancelable: true }));
        return;
      }
      // Ctrl+Z, Ctrl+Shift+Z e Ctrl+Y: histórico de ações da tela (AIE-51). Em campo de texto
      // com foco, ou com diálogo aberto, vale o desfazer nativo.
      if (
        tratarAtalhoHistorico(evento, {
          elementoFocado: document.activeElement,
          haCamadaAberta: document.querySelector(".fundo-modal, .menu-suspenso") !== null,
          avisar,
          mensagemDeErro,
        })
      ) {
        evento.preventDefault();
        return;
      }
      if (!evento.ctrlKey || evento.altKey || evento.metaKey) return;
      const comando = comandoDoEventoTeclado(listarComandos(), evento);
      if (comando !== undefined) {
        evento.preventDefault();
        comando.executar();
      }
    }
    window.addEventListener("keydown", aoTeclar, { capture: true });
    return () => window.removeEventListener("keydown", aoTeclar, { capture: true });
  }, []);

  // Sai da tela cheia sempre que o estado deixa o modo foco (por qualquer caminho).
  useEffect(() => {
    if (casca.telaCheia !== "foco" && document.fullscreenElement !== null) {
      void document.exitFullscreen().catch(() => undefined);
    }
  }, [casca.telaCheia]);

  // Esc do navegador sai da tela cheia: devolve o estado a "nenhum".
  useEffect(() => {
    function aoMudarTelaCheia() {
      if (document.fullscreenElement === null) {
        setCasca((c) => (c.telaCheia === "foco" ? { ...c, telaCheia: "nenhum" } : c));
      }
    }
    document.addEventListener("fullscreenchange", aoMudarTelaCheia);
    return () => document.removeEventListener("fullscreenchange", aoMudarTelaCheia);
  }, []);

  // Trocar de aba encerra o modo foco (a tela cheia sai pela regra acima).
  useEffect(() => {
    setCasca((c) => (c.telaCheia === "foco" ? { ...c, telaCheia: "nenhum" } : c));
  }, [casca.ativa]);

  // Desmontar sai da tela cheia para não deixar a janela presa nela.
  useEffect(() => {
    return () => {
      if (document.fullscreenElement !== null) {
        void document.exitFullscreen().catch(() => undefined);
      }
    };
  }, []);

  const fecharBusca = useCallback(() => setBuscaAberta(false), []);

  function abrirModulo(id: IdModulo) {
    setCasca((c) => abrir(c, id));
  }

  /**
   * Abre ou fecha um painel lateral. Se a janela não comporta os dois painéis
   * mais a área central mínima, abrir um fecha o outro (o último pedido vence).
   */
  function alternarPainel(lado: Lado) {
    setCasca((c) => {
      const aberto = lado === "esquerda" ? c.esquerdaAberta : c.direitaAberta;
      const novo = lado === "esquerda" ? alternarEsquerda(c) : alternarDireita(c);
      if (aberto) return novo;
      // Só há painel direito na casca no módulo Sessões; nas notas o painel fica dentro do editor.
      const direitaNaCasca = ehIdModulo(novo.ativa) && novo.ativa === "sessoes";
      if (!direitaNaCasca) return novo;
      const cabem = larguraEfetivaPaineis(
        { esquerda: novo.esquerdaAberta ? novo.larguraEsquerda : 0, direita: novo.direitaAberta ? novo.larguraDireita : 0 },
        window.innerWidth,
      );
      if (novo.esquerdaAberta && novo.direitaAberta && cabem.direita === 0) {
        return lado === "esquerda" ? { ...novo, direitaAberta: false } : { ...novo, esquerdaAberta: false };
      }
      return novo;
    });
  }

  function mudarLargura(lado: Lado, px: number) {
    setCasca((c) => redimensionar(c, lado, px));
  }

  /** Liga/desliga o modo foco: decide no estado puro e pede a tela cheia. */
  const alternarFoco = useCallback(() => {
    const novo = alternarFocoEstado(cascaRef.current);
    setCasca(novo);
    if (novo.telaCheia === "foco") {
      void areaCentralRef.current?.requestFullscreen().catch(() => undefined);
    }
  }, []);

  /** Liga/desliga o modo trabalho: só esconde os painéis, sem tela cheia. */
  const alternarTrabalho = useCallback(() => {
    setCasca(alternarTrabalhoEstado(cascaRef.current));
  }, []);

  // Comandos da paleta. Leem o estado mais recente por cascaRef e saem do
  // registro quando a casca desmonta.
  useEffect(() => {
    const mostrarVisao = (visao: VisaoPainel) => () => setCasca((c) => comPainelNaVisao(c, visao));
    const comandos: Comando[] = [
      {
        id: "abrir-paleta",
        rotulo: "Abrir paleta de comandos",
        grupo: "Geral",
        atalho: atalhoDoComando("abrir-paleta"),
        executar: () => {
          setBuscandoNota(false);
          setMostrandoPaleta(true);
        },
      },
      {
        id: "abrir-nota",
        rotulo: "Abrir nota",
        grupo: "Arquivo",
        atalho: atalhoDoComando("abrir-nota"),
        executar: () => {
          setMostrandoPaleta(false);
          setBuscandoNota(true);
        },
      },
      {
        id: "nova-nota",
        rotulo: "Nova nota",
        grupo: "Arquivo",
        atalho: atalhoDoComando("nova-nota"),
        executar: novaNota,
      },
      {
        id: "buscar-no-arquivo",
        rotulo: "Localizar no arquivo atual",
        grupo: "Arquivo",
        atalho: atalhoDoComando("buscar-no-arquivo"),
        executar: () => {
          window.dispatchEvent(new CustomEvent("aie2:abrir-busca-arquivo", { cancelable: true }));
        },
      },
      {
        id: "buscar-no-cofre",
        rotulo: "Buscar no cofre",
        grupo: "Arquivo",
        atalho: atalhoDoComando("buscar-no-cofre"),
        executar: abrirBusca,
      },
      {
        id: "fechar-aba",
        rotulo: "Fechar aba",
        grupo: "Abas",
        atalho: atalhoDoComando("fechar-aba"),
        executar: () => {
          const ativa = cascaRef.current.ativa;
          if (ativa !== null) void fecharAba(ativa);
        },
      },
      {
        id: "reabrir-aba",
        rotulo: "Reabrir aba fechada",
        grupo: "Abas",
        atalho: atalhoDoComando("reabrir-aba"),
        executar: reabrirAbaFechada,
      },
      {
        id: "proxima-aba",
        rotulo: "Próxima aba",
        grupo: "Abas",
        atalho: atalhoDoComando("proxima-aba"),
        executar: () => setCasca((c) => proxima(c)),
      },
      {
        id: "aba-anterior",
        rotulo: "Aba anterior",
        grupo: "Abas",
        atalho: atalhoDoComando("aba-anterior"),
        executar: () => setCasca((c) => anterior(c)),
      },
      {
        id: "alternar-painel-esquerdo",
        rotulo: "Mostrar ou ocultar o painel esquerdo",
        grupo: "Painéis",
        executar: () => alternarPainel("esquerda"),
      },
      {
        id: "alternar-painel-direito",
        rotulo: "Mostrar ou ocultar o painel direito",
        grupo: "Painéis",
        executar: () => alternarPainel("direita"),
      },
      { id: "mostrar-arquivos", rotulo: "Mostrar arquivos", grupo: "Painéis", executar: mostrarVisao("arquivos") },
      {
        id: "mostrar-tags",
        rotulo: "Mostrar tags",
        grupo: "Painéis",
        sinonimos: ["etiquetas"],
        executar: mostrarVisao("tags"),
      },
      { id: "mostrar-favoritos", rotulo: "Mostrar favoritos", grupo: "Painéis", executar: mostrarVisao("favoritos") },
      {
        id: "revelar-arquivo-ativo",
        rotulo: "Revelar arquivo ativo na árvore",
        grupo: "Arquivo",
        executar: () => {
          const ativa = cascaRef.current.ativa;
          const caminho = ativa === null ? null : caminhoDaAba(ativa);
          if (caminho !== null) revelarNaArvore(caminho);
        },
      },
      {
        id: "favoritar-nota-atual",
        rotulo: "Favoritar ou tirar dos favoritos a nota atual",
        grupo: "Arquivo",
        executar: favoritarNotaAtual,
      },
      { id: "modo-foco", rotulo: "Alternar modo foco", grupo: "Painéis", executar: alternarFoco },
      { id: "modo-trabalho", rotulo: "Alternar modo trabalho", grupo: "Painéis", executar: alternarTrabalho },
      {
        id: "tema-claro",
        rotulo: "Usar o modo claro",
        grupo: "Aparência",
        sinonimos: ["tema claro", "tema"],
        executar: () => mudarModoTema("claro"),
      },
      {
        id: "tema-escuro",
        rotulo: "Usar o modo escuro",
        grupo: "Aparência",
        sinonimos: ["tema escuro", "tema"],
        executar: () => mudarModoTema("escuro"),
      },
      {
        id: "tema-sistema",
        rotulo: "Seguir o modo do sistema",
        grupo: "Aparência",
        sinonimos: ["tema automático", "tema"],
        executar: () => mudarModoTema("sistema"),
      },
      ...MODULOS.filter((m) => pacoteVisivel(m.id, pacotesInstalados)).map((m) => ({
        id: `abrir-${m.id}`,
        rotulo: `Abrir ${m.rotulo}`,
        grupo: "Módulos",
        executar: () => setCasca((c) => abrir(c, m.id)),
      })),
      { id: "nota-diaria", rotulo: "Abrir a nota diária", grupo: "Arquivo", executar: abrirNotaDiaria },
      {
        id: "abrir-busca-ia",
        rotulo: "Abrir busca com IA",
        grupo: "Módulos",
        sinonimos: ["perguntar à IA", "chat", "ia local", "procurar no computador"],
        executar: () => setBuscaAberta(true),
      },
      // Vem depois dos comandos gerados dos módulos: id repetido vale o último.
      { id: "abrir-grafo", rotulo: "Abrir o grafo", grupo: "Módulos", executar: () => setCasca((c) => abrir(c, "grafo")) },
      {
        id: "historico-da-nota",
        rotulo: "Ver o histórico da nota atual",
        grupo: "Arquivo",
        executar: verHistoricoDaNotaAtual,
      },
    ];
    return registrarComandos(comandos.filter((c) => pacoteVisivel(c.id, pacotesInstalados)));
  }, [
    novaNota,
    abrirBusca,
    fecharAba,
    revelarNaArvore,
    favoritarNotaAtual,
    alternarFoco,
    alternarTrabalho,
    abrirNotaDiaria,
    verHistoricoDaNotaAtual,
    reabrirAbaFechada,
    mudarModoTema,
    pacotesInstalados,
  ]);

  const moduloAtivo: IdModulo | null = ehIdModulo(casca.ativa) ? casca.ativa : null;
  useEffect(() => {
    if (moduloAtivo !== null && !pacoteVisivel(moduloAtivo, pacotesInstalados)) {
      setCasca((c) => abrir(c, "status"));
    }
  }, [moduloAtivo, pacotesInstalados]);
  const arquivoAtivo: string | null = casca.ativa === null ? null : caminhoDaAba(casca.ativa);
  const ehNotaAtiva = casca.ativa !== null && ehIdNota(casca.ativa);
  const painelDireitoNaCasca = moduloAtivo === "sessoes";
  const direitaDesejada = painelDireitoVisivel(casca);

  const largurasPaineis = larguraEfetivaPaineis(
    {
      esquerda: painelEsquerdoVisivel(casca) ? casca.larguraEsquerda : 0,
      direita: painelDireitoNaCasca && direitaDesejada ? casca.larguraDireita : 0,
    },
    larguraJanela,
  );
  const esquerdaMostrada = largurasPaineis.esquerda > 0;
  const direitaMostrada = largurasPaineis.direita > 0;

  // Valor do contexto de tela cheia consumido pela barra de edição.
  const valorTelaCheia = useMemo<TelaCheiaDaCasca>(
    () => ({
      telaCheia: casca.telaCheia,
      aoAlternarFoco: alternarFoco,
      aoAlternarTrabalho: alternarTrabalho,
    }),
    [casca.telaCheia, alternarFoco, alternarTrabalho],
  );

  return (
    <ProvedorConfirmacao>
      <ContextoTelaCheia.Provider value={valorTelaCheia}>
        <div className={`casca casca-com-controles${direitaMostrada ? " casca-painel-direito" : ""}`}>
          <ControlesJanela />
          <div className="casca-corpo">
            <BarraModulos
              ativo={moduloAtivo}
              aoEscolher={abrirModulo}
              aoEscolherNotas={() => setCasca((c) => ativarNotas(c, historicoAbas.current.pilha))}
              selos={{ aprovacoes: pendentes + propostasPendentes + atualizacoesPendentes }}
              alertas={{ aprovacoes: propostasPendentes > 0 || atualizacoesPendentes > 0 }}
              ordem={ordemModulos}
              aoMudarOrdem={mudarOrdemModulos}
              aoAbrirBusca={
                pacotesInstalados.has("busca-ia-local")
                  ? () => setBuscaAberta((aberta) => !aberta)
                  : undefined
              }
              buscaAberta={pacotesInstalados.has("busca-ia-local") && buscaAberta}
            />
            {esquerdaMostrada && (
              <>
                <aside
                  className="painel-esquerdo"
                  style={{ width: largurasPaineis.esquerda }}
                  aria-label="Painel esquerdo"
                >
                  <PainelEsquerdo
                    ativo={moduloAtivo}
                    aoAbrir={abrirModulo}
                    visao={casca.visaoEsquerda}
                    aoMudarVisao={(visao) => setCasca((c) => mudarVisaoEsquerda(c, visao))}
                    pastaCofre={estado.pasta_cofre}
                    arquivoAtivo={arquivoAtivo}
                    pedidoRevelar={pedidoRevelar}
                    pedidoFocoBusca={pedidoFocoBusca}
                    pedidoDestaque={pedidoDestaque}
                    pedidoConsulta={pedidoConsulta}
                    notaAtiva={casca.ativa !== null && ehIdNota(casca.ativa) ? caminhoDaNota(casca.ativa) : null}
                    aoAbrirNota={abrirNota}
                    aoAbrirArquivo={abrirArquivo}
                    aoRenomeado={aoRenomeado}
                    aoExcluido={aoExcluido}
                    aoAbrirHistorico={setHistoricoDe}
                    aoNotaDiaria={abrirNotaDiaria}
                    aoErro={setErroNota}
                    erro={erroNota}
                  />
                </aside>
                <Divisor
                  lado="esquerda"
                  largura={largurasPaineis.esquerda}
                  aoMudar={(px) => mudarLargura("esquerda", px)}
                />
              </>
            )}
            <main className="area-central" ref={areaCentralRef}>
              <BarraAbas
                abas={casca.abas}
                ativa={casca.ativa}
                situacoes={situacoes}
                esquerdaAberta={esquerdaMostrada}
                direitaAberta={painelDireitoNaCasca ? direitaMostrada : ehNotaAtiva && direitaDesejada}
                mostrarBotaoDireita={ehNotaAtiva || painelDireitoNaCasca}
                aoAtivar={(id) => setCasca((c) => ativar(c, id))}
                aoFechar={(id) => void fecharAba(id)}
                aoAlternarEsquerda={() => alternarPainel("esquerda")}
                aoAlternarDireita={() => alternarPainel("direita")}
                aoMover={(id, indice) => setCasca((c) => moverAba(c, id, indice))}
                aoFecharOutras={fecharOutras}
                aoFecharADireita={fecharADireita}
                aoCopiarCaminho={copiarCaminho}
                aoCopiarCaminhoAbsoluto={copiarCaminhoAbsoluto}
                aoRevelar={revelarNaArvore}
                aoVerHistorico={setHistoricoDe}
              />
              <BarraNavegacao
                caminho={arquivoAtivo}
                titulo={casca.ativa === null ? (casca.abas.length > 0 ? "Notas" : "") : rotuloDaAba(casca.ativa)}
                podeVoltar={destinoDoHistorico(-1) >= 0}
                podeAvancar={destinoDoHistorico(1) >= 0}
                aoVoltar={() => irNoHistorico(-1)}
                aoAvancar={() => irNoHistorico(1)}
                aoCopiarCaminho={copiarCaminho}
                aoCopiarCaminhoAbsoluto={copiarCaminhoAbsoluto}
                aoRevelar={revelarNaArvore}
                aoVerHistorico={casca.ativa !== null && ehIdNota(casca.ativa) ? verHistoricoDaNotaAtual : null}
                aoRenomeado={aoRenomeado}
                aoErro={setErroNota}
              />
              <BarraBuscaDom />
              <div className="conteudo-abas">
                {casca.abas.length === 0 || casca.ativa === null ? (
                  <div className="vazio-abas">
                    <p>{casca.abas.length === 0 ? "Nenhuma aba aberta." : "Nenhuma nota aberta."}</p>
                    <ul className="vazio-abas-acoes">
                      <li>
                        <button type="button" className="botao" onClick={novaNota}>
                          Nova nota
                          <kbd className="vazio-abas-atalho">Ctrl+N</kbd>
                        </button>
                      </li>
                      <li>
                        <button type="button" className="botao" onClick={() => setBuscandoNota(true)}>
                          Ir para arquivo
                          <kbd className="vazio-abas-atalho">Ctrl+O</kbd>
                        </button>
                      </li>
                      <li>
                        <button type="button" className="botao" onClick={abrirNotaDiaria}>
                          Nota diária
                        </button>
                      </li>
                      <li>
                        <button type="button" className="botao" onClick={() => abrirModulo("status")}>
                          Abrir Status
                        </button>
                      </li>
                    </ul>
                  </div>
                ) : (
                  casca.abas.map((id) => (
                    <section
                      key={id}
                      className={ehIdNota(id) || ehIdArquivo(id) ? "painel-aba painel-aba-nota" : "painel-aba"}
                      role="tabpanel"
                      hidden={id !== casca.ativa}
                      aria-label={rotuloDaAba(id)}
                    >
                      <TelaDaAba
                        id={id}
                        ativa={casca.ativa}
                        estado={estado}
                        ultimaNota={casca.recentes[0] ?? null}
                        esquerdaAberta={esquerdaMostrada}
                        aoMostrarListaSessoes={() =>
                          setCasca((c) => (c.esquerdaAberta ? c : alternarEsquerda(c)))
                        }
                        aoMudar={aoMudar}
                        aoAbrirNota={abrirNota}
                        aoAbrirNotaNoEditor={abrirNotaNoEditor}
                        aoAbrirArquivo={abrirArquivo}
                        aoMudarSituacao={mudarSituacao}
                        aoMudarCaminho={(de, para) => aoRenomeado(de, para, false)}
                        mostrarPainelLateral={direitaDesejada}
                        aoGerenciarAgrupamentos={() => {
                          definirSecao("segredos", "seg-agrupamentos");
                          abrirModulo("segredos");
                        }}
                        aoDestravarSegredos={() => setDestravandoSegredos(true)}
                      />
                    </section>
                  ))
                )}
              </div>
            </main>
            {direitaMostrada && (
              <>
                <Divisor
                  lado="direita"
                  largura={largurasPaineis.direita}
                  aoMudar={(px) => mudarLargura("direita", px)}
                />
                <aside
                  className="painel-direito"
                  style={{ width: largurasPaineis.direita }}
                  aria-label="Painel direito"
                  data-modulo={moduloAtivo ?? undefined}
                >
                  <PainelResumoExecucao aoAbrirNota={abrirNota} />
                </aside>
              </>
            )}
          </div>
          <PilulaToolsMcp />
          <BarraStatus
            estado={estado}
            pendentes={pendentes}
            aoClicarSegredos={() => {
              if (estado.segredos_destravados) {
                abrirModulo("segredos");
              } else {
                setDestravandoSegredos(true);
              }
            }}
            aoClicarGit={() => abrirModulo("git")}
            aoClicarAprovacoes={() => abrirModulo("aprovacoes")}
          />
          <ModalAprovacao />
          <AvisoRelatorio />
          <AvisoDocumentoGerado segredosDestravados={estado.segredos_destravados} />
          {destravandoSegredos && (
            <ModalDestravarSegredos
              aoDestravar={aoMudar}
              aoFechar={() => setDestravandoSegredos(false)}
            />
          )}
          {buscandoNota && (
            <AbrirNota
              recentes={casca.recentes}
              aoEscolher={(c, novaAba) => abrirNota(c, undefined, novaAba)}
              aoFechar={() => setBuscandoNota(false)}
            />
          )}
          {mostrandoPaleta && <PaletaComandos aoFechar={() => setMostrandoPaleta(false)} />}
          {buscaAberta && pacotesInstalados.has("busca-ia-local") && (
            <ChatBusca aoFechar={fecharBusca} aoAbrirNota={(caminho) => abrirNota(caminho)} />
          )}
          {historicoDe !== null && (
            <ModalHistoricoVersao
              caminho={historicoDe}
              aoFechar={() => setHistoricoDe(null)}
              aoCadastrarRepositorio={() => abrirModulo("git")}
            />
          )}
          <ContainerAvisos />
        </div>
      </ContextoTelaCheia.Provider>
    </ProvedorConfirmacao>
  );
}
