// Tela de um arquivo .canvas: mostra nós e ligações como no Obsidian, com zoom,
// arrastar a vista e enquadrar; permite selecionar, mover, redimensionar, ligar,
// editar texto e rótulos, excluir, desfazer e refazer. Salva sozinho com a mesma
// máquina de estados do editor de notas (conflito, arquivo apagado, somente leitura).
import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import type {
  CSSProperties,
  KeyboardEvent as EventoTecla,
  MouseEvent as EventoMouse,
  PointerEvent as EventoPonteiro,
} from "react";
import {
  CircleHelp,
  FileCode,
  FileX,
  LayoutDashboard,
  Lock,
  Maximize,
  Plus,
  Scan,
  TriangleAlert,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { mensagemDeErro } from "../api";
import { EditorTexto } from "../arquivos/EditorTexto";
import type { PropsVisualizador } from "../arquivos/visualizadores";
import {
  arquivoTextoCriar,
  arquivoTextoLer,
  arquivoTextoSalvar,
  arquivoTextoVersao,
} from "../consultas/apiConsultas";
import type { FimDeLinha, NotaLida } from "../editor/apiNotas";
import { registrarEditor, salvarAntesDeFechar } from "../editor/registroEditores";
import {
  aoVerVersaoDoDisco,
  aposEdicao,
  aposRecarregar,
  aposSalvar,
  estadoInicial,
  iniciarSalvamento,
  podeSalvar,
  resolverMantendoMinha,
} from "../editor/salvamento";
import type { EstadoSalvamento, ResultadoDoSalvamento, Situacao } from "../editor/salvamento";
import { aoMudarCofre } from "../navegacao/apiNavegacao";
import { BarraCanvas } from "./BarraCanvas";
import {
  criarGrupo,
  criarNoArquivo,
  criarNoTexto,
  definirCor,
  editarRotulo,
  editarTexto,
  excluir,
  idsNoRetangulo,
  ligar,
  moverNos,
  novoId,
  posicaoLivre,
  redimensionarNo,
} from "./edicaoCanvas";
import type { Alca } from "./edicaoCanvas";
import { ErroCanvas, analisarArquivoCanvas, serializarCanvas } from "./formatoCanvas";
import type { ArquivoCanvas } from "./formatoCanvas";
import { desfazer, iniciarHistorico, podeDesfazer, podeRefazer, refazer, registrar } from "./historicoCanvas";
import type { Historico } from "./historicoCanvas";
import {
  aplicarNoArquivo,
  aplicarZoom,
  caminhoDaLigacao,
  canvasDoArquivo,
  canvasParaTela,
  centralizarNo,
  corDoNo,
  enquadrar,
  garantirNoVisivel,
  ladoMaisProximo,
  limitesDe,
  ordemDeDesenho,
  ordenarNosParaNavegacao,
  pontoDoLado,
  proximoNoNaDirecao,
  telaParaCanvas,
} from "./modeloCanvas";
import type { Canvas, DirecaoNavegacao, NoCanvas as DadosNo, Lado, Ponto, Retangulo, Vista } from "./modeloCanvas";
import { NoCanvas } from "./NoCanvas";

/** Fator de zoom de cada passo da roda. */
const FATOR_RODA = 1.1;
/** Fator de zoom dos botões. */
const FATOR_BOTAO = 1.2;
/** Tamanho da seta das ligações, em unidades do canvas. */
const TAMANHO_SETA = 12;
/** Largura da área de clique de uma ligação, em unidades do canvas. */
const LARGURA_ALVO_LIGACAO = 12;
/** Linhas da roda em modo de linha viram px por este fator. */
const PX_POR_LINHA = 16;
/** Deslocamento (px de tela) a partir do qual apertar e mover vira arrasto. */
const LIMIAR_ARRASTO = 3;
/** Distância (px de tela) entre a borda do nó e o centro do ponto de ligação. */
const DESLOCAMENTO_PONTO_PX = 24;
/** Folga ao redor do nó para manter os pontos de ligação visíveis no hover. */
const MARGEM_HOVER_PONTO_PX = 40;
/** Margem padrão ao enquadrar e garantir nó visível (px). */
const MARGEM_ENQUADRAMENTO = 48;
/** Margem inferior ao enquadrar, descontando a barra flutuante (px). */
const MARGEM_INFERIOR_ENQUADRAMENTO = 88;
/** Deslocamento de setas para mover seleção (Shift + seta) e passo largo (Ctrl/Alt + Shift + seta). */
const PASSO_SETA_CANVAS = 8;
const PASSO_SETA_RAPIDO_CANVAS = 32;
/** Espera depois da última edição para salvar. */
const ATRASO_SALVAR_MS = 1500;
/** Intervalo da conferência da versão em disco (aba ativa e janela visível). */
const INTERVALO_DISCO_MS = 2000;
/** Envios seguidos numa rodada de salvamento, no máximo. */
const MAXIMO_RODADAS = 3;
/** Tempo do aviso passageiro. */
const DURACAO_AVISO_MS = 6000;

const ALCAS: Alca[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];
const LADOS: Lado[] = ["top", "right", "bottom", "left"];

const NORMAL_LADO: Record<Lado, Ponto> = {
  top: { x: 0, y: -1 },
  right: { x: 1, y: 0 },
  bottom: { x: 0, y: 1 },
  left: { x: -1, y: 0 },
};

/** Elementos que não iniciam gestos do canvas nem atalhos. */
const SELETOR_FORA_DO_CANVAS =
  ".canvas-barra, .canvas-controles, .canvas-cabecalho, .canvas-aviso, .canvas-estado-vazio, .canvas-ajuda, .canvas-erro-painel, textarea, input, select";

type Carga =
  | { tipo: "carregando" }
  | { tipo: "erro"; mensagem: string; formato: boolean }
  | { tipo: "pronto" };

interface Tamanho {
  largura: number;
  altura: number;
}

/** Canvas aberto: o arquivo lido (base da escrita) e o que o salvamento precisa. */
interface Documento {
  caminho: string;
  fimDeLinha: FimDeLinha;
  bom: boolean;
  somenteLeitura: boolean;
  motivoSomenteLeitura: string | null;
  /** Arquivo analisado; o modelo é aplicado sobre ele para gerar o texto. */
  base: ArquivoCanvas;
  /** Último texto que sabemos estar no disco. */
  textoDisco: string;
  /** Texto gerado pelo modelo da base sem edição (difere do disco no modo genérico). */
  textoSemEdicao: string;
}

/** Envio em curso; o desmonte anota aqui o texto final para gravar depois. */
interface EnvioEmCurso {
  textoFinal: string | null;
}

/** Campo aberto sobre um nó ou ligação; `valor` é o rascunho ainda não confirmado. */
interface Edicao {
  tipo: "texto" | "rotulo";
  id: string;
  valor: string;
}

/** Gesto do ponteiro em curso (os campos mutáveis são só do próprio gesto). */
type Gesto =
  | { tipo: "vista"; px: number; py: number; vx: number; vy: number }
  | { tipo: "selecao"; px: number; py: number; inicio: Ponto; aditiva: boolean; anterior: string[]; moveu: boolean }
  | {
      tipo: "mover";
      px: number;
      py: number;
      zoom: number;
      base: Canvas;
      ids: string[];
      clicado: string;
      /** Clique sem arrasto num nó de uma seleção maior: seleciona só ele ao soltar. */
      soltarSeleciona: boolean;
      moveu: boolean;
    }
  | { tipo: "redimensionar"; px: number; py: number; zoom: number; base: Canvas; id: string; alca: Alca }
  | { tipo: "ligar"; de: string; lado: Lado; inicio: Ponto };

/** Número aleatório em [0, 1) a partir de crypto.getRandomValues. */
function aleatorioSeguro(): number {
  const valores = new Uint32Array(1);
  crypto.getRandomValues(valores);
  return valores[0] / 4294967296;
}

/** Nome do canvas sem a pasta e sem ".canvas". */
function nomeDoCanvas(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1).replace(/\.canvas$/i, "");
}

/** Dois dígitos, com zero à esquerda. */
function doisDigitos(n: number): string {
  return String(n).padStart(2, "0");
}

/** Caminho da cópia de conflito: "<nome> (cópia AAAA-MM-DD HHmm).canvas" na mesma pasta. */
function caminhoDaCopia(caminho: string, agora: Date): string {
  const corte = caminho.lastIndexOf("/");
  const pasta = caminho.slice(0, corte + 1);
  const nome = caminho.slice(corte + 1).replace(/\.canvas$/i, "");
  const data = `${agora.getFullYear()}-${doisDigitos(agora.getMonth() + 1)}-${doisDigitos(agora.getDate())}`;
  const hora = `${doisDigitos(agora.getHours())}${doisDigitos(agora.getMinutes())}`;
  return `${pasta}${nome} (cópia ${data} ${hora}).canvas`;
}

/** Texto do arquivo com o modelo aplicado. */
function textoDoCanvas(base: ArquivoCanvas, c: Canvas): string {
  return serializarCanvas(aplicarNoArquivo(base, c));
}

/** Documento a partir do texto do disco e do arquivo já analisado. */
function criarDocumento(
  caminho: string,
  nota: Pick<NotaLida, "fim_de_linha" | "bom" | "somente_leitura" | "motivo_somente_leitura">,
  texto: string,
  base: ArquivoCanvas,
): Documento {
  return {
    caminho,
    fimDeLinha: nota.fim_de_linha,
    bom: nota.bom,
    somenteLeitura: nota.somente_leitura,
    motivoSomenteLeitura: nota.motivo_somente_leitura,
    base,
    textoDisco: texto,
    textoSemEdicao: textoDoCanvas(base, canvasDoArquivo(base)),
  };
}

/** Documento depois de gravar `texto`: a base passa a ser o texto gravado. */
function documentoAposGravar(doc: Documento, texto: string): Documento {
  let base: ArquivoCanvas;
  try {
    base = analisarArquivoCanvas(texto);
  } catch {
    return doc;
  }
  return {
    ...doc,
    base,
    textoDisco: texto,
    textoSemEdicao: textoDoCanvas(base, canvasDoArquivo(base)),
  };
}

/** Estilo com a cor do item na variável --cor-no (cor inválida é ignorada). */
function estiloDeCor(cor: string | null): CSSProperties | undefined {
  const c = corDoNo(cor);
  if (c === null) return undefined;
  return { ["--cor-no" as string]: "variavel" in c ? c.variavel : c.hex } as CSSProperties;
}

/** Triângulo da seta com a ponta em `p`, apontando na direção `angulo`. */
function caminhoDaSeta(p: Ponto, angulo: number): string {
  const cos = Math.cos(angulo);
  const sen = Math.sin(angulo);
  const bx = p.x - cos * TAMANHO_SETA;
  const by = p.y - sen * TAMANHO_SETA;
  const meia = TAMANHO_SETA / 2;
  return `M ${p.x} ${p.y} L ${bx - sen * meia} ${by + cos * meia} L ${bx + sen * meia} ${by - cos * meia} Z`;
}

/** Vista inicial: nó inicial centralizado, ou tudo enquadrado, ou a origem no centro. */
function vistaInicial(canvas: Canvas, tamanho: Tamanho): Vista {
  const inicial =
    canvas.noInicial !== null ? canvas.nos.find((n) => n.id === canvas.noInicial) : undefined;
  if (inicial) return centralizarNo(inicial, tamanho.largura, tamanho.altura);
  const limites = limitesDe(canvas.nos);
  if (limites !== null) {
    return enquadrar(limites, tamanho.largura, tamanho.altura, MARGEM_ENQUADRAMENTO, MARGEM_INFERIOR_ENQUADRAMENTO);
  }
  return { x: tamanho.largura / 2, y: tamanho.altura / 2, zoom: 1 };
}

/** Descrição curta de um nó para leitores de tela. */
function descreverNoAcessivel(no: DadosNo): string {
  if (no.tipo === "group") {
    return no.rotulo ? `Grupo: ${no.rotulo}` : "Grupo sem rótulo";
  }
  if (no.tipo === "text") {
    const primeira = (no.texto ?? "").trim().split(/\r?\n/)[0] ?? "";
    if (primeira === "") return "Cartão vazio";
    const resumo = primeira.length > 60 ? `${primeira.slice(0, 60)}…` : primeira;
    return `Cartão: ${resumo}`;
  }
  if (no.tipo === "file") {
    const nome = no.arquivo ? no.arquivo.slice(no.arquivo.lastIndexOf("/") + 1) : "sem arquivo";
    return `Arquivo: ${nome}`;
  }
  if (no.tipo === "link") {
    return no.url ? `Link: ${no.url}` : "Link";
  }
  return `Nó ${no.tipo || "desconhecido"}`;
}

function direcaoDaTecla(tecla: string): DirecaoNavegacao | null {
  switch (tecla) {
    case "ArrowUp":
      return "up";
    case "ArrowDown":
      return "down";
    case "ArrowLeft":
      return "left";
    case "ArrowRight":
      return "right";
    default:
      return null;
  }
}

/** União de duas listas de ids, sem repetir. */
function unir(a: string[], b: string[]): string[] {
  return [...new Set([...a, ...b])];
}

/** Ações da renderização mais recente, usadas por efeitos, timers, gestos e pelo registro. */
interface Acoes {
  abrirDocumento(caminho: string, nota: NotaLida): boolean;
  encerrarDocumento(): void;
  salvarAgora(urgente: boolean): Promise<boolean>;
  conferirDisco(): Promise<void>;
  moverGesto(e: PointerEvent): void;
  soltarGesto(e: PointerEvent, cancelado: boolean): void;
  mudarRascunho(id: string, valor: string): void;
  confirmarEdicao(id: string, valor: string, focarArea: boolean): void;
}

export function TelaCanvas(props: PropsVisualizador) {
  const [modoTexto, setModoTexto] = useState(false);
  const [caminhoAnterior, setCaminhoAnterior] = useState(props.caminho);

  if (caminhoAnterior !== props.caminho) {
    setCaminhoAnterior(props.caminho);
    setModoTexto(false);
  }

  async function voltarParaCanvas() {
    await salvarAntesDeFechar(props.caminho);
    setModoTexto(false);
  }

  if (modoTexto) {
    return (
      <div className="canvas-pagina canvas-modo-texto">
        <div className="banner-editor canvas-modo-texto-barra">
          <FileCode aria-hidden />
          <span>Editando o arquivo do canvas como texto.</span>
          <button type="button" className="botao" onClick={() => void voltarParaCanvas()}>
            Voltar para o canvas
          </button>
        </div>
        <div className="canvas-modo-texto-corpo">
          <EditorTexto {...props} />
        </div>
      </div>
    );
  }

  return <TelaCanvasInterna {...props} aoAbrirComoTexto={() => setModoTexto(true)} />;
}

function TelaCanvasInterna({
  caminho,
  ativo,
  aoAbrirNota,
  aoAbrirArquivo,
  aoMudarSituacao,
  aoAbrirComoTexto,
}: PropsVisualizador & { aoAbrirComoTexto: () => void }) {
  const [carga, setCarga] = useState<Carga>({ tipo: "carregando" });
  const [caminhoDaCarga, setCaminhoDaCarga] = useState(caminho);
  const [tentativa, setTentativa] = useState(0);
  const [historico, setHistorico] = useState<Historico<Canvas> | null>(null);
  const [, setContador] = useState(0);
  const [aviso, setAviso] = useState<string | null>(null);
  const [vista, setVista] = useState<Vista | null>(null);
  const [tamanho, setTamanho] = useState<Tamanho | null>(null);
  // Interação.
  const [selecao, setSelecao] = useState<string[]>([]);
  const [noFocadoId, setNoFocadoId] = useState<string | null>(null);
  const [anuncio, setAnuncio] = useState("");
  const [mostrandoAjuda, setMostrandoAjuda] = useState(false);
  const [pedidoSeletorNota, setPedidoSeletorNota] = useState(0);
  const [edicao, setEdicao] = useState<{ tipo: Edicao["tipo"]; id: string } | null>(null);
  /** Canvas mostrado durante um arrasto, antes de virar passo do histórico. */
  const [previa, setPrevia] = useState<Canvas | null>(null);
  /** Retângulo de seleção, em coordenadas do canvas. */
  const [retangulo, setRetangulo] = useState<Retangulo | null>(null);
  /** Linha provisória de uma ligação sendo criada, em coordenadas do canvas. */
  const [provisoria, setProvisoria] = useState<{ de: Ponto; ate: Ponto } | null>(null);
  const [noSobPonteiro, setNoSobPonteiro] = useState<string | null>(null);
  const [gestoAtivo, setGestoAtivo] = useState<Gesto["tipo"] | null>(null);

  const idCanvas = useId();
  const idDoNoDom = (id: string) => `${idCanvas}-no-${id}`;

  const areaRef = useRef<HTMLDivElement | null>(null);
  const caminhoRef = useRef(caminho);
  const espacoRef = useRef(false);
  const vistaRef = useRef<Vista | null>(null);
  const gestoRef = useRef<{ ponteiro: number; gesto: Gesto } | null>(null);
  const pararGestoRef = useRef<(() => void) | null>(null);
  const edicaoRef = useRef<Edicao | null>(null);

  // Salvamento: tudo em refs, para timers e promessas lerem o valor vigente.
  const docRef = useRef<Documento | null>(null);
  const historicoRef = useRef<Historico<Canvas> | null>(null);
  const estadoRef = useRef<EstadoSalvamento>(estadoInicial("", "", false));
  /** Muda a cada carga e no desmonte; respostas de outra sessão são ignoradas. */
  const sessaoRef = useRef(0);
  const timerSalvarRef = useRef<number | null>(null);
  const timerAvisoRef = useRef<number | null>(null);
  const promessaSalvarRef = useRef<Promise<boolean> | null>(null);
  const envioRef = useRef<EnvioEmCurso | null>(null);
  const conferindoRef = useRef(false);
  const cacheTextoRef = useRef<{ doc: Documento; canvas: Canvas; texto: string } | null>(null);
  const aoMudarSituacaoRef = useRef(aoMudarSituacao);
  const acoes = useRef<Acoes | null>(null);

  // Trocar de arquivo zera a tela já nesta renderização; o documento anterior
  // é salvo na limpeza do efeito de carga.
  if (caminhoDaCarga !== caminho) {
    setCaminhoDaCarga(caminho);
    setCarga({ tipo: "carregando" });
    setHistorico(null);
    setVista(null);
    setAviso(null);
    setSelecao([]);
    setNoFocadoId(null);
    setAnuncio("");
    setMostrandoAjuda(false);
    setEdicao(null);
    setPrevia(null);
    setRetangulo(null);
    setProvisoria(null);
    setNoSobPonteiro(null);
  }

  const estado = estadoRef.current;
  const situacao = estado.situacao;
  const doc = docRef.current;
  const somenteLeitura = doc !== null && doc.somenteLeitura;
  const podeEditar = carga.tipo === "pronto" && doc !== null && !doc.somenteLeitura;

  // ---- funções internas: só leem refs e setters, então qualquer versão serve ----

  /** Troca o estado do salvamento e força a renderização se mudou. */
  function definirEstado(novo: EstadoSalvamento) {
    if (novo === estadoRef.current) return;
    estadoRef.current = novo;
    setContador((c) => c + 1);
  }

  /** Situação vigente, lida na hora (útil depois de um await). */
  function situacaoAtual(): Situacao {
    return estadoRef.current.situacao;
  }

  function mostrarAviso(mensagem: string) {
    if (timerAvisoRef.current !== null) window.clearTimeout(timerAvisoRef.current);
    setAviso(mensagem);
    timerAvisoRef.current = window.setTimeout(() => {
      timerAvisoRef.current = null;
      setAviso(null);
    }, DURACAO_AVISO_MS);
  }

  function limparTimerSalvar() {
    if (timerSalvarRef.current !== null) {
      window.clearTimeout(timerSalvarRef.current);
      timerSalvarRef.current = null;
    }
  }

  function agendarSalvamento() {
    limparTimerSalvar();
    timerSalvarRef.current = window.setTimeout(() => {
      timerSalvarRef.current = null;
      void acoes.current?.salvarAgora(false);
    }, ATRASO_SALVAR_MS);
  }

  /**
   * Texto que o canvas teria no disco agora. Sem edição, é o próprio texto do
   * disco (assim um canvas não mexido nunca parece diferente do salvo).
   */
  function textoAtual(): string {
    const d = docRef.current;
    const h = historicoRef.current;
    if (d === null || h === null) return estadoRef.current.textoSalvo;
    const cache = cacheTextoRef.current;
    if (cache !== null && cache.doc === d && cache.canvas === h.presente) return cache.texto;
    const bruto = textoDoCanvas(d.base, h.presente);
    const texto = bruto === d.textoSemEdicao ? d.textoDisco : bruto;
    cacheTextoRef.current = { doc: d, canvas: h.presente, texto };
    return texto;
  }

  /** Reavalia o salvamento depois de o canvas mudar e agenda a gravação. */
  function reavaliar() {
    const texto = textoAtual();
    definirEstado(aposEdicao(estadoRef.current, texto));
    if (podeSalvar(estadoRef.current, texto)) agendarSalvamento();
  }

  /** Troca o histórico (edição, desfazer ou refazer) e reavalia o salvamento. */
  function definirHistorico(novo: Historico<Canvas>) {
    if (novo === historicoRef.current) return;
    historicoRef.current = novo;
    setHistorico(novo);
    reavaliar();
  }

  /** Aplica uma operação como um passo do histórico; sem mudança, nada acontece. */
  function editar(operacao: (c: Canvas) => Canvas) {
    const h = historicoRef.current;
    const d = docRef.current;
    if (h === null || d === null || d.somenteLeitura) return;
    const novo = operacao(h.presente);
    if (novo === h.presente) return;
    definirHistorico(registrar(h, novo));
  }

  function focarArea() {
    areaRef.current?.focus({ preventScroll: true });
  }

  // ---- edição de texto e rótulos ----

  function mudarRascunho(id: string, valor: string) {
    const e = edicaoRef.current;
    if (e !== null && e.id === id) edicaoRef.current = { ...e, valor };
  }

  /** Confirma a edição aberta (um passo do histórico). Repetir não faz nada. */
  function confirmarEdicao(id: string, valor: string, focar: boolean) {
    const e = edicaoRef.current;
    if (e === null || e.id !== id) return;
    edicaoRef.current = null;
    setEdicao(null);
    if (e.tipo === "texto") editar((c) => editarTexto(c, id, valor));
    else editar((c) => editarRotulo(c, id, valor));
    if (focar) focarArea();
  }

  /** Confirma o rascunho aberto, se houver (antes de salvar com urgência). */
  function confirmarEdicaoPendente() {
    const e = edicaoRef.current;
    if (e !== null) confirmarEdicao(e.id, e.valor, false);
  }

  function abrirEdicao(tipo: Edicao["tipo"], id: string, valor: string) {
    if (!podeEditar) return;
    confirmarEdicaoPendente();
    edicaoRef.current = { tipo, id, valor };
    setEdicao({ tipo, id });
  }

  /** Para o gesto em curso e apaga o que só existe durante a interação. */
  function limparInteracao() {
    pararGestoRef.current?.();
    gestoRef.current = null;
    edicaoRef.current = null;
    setGestoAtivo(null);
    setEdicao(null);
    setPrevia(null);
    setRetangulo(null);
    setProvisoria(null);
    setSelecao([]);
    setNoFocadoId(null);
  }

  // ---- documento e salvamento ----

  /** Abre o canvas lido do disco: base, histórico novo e estado do salvamento. */
  function abrirDocumento(cam: string, nota: NotaLida): boolean {
    limparInteracao();
    let base: ArquivoCanvas;
    try {
      base = analisarArquivoCanvas(nota.texto);
    } catch (erro) {
      docRef.current = null;
      historicoRef.current = null;
      cacheTextoRef.current = null;
      setHistorico(null);
      definirEstado(estadoInicial("", "", false));
      setCarga({
        tipo: "erro",
        mensagem: erro instanceof ErroCanvas ? erro.message : mensagemDeErro(erro),
        formato: erro instanceof ErroCanvas,
      });
      return false;
    }
    docRef.current = criarDocumento(cam, nota, nota.texto, base);
    const h = iniciarHistorico(canvasDoArquivo(base));
    historicoRef.current = h;
    setHistorico(h);
    definirEstado(
      aposRecarregar({ versao: nota.versao, texto: nota.texto, somenteLeitura: nota.somente_leitura }),
    );
    setCarga({ tipo: "pronto" });
    return true;
  }

  /** Salvamento de melhor esforço ao sair do documento, sem await: só refs. */
  function salvarNoDesmonte() {
    const d = docRef.current;
    if (d === null) return;
    confirmarEdicaoPendente();
    const e = estadoRef.current;
    const texto = textoAtual();
    if (e.situacao === "salvando") {
      // O envio em curso grava o texto final quando terminar.
      if (envioRef.current) envioRef.current.textoFinal = texto;
      return;
    }
    if (!podeSalvar(e, texto)) return;
    void arquivoTextoSalvar(d.caminho, texto, d.fimDeLinha, d.bom, e.versaoBase).catch(() => undefined);
  }

  /** Sai do documento (troca de arquivo, nova carga ou desmonte). */
  function encerrarDocumento() {
    salvarNoDesmonte();
    pararGestoRef.current?.();
    gestoRef.current = null;
    edicaoRef.current = null;
    sessaoRef.current++;
    limparTimerSalvar();
    docRef.current = null;
    historicoRef.current = null;
    cacheTextoRef.current = null;
    envioRef.current = null;
    promessaSalvarRef.current = null;
    estadoRef.current = estadoInicial("", "", false);
  }

  /** Uma rodada de envios ao disco; repete se o canvas mudou durante o envio. */
  async function rodarSalvamento(sessao: number): Promise<boolean> {
    for (let rodada = 0; rodada < MAXIMO_RODADAS; rodada++) {
      const texto = textoAtual();
      const base = estadoRef.current;
      const d = docRef.current;
      if (d === null || !podeSalvar(base, texto)) break;
      const envio: EnvioEmCurso = { textoFinal: null };
      envioRef.current = envio;
      definirEstado(iniciarSalvamento(base));
      let r: ResultadoDoSalvamento;
      try {
        const res = await arquivoTextoSalvar(d.caminho, texto, d.fimDeLinha, d.bom, base.versaoBase);
        r =
          res.resultado === "gravado"
            ? { tipo: "gravado", versao: res.versao, textoEnviado: texto }
            : { tipo: "conflito", versaoDisco: res.versao_disco };
      } catch (erro) {
        r = { tipo: "erro", mensagem: mensagemDeErro(erro) };
      }
      if (envioRef.current === envio) envioRef.current = null;
      if (sessaoRef.current !== sessao) {
        // O documento foi fechado durante o envio: grava o texto final, se mudou.
        if (r.tipo === "gravado" && envio.textoFinal !== null && envio.textoFinal !== texto) {
          void arquivoTextoSalvar(d.caminho, envio.textoFinal, d.fimDeLinha, d.bom, r.versao).catch(
            () => undefined,
          );
        }
        return r.tipo === "gravado";
      }
      // Gravado: o texto enviado vira a nova base (os originais passam a ser os novos).
      if (r.tipo === "gravado" && docRef.current !== null) {
        docRef.current = documentoAposGravar(docRef.current, texto);
      }
      definirEstado(aposSalvar(estadoRef.current, r, textoAtual()));
      if (estadoRef.current.situacao !== "sujo") break;
    }
    if (estadoRef.current.situacao === "sujo") agendarSalvamento();
    return estadoRef.current.situacao === "limpo";
  }

  /**
   * Salva já. Devolve true se o canvas ficou salvo (ou não tem o que salvar).
   * `urgente` (fechar, trocar de aba, esconder a janela) confirma antes o texto
   * ou rótulo em edição; o salvamento agendado não fecha o campo aberto.
   */
  async function salvarAgora(urgente: boolean): Promise<boolean> {
    if (urgente) confirmarEdicaoPendente();
    limparTimerSalvar();
    if (docRef.current === null) {
      const s = situacaoAtual();
      return s === "limpo" || s === "somente-leitura";
    }
    const sessao = sessaoRef.current;
    while (situacaoAtual() === "salvando" && promessaSalvarRef.current) {
      await promessaSalvarRef.current;
      if (sessaoRef.current !== sessao) return false;
    }
    if (!podeSalvar(estadoRef.current, textoAtual())) {
      const s = situacaoAtual();
      return s === "limpo" || s === "somente-leitura";
    }
    const promessa = rodarSalvamento(sessao);
    promessaSalvarRef.current = promessa;
    try {
      return await promessa;
    } finally {
      if (promessaSalvarRef.current === promessa) promessaSalvarRef.current = null;
    }
  }

  /**
   * Relê o canvas do disco e recomeça o histórico. Com soSemEdicao, desiste se
   * houver edição não salva, campo aberto ou arrasto em curso (a próxima
   * conferência decide de novo, e uma edição feita vira conflito).
   */
  async function recarregarDoDisco(soSemEdicao: boolean): Promise<boolean> {
    const d = docRef.current;
    if (d === null) return false;
    const sessao = sessaoRef.current;
    let nota: NotaLida;
    try {
      nota = await arquivoTextoLer(d.caminho);
    } catch (erro) {
      mostrarAviso(mensagemDeErro(erro));
      return false;
    }
    if (sessaoRef.current !== sessao || situacaoAtual() === "salvando") return false;
    if (soSemEdicao) {
      if (textoAtual() !== estadoRef.current.textoSalvo) return false;
      if (edicaoRef.current !== null || gestoRef.current !== null) return false;
    }
    limparTimerSalvar();
    return abrirDocumento(d.caminho, nota);
  }

  async function conferirDisco() {
    const d = docRef.current;
    if (d === null || conferindoRef.current) return;
    if (document.visibilityState !== "visible") return;
    if (situacaoAtual() === "salvando") return;
    const sessao = sessaoRef.current;
    conferindoRef.current = true;
    try {
      let versao: string | null;
      try {
        versao = (await arquivoTextoVersao(d.caminho))?.versao ?? null;
      } catch {
        return;
      }
      if (sessaoRef.current !== sessao || situacaoAtual() === "salvando") return;
      const r = aoVerVersaoDoDisco(estadoRef.current, versao, textoAtual());
      definirEstado(r.estado);
      if (r.acao === "recarregar") await recarregarDoDisco(true);
    } finally {
      conferindoRef.current = false;
    }
  }

  // ---- ações dos banners ----

  async function manterMinhaVersao() {
    definirEstado(resolverMantendoMinha(estadoRef.current));
    await salvarAgora(false);
  }

  async function salvarComoCopia() {
    const d = docRef.current;
    if (d === null) return;
    confirmarEdicaoPendente();
    const destino = caminhoDaCopia(d.caminho, new Date());
    try {
      const copia = await arquivoTextoCriar(destino, textoAtual());
      await recarregarDoDisco(false);
      aoAbrirArquivo(copia.caminho);
    } catch (erro) {
      mostrarAviso(mensagemDeErro(erro));
    }
  }

  async function recriarCanvas() {
    const d = docRef.current;
    if (d === null) return;
    confirmarEdicaoPendente();
    const sessao = sessaoRef.current;
    try {
      const nota = await arquivoTextoCriar(d.caminho, textoAtual());
      const atual = docRef.current;
      if (sessaoRef.current !== sessao || atual === null) return;
      let base: ArquivoCanvas;
      try {
        base = analisarArquivoCanvas(nota.texto);
      } catch {
        base = atual.base;
      }
      docRef.current = criarDocumento(atual.caminho, nota, nota.texto, base);
      definirEstado(
        aposRecarregar({ versao: nota.versao, texto: nota.texto, somenteLeitura: nota.somente_leitura }),
      );
      // Se o canvas mudou durante a criação, a mudança fica para salvar.
      reavaliar();
    } catch (erro) {
      mostrarAviso(mensagemDeErro(erro));
    }
  }

  // ---- gestos do ponteiro ----

  /** Ponto do canvas sob o ponteiro (coordenadas de cliente). */
  function pontoDoCanvas(clienteX: number, clienteY: number): Ponto | null {
    const area = areaRef.current;
    const v = vistaRef.current;
    if (area === null || v === null) return null;
    const caixa = area.getBoundingClientRect();
    return telaParaCanvas(v, clienteX - caixa.left, clienteY - caixa.top);
  }

  /** Começa um gesto: os movimentos e a soltura são ouvidos na janela. */
  function iniciarGesto(ponteiro: number, gesto: Gesto) {
    pararGestoRef.current?.();
    gestoRef.current = { ponteiro, gesto };
    setGestoAtivo(gesto.tipo);
    const aoMover = (e: PointerEvent) => {
      if (e.pointerId === ponteiro) acoes.current?.moverGesto(e);
    };
    const aoSoltar = (e: PointerEvent) => {
      if (e.pointerId !== ponteiro) return;
      parar();
      acoes.current?.soltarGesto(e, e.type === "pointercancel");
    };
    function parar() {
      window.removeEventListener("pointermove", aoMover);
      window.removeEventListener("pointerup", aoSoltar);
      window.removeEventListener("pointercancel", aoSoltar);
      if (pararGestoRef.current === parar) pararGestoRef.current = null;
    }
    window.addEventListener("pointermove", aoMover);
    window.addEventListener("pointerup", aoSoltar);
    window.addEventListener("pointercancel", aoSoltar);
    pararGestoRef.current = parar;
  }

  function moverGesto(e: PointerEvent) {
    const atual = gestoRef.current;
    if (atual === null) return;
    const g = atual.gesto;
    const dx = "px" in g ? e.clientX - g.px : 0;
    const dy = "py" in g ? e.clientY - g.py : 0;
    switch (g.tipo) {
      case "vista": {
        const x = g.vx + dx;
        const y = g.vy + dy;
        setVista((v) => (v === null ? v : { ...v, x, y }));
        return;
      }
      case "selecao": {
        if (!g.moveu && Math.hypot(dx, dy) < LIMIAR_ARRASTO) return;
        g.moveu = true;
        const p = pontoDoCanvas(e.clientX, e.clientY);
        const h = historicoRef.current;
        if (p === null || h === null) return;
        const r: Retangulo = { x: g.inicio.x, y: g.inicio.y, largura: p.x - g.inicio.x, altura: p.y - g.inicio.y };
        setRetangulo(r);
        const ids = idsNoRetangulo(h.presente, r);
        setSelecao(g.aditiva ? unir(g.anterior, ids) : ids);
        return;
      }
      case "mover": {
        if (!g.moveu && Math.hypot(dx, dy) < LIMIAR_ARRASTO) return;
        g.moveu = true;
        setPrevia(moverNos(g.base, g.ids, dx / g.zoom, dy / g.zoom));
        return;
      }
      case "redimensionar":
        setPrevia(redimensionarNo(g.base, g.id, g.alca, dx / g.zoom, dy / g.zoom));
        return;
      case "ligar": {
        const p = pontoDoCanvas(e.clientX, e.clientY);
        if (p !== null) setProvisoria({ de: g.inicio, ate: p });
        return;
      }
    }
  }

  /** Registra o resultado de um arrasto como um passo, se o canvas não mudou no meio. */
  function registrarArrasto(base: Canvas, final: Canvas) {
    editar((c) => (c === base ? final : c));
  }

  function soltarGesto(e: PointerEvent, cancelado: boolean) {
    const atual = gestoRef.current;
    gestoRef.current = null;
    setGestoAtivo(null);
    if (atual === null) return;
    const g = atual.gesto;
    switch (g.tipo) {
      case "vista":
        return;
      case "selecao":
        setRetangulo(null);
        if (!g.moveu && !g.aditiva && !cancelado) setSelecao([]);
        return;
      case "mover": {
        setPrevia(null);
        if (cancelado) return;
        if (!g.moveu) {
          if (g.soltarSeleciona) setSelecao([g.clicado]);
          return;
        }
        registrarArrasto(g.base, moverNos(g.base, g.ids, (e.clientX - g.px) / g.zoom, (e.clientY - g.py) / g.zoom));
        return;
      }
      case "redimensionar":
        setPrevia(null);
        if (cancelado) return;
        registrarArrasto(
          g.base,
          redimensionarNo(g.base, g.id, g.alca, (e.clientX - g.px) / g.zoom, (e.clientY - g.py) / g.zoom),
        );
        return;
      case "ligar": {
        setProvisoria(null);
        const h = historicoRef.current;
        if (cancelado || h === null) return;
        const alvo = document.elementFromPoint(e.clientX, e.clientY);
        const ponto = alvo?.closest<HTMLElement>(".ponto-conexao") ?? null;
        const para = ponto?.dataset.no ?? alvo?.closest<HTMLElement>(".no-canvas")?.dataset.id;
        if (para === undefined) return;
        const origem = h.presente.nos.find((n) => n.id === g.de);
        const destino = h.presente.nos.find((n) => n.id === para);
        if (!origem || !destino) return;
        const ladoDoPonto = ponto?.dataset.lado;
        const ladoPara = LADOS.find((l) => l === ladoDoPonto) ?? ladoMaisProximo(destino, origem);
        const id = novoId(aleatorioSeguro);
        editar((c) => ligar(c, g.de, g.lado, para, ladoPara, id));
        if (historicoRef.current?.presente.ligacoes.some((l) => l.id === id)) setSelecao([id]);
        return;
      }
    }
  }

  function aoApertarPonteiro(e: EventoPonteiro<HTMLDivElement>) {
    const v = vistaRef.current;
    const h = historicoRef.current;
    if (v === null || h === null) return;
    const alvo = e.target as Element;
    if (alvo.closest(SELETOR_FORA_DO_CANVAS)) return;
    setMostrandoAjuda(false);

    // Vista: botão do meio, ou espaço + botão principal.
    if (e.button === 1 || (e.button === 0 && espacoRef.current)) {
      e.preventDefault();
      focarArea();
      iniciarGesto(e.pointerId, { tipo: "vista", px: e.clientX, py: e.clientY, vx: v.x, vy: v.y });
      return;
    }
    if (e.button !== 0) return;
    const c = h.presente;

    const alca = alvo.closest<HTMLElement>("[data-alca]");
    if (alca !== null) {
      const id = alca.dataset.no;
      const nome = ALCAS.find((a) => a === alca.dataset.alca);
      if (!podeEditar || id === undefined || nome === undefined) return;
      e.preventDefault();
      focarArea();
      iniciarGesto(e.pointerId, {
        tipo: "redimensionar",
        px: e.clientX,
        py: e.clientY,
        zoom: v.zoom,
        base: c,
        id,
        alca: nome,
      });
      return;
    }

    const ponto = alvo.closest<HTMLElement>(".ponto-conexao");
    if (ponto !== null) {
      const no = c.nos.find((n) => n.id === ponto.dataset.no);
      const lado = LADOS.find((l) => l === ponto.dataset.lado);
      if (!podeEditar || !no || lado === undefined) return;
      e.preventDefault();
      focarArea();
      const inicio = pontoDoLado(no, lado);
      setProvisoria({ de: inicio, ate: inicio });
      iniciarGesto(e.pointerId, { tipo: "ligar", de: no.id, lado, inicio });
      return;
    }

    const ligacao = alvo.closest<HTMLElement>("[data-ligacao]");
    if (ligacao !== null) {
      const id = ligacao.dataset.ligacao;
      if (id === undefined) return;
      focarArea();
      if (e.shiftKey) setSelecao((s) => (s.includes(id) ? s.filter((x) => x !== id) : [...s, id]));
      else setSelecao([id]);
      return;
    }

    const noEl = alvo.closest<HTMLElement>(".no-canvas");
    if (noEl !== null) {
      // Botões e links dentro do nó (wikilinks, "Abrir") funcionam normalmente.
      if (alvo.closest("button, a")) return;
      const id = noEl.dataset.id;
      if (id === undefined) return;
      focarArea();
      if (e.shiftKey) {
        setSelecao((s) => (s.includes(id) ? s.filter((x) => x !== id) : [...s, id]));
        return;
      }
      const jaSelecionado = selecao.includes(id);
      const nos = new Set(c.nos.map((n) => n.id));
      const ids = jaSelecionado ? selecao.filter((x) => nos.has(x)) : [id];
      if (!jaSelecionado) {
        setSelecao([id]);
        setNoFocadoId(id);
      }
      if (!podeEditar) return;
      iniciarGesto(e.pointerId, {
        tipo: "mover",
        px: e.clientX,
        py: e.clientY,
        zoom: v.zoom,
        base: c,
        ids,
        clicado: id,
        soltarSeleciona: jaSelecionado && selecao.length > 1,
        moveu: false,
      });
      return;
    }

    // Fundo: retângulo de seleção (Shift soma à seleção atual).
    const inicio = pontoDoCanvas(e.clientX, e.clientY);
    if (inicio === null) return;
    setNoFocadoId(null);
    focarArea();
    iniciarGesto(e.pointerId, {
      tipo: "selecao",
      px: e.clientX,
      py: e.clientY,
      inicio,
      aditiva: e.shiftKey,
      anterior: e.shiftKey ? selecao : [],
      moveu: false,
    });
  }

  /** Acompanha o nó sob o ponteiro, mantendo os pontos visíveis ao cruzar a borda até o "+". */
  function aoPassarPonteiro(e: EventoPonteiro<HTMLDivElement>) {
    const g = gestoRef.current?.gesto;
    if (g !== undefined && g.tipo !== "ligar") return;
    const alvo = e.target as Element;
    if (alvo.closest(".ponto-conexao")) return;
    const id = alvo.closest<HTMLElement>(".no-canvas")?.dataset.id ?? null;
    if (id !== null) {
      if (id !== noSobPonteiro) setNoSobPonteiro(id);
      return;
    }
    if (noSobPonteiro !== null) {
      const area = areaRef.current;
      const v = vistaRef.current;
      const atual = historicoRef.current?.presente.nos.find((n) => n.id === noSobPonteiro);
      if (area !== null && v !== null && atual !== undefined) {
        const caixa = area.getBoundingClientRect();
        const px = e.clientX - caixa.left;
        const py = e.clientY - caixa.top;
        const sup = canvasParaTela(v, atual.x, atual.y);
        const inf = canvasParaTela(v, atual.x + atual.largura, atual.y + atual.altura);
        if (
          px >= sup.x - MARGEM_HOVER_PONTO_PX &&
          px <= inf.x + MARGEM_HOVER_PONTO_PX &&
          py >= sup.y - MARGEM_HOVER_PONTO_PX &&
          py <= inf.y + MARGEM_HOVER_PONTO_PX
        ) {
          return;
        }
      }
      setNoSobPonteiro(null);
    }
  }

  function aoDuploClique(e: EventoMouse<HTMLDivElement>) {
    if (!podeEditar) return;
    const alvo = e.target as Element;
    if (alvo.closest(`${SELETOR_FORA_DO_CANVAS}, button, a, [data-alca], .ponto-conexao`)) return;
    const h = historicoRef.current;
    if (h === null) return;
    const c = h.presente;

    const ligacaoEl = alvo.closest<HTMLElement>("[data-ligacao]");
    if (ligacaoEl !== null) {
      const l = c.ligacoes.find((x) => x.id === ligacaoEl.dataset.ligacao);
      if (!l) return;
      setSelecao([l.id]);
      abrirEdicao("rotulo", l.id, l.rotulo ?? "");
      return;
    }

    const noEl = alvo.closest<HTMLElement>(".no-canvas");
    if (noEl !== null) {
      const no = c.nos.find((n) => n.id === noEl.dataset.id);
      if (!no) return;
      if (no.tipo === "text") {
        setSelecao([no.id]);
        abrirEdicao("texto", no.id, no.texto ?? "");
        return;
      }
      if (no.tipo === "group" && alvo.closest(".no-canvas-rotulo")) {
        setSelecao([no.id]);
        abrirEdicao("rotulo", no.id, no.rotulo ?? "");
        return;
      }
      // Dentro de um grupo, o duplo clique cria um cartão como no fundo.
      if (no.tipo !== "group") return;
    }

    const p = pontoDoCanvas(e.clientX, e.clientY);
    if (p === null) return;
    const id = novoId(aleatorioSeguro);
    editar((cv) => criarNoTexto(cv, p.x, p.y, id));
    if (!historicoRef.current?.presente.nos.some((n) => n.id === id)) return;
    setSelecao([id]);
    abrirEdicao("texto", id, "");
  }

  // ---- teclado ----

  function desfazerPasso() {
    const h = historicoRef.current;
    if (!podeEditar || h === null || !podeDesfazer(h)) return;
    definirHistorico(desfazer(h));
  }

  function refazerPasso() {
    const h = historicoRef.current;
    if (!podeEditar || h === null || !podeRefazer(h)) return;
    definirHistorico(refazer(h));
  }

  function excluirSelecao() {
    if (selecao.length === 0) return;
    editar((c) => excluir(c, selecao));
    setSelecao([]);
  }

  // ---- ações da barra ----

  /** Ponto do canvas no centro da área visível. */
  function centroDaVista(): Ponto | null {
    if (vista === null || tamanho === null) return null;
    return telaParaCanvas(vista, tamanho.largura / 2, tamanho.altura / 2);
  }

  function novoCartaoNoCentro() {
    const p = centroDaVista();
    const h = historicoRef.current;
    if (p === null || h === null) return;
    const livre = posicaoLivre(h.presente, p.x, p.y, 250, 60);
    const id = novoId(aleatorioSeguro);
    editar((c) => criarNoTexto(c, livre.x, livre.y, id));
    if (!historicoRef.current?.presente.nos.some((n) => n.id === id)) return;
    setSelecao([id]);
    setNoFocadoId(id);
    abrirEdicao("texto", id, "");
  }

  function adicionarNota(caminhoNota: string) {
    const p = centroDaVista();
    const h = historicoRef.current;
    if (p === null || h === null) return;
    const livre = posicaoLivre(h.presente, p.x, p.y, 400, 400);
    const id = novoId(aleatorioSeguro);
    editar((c) => criarNoArquivo(c, livre.x, livre.y, caminhoNota, id));
    if (historicoRef.current?.presente.nos.some((n) => n.id === id)) {
      setSelecao([id]);
      setNoFocadoId(id);
    }
    focarArea();
  }

  function agruparSelecao() {
    const id = novoId(aleatorioSeguro);
    editar((c) => criarGrupo(c, selecao, id) ?? c);
    focarArea();
  }

  function definirCorDaSelecao(cor: string | null) {
    editar((c) => definirCor(c, selecao, cor));
    focarArea();
  }

  function focarNo(no: DadosNo) {
    setSelecao([no.id]);
    setNoFocadoId(no.id);
    setAnuncio(descreverNoAcessivel(no));
    if (tamanho !== null) {
      setVista((v) =>
        v === null
          ? v
          : garantirNoVisivel(
              v,
              no,
              tamanho.largura,
              tamanho.altura,
              MARGEM_ENQUADRAMENTO,
              MARGEM_INFERIOR_ENQUADRAMENTO,
            ),
      );
    }
  }

  function abrirNoPorTeclado(no: DadosNo) {
    if (no.tipo === "text" && podeEditar) {
      abrirEdicao("texto", no.id, no.texto ?? "");
      return;
    }
    if (no.tipo === "group" && podeEditar) {
      abrirEdicao("rotulo", no.id, no.rotulo ?? "");
      return;
    }
    if (no.tipo === "file" && no.arquivo !== null && no.arquivo !== "") {
      if (no.arquivo.toLowerCase().endsWith(".md")) aoAbrirNota(no.arquivo);
      else aoAbrirArquivo(no.arquivo);
      return;
    }
    if (no.tipo === "link" && no.url !== null && /^(https?:|mailto:)/i.test(no.url.trim())) {
      window.open(no.url.trim(), "_blank", "noopener,noreferrer");
    }
  }

  function aoApertarTecla(e: EventoTecla<HTMLDivElement>) {
    const alvo = e.target as Element;
    const emCampo = alvo.closest("textarea, input, select") !== null;
    if (e.key === " ") {
      if (emCampo) return;
      espacoRef.current = true;
      // Só segura o espaço quando o foco está na própria área (não em botões).
      if (e.target === e.currentTarget) e.preventDefault();
      return;
    }
    // Atalhos só com o foco na própria área, sem campo aberto nem gesto em curso.
    if (e.target !== e.currentTarget || edicaoRef.current !== null || gestoRef.current !== null) return;
    const h = historicoRef.current;
    if (h === null) return;
    const ctrl = e.ctrlKey || e.metaKey;
    const tecla = e.key.toLowerCase();

    if (e.key === "Tab") {
      const ordenados = ordenarNosParaNavegacao(h.presente.nos);
      if (ordenados.length === 0) return;
      const atualId = noFocadoId ?? (selecao.length === 1 ? selecao[0] : null);
      const indice = atualId !== null ? ordenados.findIndex((n) => n.id === atualId) : -1;
      if (!e.shiftKey) {
        const proximo = indice === -1 ? 0 : indice + 1;
        if (proximo < ordenados.length) {
          e.preventDefault();
          focarNo(ordenados[proximo]);
        }
        return;
      }
      if (indice > 0) {
        e.preventDefault();
        focarNo(ordenados[indice - 1]);
      }
      return;
    }

    const direcao = direcaoDaTecla(e.key);
    if (direcao !== null) {
      e.preventDefault();
      if (e.shiftKey) {
        if (!podeEditar || selecao.length === 0) return;
        const passo = e.ctrlKey || e.altKey ? PASSO_SETA_RAPIDO_CANVAS : PASSO_SETA_CANVAS;
        const dx = direcao === "left" ? -passo : direcao === "right" ? passo : 0;
        const dy = direcao === "up" ? -passo : direcao === "down" ? passo : 0;
        editar((c) => moverNos(c, selecao, dx, dy));
        setAnuncio("Seleção movida.");
        return;
      }
      const atualId = noFocadoId ?? (selecao.length === 1 ? selecao[0] : null);
      const proximoId = proximoNoNaDirecao(h.presente.nos, atualId, direcao);
      if (proximoId !== null) {
        const proximo = h.presente.nos.find((n) => n.id === proximoId);
        if (proximo) focarNo(proximo);
      }
      return;
    }

    if (e.key === "Enter" || e.key === "F2") {
      if (selecao.length === 1) {
        const no = h.presente.nos.find((n) => n.id === selecao[0]);
        if (no) {
          e.preventDefault();
          abrirNoPorTeclado(no);
          return;
        }
        const ligacao = h.presente.ligacoes.find((l) => l.id === selecao[0]);
        if (ligacao && podeEditar) {
          e.preventDefault();
          abrirEdicao("rotulo", ligacao.id, ligacao.rotulo ?? "");
          return;
        }
      }
    }

    if (!ctrl && !e.altKey && (e.key === "+" || e.key === "=")) {
      e.preventDefault();
      zoomNoCentro(FATOR_BOTAO);
      return;
    }
    if (!ctrl && !e.altKey && (e.key === "-" || e.key === "_")) {
      e.preventDefault();
      zoomNoCentro(1 / FATOR_BOTAO);
      return;
    }
    if ((!ctrl && !e.altKey && e.key === "0") || (e.shiftKey && e.key === "!")) {
      e.preventDefault();
      enquadrarTudo();
      setAnuncio("Canvas enquadrado.");
      return;
    }
    if (!ctrl && !e.altKey && !e.shiftKey && e.key === "1") {
      e.preventDefault();
      if (vista !== null) {
        zoomNoCentro(1 / vista.zoom);
        setAnuncio("Zoom em 100%.");
      }
      return;
    }
    if (!ctrl && !e.altKey && (e.key === "?" || e.key === "F1")) {
      e.preventDefault();
      setMostrandoAjuda((a) => !a);
      return;
    }

    if (ctrl && !e.shiftKey && !e.altKey && tecla === "a") {
      e.preventDefault();
      setSelecao([...h.presente.nos.map((n) => n.id), ...h.presente.ligacoes.map((l) => l.id)]);
      setNoFocadoId(null);
      return;
    }
    if (e.key === "Escape") {
      if (mostrandoAjuda) {
        e.preventDefault();
        setMostrandoAjuda(false);
        return;
      }
      if (selecao.length > 0 || noFocadoId !== null) {
        e.preventDefault();
        setSelecao([]);
        setNoFocadoId(null);
      }
      return;
    }
    if (!podeEditar) return;
    if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      excluirSelecao();
      setNoFocadoId(null);
      return;
    }
    if (ctrl && !e.altKey && tecla === "z") {
      e.preventDefault();
      if (e.shiftKey) refazerPasso();
      else desfazerPasso();
      return;
    }
    if (ctrl && !e.altKey && !e.shiftKey && tecla === "y") {
      e.preventDefault();
      refazerPasso();
    }
  }

  function aoSoltarTecla(e: EventoTecla<HTMLDivElement>) {
    if (e.key === " ") espacoRef.current = false;
  }

  // Efeitos, timers, gestos e o registro chamam sempre as ações da renderização mais recente.
  useLayoutEffect(() => {
    aoMudarSituacaoRef.current = aoMudarSituacao;
    caminhoRef.current = caminho;
    vistaRef.current = vista;
    acoes.current = {
      abrirDocumento,
      encerrarDocumento,
      salvarAgora,
      conferirDisco,
      moverGesto,
      soltarGesto,
      mudarRascunho,
      confirmarEdicao,
    };
  });

  // Callbacks estáveis para os nós (que só redesenham quando os dados deles mudam).
  const aoMudarRascunho = useCallback((id: string, valor: string) => {
    acoes.current?.mudarRascunho(id, valor);
  }, []);
  const aoConfirmarEdicao = useCallback((id: string, valor: string, focar: boolean) => {
    acoes.current?.confirmarEdicao(id, valor, focar);
  }, []);

  // ---- efeitos ----

  // Carga ao montar, ao trocar de arquivo e a cada nova tentativa; a limpeza
  // salva o documento que sai (melhor esforço) e invalida as respostas antigas.
  useEffect(() => {
    const sessao = ++sessaoRef.current;
    arquivoTextoLer(caminho)
      .then((nota) => {
        if (sessao === sessaoRef.current) acoes.current?.abrirDocumento(caminho, nota);
      })
      .catch((erro: unknown) => {
        if (sessao === sessaoRef.current) {
          setCarga({ tipo: "erro", mensagem: mensagemDeErro(erro), formato: false });
        }
      });
    return () => acoes.current?.encerrarDocumento();
  }, [caminho, tentativa]);

  // Registro para a casca salvar antes de fechar a aba ou sair.
  useEffect(
    () =>
      registrarEditor(caminho, {
        salvarAgora: () => acoes.current?.salvarAgora(true) ?? Promise.resolve(true),
        situacao: () => estadoRef.current.situacao,
        focar: () => areaRef.current?.focus(),
        irPara: () => false,
      }),
    [caminho],
  );

  // Aba ativa: confere o disco já; aba inativa: salva já.
  useEffect(() => {
    if (ativo) void acoes.current?.conferirDisco();
    else void acoes.current?.salvarAgora(true);
  }, [ativo]);

  // Conferência da versão em disco, só com a aba ativa.
  useEffect(() => {
    if (!ativo) return;
    const id = window.setInterval(() => {
      void acoes.current?.conferirDisco();
    }, INTERVALO_DISCO_MS);
    return () => window.clearInterval(id);
  }, [ativo]);

  // Janela escondida: salva já.
  useEffect(() => {
    function aoMudarVisibilidade() {
      if (document.visibilityState === "hidden") void acoes.current?.salvarAgora(true);
    }
    document.addEventListener("visibilitychange", aoMudarVisibilidade);
    return () => document.removeEventListener("visibilitychange", aoMudarVisibilidade);
  }, []);

  // Mudança no cofre que toca este canvas: confere o disco imediatamente.
  useEffect(() => {
    let vivo = true;
    let parar: (() => void) | null = null;
    aoMudarCofre((m) => {
      if (!vivo) return;
      if (!m.tudo && !m.caminhos.includes(caminhoRef.current)) return;
      void acoes.current?.conferirDisco();
    })
      .then((p) => {
        if (vivo) parar = p;
        else p();
      })
      .catch(() => undefined);
    return () => {
      vivo = false;
      parar?.();
    };
  }, []);

  // Avisa a casca de cada mudança de situação.
  useEffect(() => {
    aoMudarSituacaoRef.current(caminho, situacao);
  }, [caminho, situacao]);

  // Desmonte: limpa o timer do aviso e para o gesto em curso.
  useEffect(
    () => () => {
      if (timerAvisoRef.current !== null) window.clearTimeout(timerAvisoRef.current);
      pararGestoRef.current?.();
    },
    [],
  );

  // Tamanho da área (aba oculta mede zero e não conta).
  useEffect(() => {
    const area = areaRef.current;
    if (!area) return;
    const observador = new ResizeObserver(() => {
      const largura = area.clientWidth;
      const altura = area.clientHeight;
      if (largura > 0 && altura > 0) setTamanho({ largura, altura });
    });
    observador.observe(area);
    return () => observador.disconnect();
  }, []);

  // Vista inicial, no primeiro leiaute com o canvas pronto.
  useEffect(() => {
    if (vista !== null || historico === null || tamanho === null) return;
    setVista(vistaInicial(historico.presente, tamanho));
  }, [vista, historico, tamanho]);

  // Roda: com Ctrl, zoom no ponteiro; sem Ctrl, move a vista. Ouvinte não passivo.
  // Dentro de campos de texto e da barra, a roda rola o próprio elemento.
  useEffect(() => {
    const area = areaRef.current;
    if (!area) return;
    const aoRolar = (e: WheelEvent) => {
      if (e.target instanceof Element && e.target.closest("textarea, .canvas-barra")) return;
      e.preventDefault();
      const escala = e.deltaMode === 1 ? PX_POR_LINHA : 1;
      if (e.ctrlKey) {
        const caixa = area.getBoundingClientRect();
        const px = e.clientX - caixa.left;
        const py = e.clientY - caixa.top;
        const fator = e.deltaY < 0 ? FATOR_RODA : 1 / FATOR_RODA;
        setVista((v) => (v === null ? v : aplicarZoom(v, fator, px, py)));
      } else {
        const dx = e.deltaX * escala;
        const dy = e.deltaY * escala;
        setVista((v) => (v === null ? v : { ...v, x: v.x - dx, y: v.y - dy }));
      }
    };
    area.addEventListener("wheel", aoRolar, { passive: false });
    return () => area.removeEventListener("wheel", aoRolar);
  }, []);

  /** Zoom pelos botões, no centro da área. */
  function zoomNoCentro(fator: number) {
    if (tamanho === null) return;
    setVista((v) => (v === null ? v : aplicarZoom(v, fator, tamanho.largura / 2, tamanho.altura / 2)));
  }

  function enquadrarTudo() {
    if (tamanho === null || historico === null) return;
    const limites = limitesDe(historico.presente.nos);
    setVista(
      limites !== null
        ? enquadrar(limites, tamanho.largura, tamanho.altura, MARGEM_ENQUADRAMENTO, MARGEM_INFERIOR_ENQUADRAMENTO)
        : { x: tamanho.largura / 2, y: tamanho.altura / 2, zoom: 1 },
    );
  }

  // ---- renderização ----

  const presente = carga.tipo === "pronto" && historico !== null ? historico.presente : null;
  /** Canvas desenhado: a prévia do arrasto, se houver, ou o presente do histórico. */
  const canvas = presente === null ? null : (previa ?? presente);

  // Nós e ligações só mudam com o canvas, a seleção ou a edição; mover a vista não os redesenha.
  // Abas inativas desmontam os nós para não manter centenas de elementos no DOM.
  const conteudo = useMemo(() => {
    if (!ativo || canvas === null) return null;
    const selecionados = new Set(selecao);
    const mapa = new Map<string, DadosNo>(canvas.nos.map((n) => [n.id, n]));
    const ligacoes = canvas.ligacoes.flatMap((l) => {
      const c = caminhoDaLigacao(l, mapa);
      return c === null ? [] : [{ l, c }];
    });
    const ordem = ordemDeDesenho(canvas.nos);
    const desenharNo = (no: DadosNo) => (
      <NoCanvas
        key={no.id}
        no={no}
        idDom={`${idCanvas}-no-${no.id}`}
        descricaoAcessivel={descreverNoAcessivel(no)}
        caminhoCanvas={caminho}
        aoAbrirNota={aoAbrirNota}
        aoAbrirArquivo={aoAbrirArquivo}
        selecionado={selecionados.has(no.id)}
        focado={noFocadoId === no.id}
        editando={edicao !== null && edicao.id === no.id}
        somenteLeitura={somenteLeitura}
        aoMudarRascunho={aoMudarRascunho}
        aoConfirmarEdicao={aoConfirmarEdicao}
      />
    );
    return (
      <>
        {/* Grupos atrás das ligações, para que as ligações dentro deles possam ser clicadas. */}
        {ordem.filter((n) => n.tipo === "group").map(desenharNo)}
        <svg className="canvas-ligacoes" width={1} height={1} aria-hidden>
          {ligacoes.map(({ l, c }) => (
            <g
              key={l.id}
              className={selecionados.has(l.id) ? "ligacao-selecionada" : undefined}
              style={estiloDeCor(l.cor)}
            >
              <path className="ligacao-linha" d={c.d} fill="none" strokeWidth={2} />
              {l.pontaPara === "arrow" && (
                <path className="ligacao-seta" d={caminhoDaSeta(c.fim, c.anguloFim)} />
              )}
              {l.pontaDe === "arrow" && (
                <path className="ligacao-seta" d={caminhoDaSeta(c.inicio, c.anguloInicio)} />
              )}
              <path
                className="ligacao-alvo"
                d={c.d}
                fill="none"
                stroke="transparent"
                strokeWidth={LARGURA_ALVO_LIGACAO}
                pointerEvents="stroke"
                data-ligacao={l.id}
              />
            </g>
          ))}
        </svg>
        {ordem.filter((n) => n.tipo !== "group").map(desenharNo)}
        {ligacoes.map(({ l, c }) => {
          const estilo = { ...estiloDeCor(l.cor), left: c.meio.x, top: c.meio.y };
          if (edicao !== null && edicao.id === l.id && !somenteLeitura) {
            return (
              <input
                key={`rotulo-${l.id}`}
                className="canvas-rotulo-ligacao canvas-edicao-rotulo"
                style={estilo}
                aria-label="Rótulo da ligação"
                defaultValue={l.rotulo ?? ""}
                autoFocus
                onChange={(e) => aoMudarRascunho(l.id, e.currentTarget.value)}
                onBlur={(e) => aoConfirmarEdicao(l.id, e.currentTarget.value, false)}
                onKeyDown={(e) => {
                  if (e.key !== "Escape" && e.key !== "Enter") return;
                  e.preventDefault();
                  e.stopPropagation();
                  aoConfirmarEdicao(l.id, e.currentTarget.value, true);
                }}
              />
            );
          }
          if (l.rotulo === null || l.rotulo === "") return null;
          return (
            <div
              key={`rotulo-${l.id}`}
              className={`canvas-rotulo-ligacao${selecionados.has(l.id) ? " ligacao-selecionada" : ""}`}
              style={estilo}
              data-ligacao={l.id}
            >
              {l.rotulo}
            </div>
          );
        })}
      </>
    );
  }, [
    ativo,
    canvas,
    selecao,
    noFocadoId,
    idCanvas,
    edicao,
    somenteLeitura,
    caminho,
    aoAbrirNota,
    aoAbrirArquivo,
    aoMudarRascunho,
    aoConfirmarEdicao,
  ]);

  // Sobreposição em px de tela: alças, pontos de conexão (fora da borda), seleção e ligação provisória.
  let sobreposicao = null;
  if (ativo && canvas !== null && vista !== null) {
    const mapa = new Map<string, DadosNo>(canvas.nos.map((n) => [n.id, n]));
    const unico = selecao.length === 1 ? mapa.get(selecao[0]) : undefined;
    const sob = noSobPonteiro !== null ? mapa.get(noSobPonteiro) : undefined;
    const nosComPontos: DadosNo[] = [];
    if (podeEditar && edicao === null) {
      if (gestoAtivo === "ligar") {
        if (sob !== undefined) nosComPontos.push(sob);
      } else if (gestoAtivo === null) {
        if (sob !== undefined) nosComPontos.push(sob);
        if (unico !== undefined && unico.id !== sob?.id) nosComPontos.push(unico);
      }
    }
    let moldura = null;
    if (podeEditar && unico !== undefined && edicao === null) {
      const p = canvasParaTela(vista, unico.x, unico.y);
      moldura = (
        <div
          className="canvas-moldura"
          style={{ left: p.x, top: p.y, width: unico.largura * vista.zoom, height: unico.altura * vista.zoom }}
        >
          {ALCAS.map((a) => (
            <div key={a} className={`alca-canvas alca-${a}`} data-alca={a} data-no={unico.id} aria-hidden />
          ))}
        </div>
      );
    }
    let caixaSelecao = null;
    if (retangulo !== null) {
      const a = canvasParaTela(vista, retangulo.x, retangulo.y);
      const b = canvasParaTela(vista, retangulo.x + retangulo.largura, retangulo.y + retangulo.altura);
      caixaSelecao = (
        <div
          className="canvas-selecao-retangulo"
          style={{
            left: Math.min(a.x, b.x),
            top: Math.min(a.y, b.y),
            width: Math.abs(b.x - a.x),
            height: Math.abs(b.y - a.y),
          }}
        />
      );
    }
    let linha = null;
    if (provisoria !== null) {
      const a = canvasParaTela(vista, provisoria.de.x, provisoria.de.y);
      const b = canvasParaTela(vista, provisoria.ate.x, provisoria.ate.y);
      linha = (
        <svg className="canvas-ligacao-provisoria-camada" aria-hidden>
          <line className="canvas-ligacao-provisoria" x1={a.x} y1={a.y} x2={b.x} y2={b.y} />
        </svg>
      );
    }
    sobreposicao = (
      <div className="canvas-sobreposicao">
        {moldura}
        {nosComPontos.map((alvoNo) =>
          LADOS.map((lado) => {
            const p = pontoDoLado(alvoNo, lado);
            const t = canvasParaTela(vista, p.x, p.y);
            const normal = NORMAL_LADO[lado];
            return (
              <div
                key={`${alvoNo.id}-${lado}`}
                className={`ponto-conexao ponto-conexao-${lado}`}
                data-no={alvoNo.id}
                data-lado={lado}
                title="Arraste para ligar"
                style={{
                  left: t.x + normal.x * DESLOCAMENTO_PONTO_PX,
                  top: t.y + normal.y * DESLOCAMENTO_PONTO_PX,
                }}
                aria-hidden
              >
                <Plus aria-hidden />
              </div>
            );
          }),
        )}
        {caixaSelecao}
        {linha}
      </div>
    );
  }

  // Estado da barra: só ids que ainda existem contam.
  const idsDeNos = new Set(presente?.nos.map((n) => n.id) ?? []);
  const idsDeLigacoes = new Set(presente?.ligacoes.map((l) => l.id) ?? []);
  const nosSelecionados = selecao.filter((id) => idsDeNos.has(id)).length;
  const temSelecao = nosSelecionados > 0 || selecao.some((id) => idsDeLigacoes.has(id));
  const noAtivoId = noFocadoId !== null && idsDeNos.has(noFocadoId) ? noFocadoId : null;
  const canvasVazio = carga.tipo === "pronto" && presente !== null && presente.nos.length === 0;

  const classeArea = [
    "tela-canvas",
    podeEditar ? "tela-canvas-editavel" : "",
    gestoAtivo !== null ? `tela-canvas-gesto-${gestoAtivo}` : "",
  ]
    .filter((c) => c !== "")
    .join(" ");

  return (
    <div className="canvas-pagina">
      <div className="canvas-banners">
        {aviso !== null && (
          <p className="banner-editor banner-editor-alerta" role="alert">
            <TriangleAlert aria-hidden />
            <span>{aviso}</span>
          </p>
        )}
        {somenteLeitura && (
          <div className="banner-editor" role="status">
            <Lock aria-hidden />
            <span>
              {doc.motivoSomenteLeitura ? `Somente leitura: ${doc.motivoSomenteLeitura}` : "Somente leitura."}
            </span>
          </div>
        )}
        {situacao === "conflito" && (
          <div className="banner-editor banner-editor-alerta" role="alert">
            <TriangleAlert aria-hidden />
            <span>O canvas foi alterado fora do app.</span>
            <button
              type="button"
              className="botao"
              title="Descarta as alterações locais e carrega a versão do disco"
              onClick={() => void recarregarDoDisco(false)}
            >
              Recarregar do disco
            </button>
            <button
              type="button"
              className="botao"
              title="Sobrescreve o arquivo do disco com a sua versão atual"
              onClick={() => void manterMinhaVersao()}
            >
              Manter a minha versão
            </button>
            <button
              type="button"
              className="botao"
              title="Salva a sua versão em um novo arquivo e recarrega este"
              onClick={() => void salvarComoCopia()}
            >
              Salvar como cópia
            </button>
          </div>
        )}
        {situacao === "apagada" && (
          <div className="banner-editor banner-editor-alerta" role="alert">
            <FileX aria-hidden />
            <span>O canvas foi apagado ou movido.</span>
            <button type="button" className="botao" onClick={() => void recriarCanvas()}>
              Recriar com o meu conteúdo
            </button>
          </div>
        )}
        {situacao === "erro" && (
          <div className="banner-editor banner-editor-alerta" role="alert">
            <TriangleAlert aria-hidden />
            <span>{estado.mensagem ?? "Não foi possível salvar o canvas."}</span>
            <button type="button" className="botao" onClick={() => void salvarAgora(false)}>
              Tentar de novo
            </button>
          </div>
        )}
      </div>

      <div
        ref={areaRef}
        className={classeArea}
        tabIndex={0}
        role="application"
        aria-label={`Canvas ${nomeDoCanvas(caminho)}`}
        aria-activedescendant={noAtivoId !== null ? idDoNoDom(noAtivoId) : undefined}
        onPointerDown={aoApertarPonteiro}
        onPointerMove={aoPassarPonteiro}
        onPointerLeave={() => setNoSobPonteiro(null)}
        onDoubleClick={aoDuploClique}
        onKeyDown={aoApertarTecla}
        onKeyUp={aoSoltarTecla}
        onBlur={() => {
          espacoRef.current = false;
        }}
      >
        <div className="canvas-leitor-oculto" aria-live="polite" aria-atomic="true">
          {anuncio}
        </div>

        {vista !== null && conteudo !== null && (
          <div
            className="canvas-camada"
            style={{ transform: `translate(${vista.x}px, ${vista.y}px) scale(${vista.zoom})` }}
          >
            {conteudo}
          </div>
        )}

        {sobreposicao}

        <div className="canvas-cabecalho">
          <LayoutDashboard aria-hidden />
          <span className="canvas-nome">{nomeDoCanvas(caminho)}</span>
          {somenteLeitura && <span className="legenda">Somente leitura</span>}
        </div>

        {carga.tipo === "carregando" && <p className="legenda canvas-aviso">Carregando o canvas...</p>}
        {carga.tipo === "erro" && (
          <div className="canvas-erro-painel" role="alert">
            <h2>Não foi possível abrir este canvas</h2>
            <p className="descricao">
              {carga.mensagem}{" "}
              {carga.formato
                ? "Nada foi alterado no disco. Abra como texto para corrigir ou tente de novo depois de salvar o arquivo."
                : "Verifique se o arquivo existe no cofre ou tente de novo."}
            </p>
            <div className="linha-botoes">
              <button type="button" className="botao botao-primario" onClick={aoAbrirComoTexto}>
                Abrir como texto
              </button>
              <button
                type="button"
                className="botao"
                onClick={() => {
                  setCarga({ tipo: "carregando" });
                  setTentativa((t) => t + 1);
                }}
              >
                Tentar de novo
              </button>
            </div>
          </div>
        )}

        {canvasVazio && (
          <div className="canvas-estado-vazio">
            <h2>Este canvas está vazio</h2>
            <p className="descricao">
              {podeEditar
                ? "Comece criando um cartão ou ligando uma nota do cofre."
                : "Este canvas ainda não tem cartões e está aberto somente para leitura."}
            </p>
            <ul>
              <li>
                <kbd>Duplo clique</kbd> no fundo cria um cartão
              </li>
              <li>
                <kbd>Arrastar</kbd> de um botão <kbd>+</kbd> liga dois cartões
              </li>
              <li>
                <kbd>Espaço</kbd> + arrastar move a vista
              </li>
              <li>
                <kbd>Tab</kbd> ou <kbd>Setas</kbd> percorre nós; <kbd>+</kbd> <kbd>-</kbd> <kbd>0</kbd> ajusta o zoom
              </li>
            </ul>
            {podeEditar && (
              <div className="linha-botoes">
                <button type="button" className="botao botao-primario" onClick={novoCartaoNoCentro}>
                  Novo cartão
                </button>
                <button
                  type="button"
                  className="botao"
                  onClick={() => setPedidoSeletorNota((n) => n + 1)}
                >
                  Adicionar nota do cofre
                </button>
              </div>
            )}
          </div>
        )}

        {mostrandoAjuda && (
          <div className="canvas-ajuda" role="dialog" aria-label="Atalhos e gestos do canvas">
            <div className="canvas-ajuda-topo">
              <strong>Atalhos e gestos</strong>
              <button type="button" className="botao" onClick={() => setMostrandoAjuda(false)}>
                Fechar
              </button>
            </div>
            <ul>
              <li>
                <kbd>Duplo clique</kbd> Novo cartão ou editar texto
              </li>
              <li>
                <kbd>Arrastar +</kbd> Ligar dois cartões
              </li>
              <li>
                <kbd>Espaço</kbd> + arrastar ou <kbd>Roda</kbd> Mover a vista
              </li>
              <li>
                <kbd>Ctrl</kbd> + roda, <kbd>+</kbd> / <kbd>-</kbd> Zoom
              </li>
              <li>
                <kbd>0</kbd> Enquadrar tudo · <kbd>1</kbd> Tamanho real (100%)
              </li>
              <li>
                <kbd>Tab</kbd> / <kbd>Setas</kbd> Percorrer nós · <kbd>Enter</kbd> Editar ou abrir
              </li>
              <li>
                <kbd>Shift</kbd> + <kbd>Setas</kbd> Mover seleção · <kbd>Delete</kbd> Excluir
              </li>
              <li>
                <kbd>Ctrl+Z</kbd> / <kbd>Ctrl+Y</kbd> Desfazer e refazer
              </li>
            </ul>
          </div>
        )}

        {carga.tipo === "pronto" && (
          <div className="canvas-controles" role="group" aria-label="Controles de visualização">
            <button
              type="button"
              aria-label="Aproximar"
              title="Aproximar (+)"
              onClick={() => zoomNoCentro(FATOR_BOTAO)}
            >
              <ZoomIn aria-hidden />
            </button>
            <span className="canvas-zoom" aria-label="Zoom atual">
              {vista !== null ? `${Math.round(vista.zoom * 100)}%` : ""}
            </span>
            <button
              type="button"
              aria-label="Afastar"
              title="Afastar (-)"
              onClick={() => zoomNoCentro(1 / FATOR_BOTAO)}
            >
              <ZoomOut aria-hidden />
            </button>
            <button
              type="button"
              aria-label="Enquadrar"
              title="Enquadrar tudo (0)"
              onClick={enquadrarTudo}
            >
              <Maximize aria-hidden />
            </button>
            <button
              type="button"
              aria-label="Tamanho real"
              title="Tamanho real (1)"
              onClick={() => {
                if (vista !== null) zoomNoCentro(1 / vista.zoom);
              }}
            >
              <Scan aria-hidden />
            </button>
            <button
              type="button"
              aria-label="Atalhos e gestos"
              title="Atalhos e gestos (?)"
              aria-expanded={mostrandoAjuda}
              onClick={() => setMostrandoAjuda((a) => !a)}
            >
              <CircleHelp aria-hidden />
            </button>
          </div>
        )}

        {podeEditar && historico !== null && (
          <BarraCanvas
            podeAgrupar={nosSelecionados >= 2}
            temSelecao={temSelecao}
            podeDesfazer={podeDesfazer(historico)}
            podeRefazer={podeRefazer(historico)}
            abrirSeletorNota={pedidoSeletorNota}
            aoNovoCartao={novoCartaoNoCentro}
            aoAdicionarNota={adicionarNota}
            aoAgrupar={agruparSelecao}
            aoDefinirCor={definirCorDaSelecao}
            aoExcluir={() => {
              excluirSelecao();
              focarArea();
            }}
            aoDesfazer={() => {
              desfazerPasso();
              focarArea();
            }}
            aoRefazer={() => {
              refazerPasso();
              focarArea();
            }}
          />
        )}
      </div>
    </div>
  );
}
