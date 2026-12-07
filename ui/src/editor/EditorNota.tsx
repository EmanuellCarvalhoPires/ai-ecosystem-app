// Editor de uma nota aberta numa aba: CodeMirror 6 com live preview, salvamento
// automático seguro via `useSessaoDocumento`, painel de propriedades e diff das propostas da IA.
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { closeBracketsKeymap, completionKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, redo, undo } from "@codemirror/commands";
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { Compartment, EditorState, Transaction } from "@codemirror/state";
import { EditorView, keymap, type ViewUpdate } from "@codemirror/view";
import { Lock, TriangleAlert } from "lucide-react";
import { BarraBuscaEditor, EVENTO_ABRIR_BUSCA_ARQUIVO } from "../componentes/BarraBuscaArquivo";
import { confirmar } from "../componentes/DialogoConfirmacao";
import { MenuContexto } from "../casca/MenuContexto";
import { arquivoAbrirNoSistema, itensMenuAbrirNota, temVisualizadorInterno } from "../casca/menuAbrirNota";
import { arquivoLerBinario, consultaExecutar } from "../consultas/apiConsultas";
import { extensaoConsultas, invalidarConsultas } from "../consultas/consultaWidget";
import { useEventoTauri } from "../estado/armazem";
import { historicoApp } from "../historico/historicoAcoes";
import { cofreArvore, EVENTO_COFRE, type EntradaArvore, type MudancaCofre } from "../navegacao/apiNavegacao";
import { PainelDireito } from "../navegacao/PainelDireito";
import { PreviaNota } from "../navegacao/PreviaNota";
import { itensDoSumario, linhaDoDestino, separarAlvo } from "../navegacao/sumario";
import { mensagemDeErro } from "../transporte/ipc";
import {
  consumirNotaInicial,
  EVENTO_PROPOSTA,
  linkResolver,
  notaAnexarBytes,
  notaCriar,
  notaLer,
  notaLocalizarMovida,
  notaNormalizarFimDeLinha,
  notaSalvar,
  notaVersao,
  propostaDescartar,
  propostasListar,
  propriedadesAplicar,
  semearNotaInicial,
  type EdicaoPropriedade,
  type FimDeLinha,
  type NotaLida,
  type Proposta,
} from "./apiNotas";
import { criarEntradaOtimistaNota, inserirEntradaOtimista } from "../arquivos/cacheArvore";
import { extensaoArrastarSoltar } from "./arrastarSoltar";
import { BarraEdicao } from "./barraEdicao";
import { extensaoBuscaEditor } from "./buscaEditor";
import { mapaDeAtalhos } from "./formatacao";
import { LightboxImagem, type EstadoLightboxEditor } from "./LightboxImagem";
import { definirChipsLigados, definirPrevia, extensaoChipsVariaveis } from "./chipsVariaveis";
import { compartimentoModo, efeitoRecalcular, extensaoDoModo, extensoesLivePreview } from "./livePreview";
import { extensaoMarkdown, mapaEnterLista } from "./markdown";
import { extensaoSlotPropriedades } from "./slotPropriedades";
import { PainelPropriedades } from "./PainelPropriedades";
import { PainelProposta } from "./PainelProposta";
import { TituloNotaTopo } from "./TituloNotaTopo";
import { DivisorPainelNota } from "./DivisorPainelNota";
import { gravarLarguraPainelNota, lerLarguraPainelNota } from "./larguraPainelNota";
import { aplicarEdicaoNoEditor, blocoFrontmatter } from "./propriedades";
import {
  aceitarTudo,
  compartimentoProposta,
  diffResolvido,
  emDiff,
  encerrarProposta,
  iniciarProposta,
  irParaTrecho,
  listarTrechos,
  recusarTudo,
  resolverTodosAnimado,
  resolverTrecho,
  resumoDaProposta,
  type InfoTrecho,
  type ResumoProposta,
} from "./proposta";
import {
  esquecerSumario,
  pedirDestino,
  publicarTexto,
  publicarSumario,
  retirarDestinoPendente,
  type DestinoNota,
} from "./registroEditores";
import type { ModoEditor } from "./regrasPreview";
import {
  aposRecarregar,
  contarPalavras,
  rotuloDeSituacao,
  type Situacao,
} from "./salvamento";
import { useSessaoDocumento } from "./useSessaoDocumento";
import {
  apiPlaceholdersReal,
  extensaoDestaquePlaceholders,
  fontePlaceholders,
} from "./placeholdersAgrupamento";
import { alvoDoWikilinkEm, apiLinksReal, extensoesWikilinks } from "./wikilinks";
import {
  gitEditorBlame,
  gitEditorContexto,
  gitEditorMarcas,
  type ContextoGitEditor,
  type LinhaBlameEditor,
  type TrechoDiff,
} from "../git/apiGit";
import {
  BannerConflitosGitEditor,
  PopoverBlameEditor,
  PopoverTrechoEditor,
} from "./ControlesGitEditor";
import {
  atualizarBlameGit,
  campoBlameGit,
  compartimentoBlameGit,
  extensaoGitBlame,
} from "./gitBlame";
import { extensaoGitConflitos } from "./gitConflitos";
import {
  atualizarMarcasGit,
  extensaoGitMarcas,
  navegarTrechoGit,
} from "./gitMarcas";

/** Chave do modo (preview ou fonte) no localStorage. */
const CHAVE_MODO = "aie2.editor.modo";
/** Atraso da contagem de palavras depois da última edição. */
const ATRASO_PALAVRAS_MS = 300;
/** Tempo que o aviso de erro fica no topo. */
const DURACAO_AVISO_MS = 6000;
/** Atraso da publicação do sumário depois da última edição. */
const ATRASO_SUMARIO_MS = 250;
/** Tempo máximo de análise sintática ao calcular o sumário ou um título. */
const TEMPO_ARVORE_MS = 200;
/** Atraso para abrir a prévia com Ctrl ou Cmd sobre um wikilink. */
const ATRASO_ABRIR_PREVIA_MS = 300;
/** Atraso para fechar a prévia quando o ponteiro sai do link. */
const ATRASO_FECHAR_PREVIA_MS = 200;
/** Atraso para refazer as consultas depois de uma mudança no cofre (junta eventos seguidos). */
const ATRASO_CONSULTAS_MS = 1000;

/** Liga e desliga o somente leitura sem recriar o editor. */
const compartimentoSomenteLeitura = new Compartment();

function extensaoSomenteLeitura(somenteLeitura: boolean) {
  return [
    EditorState.readOnly.of(somenteLeitura),
    EditorView.editable.of(!somenteLeitura),
  ];
}

function lerModo(): ModoEditor {
  try {
    return localStorage.getItem(CHAVE_MODO) === "fonte" ? "fonte" : "preview";
  } catch {
    return "preview";
  }
}

function gravarModo(modo: ModoEditor): void {
  try {
    localStorage.setItem(CHAVE_MODO, modo);
  } catch {
    // Sem armazenamento: o modo vale só nesta sessão.
  }
}

/** Dados da nota vigente que o salvamento precisa. */
interface NotaVigente {
  caminho: string;
  fim_de_linha: FimDeLinha;
  bom: boolean;
  motivo_somente_leitura: string | null;
}

type Carga =
  | { tipo: "carregando" }
  | { tipo: "erro"; mensagem: string }
  | { tipo: "pronta"; nota: NotaLida };

/** Prévia aberta: alvo do wikilink e posição do ponteiro na janela. */
interface EstadoPrevia {
  alvo: string;
  x: number;
  y: number;
}

/** Árvore sintática do estado, analisando até o fim por um tempo limitado. */
function arvoreDoEstado(state: EditorState) {
  return ensureSyntaxTree(state, state.doc.length, TEMPO_ARVORE_MS) ?? syntaxTree(state);
}

/** Alvo do wikilink sob o ponteiro: o elemento do live preview ou o texto bruto. */
function alvoSobPonteiro(evento: MouseEvent, visao: EditorView): string | null {
  const elementoEvento = evento.target;
  if (elementoEvento instanceof Element) {
    const elemento = elementoEvento.closest<HTMLElement>(
      ".cm-aie-wikilink[data-alvo], .cm-aie-embed[data-alvo]",
    );
    const valor = elemento?.getAttribute("data-alvo");
    if (valor) return valor;
  }
  const pos = visao.posAtCoords({ x: evento.clientX, y: evento.clientY });
  if (pos === null) return null;
  const linha = visao.state.doc.lineAt(pos);
  return alvoDoWikilinkEm(linha.text, pos - linha.from);
}

const CHAVE_PAINEL_PROPOSTA = "aie.painelProposta.recolhido";

/** O painel da proposta começa recolhido em janelas estreitas ou se o usuário o recolheu. */
function lerPainelRecolhido(): boolean {
  try {
    const guardado = window.localStorage.getItem(CHAVE_PAINEL_PROPOSTA);
    if (guardado !== null) return guardado === "1";
  } catch {
    // Sem armazenamento: usa o padrão.
  }
  return window.innerWidth < 1000;
}

/** Ações do componente; sempre lidas da renderização mais recente. */
interface Acoes {
  irPara(destino: DestinoNota): boolean;
  publicarSumarioAgora(): void;
  aoMoverPonteiro(evento: MouseEvent, visao: EditorView): void;
  agendarFecharPrevia(): void;
  fecharPrevia(): void;
  aoAtualizar(update: ViewUpdate): void;
  salvarAgora(fechando?: boolean): Promise<boolean>;
  alternarModo(): void;
  resolvido(alvo: string): boolean | undefined;
  abrirLink(alvo: string, novaAba?: boolean): void;
  abrirMenuLink(alvo: string, x: number, y: number): void;
  limparCacheDeLinks(): void;
  conferirDisco(): Promise<void>;
  abrirDiff(): Promise<void>;
  receberProposta(proposta: Proposta | null): void;
  notificarMudancaDeCaminho(caminhoAntigo: string, novoCaminho: string): void;
  obterTamanhoArquivo(caminhoArquivo: string): Promise<number | null>;
  obterArvoreComCache(): Promise<EntradaArvore[]>;
  mostrarAviso(mensagem: string): void;
  situacaoAtual(): Situacao;
}

export function EditorNota({
  caminho,
  ativo,
  mostrarPainelLateral = true,
  aoAbrirNota,
  aoAbrirArquivo,
  aoGerenciarAgrupamentos,
  aoDestravarSegredos,
  aoMudarSituacao,
  aoMudarCaminho,
}: {
  caminho: string;
  ativo: boolean;
  mostrarPainelLateral?: boolean;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoAbrirArquivo?: (caminho: string, novaAba?: boolean) => void;
  aoGerenciarAgrupamentos?: () => void;
  aoDestravarSegredos?: () => void;
  aoMudarSituacao: (caminho: string, situacao: Situacao) => void;
  aoMudarCaminho?: (caminhoAntigo: string, novoCaminho: string) => void;
}) {
  const notaInicialRef = useRef<{ caminho: string; nota: NotaLida } | null>(null);
  const [carga, setCarga] = useState<Carga>(() => {
    const inicial = consumirNotaInicial(caminho);
    if (inicial) {
      notaInicialRef.current = { caminho, nota: inicial };
      return { tipo: "pronta", nota: inicial };
    }
    return { tipo: "carregando" };
  });
  const [caminhoDaCarga, setCaminhoDaCarga] = useState(caminho);
  const [caminhoExibido, setCaminhoExibido] = useState(caminho);
  const [tentativa, setTentativa] = useState(0);
  const [modo, setModo] = useState<ModoEditor>(lerModo);
  const [visao, setVisao] = useState<EditorView | null>(null);
  const [bloco, setBloco] = useState("");
  const [palavras, setPalavras] = useState(0);
  const [emDiffEstado, setEmDiffEstado] = useState(false);
  const [proposta, setProposta] = useState<Proposta | null>(null);
  const [resumo, setResumo] = useState<ResumoProposta | null>(null);
  const [painel, setPainel] = useState<{ trechos: InfoTrecho[]; ativo: number } | null>(null);
  const [painelRecolhido, setPainelRecolhido] = useState(lerPainelRecolhido);
  const [larguraPainelNota, setLarguraPainelNota] = useState(lerLarguraPainelNota);
  const [propostaEntrando, setPropostaEntrando] = useState(false);
  const [aviso, setAviso] = useState<string | null>(null);
  const [previa, setPrevia] = useState<EstadoPrevia | null>(null);
  const [menuLink, setMenuLink] = useState<{ x: number; y: number; alvo: string } | null>(null);
  const [lightbox, setLightbox] = useState<EstadoLightboxEditor | null>(null);
  const [contextoGit, setContextoGit] = useState<ContextoGitEditor | null>(null);
  const [blameAtivo, setBlameAtivo] = useState(false);
  const [qtdConflitos, setQtdConflitos] = useState(0);
  const [tinhaConflito, setTinhaConflito] = useState(false);
  const [popoverTrecho, setPopoverTrecho] = useState<{ trecho: TrechoDiff; x: number; y: number } | null>(null);
  const [popoverBlame, setPopoverBlame] = useState<{ info: LinhaBlameEditor; x: number; y: number } | null>(null);
  const [versaoGitMarcas, setVersaoGitMarcas] = useState(0);
  const fecharMenuLink = useCallback(() => setMenuLink(null), []);

  const containerRef = useRef<HTMLDivElement | null>(null);
  // Elemento onde o painel de propriedades aparece, no topo do texto da nota.
  const slotPropriedadesRef = useRef<HTMLDivElement | null>(null);
  if (slotPropriedadesRef.current === null) {
    const slot = document.createElement("div");
    slot.className = "propriedades-slot";
    slotPropriedadesRef.current = slot;
  }
  const visaoRef = useRef<EditorView | null>(null);
  const notaRef = useRef<NotaVigente>({
    caminho,
    fim_de_linha: "lf",
    bom: false,
    motivo_somente_leitura: null,
  });
  const textoAtualRef = useRef("");
  const modoRef = useRef<ModoEditor>(modo);
  const timerPalavrasRef = useRef<number | null>(null);
  const timerAvisoRef = useRef<number | null>(null);
  const timerSumarioRef = useRef<number | null>(null);
  const timerConsultasRef = useRef<number | null>(null);
  const timerAbrirPreviaRef = useRef<number | null>(null);
  const timerFecharPreviaRef = useRef<number | null>(null);
  /** Prévia aberta agora (espelho do estado, para os tratadores). */
  const previaRef = useRef<EstadoPrevia | null>(null);
  /** Alvo da prévia aberta ou agendada. */
  const alvoPreviaRef = useRef<string | null>(null);
  const cacheLinksRef = useRef(new Map<string, boolean>());
  const pendentesLinksRef = useRef(new Set<string>());
  const geracaoLinksRef = useRef(0);
  const promessaArvoreRef = useRef<Promise<EntradaArvore[]> | null>(null);
  const propostaRef = useRef<Proposta | null>(null);
  const propostaSeguinteRef = useRef<Proposta | null>(null);
  const propostaAbertaRef = useRef<string | null>(null);
  const chavePainelRef = useRef("");
  const timerEntradaRef = useRef<number | null>(null);
  const aoMudarCaminhoRef = useRef(aoMudarCaminho);
  const acoes = useRef<Acoes | null>(null);

  // Trocar de nota zera a carga já nesta renderização: o editor da nota
  // anterior é desmontado (e salvo) antes de qualquer efeito da nova.
  if (caminhoDaCarga !== caminho) {
    setCaminhoDaCarga(caminho);
    setCaminhoExibido(caminho);
    const inicial = consumirNotaInicial(caminho);
    if (inicial) {
      notaInicialRef.current = { caminho, nota: inicial };
      setCarga({ tipo: "pronta", nota: inicial });
    } else {
      notaInicialRef.current = null;
      setCarga({ tipo: "carregando" });
    }
  }

  const notaCarregada = carga.tipo === "pronta" ? carga.nota : null;

  // ---- funções internas: só leem refs e setters, então qualquer versão serve ----

  function mostrarAviso(mensagem: string) {
    if (timerAvisoRef.current !== null) window.clearTimeout(timerAvisoRef.current);
    setAviso(mensagem);
    timerAvisoRef.current = window.setTimeout(() => {
      timerAvisoRef.current = null;
      setAviso(null);
    }, DURACAO_AVISO_MS);
  }

  function aplicarTextoNoEditor(v: EditorView, texto: string, somenteLeitura: boolean) {
    v.dispatch({
      changes: { from: 0, to: v.state.doc.length, insert: texto },
      effects: compartimentoSomenteLeitura.reconfigure(extensaoSomenteLeitura(somenteLeitura)),
      annotations: Transaction.addToHistory.of(false),
    });
    textoAtualRef.current = v.state.doc.toString();
  }

  const {
    estado,
    situacao,
    sessao,
    notificarEdicao,
    salvarAgora,
    conferirDisco,
    recarregarDoDisco,
    manterMinhaVersao,
    salvarComoCopia,
  } = useSessaoDocumento({
    documento: notaCarregada
      ? {
          caminho,
          versao: notaCarregada.versao,
          texto: notaCarregada.texto,
          somenteLeitura: notaCarregada.somente_leitura,
        }
      : null,
    ativo,
    adaptador: {
      ler: async (cam) => {
        const nota = await notaLer(cam);
        notaRef.current = {
          caminho: cam,
          fim_de_linha: nota.fim_de_linha,
          bom: nota.bom,
          motivo_somente_leitura: nota.motivo_somente_leitura,
        };
        return {
          texto: nota.texto,
          versao: nota.versao,
          somenteLeitura: nota.somente_leitura,
        };
      },
      salvar: async (cam, texto, versaoBase) => {
        const nota = notaRef.current;
        const res = await notaSalvar(cam, texto, nota.fim_de_linha, nota.bom, versaoBase);
        return res.resultado === "gravado"
          ? { tipo: "gravado", versao: res.versao, textoEnviado: texto }
          : { tipo: "conflito", versaoDisco: res.versao_disco };
      },
      versaoDisco: async (cam) => (await notaVersao(cam))?.versao ?? null,
      criarCopia: async (destino, texto) => {
        await notaCriar(destino, texto);
      },
      localizarMovida: (cam, versaoBase, textoAtual) =>
        notaLocalizarMovida(cam, versaoBase, textoAtual),
    },
    obterTextoAtual: () => textoAtualRef.current,
    aoAplicarTextoDoDisco: (texto, somenteLeitura) => {
      const v = visaoRef.current;
      if (v) aplicarTextoNoEditor(v, texto, somenteLeitura);
    },
    aoLocalizarMovida: (novoCaminho, caminhoAntigo) => {
      notaRef.current = { ...notaRef.current, caminho: novoCaminho };
      setCaminhoExibido(novoCaminho);
      aoMudarCaminhoRef.current?.(caminhoAntigo, novoCaminho);
    },
    aoAvisar: mostrarAviso,
    aoMudarSituacao,
    podeSalvarAgora: () => !(visaoRef.current && emDiff(visaoRef.current.state)),
    podeRecarregarAutomaticamente: () => !(visaoRef.current && emDiff(visaoRef.current.state)),
    prepararSalvamento: (origem) => {
      const v = visaoRef.current;
      if (v && emDiff(v.state)) {
        if (origem !== "fechar") return false;
        recusarTudo(v);
        finalizarDiff(false);
      }
      return true;
    },
    registro: {
      caminho: caminhoExibido,
      pronto: visao !== null,
      controle: () => ({
        focar: () => visaoRef.current?.focus(),
        irPara: (destino) => acoes.current?.irPara(destino) ?? false,
        lerTexto: () => visaoRef.current?.state.doc.toString() ?? "",
        inserirNoCursor: (texto) => {
          const v = visaoRef.current;
          if (!v) return;
          v.dispatch({ ...v.state.replaceSelection(texto), scrollIntoView: true, userEvent: "input" });
          v.focus();
        },
        definirPrevia: (valores) => {
          const v = visaoRef.current;
          if (v) definirPrevia(v, valores);
        },
      }),
    },
  });

  function agendarPalavras(texto: string) {
    if (timerPalavrasRef.current !== null) window.clearTimeout(timerPalavrasRef.current);
    timerPalavrasRef.current = window.setTimeout(() => {
      timerPalavrasRef.current = null;
      setPalavras(contarPalavras(texto));
    }, ATRASO_PALAVRAS_MS);
  }

  /** Publica já o sumário da nota, lido da árvore sintática do editor. */
  function publicarSumarioAgora() {
    const v = visaoRef.current;
    if (!v) return;
    publicarSumario(notaRef.current.caminho, itensDoSumario(v.state.doc, arvoreDoEstado(v.state)));
    publicarTexto(notaRef.current.caminho, v.state.doc.toString());
  }

  function agendarSumario() {
    if (timerSumarioRef.current !== null) window.clearTimeout(timerSumarioRef.current);
    timerSumarioRef.current = window.setTimeout(() => {
      timerSumarioRef.current = null;
      acoes.current?.publicarSumarioAgora();
    }, ATRASO_SUMARIO_MS);
  }

  /** Leva a seleção e a rolagem ao destino; só muda seleção, rolagem e foco. */
  function irPara(destino: DestinoNota): boolean {
    const v = visaoRef.current;
    if (!v) return false;
    const state = v.state;
    const numero = linhaDoDestino(state.doc, () => arvoreDoEstado(state), destino);
    if (numero === null) return false;
    const linha = state.doc.line(numero);
    v.dispatch({
      selection: { anchor: linha.from },
      effects: EditorView.scrollIntoView(linha.from, { y: "start", yMargin: 48 }),
    });
    v.focus();
    return true;
  }

  // ---- prévia de nota (Ctrl ou Cmd sobre um wikilink) ----

  function cancelarAberturaDaPrevia() {
    if (timerAbrirPreviaRef.current !== null) {
      window.clearTimeout(timerAbrirPreviaRef.current);
      timerAbrirPreviaRef.current = null;
    }
  }

  function cancelarFechamentoDaPrevia() {
    if (timerFecharPreviaRef.current !== null) {
      window.clearTimeout(timerFecharPreviaRef.current);
      timerFecharPreviaRef.current = null;
    }
  }

  function fecharPrevia() {
    cancelarAberturaDaPrevia();
    cancelarFechamentoDaPrevia();
    alvoPreviaRef.current = null;
    if (previaRef.current === null) return;
    previaRef.current = null;
    setPrevia(null);
  }

  /** Desiste da abertura pendente e fecha a prévia aberta daqui a pouco. */
  function agendarFecharPrevia() {
    cancelarAberturaDaPrevia();
    alvoPreviaRef.current = previaRef.current?.alvo ?? null;
    if (previaRef.current === null || timerFecharPreviaRef.current !== null) return;
    timerFecharPreviaRef.current = window.setTimeout(() => {
      timerFecharPreviaRef.current = null;
      fecharPrevia();
    }, ATRASO_FECHAR_PREVIA_MS);
  }

  function aoMoverPonteiro(evento: MouseEvent, v: EditorView) {
    if (!(evento.ctrlKey || evento.metaKey)) {
      agendarFecharPrevia();
      return;
    }
    const alvo = alvoSobPonteiro(evento, v);
    if (alvo === null) {
      agendarFecharPrevia();
      return;
    }
    cancelarFechamentoDaPrevia();
    // Mesmo alvo já aberto ou agendado: nada a fazer.
    if (alvo === alvoPreviaRef.current) return;
    cancelarAberturaDaPrevia();
    alvoPreviaRef.current = alvo;
    const x = evento.clientX;
    const y = evento.clientY;
    timerAbrirPreviaRef.current = window.setTimeout(() => {
      timerAbrirPreviaRef.current = null;
      const nova = { alvo, x, y };
      previaRef.current = nova;
      setPrevia(nova);
    }, ATRASO_ABRIR_PREVIA_MS);
  }

  function aoAtualizar(update: ViewUpdate) {
    if (update.view !== visaoRef.current) return;
    // A árvore também muda quando a análise em segundo plano avança.
    if (update.docChanged || syntaxTree(update.state) !== syntaxTree(update.startState)) agendarSumario();
    if (update.docChanged) {
      const texto = update.state.doc.toString();
      textoAtualRef.current = texto;
      setBloco(blocoFrontmatter(texto).bloco);
      agendarPalavras(texto);
      // O texto do diff é proposta, não edição do usuário: nada de sujo nem de salvar.
      if (!emDiff(update.state)) {
        notificarEdicao();
      }
    }
    if (emDiff(update.state)) atualizarPainel(update.state);
    if (diffResolvido(update.state)) {
      // Todos os trechos decididos pelos botões do diff. Se o diff já foi
      // encerrado por outro caminho (aceitar/recusar tudo, fechar), nada a fazer.
      queueMicrotask(() => {
        const v = visaoRef.current;
        if (v && emDiff(v.state) && diffResolvido(v.state)) finalizarDiff(true);
      });
    }
  }

  /** Lista de trechos do painel lateral; só renderiza de novo quando algo muda. */
  function atualizarPainel(state: EditorState) {
    const lido = listarTrechos(state);
    const chave = lido ? JSON.stringify(lido) : "";
    if (chave === chavePainelRef.current) return;
    chavePainelRef.current = chave;
    setPainel(lido);
  }

  /** Desliga o diff e reavalia o salvamento; descartar remove a proposta do backend. */
  function finalizarDiff(descartar: boolean) {
    const v = visaoRef.current;
    if (v && emDiff(v.state)) encerrarProposta(v);
    setEmDiffEstado(false);
    setResumo(null);
    chavePainelRef.current = "";
    setPainel(null);
    const atual = propostaRef.current;
    if (descartar && atual) {
      void propostaDescartar(atual.id).catch(() => undefined);
      propostaRef.current = null;
      setProposta(null);
    }
    const seguinte = propostaSeguinteRef.current;
    if (seguinte) {
      propostaSeguinteRef.current = null;
      propostaRef.current = seguinte;
      setProposta(seguinte);
    }
    // Aceitar não muda o documento: o listener não dispararia sozinho.
    notificarEdicao();
  }

  function alternarModo() {
    const novo: ModoEditor = modoRef.current === "preview" ? "fonte" : "preview";
    modoRef.current = novo;
    setModo(novo);
    gravarModo(novo);
    visaoRef.current?.dispatch({ effects: compartimentoModo.reconfigure(extensaoDoModo(novo)) });
    if (visaoRef.current) definirChipsLigados(visaoRef.current, novo === "preview");
  }

  /** Resolução síncrona de wikilink: devolve o cache ou dispara a consulta. */
  function resolvido(alvo: string): boolean | undefined {
    const cache = cacheLinksRef.current;
    if (cache.has(alvo)) return cache.get(alvo);
    if (pendentesLinksRef.current.has(alvo)) return undefined;
    pendentesLinksRef.current.add(alvo);
    const geracao = geracaoLinksRef.current;
    linkResolver(alvo, notaRef.current.caminho)
      .then((destino) => {
        if (geracao !== geracaoLinksRef.current) return;
        pendentesLinksRef.current.delete(alvo);
        cache.set(alvo, destino !== null);
        visaoRef.current?.dispatch({ effects: efeitoRecalcular.of(null) });
      })
      .catch(() => {
        if (geracao === geracaoLinksRef.current) pendentesLinksRef.current.delete(alvo);
      });
    return undefined;
  }

  function limparCacheDeLinks() {
    geracaoLinksRef.current++;
    cacheLinksRef.current = new Map();
    pendentesLinksRef.current = new Set();
    promessaArvoreRef.current = null;
    visaoRef.current?.dispatch({ effects: efeitoRecalcular.of(null) });
  }

  function obterArvoreComCache(): Promise<EntradaArvore[]> {
    if (!promessaArvoreRef.current) {
      promessaArvoreRef.current = cofreArvore().catch((erro) => {
        promessaArvoreRef.current = null;
        throw erro;
      });
    }
    return promessaArvoreRef.current;
  }

  async function obterTamanhoArquivo(caminhoArquivo: string): Promise<number | null> {
    try {
      const entradas = await obterArvoreComCache();
      const achado = entradas.find((e) => e.caminho === caminhoArquivo && !e.eh_pasta);
      return achado ? achado.tamanho : null;
    } catch {
      return null;
    }
  }

  async function abrirLinkAsync(alvo: string, novaAba = false) {
    const origem = notaRef.current.caminho;
    const { nota: semSecao, destino: destinoSeparado } = separarAlvo(alvo);
    // Link para a própria nota ("[[#Seção]]"): só leva ao destino.
    if (!semSecao) {
      if (destinoSeparado) irPara(destinoSeparado);
      return;
    }
    try {
      const destino = await linkResolver(semSecao, origem);
      if (destino) {
        if (!temVisualizadorInterno(destino)) {
          await arquivoAbrirNoSistema(destino);
        } else {
          aoAbrirNota(destino, destinoSeparado ?? undefined, novaAba);
        }
        return;
      }
      let novo = semSecao.replace(/^[/\\]+/, "");
      const ultimo = novo.slice(Math.max(novo.lastIndexOf("/"), novo.lastIndexOf("\\")) + 1);
      const extensao = /\.([A-Za-z][A-Za-z0-9]{0,7})$/.exec(ultimo);
      if (extensao && extensao[1].toLowerCase() !== "md") return; // Anexo inexistente: não cria.
      if (!extensao) novo += ".md";
      const criada = await notaCriar(novo, "");
      inserirEntradaOtimista(criarEntradaOtimistaNota(criada.caminho, criada.tamanho, criada.mtime_ms));
      semearNotaInicial(criada);
      aoAbrirNota(criada.caminho, undefined, novaAba);
    } catch (erro) {
      mostrarAviso(mensagemDeErro(erro));
    }
  }

  function notificarMudancaDeCaminho(caminhoAntigo: string, novoCaminho: string) {
    notaRef.current = { ...notaRef.current, caminho: novoCaminho };
    setCaminhoExibido(novoCaminho);
    sessao.atualizarCaminho(novoCaminho);
    aoMudarCaminhoRef.current?.(caminhoAntigo, novoCaminho);
  }

  // ---- ações dos banners ----

  async function normalizarFimDeLinha() {
    const v = visaoRef.current;
    if (!v) return;
    try {
      const normalizada = await notaNormalizarFimDeLinha(
        notaRef.current.caminho,
        sessao.ler().versaoBase,
        "lf",
      );
      if (visaoRef.current !== v) return;
      notaRef.current = {
        caminho: notaRef.current.caminho,
        fim_de_linha: normalizada.fim_de_linha,
        bom: normalizada.bom,
        motivo_somente_leitura: normalizada.motivo_somente_leitura,
      };
      sessao.definir(() =>
        aposRecarregar({
          versao: normalizada.versao,
          texto: normalizada.texto,
          somenteLeitura: normalizada.somente_leitura,
        }),
      );
      aplicarTextoNoEditor(v, normalizada.texto, normalizada.somente_leitura);
      notificarEdicao();
    } catch (erro) {
      mostrarAviso(mensagemDeErro(erro));
    }
  }

  async function abrirCopia() {
    const destino = await salvarComoCopia();
    if (destino) aoAbrirNota(destino);
  }

  async function recarregarEmConflito() {
    if (situacao !== "conflito") {
      await recarregarDoDisco(false);
      return;
    }
    const confirmado = await confirmar({
      titulo: "Recarregar do disco",
      mensagem:
        "Recarregar a versão do disco vai descartar suas edições locais nesta nota sem possibilidade de desfazer.",
      rotuloConfirmar: "Descartar minhas edições",
      rotuloCancelar: "Cancelar",
      perigosa: true,
    });
    if (!confirmado) return;
    await recarregarDoDisco(false);
  }

  async function manterMinhaVersaoComConfirmacao() {
    const confirmado = await confirmar({
      titulo: "Sobrescrever arquivo no disco",
      mensagem:
        "Manter a sua versão vai sobrescrever o arquivo em disco e descartar as alterações externas feitas fora do app.",
      rotuloConfirmar: "Sobrescrever arquivo",
      rotuloCancelar: "Cancelar",
      perigosa: true,
    });
    if (!confirmado) return;
    await manterMinhaVersao();
  }

  // ---- proposta da IA ----

  function receberProposta(nova: Proposta | null) {
    const v = visaoRef.current;
    if (nova && v && emDiff(v.state) && propostaRef.current && propostaRef.current.id !== nova.id) {
      // Já há um diff aberto: a nova espera o fim dele.
      propostaSeguinteRef.current = nova;
      return;
    }
    propostaRef.current = nova;
    setProposta(nova);
  }

  async function abrirDiff() {
    const v = visaoRef.current;
    const p = propostaRef.current;
    if (!v || !p || emDiff(v.state)) return;
    propostaAbertaRef.current = p.id;
    if (sessao.ler().situacao === "sujo") await salvarAgora(false);
    if (visaoRef.current !== v || propostaRef.current !== p || emDiff(v.state)) return;
    const e = sessao.ler();
    if (e.situacao !== "limpo") {
      mostrarAviso(
        e.mensagem ??
          (e.situacao === "somente-leitura"
            ? "A nota está somente leitura; a proposta não pode ser aplicada."
            : "Salve ou resolva o aviso da nota antes de ver a proposta."),
      );
      return;
    }
    const r = iniciarProposta(v, p.texto_proposto);
    if (!r) {
      mostrarAviso("A proposta não muda nada no texto atual.");
      return;
    }
    setResumo(resumoDaProposta(r.base, p.texto_proposto));
    setEmDiffEstado(true);
    // Os blocos entram com uma transição curta, só na abertura do diff.
    setPropostaEntrando(true);
    if (timerEntradaRef.current !== null) window.clearTimeout(timerEntradaRef.current);
    timerEntradaRef.current = window.setTimeout(() => {
      timerEntradaRef.current = null;
      setPropostaEntrando(false);
    }, 700);
  }

  function aceitarProposta() {
    const v = visaoRef.current;
    if (!v) {
      finalizarDiff(true);
      return;
    }
    resolverTodosAnimado(v, "aceitar", () => {
      aceitarTudo(v);
      finalizarDiff(true);
    });
  }

  function recusarProposta() {
    const v = visaoRef.current;
    if (!v) {
      finalizarDiff(true);
      return;
    }
    resolverTodosAnimado(v, "recusar", () => {
      recusarTudo(v);
      finalizarDiff(true);
    });
  }

  function irParaTrechoDaProposta(indice: number) {
    const v = visaoRef.current;
    if (v) irParaTrecho(v, indice);
  }

  function resolverTrechoDaProposta(tipo: "aceitar" | "recusar", de: number) {
    const v = visaoRef.current;
    if (v) resolverTrecho(v, tipo, de);
  }

  function alternarPainelRecolhido() {
    setPainelRecolhido((atual) => {
      const novo = !atual;
      try {
        window.localStorage.setItem(CHAVE_PAINEL_PROPOSTA, novo ? "1" : "0");
      } catch {
        // Sem armazenamento: a escolha vale só nesta sessão.
      }
      return novo;
    });
  }

  function descartarProposta() {
    const p = propostaRef.current;
    if (!p) return;
    void propostaDescartar(p.id).catch(() => undefined);
    propostaRef.current = null;
    setProposta(null);
  }

  async function editarPropriedade(edicao: EdicaoPropriedade): Promise<void> {
    const v = visaoRef.current;
    if (!v) throw new Error("O editor ainda não está pronto.");
    const r = await aplicarEdicaoNoEditor(v, edicao, { aplicar: propriedadesAplicar });
    if (r === "documento-mudou") throw new Error("O texto mudou durante a edição. Tente de novo.");
  }

  // As extensões e os efeitos chamam sempre as ações da renderização mais recente.
  useLayoutEffect(() => {
    aoMudarCaminhoRef.current = aoMudarCaminho;
    acoes.current = {
      irPara,
      publicarSumarioAgora,
      aoMoverPonteiro,
      agendarFecharPrevia,
      fecharPrevia,
      aoAtualizar,
      salvarAgora,
      alternarModo,
      resolvido,
      abrirLink: (alvo, novaAba) => void abrirLinkAsync(alvo, novaAba),
      abrirMenuLink: (alvo, x, y) => setMenuLink({ x, y, alvo }),
      limparCacheDeLinks,
      conferirDisco,
      abrirDiff,
      receberProposta,
      notificarMudancaDeCaminho,
      obterTamanhoArquivo,
      obterArvoreComCache,
      mostrarAviso,
      situacaoAtual: () => sessao.ler().situacao,
    };
  });

  // ---- efeitos ----

  // Carga da nota; respostas de um caminho anterior são descartadas.
  useEffect(() => {
    let vivo = true;
    cacheLinksRef.current = new Map();
    pendentesLinksRef.current = new Set();
    geracaoLinksRef.current++;
    propostaRef.current = null;
    propostaSeguinteRef.current = null;
    propostaAbertaRef.current = null;
    setProposta(null);
    setResumo(null);
    chavePainelRef.current = "";
    setPainel(null);
    setEmDiffEstado(false);

    if (tentativa === 0 && notaInicialRef.current?.caminho === caminho) {
      const nota = notaInicialRef.current.nota;
      notaInicialRef.current = null;
      setCarga({ tipo: "pronta", nota });
      return () => {
        vivo = false;
      };
    }

    const semeada = tentativa === 0 ? consumirNotaInicial(caminho) : null;
    if (semeada) {
      setCarga({ tipo: "pronta", nota: semeada });
      return () => {
        vivo = false;
      };
    }

    setCarga({ tipo: "carregando" });
    notaLer(caminho)
      .then((nota) => {
        if (vivo) setCarga({ tipo: "pronta", nota });
      })
      .catch((erro: unknown) => {
        if (vivo) setCarga({ tipo: "erro", mensagem: mensagemDeErro(erro) });
      });
    return () => {
      vivo = false;
    };
  }, [caminho, tentativa]);

  // Criação do CodeMirror quando a nota fica pronta.
  useEffect(() => {
    const container = containerRef.current;
    if (!notaCarregada || !container) return;
    const nota = notaCarregada;
    notaRef.current = {
      caminho,
      fim_de_linha: nota.fim_de_linha,
      bom: nota.bom,
      motivo_somente_leitura: nota.motivo_somente_leitura,
    };
    textoAtualRef.current = nota.texto;
    setBloco(blocoFrontmatter(nota.texto).bloco);
    setPalavras(contarPalavras(nota.texto));

    const v = new EditorView({
      parent: container,
      state: EditorState.create({
        doc: nota.texto,
        extensions: [
          history(),
          keymap.of([
            ...mapaDeAtalhos,
            {
              key: "Mod-e",
              run: () => {
                acoes.current?.alternarModo();
                return true;
              },
              preventDefault: true,
            },
            {
              key: "Mod-f",
              run: () => {
                window.dispatchEvent(
                  new CustomEvent(EVENTO_ABRIR_BUSCA_ARQUIVO, { cancelable: true }),
                );
                return true;
              },
              preventDefault: true,
            },
            {
              key: "Alt-ArrowDown",
              run: (view) => navegarTrechoGit(view, 1) !== null,
            },
            {
              key: "Alt-ArrowUp",
              run: (view) => navegarTrechoGit(view, -1) !== null,
            },
            ...completionKeymap,
            ...mapaEnterLista,
            ...closeBracketsKeymap,
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          extensaoMarkdown(),
          EditorView.lineWrapping,
          compartimentoModo.of(extensaoDoModo(modoRef.current)),
          ...extensoesLivePreview({
            resolvido: (alvo) => acoes.current?.resolvido(alvo),
            origem: () => notaRef.current.caminho,
            resolverCaminho: linkResolver,
            lerBinario: arquivoLerBinario,
            lerNotaTexto: async (cam) => (await notaLer(cam)).texto,
            obterTamanho: (cam) => acoes.current?.obterTamanhoArquivo(cam) ?? Promise.resolve(null),
            aoAbrirArquivo: (alvo, novaAba) => acoes.current?.abrirLink(alvo, novaAba),
            aoAbrirNoAppPadrao: arquivoAbrirNoSistema,
            aoAbrirLightbox: (estadoLb) => setLightbox(estadoLb),
            aoAvisar: (msg) => acoes.current?.mostrarAviso(msg),
          }),
          extensaoArrastarSoltar({
            somenteLeitura: () => {
              const s = acoes.current?.situacaoAtual();
              return (
                s === "somente-leitura" ||
                s === "apagada" ||
                (visaoRef.current ? emDiff(visaoRef.current.state) : false)
              );
            },
            anexarBytes: notaAnexarBytes,
            listarArvore: () => acoes.current?.obterArvoreComCache() ?? cofreArvore(),
            aoAvisar: (msg) => acoes.current?.mostrarAviso(msg),
          }),
          ...extensaoConsultas({
            origem: () => notaRef.current.caminho,
            executar: consultaExecutar,
          }),
          ...(slotPropriedadesRef.current ? [extensaoSlotPropriedades(slotPropriedadesRef.current)] : []),
          ...extensoesWikilinks(
            apiLinksReal,
            () => notaRef.current.caminho,
            (alvo, novaAba) => acoes.current?.abrirLink(alvo, novaAba),
            [fontePlaceholders(apiPlaceholdersReal)],
          ),
          extensaoDestaquePlaceholders(apiPlaceholdersReal),
          extensaoChipsVariaveis(apiPlaceholdersReal, modoRef.current === "preview"),
          extensaoBuscaEditor(),
          extensaoGitMarcas((trecho, x, y) => {
            setPopoverBlame(null);
            setPopoverTrecho({ trecho, x, y });
          }),
          campoBlameGit,
          compartimentoBlameGit.of([]),
          extensaoGitConflitos((qtd) => {
            setQtdConflitos(qtd);
            if (qtd > 0) setTinhaConflito(true);
          }),
          compartimentoProposta.of([]),
          compartimentoSomenteLeitura.of(extensaoSomenteLeitura(nota.somente_leitura)),
          EditorView.updateListener.of((update) => acoes.current?.aoAtualizar(update)),
          EditorView.domEventHandlers({
            blur: () => {
              void acoes.current?.salvarAgora(false);
              return false;
            },
          }),
          // Prévia da nota de um wikilink com Ctrl ou Cmd e menu ao clicar com o botão direito.
          EditorView.domEventHandlers({
            mousemove: (evento, visao) => {
              acoes.current?.aoMoverPonteiro(evento, visao);
              return false;
            },
            mouseleave: () => {
              acoes.current?.agendarFecharPrevia();
              return false;
            },
            contextmenu: (evento, visao) => {
              const alvo = alvoSobPonteiro(evento, visao);
              if (alvo === null) return false;
              evento.preventDefault();
              acoes.current?.abrirMenuLink(alvo, evento.clientX, evento.clientY);
              return true;
            },
          }),
          EditorView.contentAttributes.of({ "aria-label": "Texto da nota" }),
        ],
      }),
    });
    visaoRef.current = v;
    setVisao(v);

    // Destino pedido antes de o editor existir: aplicado depois do primeiro layout.
    const destinoPendente = retirarDestinoPendente(caminho);
    let quadroDestino: number | null = null;
    if (destinoPendente) {
      quadroDestino = requestAnimationFrame(() => {
        quadroDestino = null;
        acoes.current?.irPara(destinoPendente);
      });
    }

    acoes.current?.publicarSumarioAgora();

    function limparTimers() {
      for (const timer of [timerPalavrasRef, timerSumarioRef]) {
        if (timer.current !== null) {
          window.clearTimeout(timer.current);
          timer.current = null;
        }
      }
    }

    return () => {
      if (quadroDestino !== null) {
        // O destino não chegou a ser aplicado: volta a ficar pendente.
        cancelAnimationFrame(quadroDestino);
        if (destinoPendente) pedirDestino(caminho, destinoPendente);
      }
      esquecerSumario(caminho);
      limparTimers();
      visaoRef.current = null;
      setVisao(null);
      v.destroy();
    };
  }, [notaCarregada, caminho]);

  // Aba ativa: foca, confere os links e mede o editor.
  useEffect(() => {
    if (!visao || !ativo) return;
    acoes.current?.limparCacheDeLinks();
    void acoes.current?.conferirDisco();
    visao.requestMeasure();
    const quadro = requestAnimationFrame(() => visao.focus());
    return () => cancelAnimationFrame(quadro);
  }, [ativo, visao]);

  // Histórico de ações (Ctrl+Z): com a nota ativa e o foco fora do texto, desfaz e refaz pelo
  // histórico do próprio editor; com o foco no texto, o CodeMirror cuida do atalho.
  useEffect(() => {
    if (!visao || !ativo) return;
    const contexto = `nota:${caminho}`;
    historicoApp.definirDelegado(contexto, {
      rotulo: "edição da nota",
      desfazer: () => undo(visao),
      refazer: () => redo(visao),
    });
    historicoApp.ativarContexto(contexto);
    return () => {
      historicoApp.definirDelegado(contexto, null);
      historicoApp.desativarContexto(contexto);
    };
  }, [visao, ativo, caminho]);

  // Propostas pendentes desta nota e as que chegarem depois.
  useEffect(() => {
    if (!visao) return;
    let vivo = true;
    propostasListar(caminho)
      .then((lista) => {
        if (vivo && lista.length > 0) acoes.current?.receberProposta(lista[lista.length - 1]);
      })
      .catch(() => undefined);
    return () => {
      vivo = false;
    };
  }, [visao, caminho]);

  useEventoTauri<Proposta>(
    EVENTO_PROPOSTA,
    (p) => {
      if (p.caminho === caminho) acoes.current?.receberProposta(p);
    },
    visao !== null,
  );

  // Mudanças no cofre conferem nota movida e refazem as consultas da nota, juntando eventos seguidos.
  useEventoTauri<MudancaCofre>(
    EVENTO_COFRE,
    (mudanca) => {
      promessaArvoreRef.current = null;
      if (mudanca.tudo || mudanca.caminhos.includes(notaRef.current.caminho)) {
        void acoes.current?.conferirDisco();
      }
      if (timerConsultasRef.current !== null) window.clearTimeout(timerConsultasRef.current);
      timerConsultasRef.current = window.setTimeout(() => {
        timerConsultasRef.current = null;
        if (visaoRef.current) invalidarConsultas(visaoRef.current);
      }, ATRASO_CONSULTAS_MS);
    },
    visao !== null,
  );

  useEffect(
    () => () => {
      if (timerConsultasRef.current !== null) {
        window.clearTimeout(timerConsultasRef.current);
        timerConsultasRef.current = null;
      }
    },
    [visao],
  );

  // Abre o diff sozinho quando a nota está salva e a proposta ainda não foi vista.
  useEffect(() => {
    if (!ativo || !visao || !proposta || emDiffEstado) return;
    if (situacao !== "limpo" || propostaAbertaRef.current === proposta.id) return;
    void acoes.current?.abrirDiff();
  }, [ativo, visao, proposta, emDiffEstado, situacao]);

  // AIE-232: detecta se a nota pertence a um repositório Git cadastrado.
  useEffect(() => {
    let vivo = true;
    setContextoGit(null);
    setPopoverTrecho(null);
    setPopoverBlame(null);
    setTinhaConflito(false);
    void gitEditorContexto(caminhoExibido)
      .then((ctx) => {
        if (vivo) setContextoGit(ctx);
      })
      .catch(() => {
        if (vivo) setContextoGit(null);
      });
    return () => {
      vivo = false;
    };
  }, [caminhoExibido]);

  // AIE-232: calcula marcas Git na margem fora da thread da UI (ao abrir e após salvar).
  useEffect(() => {
    if (!visao || !contextoGit?.em_repositorio || !contextoGit.repositorio_id || !contextoGit.caminho_relativo) {
      return;
    }
    if (situacao !== "limpo" && situacao !== "somente-leitura") return;
    let vivo = true;
    void gitEditorMarcas(contextoGit.repositorio_id, contextoGit.caminho_relativo)
      .then((res) => {
        if (vivo && visaoRef.current === visao) {
          atualizarMarcasGit(visao, { marcas: res.marcas, trechos: res.trechos });
        }
      })
      .catch(() => undefined);
    return () => {
      vivo = false;
    };
  }, [visao, contextoGit, situacao, versaoGitMarcas]);

  // AIE-232: liga/desliga o Blame na margem (nunca aparece no modo leitura).
  useEffect(() => {
    if (!visao) return;
    const exibir =
      blameAtivo &&
      situacao !== "somente-leitura" &&
      Boolean(contextoGit?.em_repositorio && contextoGit.repositorio_id && contextoGit.caminho_relativo);

    visao.dispatch({
      effects: compartimentoBlameGit.reconfigure(
        extensaoGitBlame(exibir, (info, x, y) => {
          setPopoverTrecho(null);
          setPopoverBlame({ info, x, y });
        }),
      ),
    });

    if (!exibir || !contextoGit?.repositorio_id || !contextoGit.caminho_relativo) {
      setPopoverBlame(null);
      return;
    }
    let vivo = true;
    void gitEditorBlame(contextoGit.repositorio_id, contextoGit.caminho_relativo)
      .then((res) => {
        if (vivo && visaoRef.current === visao) {
          atualizarBlameGit(visao, res.linhas);
        }
      })
      .catch(() => undefined);
    return () => {
      vivo = false;
    };
  }, [visao, blameAtivo, situacao, contextoGit, versaoGitMarcas]);

  // Limpa o timer do aviso ao desmontar.
  useEffect(
    () => () => {
      if (timerAvisoRef.current !== null) window.clearTimeout(timerAvisoRef.current);
      if (timerEntradaRef.current !== null) window.clearTimeout(timerEntradaRef.current);
    },
    [],
  );

  // Soltar Ctrl ou Cmd fecha a prévia; desmontar cancela os timers dela.
  useEffect(() => {
    function aoSoltarTecla(evento: KeyboardEvent) {
      if (evento.key === "Control" || evento.key === "Meta") acoes.current?.fecharPrevia();
    }
    window.addEventListener("keyup", aoSoltarTecla);
    return () => {
      window.removeEventListener("keyup", aoSoltarTecla);
      for (const timer of [timerAbrirPreviaRef, timerFecharPreviaRef]) {
        if (timer.current !== null) {
          window.clearTimeout(timer.current);
          timer.current = null;
        }
      }
    };
  }, []);

  // ---- renderização ----

  if (carga.tipo === "carregando") {
    return (
      <div className="editor-nota" aria-busy="true">
        <p className="editor-nota-carregando legenda">Carregando a nota...</p>
      </div>
    );
  }

  if (carga.tipo === "erro") {
    return (
      <div className="editor-nota">
        <div className="editor-nota-erro" role="alert">
          <p>{carga.mensagem}</p>
          <button type="button" className="botao" onClick={() => setTentativa((t) => t + 1)}>
            Tentar de novo
          </button>
        </div>
      </div>
    );
  }

  const somenteLeitura = situacao === "somente-leitura";
  const edicaoDesabilitada = somenteLeitura || emDiffEstado || situacao === "apagada";
  const alerta = situacao === "conflito" || situacao === "erro" || situacao === "apagada";

  return (
    <div
      className="editor-nota"
      onPointerDownCapture={() => {
        if (aviso !== null) setAviso(null);
      }}
    >
      <div className="editor-nota-topo">
        {aviso !== null ? (
          <p className="banner-editor banner-editor-alerta" role="alert">
            <TriangleAlert aria-hidden />
            <span>{aviso}</span>
          </p>
        ) : null}
        {somenteLeitura ? (
          <div className="banner-editor" role="status">
            <Lock aria-hidden />
            <span className="banner-editor-mensagem">
              {notaRef.current.motivo_somente_leitura
                ? `Esta nota está somente para leitura: ${notaRef.current.motivo_somente_leitura}`
                : "Esta nota está aberta somente para leitura."}
            </span>
            <div className="banner-editor-acoes">
              {notaRef.current.fim_de_linha === "misto" ? (
                <button
                  type="button"
                  className="botao botao-primario"
                  onClick={() => void normalizarFimDeLinha()}
                >
                  Normalizar fim de linha
                </button>
              ) : null}
              <button
                type="button"
                className={notaRef.current.fim_de_linha === "misto" ? "botao" : "botao botao-primario"}
                onClick={() => void recarregarDoDisco(false)}
              >
                Recarregar do disco
              </button>
            </div>
          </div>
        ) : null}
        {situacao === "conflito" ? (
          <div className="banner-editor banner-editor-alerta" role="alert">
            <TriangleAlert aria-hidden />
            <span className="banner-editor-mensagem">
              Esta nota foi alterada fora do app. Escolha qual versão deseja manter:
            </span>
            <div className="banner-editor-acoes">
              <button
                type="button"
                className="botao botao-primario"
                onClick={() => void recarregarEmConflito()}
              >
                Recarregar do disco
              </button>
              <button
                type="button"
                className="botao"
                onClick={() => void manterMinhaVersaoComConfirmacao()}
              >
                Manter a minha versão
              </button>
              <button type="button" className="botao" onClick={() => void abrirCopia()}>
                Salvar como cópia
              </button>
            </div>
          </div>
        ) : null}
        {situacao === "erro" ? (
          <div className="banner-editor banner-editor-alerta" role="alert">
            <TriangleAlert aria-hidden />
            <span className="banner-editor-mensagem">
              {estado.mensagem ?? "Não foi possível salvar a nota."}
            </span>
            <div className="banner-editor-acoes">
              <button
                type="button"
                className="botao botao-primario"
                onClick={() => void salvarAgora(false)}
              >
                Tentar de novo
              </button>
            </div>
          </div>
        ) : null}
        <BannerConflitosGitEditor
          visao={visao}
          contexto={contextoGit}
          qtdConflitos={qtdConflitos}
          tinhaConflito={tinhaConflito}
          aoSalvarAntes={() => acoes.current?.salvarAgora(false) ?? Promise.resolve(false)}
          aoMarcarResolvido={() => {
            setTinhaConflito(false);
            setVersaoGitMarcas((n) => n + 1);
          }}
        />
      </div>
      <BarraEdicao
        visao={visao}
        modo={modo}
        somenteLeitura={edicaoDesabilitada}
        aoAlternarModo={alternarModo}
        gitDisponivel={Boolean(contextoGit?.em_repositorio)}
        blameAtivo={blameAtivo}
        aoAlternarBlame={() => setBlameAtivo((v) => !v)}
      />
      <div
        className="editor-nota-palco"
        data-proposta={emDiffEstado ? "aberta" : undefined}
        data-entrando={propostaEntrando ? "true" : undefined}
      >
        <div className="editor-nota-area">
          <div className="editor-nota-cm" ref={containerRef} />
          <BarraBuscaEditor visao={visao} ativo={ativo} />
        </div>
        {proposta ? (
          <PainelProposta
            proposta={proposta}
            resumo={resumo}
            emDiff={emDiffEstado}
            notaMudou={proposta.versao_base !== estado.versaoBase}
            trechos={painel?.trechos ?? []}
            ativo={painel?.ativo ?? -1}
            recolhido={painelRecolhido}
            aoAlternarRecolher={alternarPainelRecolhido}
            aoVerDiferenca={() => void abrirDiff()}
            aoDescartar={descartarProposta}
            aoAceitarTudo={aceitarProposta}
            aoRecusarTudo={recusarProposta}
            aoIrParaTrecho={irParaTrechoDaProposta}
            aoAceitarTrecho={(de) => resolverTrechoDaProposta("aceitar", de)}
            aoRecusarTrecho={(de) => resolverTrechoDaProposta("recusar", de)}
          />
        ) : mostrarPainelLateral && ativo ? (
          <>
            <DivisorPainelNota
              largura={larguraPainelNota}
              aoMudar={setLarguraPainelNota}
              aoConfirmar={gravarLarguraPainelNota}
            />
            <aside
              className="painel-nota-lateral"
              aria-label="Painel da nota"
              style={{ width: larguraPainelNota }}
            >
              <PainelDireito
                notaAtiva={caminhoExibido}
                aoAbrirNota={aoAbrirNota}
                aoAbrirArquivo={aoAbrirArquivo ?? ((c, novaAba) => aoAbrirNota(c, undefined, novaAba))}
                aoGerenciarAgrupamentos={aoGerenciarAgrupamentos ?? (() => undefined)}
                aoDestravarSegredos={aoDestravarSegredos ?? (() => undefined)}
              />
            </aside>
          </>
        ) : null}
      </div>
      {slotPropriedadesRef.current
        ? createPortal(
            <>
              <TituloNotaTopo
                caminho={caminhoExibido}
                desabilitado={edicaoDesabilitada}
                aoSalvarAntes={() => acoes.current?.salvarAgora(false) ?? Promise.resolve(false)}
                aoMudarCaminho={(de, para) => acoes.current?.notificarMudancaDeCaminho(de, para)}
                aoFocarEditor={() => visaoRef.current?.focus()}
              />
              {modo === "preview" ? (
                <PainelPropriedades
                  bloco={bloco}
                  somenteLeitura={edicaoDesabilitada}
                  aoEditar={editarPropriedade}
                />
              ) : null}
            </>,
            slotPropriedadesRef.current,
          )
        : null}
      <div className="rodape-editor">
        <span>{palavras === 1 ? "1 palavra" : `${palavras} palavras`}</span>
        <span className={alerta ? "rodape-editor-alerta" : undefined}>{rotuloDeSituacao(estado)}</span>
      </div>
      {previa !== null ? (
        <PreviaNota
          key={previa.alvo}
          alvo={previa.alvo}
          origem={caminho}
          x={previa.x}
          y={previa.y}
          aoAbrir={(c, d, novaAba) => aoAbrirNota(c, d, novaAba)}
          aoEntrar={cancelarFechamentoDaPrevia}
          aoSair={agendarFecharPrevia}
          aoFechar={fecharPrevia}
        />
      ) : null}
      {menuLink !== null ? (
        <MenuContexto
          x={menuLink.x}
          y={menuLink.y}
          itens={itensMenuAbrirNota(
            () => void abrirLinkAsync(menuLink.alvo, false),
            () => void abrirLinkAsync(menuLink.alvo, true),
          )}
          aoFechar={fecharMenuLink}
        />
      ) : null}
      {lightbox !== null
        ? createPortal(
            <LightboxImagem estado={lightbox} aoFechar={() => setLightbox(null)} />,
            document.body,
          )
        : null}
      {popoverTrecho && contextoGit?.em_repositorio
        ? createPortal(
            <PopoverTrechoEditor
              trecho={popoverTrecho.trecho}
              x={popoverTrecho.x}
              y={popoverTrecho.y}
              visao={visao}
              contexto={contextoGit}
              aoFechar={() => setPopoverTrecho(null)}
              aoAtualizar={() => {
                setVersaoGitMarcas((n) => n + 1);
                void acoes.current?.conferirDisco();
              }}
            />,
            document.body,
          )
        : null}
      {popoverBlame
        ? createPortal(
            <PopoverBlameEditor
              info={popoverBlame.info}
              x={popoverBlame.x}
              y={popoverBlame.y}
              aoFechar={() => setPopoverBlame(null)}
            />,
            document.body,
          )
        : null}
    </div>
  );
}
