// Aba "Grafo": desenha as ligações do cofre num <canvas> com simulação de
// forças (d3-force). A simulação para sozinha quando esfria; o desenho só roda
// enquanto ela anda ou algo muda (arraste, zoom, mouse sobre um nó, opções).
import {
   useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
} from "react";
import { List, LocateFixed, Maximize2, ZoomIn, ZoomOut } from "lucide-react";
import {
  forceCenter,
  forceCollide,
  forceLink,
  forceManyBody,
  forceSimulation,
  forceX,
  forceY,
  type ForceLink,
  type ForceManyBody,
  type ForceX,
  type ForceY,
  type Simulation,
} from "d3-force";
import { mensagemDeErro } from "../api";
import { nomeDaNota } from "../casca/modulos";
import { aoMudarCofre, cofreGrafo, type OpcoesGrafo } from "./apiNavegacao";
import {
  ajustarAoConteudo,
  centralizarNoNo,
  construirAdjacencia,
  CORES_GRUPO,
  escolherRotulos,
  filtrarNosPorTexto,
  grupoDoNo,
  lerOpcoesGrafoSalvas,
  noEm,
  OPCOES_PADRAO_GRAFO,
  ordenarNosParaLista,
  paraMundo,
  prepararGrafo,
  proximoNoNaLista,
  raioDoNo,
  zoomEm,
  type ArestaSimulada,
  type CorGrupo,
  type NoSimulado,
  type OpcoesGrafoSalvas,
  type Transformacao,
} from "./grafo";
import { PainelFiltrosGrafo } from "./PainelFiltrosGrafo";

/** Chave do localStorage com as opções da tela. */
const CHAVE_OPCOES = "aie2.grafo.opcoes";
/** Atraso para recarregar depois de mudar as opções que vão ao backend. */
const ATRASO_OPCOES_MS = 300;
/** Atraso para recarregar depois de uma mudança no cofre. */
const ATRASO_COFRE_MS = 2000;
/** Deslocamento mínimo, em pixels, para o clique virar arraste. */
const LIMITE_ARRASTE_PX = 4;
/** Opacidade do que não é o nó sob o mouse nem seus vizinhos. */
const OPACIDADE_ESMAECIDO = 0.15;
/** Opacidade das arestas que tocam o nó sob o mouse. */
const OPACIDADE_ARESTA_LIGADA = 0.85;
/** Tamanho da fonte dos rótulos, em pixels da tela. */
const FONTE_ROTULO_PX = 12;
/** Escala a partir da qual as pontas de seta aparecem. */
const ESCALA_SETAS = 1;
/** Tamanho da ponta de seta, em pixels da tela. */
const TAMANHO_SETA_PX = 6;
/** Fração da força centrípeta (0 a 1 no controle) aplicada a forceX e forceY. */
const ESCALA_FORCA_CENTRO = 0.2;
/** Intensidade com que mudar uma força reaquece a simulação. */
const ALPHA_REAQUECER = 0.3;

/** Vizinhança vazia, compartilhada. */
const SEM_VIZINHOS: ReadonlySet<string> = new Set();

/** Lê as opções salvas; qualquer problema devolve o padrão. */
function lerOpcoes(): OpcoesGrafoSalvas {
  try {
    return lerOpcoesGrafoSalvas(localStorage.getItem(CHAVE_OPCOES));
  } catch {
    return OPCOES_PADRAO_GRAFO;
  }
}

/** Parâmetros das forças da simulação. */
interface Forcas {
  centro: number;
  repulsao: number;
  links: number;
  distancia: number;
}

function forcasDe(opcoes: OpcoesGrafoSalvas): Forcas {
  return {
    centro: opcoes.forcaCentro,
    repulsao: opcoes.forcaRepulsao,
    links: opcoes.forcaLinks,
    distancia: opcoes.distanciaLinks,
  };
}

/** Id de uma ponta de aresta, resolvida (nó) ou não (id). */
function idDaPonta(extremo: ArestaSimulada["source"]): string {
  return typeof extremo === "object" ? extremo.id : String(extremo);
}

/** Posição de uma ponta da aresta; null enquanto a simulação não a resolveu. */
function ponta(extremo: ArestaSimulada["source"]): NoSimulado | null {
  return typeof extremo === "object" ? extremo : null;
}

/**
 * Aplica os parâmetros às forças da simulação. A força dos links multiplica o
 * padrão do d3 (1 dividido pelo menor grau das duas pontas); 1 mantém o padrão.
 */
function aplicarForcas(
  sim: Simulation<NoSimulado, ArestaSimulada>,
  forcas: Forcas,
  adjacencia: ReadonlyMap<string, ReadonlySet<string>>,
): void {
  sim.force<ForceManyBody<NoSimulado>>("carga")?.strength(-forcas.repulsao);
  sim
    .force<ForceLink<NoSimulado, ArestaSimulada>>("ligacoes")
    ?.distance(forcas.distancia)
    .strength((aresta) => {
      const grauDe = adjacencia.get(idDaPonta(aresta.source))?.size ?? 1;
      const grauPara = adjacencia.get(idDaPonta(aresta.target))?.size ?? 1;
      return forcas.links / Math.max(1, Math.min(grauDe, grauPara));
    });
  sim.force<ForceX<NoSimulado>>("centroX")?.strength(forcas.centro * ESCALA_FORCA_CENTRO);
  sim.force<ForceY<NoSimulado>>("centroY")?.strength(forcas.centro * ESCALA_FORCA_CENTRO);
}

/** Cria a simulação de forças do grafo. */
function criarSimulacao(
  nos: NoSimulado[],
  arestas: ArestaSimulada[],
  forcas: Forcas,
  adjacencia: ReadonlyMap<string, ReadonlySet<string>>,
): Simulation<NoSimulado, ArestaSimulada> {
  const sim = forceSimulation<NoSimulado>(nos)
    .force("carga", forceManyBody<NoSimulado>())
    .force(
      "ligacoes",
      forceLink<NoSimulado, ArestaSimulada>(arestas).id((n) => n.id),
    )
    .force("centro", forceCenter<NoSimulado>(0, 0))
    .force("centroX", forceX<NoSimulado>(0))
    .force("centroY", forceY<NoSimulado>(0))
    .force(
      "colisao",
      forceCollide<NoSimulado>((n) => raioDoNo(n.grau) + 2),
    );
  aplicarForcas(sim, forcas, adjacencia);
  return sim;
}

/** Larguras de texto já medidas, por família de fonte. */
interface CacheMedidas {
  familia: string;
  mapa: Map<string, number>;
}

/** Dados de um quadro do desenho. */
interface Quadro {
  largura: number;
  altura: number;
  proporcao: number;
  t: Transformacao;
  /** Só os nós e as arestas visíveis (depois do filtro de texto). */
  nos: NoSimulado[];
  arestas: ArestaSimulada[];
  /** Id do nó sob o mouse ou null. */
  destaque: string | null;
  /** Nota aberta mais recentemente, para destacar com anel no mapa. */
  notaAberta: string | null;
  /** Vizinhos do nó sob o mouse (do mapa de adjacência; nada é calculado por quadro). */
  vizinhos: ReadonlySet<string>;
  corPorNo: ReadonlyMap<string, CorGrupo>;
  setas: boolean;
  limiteTexto: number;
  tamanhoNos: number;
  grossuraLinks: number;
  medidas: CacheMedidas;
}

/** Ponto na tela, relativo ao canto do canvas. */
interface Ponto {
  x: number;
  y: number;
}

/** O que o ponteiro está fazendo: arrastando um nó ou o fundo (ou só pressionado). */
type Arraste =
  | { tipo: "no"; no: NoSimulado; inicio: Ponto; moveu: boolean }
  | { tipo: "fundo"; inicio: Ponto; origem: Transformacao; moveu: boolean };

/** Acrescenta ao caminho a ponta de seta que chega ao nó de destino. */
function acrescentarSeta(caminho: Path2D, de: NoSimulado, para: NoSimulado, raioPara: number, tamanho: number): void {
  if (de.x === undefined || de.y === undefined || para.x === undefined || para.y === undefined) return;
  const dx = para.x - de.x;
  const dy = para.y - de.y;
  const distancia = Math.hypot(dx, dy);
  if (distancia < raioPara + tamanho) return;
  const ux = dx / distancia;
  const uy = dy / distancia;
  const pontaX = para.x - ux * raioPara;
  const pontaY = para.y - uy * raioPara;
  caminho.moveTo(pontaX, pontaY);
  caminho.lineTo(pontaX - ux * tamanho + uy * tamanho * 0.5, pontaY - uy * tamanho - ux * tamanho * 0.5);
  caminho.lineTo(pontaX - ux * tamanho - uy * tamanho * 0.5, pontaY - uy * tamanho + ux * tamanho * 0.5);
  caminho.closePath();
}

/** Desenha um quadro; as cores vêm das variáveis CSS do tema. */
function desenharQuadro(canvas: HTMLCanvasElement, q: Quadro): void {
  const ctx = canvas.getContext("2d");
  if (ctx === null || q.largura === 0 || q.altura === 0) return;
  const estilo = getComputedStyle(document.documentElement);
  const cor = (nome: string) => estilo.getPropertyValue(nome).trim();
  const corBorda = cor("--border");
  const corAcento = cor("--accent");
  const corTexto = cor("--text");
  const corMudo = cor("--text-muted");
  const corFundo = cor("--bg");
  const coresPorTipo: Record<NoSimulado["tipo"], string> = {
    nota: corMudo,
    anexo: cor("--info"),
    tag: cor("--success"),
    "nao-resolvido": cor("--warning"),
  };
  const coresDosGrupos = {} as Record<CorGrupo, string>;
  for (const nome of CORES_GRUPO) coresDosGrupos[nome] = cor(nome);
  const familia = cor("--font-sans") || "sans-serif";
  const { t, destaque } = q;
  const comDestaque = destaque !== null;
  const comSetas = q.setas && t.k >= ESCALA_SETAS;
  const tamanhoSeta = TAMANHO_SETA_PX / t.k;

  ctx.setTransform(q.proporcao, 0, 0, q.proporcao, 0, 0);
  ctx.clearRect(0, 0, q.largura, q.altura);
  ctx.save();
  ctx.translate(t.x, t.y);
  ctx.scale(t.k, t.k);

  // Arestas: as que tocam o nó sob o mouse num caminho à parte, em destaque.
  const linhasComuns = new Path2D();
  const linhasLigadas = new Path2D();
  const setasComuns = new Path2D();
  const setasLigadas = new Path2D();
  for (const aresta of q.arestas) {
    const de = ponta(aresta.source);
    const para = ponta(aresta.target);
    if (de === null || para === null) continue;
    if (de.x === undefined || de.y === undefined || para.x === undefined || para.y === undefined) continue;
    const ligada = comDestaque && (aresta.de === destaque || aresta.para === destaque);
    const linhas = ligada ? linhasLigadas : linhasComuns;
    linhas.moveTo(de.x, de.y);
    linhas.lineTo(para.x, para.y);
    if (comSetas) {
      acrescentarSeta(ligada ? setasLigadas : setasComuns, de, para, raioDoNo(para.grau, q.tamanhoNos), tamanhoSeta);
    }
  }
  ctx.lineWidth = q.grossuraLinks / t.k;
  ctx.globalAlpha = comDestaque ? OPACIDADE_ESMAECIDO : 0.4;
  ctx.strokeStyle = corMudo || corBorda;
  ctx.stroke(linhasComuns);
  ctx.fillStyle = corMudo;
  ctx.fill(setasComuns);
  if (comDestaque) {
    ctx.globalAlpha = OPACIDADE_ARESTA_LIGADA;
    ctx.lineWidth = (q.grossuraLinks * 1.5) / t.k;
    ctx.strokeStyle = corAcento;
    ctx.stroke(linhasLigadas);
    ctx.fillStyle = corAcento;
    ctx.fill(setasLigadas);
  }

  // Nós: primeiro os esmaecidos, depois o nó sob o mouse e os vizinhos por cima.
  for (const passo of [0, 1]) {
    if (passo === 1 && !comDestaque) break;
    for (const no of q.nos) {
      if (no.x === undefined || no.y === undefined) continue;
      const emDestaque = comDestaque && (no.id === destaque || q.vizinhos.has(no.id));
      if (emDestaque !== (passo === 1)) continue;
      const grupo = q.corPorNo.get(no.id);
      const raio = raioDoNo(no.grau, q.tamanhoNos);
      ctx.globalAlpha = comDestaque && !emDestaque ? OPACIDADE_ESMAECIDO : 1;
      ctx.fillStyle = emDestaque ? corAcento : grupo !== undefined ? coresDosGrupos[grupo] : coresPorTipo[no.tipo];
      ctx.beginPath();
      ctx.arc(no.x, no.y, raio, 0, Math.PI * 2);
      ctx.fill();
      if (q.notaAberta !== null && no.id === q.notaAberta) {
        ctx.strokeStyle = corAcento;
        ctx.lineWidth = 2 / t.k;
        ctx.beginPath();
        ctx.arc(no.x, no.y, raio + 3 / t.k, 0, Math.PI * 2);
        ctx.stroke();
      }
    }
  }
  ctx.restore();

  // Rótulos, em pixels da tela: contorno na cor do fundo e depois o texto.
  ctx.globalAlpha = 1;
  ctx.font = `${FONTE_ROTULO_PX}px ${familia}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  if (q.medidas.familia !== familia) {
    q.medidas.mapa.clear();
    q.medidas.familia = familia;
  }
  const medir = (texto: string) => {
    let largura = q.medidas.mapa.get(texto);
    if (largura === undefined) {
      largura = ctx.measureText(texto).width;
      q.medidas.mapa.set(texto, largura);
    }
    return largura;
  };
  const rotulos = escolherRotulos({
    nos: q.nos,
    t,
    largura: q.largura,
    altura: q.altura,
    limiteVisibilidade: q.limiteTexto,
    hover: destaque,
    vizinhos: q.vizinhos,
    tamanhoNos: q.tamanhoNos,
    fontePx: FONTE_ROTULO_PX,
    medir,
  });
  ctx.lineJoin = "round";
  ctx.lineWidth = 3;
  ctx.strokeStyle = corFundo;
  ctx.fillStyle = corTexto;
  for (const rotulo of rotulos) {
    ctx.strokeText(rotulo.texto, rotulo.x, rotulo.y);
    ctx.fillText(rotulo.texto, rotulo.x, rotulo.y);
  }
}

/** Tela do grafo do cofre. */
export function TelaGrafo({
  ativo,
  ultimaNota,
  aoAbrirNota,
  aoAbrirArquivo,
}: {
  /** Verdadeiro quando a aba do grafo é a aba ativa. */
  ativo: boolean;
  /** Nota aberta mais recentemente; centro do grafo local. */
  ultimaNota: string | null;
  aoAbrirNota: (caminho: string) => void;
  aoAbrirArquivo: (caminho: string) => void;
}) {
  const [opcoes, setOpcoes] = useState<OpcoesGrafoSalvas>(lerOpcoes);
  const [carregando, setCarregando] = useState(true);
  const [erro, setErro] = useState<string | null>(null);
  const [truncado, setTruncado] = useState(false);
  // Contagem do que está visível (depois do filtro de texto).
  const [contagem, setContagem] = useState({ nos: 0, notas: 0, ligacoes: 0 });
  // Lista navegável por teclado (alternativa acessível ao canvas).
  const [listaAberta, setListaAberta] = useState(false);
  const [nosOrdenados, setNosOrdenados] = useState<NoSimulado[]>([]);
  const [noSelecionadoId, setNoSelecionadoId] = useState<string | null>(null);
  const ultimaNotaRef = useRef<string | null>(ultimaNota);
  ultimaNotaRef.current = ultimaNota;

  const areaRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const simRef = useRef<Simulation<NoSimulado, ArestaSimulada> | null>(null);
  // Tudo o que veio do backend e o que sobrou do filtro de texto.
  const nosRef = useRef<NoSimulado[]>([]);
  const arestasRef = useRef<ArestaSimulada[]>([]);
  const nosVisiveisRef = useRef<NoSimulado[]>([]);
  const arestasVisiveisRef = useRef<ArestaSimulada[]>([]);
  // Mapa de adjacência, construído uma vez por grafo carregado.
  const adjacenciaRef = useRef<Map<string, Set<string>>>(new Map());
  const corPorNoRef = useRef<ReadonlyMap<string, CorGrupo>>(new Map());
  const cacheMedidasRef = useRef<CacheMedidas>({ familia: "", mapa: new Map() });
  const opcoesRef = useRef(opcoes);
  const transfRef = useRef<Transformacao>({ x: 0, y: 0, k: 1 });
  const tamanhoRef = useRef({ largura: 0, altura: 0, proporcao: 1 });
  const destaqueRef = useRef<string | null>(null);
  const vizinhosRef = useRef<ReadonlySet<string>>(SEM_VIZINHOS);
  const arrasteRef = useRef<Arraste | null>(null);
  // Último ponto do mouse e o pedido de acerto pendente (um por quadro).
  const ponteiroRef = useRef<Ponto | null>(null);
  const acertoRef = useRef<number | null>(null);
  const quadroRef = useRef<number | null>(null);
  const pedidoRef = useRef(0);
  const vivoRef = useRef(false);
  const ativoRef = useRef(ativo);
  // Já enquadrou o conteúdo depois que a simulação esfriou pela primeira vez.
  const ajustadoRef = useRef(false);
  // Houve mudança no cofre com a aba inativa: recarrega ao voltar.
  const desatualizadoRef = useRef(false);
  const jaCarregouRef = useRef(false);

  const centro = opcoes.local && ultimaNota !== null ? ultimaNota : null;
  const opcoesApi = useMemo<OpcoesGrafo>(
    () => ({
      incluir_anexos: opcoes.anexos,
      incluir_tags: opcoes.tags,
      incluir_orfas: opcoes.orfas,
      incluir_nao_resolvidos: !opcoes.apenasExistentes,
      filtro_caminho: null,
      centro,
      profundidade: opcoes.profundidade,
    }),
    [opcoes.anexos, opcoes.tags, opcoes.orfas, opcoes.apenasExistentes, centro, opcoes.profundidade],
  );
  const opcoesApiRef = useRef(opcoesApi);

  /** Pede um desenho no próximo quadro; vários pedidos viram um só. */
  const agendar = useCallback(() => {
    if (quadroRef.current !== null) return;
    quadroRef.current = requestAnimationFrame(() => {
      quadroRef.current = null;
      const canvas = canvasRef.current;
      if (canvas === null) return;
      const o = opcoesRef.current;
      desenharQuadro(canvas, {
        ...tamanhoRef.current,
        t: transfRef.current,
        nos: nosVisiveisRef.current,
        arestas: arestasVisiveisRef.current,
        destaque: destaqueRef.current,
        notaAberta: ultimaNotaRef.current,
        vizinhos: vizinhosRef.current,
        corPorNo: corPorNoRef.current,
        setas: o.setas,
        limiteTexto: o.limiteTexto,
        tamanhoNos: o.tamanhoNos,
        grossuraLinks: o.grossuraLinks,
        medidas: cacheMedidasRef.current,
      });
    });
  }, []);

  /** Refaz os nós e as arestas visíveis a partir da busca (só no cliente). */
  const recalcularVisiveis = useCallback(
    (busca: string) => {
      const nos = nosRef.current;
      const arestas = arestasRef.current;
      const casados = filtrarNosPorTexto(nos, busca);
      const visiveis = casados === null ? nos : nos.filter((n) => casados.has(n.id));
      nosVisiveisRef.current = visiveis;
      arestasVisiveisRef.current =
        casados === null ? arestas : arestas.filter((a) => casados.has(a.de) && casados.has(a.para));
      const ordenados = ordenarNosParaLista(visiveis);
      setNosOrdenados(ordenados);
      setNoSelecionadoId((atual) => (atual !== null && visiveis.some((n) => n.id === atual) ? atual : null));
      setContagem({
        nos: visiveis.length,
        notas: visiveis.reduce((total, n) => (n.tipo === "nota" ? total + 1 : total), 0),
        ligacoes: arestasVisiveisRef.current.length,
      });
      agendar();
    },
    [agendar],
  );

  /** Refaz a cor de grupo de cada nó (o primeiro grupo que casa). */
  const recalcularGrupos = useCallback(
    (grupos: OpcoesGrafoSalvas["grupos"]) => {
      const cores = new Map<string, CorGrupo>();
      if (grupos.length > 0) {
        for (const no of nosRef.current) {
          const grupo = grupoDoNo(no, grupos);
          if (grupo !== null) cores.set(no.id, grupo.cor);
        }
      }
      corPorNoRef.current = cores;
      agendar();
    },
    [agendar],
  );

  /** Enquadra o conteúdo se isso ainda não foi feito e a área já tem tamanho. */
  const enquadrarSePreciso = useCallback(() => {
    if (ajustadoRef.current) return;
    const { largura, altura } = tamanhoRef.current;
    if (largura === 0 || altura === 0) return;
    transfRef.current = ajustarAoConteudo(nosVisiveisRef.current, largura, altura);
    ajustadoRef.current = true;
  }, []);

  /** A simulação esfriou: enquadra na primeira vez e redesenha. */
  const aoEsfriar = useCallback(() => {
    enquadrarSePreciso();
    agendar();
  }, [enquadrarSePreciso, agendar]);

  /**
   * Carrega o grafo e reinicia a simulação. Numa recarga (mudança no cofre) os
   * nós que já existiam mantêm a posição e a vista não muda.
   */
  const carregar = useCallback(
    (o: OpcoesGrafo, recarga: boolean) => {
      const meu = ++pedidoRef.current;
      setCarregando(true);
      cofreGrafo(o)
        .then((grafo) => {
          if (!vivoRef.current || meu !== pedidoRef.current) return;
          const anteriores = new Map(nosRef.current.map((n) => [n.id, n]));
          const { nos, arestas } = prepararGrafo(grafo);
          let preservados = 0;
          if (recarga) {
            for (const no of nos) {
              const antigo = anteriores.get(no.id);
              if (antigo?.x !== undefined && antigo.y !== undefined) {
                no.x = antigo.x;
                no.y = antigo.y;
                preservados += 1;
              }
            }
          } else {
            ajustadoRef.current = false;
            const { largura, altura } = tamanhoRef.current;
            transfRef.current = { x: largura / 2, y: altura / 2, k: 1 };
          }
          simRef.current?.stop();
          // O mapa de adjacência é feito uma vez aqui; o hover só consulta.
          const adjacencia = construirAdjacencia(arestas);
          const sim = criarSimulacao(nos, arestas, forcasDe(opcoesRef.current), adjacencia)
            .on("tick", agendar)
            .on("end", aoEsfriar);
          if (preservados > 0) sim.alpha(ALPHA_REAQUECER);
          if (!ativoRef.current) sim.stop();
          simRef.current = sim;
          nosRef.current = nos;
          arestasRef.current = arestas;
          adjacenciaRef.current = adjacencia;
          destaqueRef.current = null;
          vizinhosRef.current = SEM_VIZINHOS;
          arrasteRef.current = null;
          recalcularVisiveis(opcoesRef.current.busca);
          recalcularGrupos(opcoesRef.current.grupos);
          setTruncado(grafo.truncado);
          setErro(null);
          setCarregando(false);
          agendar();
        })
        .catch((e: unknown) => {
          if (!vivoRef.current || meu !== pedidoRef.current) return;
          setErro(mensagemDeErro(e));
          setCarregando(false);
        });
    },
    [agendar, aoEsfriar, recalcularVisiveis, recalcularGrupos],
  );

  // Guarda as opções a cada mudança e as deixa à mão dos tratadores (refs).
  useEffect(() => {
    opcoesRef.current = opcoes;
    try {
      localStorage.setItem(CHAVE_OPCOES, JSON.stringify(opcoes));
    } catch {
      // Sem armazenamento: segue só em memória.
    }
  }, [opcoes]);

  // Busca e grupos valem só no cliente: refazem o que é visível sem recarregar.
  useEffect(() => {
    recalcularVisiveis(opcoes.busca);
  }, [opcoes.busca, recalcularVisiveis]);
  useEffect(() => {
    recalcularGrupos(opcoes.grupos);
  }, [opcoes.grupos, recalcularGrupos]);

  // Opções de tela: só pedem um novo desenho.
  useEffect(() => {
    agendar();
  }, [opcoes.setas, opcoes.limiteTexto, opcoes.tamanhoNos, opcoes.grossuraLinks, agendar]);

  // Forças: reaquece a simulação sem recarregar o grafo nem reenquadrar a vista.
  useEffect(() => {
    const sim = simRef.current;
    if (sim === null) return;
    aplicarForcas(
      sim,
      { centro: opcoes.forcaCentro, repulsao: opcoes.forcaRepulsao, links: opcoes.forcaLinks, distancia: opcoes.distanciaLinks },
      adjacenciaRef.current,
    );
    if (ativoRef.current) sim.alpha(ALPHA_REAQUECER).restart();
  }, [opcoes.forcaCentro, opcoes.forcaRepulsao, opcoes.forcaLinks, opcoes.distanciaLinks]);

  // Vida do componente: ao desmontar, para a simulação e cancela os quadros pendentes.
  useEffect(() => {
    vivoRef.current = true;
    return () => {
      vivoRef.current = false;
      pedidoRef.current += 1;
      simRef.current?.stop();
      if (quadroRef.current !== null) cancelAnimationFrame(quadroRef.current);
      quadroRef.current = null;
      if (acertoRef.current !== null) cancelAnimationFrame(acertoRef.current);
      acertoRef.current = null;
    };
  }, []);

  // Aba inativa: para a simulação. Ativa de novo: recarrega se o cofre mudou
  // nesse meio tempo ou retoma a simulação se ainda não tinha esfriado.
  useEffect(() => {
    ativoRef.current = ativo;
    const sim = simRef.current;
    if (!ativo) {
      sim?.stop();
      return;
    }
    if (desatualizadoRef.current) {
      desatualizadoRef.current = false;
      carregar(opcoesApiRef.current, true);
      return;
    }
    if (sim !== null && sim.alpha() >= sim.alphaMin()) sim.restart();
    agendar();
  }, [ativo, carregar, agendar]);

  // Carrega ao montar (na hora) e ao mudar as opções do backend (com atraso).
  useEffect(() => {
    opcoesApiRef.current = opcoesApi;
    if (!jaCarregouRef.current) {
      jaCarregouRef.current = true;
      carregar(opcoesApi, false);
      return;
    }
    const timer = window.setTimeout(() => carregar(opcoesApi, false), ATRASO_OPCOES_MS);
    return () => window.clearTimeout(timer);
  }, [opcoesApi, carregar]);

  // Recarrega depois de mudanças no cofre, com atraso e só com a aba ativa.
  useEffect(() => {
    let vivo = true;
    let timer: number | null = null;
    let parar: (() => void) | null = null;
    aoMudarCofre(() => {
      if (!vivo) return;
      if (timer !== null) window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        timer = null;
        if (!ativoRef.current) {
          desatualizadoRef.current = true;
          return;
        }
        carregar(opcoesApiRef.current, true);
      }, ATRASO_COFRE_MS);
    })
      .then((p) => {
        if (vivo) {
          parar = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);
    return () => {
      vivo = false;
      if (timer !== null) window.clearTimeout(timer);
      parar?.();
    };
  }, [carregar]);

  // Acompanha o tamanho da área e ajusta o canvas ao devicePixelRatio.
  useEffect(() => {
    const area = areaRef.current;
    const canvas = canvasRef.current;
    if (area === null || canvas === null) return;
    const observador = new ResizeObserver((entradas) => {
      const medida = entradas[entradas.length - 1]?.contentRect;
      if (medida === undefined || medida.width === 0 || medida.height === 0) return;
      const proporcao = window.devicePixelRatio || 1;
      const primeira = tamanhoRef.current.largura === 0;
      tamanhoRef.current = { largura: medida.width, altura: medida.height, proporcao };
      canvas.width = Math.max(1, Math.round(medida.width * proporcao));
      canvas.height = Math.max(1, Math.round(medida.height * proporcao));
      if (primeira && !ajustadoRef.current) {
        transfRef.current = { x: medida.width / 2, y: medida.height / 2, k: 1 };
      }
      const sim = simRef.current;
      if (sim !== null && sim.alpha() < sim.alphaMin()) enquadrarSePreciso();
      agendar();
    });
    observador.observe(area);
    return () => observador.disconnect();
  }, [agendar, enquadrarSePreciso]);

  // Roda do mouse: aproxima ou afasta em torno do ponteiro. O ouvinte não é
  // passivo para poder impedir a rolagem da página.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas === null) return;
    function aoRolar(evento: WheelEvent) {
      evento.preventDefault();
      if (canvas === null) return;
      const caixa = canvas.getBoundingClientRect();
      const passo = evento.deltaMode === 1 ? evento.deltaY * 16 : evento.deltaY;
      const fator = Math.exp(-passo * 0.0015);
      transfRef.current = zoomEm(
        transfRef.current,
        { x: evento.clientX - caixa.left, y: evento.clientY - caixa.top },
        fator,
      );
      agendar();
    }
    canvas.addEventListener("wheel", aoRolar, { passive: false });
    return () => canvas.removeEventListener("wheel", aoRolar);
  }, [agendar]);

  /** Ponto do evento relativo ao canto do canvas. */
  function pontoDoEvento(evento: PointerEvent<HTMLCanvasElement>): Ponto {
    const caixa = evento.currentTarget.getBoundingClientRect();
    return { x: evento.clientX - caixa.left, y: evento.clientY - caixa.top };
  }

  /** Nó visível sob um ponto da tela. */
  function noSob(ponto: Ponto): NoSimulado | null {
    return noEm(nosVisiveisRef.current, ponto, transfRef.current, opcoesRef.current.tamanhoNos);
  }

  /**
   * Muda o nó em destaque (sob o mouse), com os vizinhos tirados do mapa de
   * adjacência (O(1)), e redesenha só quando o nó muda.
   */
  function destacar(no: NoSimulado | null) {
    const id = no === null ? null : no.id;
    if (id === destaqueRef.current) return;
    destaqueRef.current = id;
    vizinhosRef.current = id === null ? SEM_VIZINHOS : (adjacenciaRef.current.get(id) ?? SEM_VIZINHOS);
    if (canvasRef.current !== null) canvasRef.current.style.cursor = id === null ? "" : "pointer";
    agendar();
  }

  function aoPressionar(evento: PointerEvent<HTMLCanvasElement>) {
    if (evento.button !== 0) return;
    const ponto = pontoDoEvento(evento);
    evento.currentTarget.setPointerCapture(evento.pointerId);
    const no = noSob(ponto);
    arrasteRef.current = no
      ? { tipo: "no", no, inicio: ponto, moveu: false }
      : { tipo: "fundo", inicio: ponto, origem: transfRef.current, moveu: false };
  }

  function aoMover(evento: PointerEvent<HTMLCanvasElement>) {
    const ponto = pontoDoEvento(evento);
    const arraste = arrasteRef.current;
    if (arraste === null) {
      // O acerto do nó sob o mouse roda no máximo uma vez por quadro.
      ponteiroRef.current = ponto;
      if (acertoRef.current === null) {
        acertoRef.current = requestAnimationFrame(() => {
          acertoRef.current = null;
          const ultimo = ponteiroRef.current;
          if (ultimo !== null && arrasteRef.current === null) destacar(noSob(ultimo));
        });
      }
      return;
    }
    const dx = ponto.x - arraste.inicio.x;
    const dy = ponto.y - arraste.inicio.y;
    if (!arraste.moveu) {
      if (Math.hypot(dx, dy) < LIMITE_ARRASTE_PX) return;
      arraste.moveu = true;
      if (arraste.tipo === "no") {
        // Aquece a simulação enquanto o nó é arrastado.
        if (ativoRef.current) simRef.current?.alphaTarget(0.3).restart();
      } else if (canvasRef.current !== null) {
        canvasRef.current.style.cursor = "grabbing";
      }
    }
    if (arraste.tipo === "no") {
      const mundo = paraMundo(ponto, transfRef.current);
      arraste.no.fx = mundo.x;
      arraste.no.fy = mundo.y;
      destacar(arraste.no);
    } else {
      transfRef.current = { ...arraste.origem, x: arraste.origem.x + dx, y: arraste.origem.y + dy };
    }
    agendar();
  }

  function aoSoltar(evento: PointerEvent<HTMLCanvasElement>) {
    const arraste = arrasteRef.current;
    arrasteRef.current = null;
    if (evento.currentTarget.hasPointerCapture(evento.pointerId)) {
      evento.currentTarget.releasePointerCapture(evento.pointerId);
    }
    if (arraste === null) return;
    if (arraste.tipo === "fundo") {
      if (canvasRef.current !== null) canvasRef.current.style.cursor = "";
      return;
    }
    // Solta o nó fixado durante o arraste.
    arraste.no.fx = null;
    arraste.no.fy = null;
    if (arraste.moveu) {
      simRef.current?.alphaTarget(0);
      return;
    }
    if (arraste.no.tipo === "nota") aoAbrirNota(arraste.no.id);
    else if (arraste.no.tipo === "anexo") aoAbrirArquivo(arraste.no.id);
  }

  function aoSairDoCanvas() {
    ponteiroRef.current = null;
    if (acertoRef.current !== null) {
      cancelAnimationFrame(acertoRef.current);
      acertoRef.current = null;
    }
    if (arrasteRef.current === null) destacar(null);
  }

  /** Reinicia a simulação a partir do centro, com energia máxima, para o grafo "crescer". */
  const animar = useCallback(() => {
    const sim = simRef.current;
    if (sim === null) return;
    for (const no of nosRef.current) {
      delete no.x;
      delete no.y;
      delete no.vx;
      delete no.vy;
      no.fx = null;
      no.fy = null;
    }
    // Reatribuir os nós faz o d3 recolocá-los perto do centro.
    sim.nodes(nosRef.current);
    ajustadoRef.current = false;
    const { largura, altura } = tamanhoRef.current;
    transfRef.current = { x: largura / 2, y: altura / 2, k: 1 };
    if (ativoRef.current) sim.alpha(1).restart();
    agendar();
  }, [agendar]);

  const mudar = useCallback((parcial: Partial<OpcoesGrafoSalvas>) => {
    setOpcoes((o) => ({ ...o, ...parcial }));
  }, []);

  const restaurar = useCallback(() => setOpcoes(OPCOES_PADRAO_GRAFO), []);

  /** Aplica zoom em torno do centro da tela. */
  const aplicarZoomCentro = useCallback(
    (fator: number) => {
      const { largura, altura } = tamanhoRef.current;
      if (largura === 0 || altura === 0) return;
      transfRef.current = zoomEm(transfRef.current, { x: largura / 2, y: altura / 2 }, fator);
      agendar();
    },
    [agendar],
  );

  /** Enquadra todos os nós visíveis na área do grafo. */
  const enquadrarTudo = useCallback(() => {
    const { largura, altura } = tamanhoRef.current;
    if (largura === 0 || altura === 0) return;
    transfRef.current = ajustarAoConteudo(nosVisiveisRef.current, largura, altura);
    ajustadoRef.current = true;
    agendar();
  }, [agendar]);

  /** Seleciona, destaca e centraliza um nó no mapa. */
  const selecionarECentralizarNo = useCallback(
    (no: NoSimulado | null) => {
      if (no === null) return;
      setNoSelecionadoId(no.id);
      destaqueRef.current = no.id;
      vizinhosRef.current = adjacenciaRef.current.get(no.id) ?? SEM_VIZINHOS;
      const { largura, altura } = tamanhoRef.current;
      if (largura > 0 && altura > 0 && no.x !== undefined && no.y !== undefined) {
        transfRef.current = centralizarNoNo(no, largura, altura, transfRef.current.k);
      }
      agendar();
    },
    [agendar],
  );

  /** Centraliza a vista na nota aberta mais recentemente, se estiver no grafo. */
  const centralizarNaNotaAberta = useCallback(() => {
    if (ultimaNota === null) return;
    const alvo = nosVisiveisRef.current.find((n) => n.id === ultimaNota) ?? null;
    selecionarECentralizarNo(alvo);
  }, [ultimaNota, selecionarECentralizarNo]);

  /** Abre a nota ou anexo de um nó. */
  const abrirNo = useCallback(
    (no: NoSimulado | null | undefined) => {
      if (!no) return;
      if (no.tipo === "nota") aoAbrirNota(no.id);
      else if (no.tipo === "anexo") aoAbrirArquivo(no.id);
    },
    [aoAbrirNota, aoAbrirArquivo],
  );

  function aoTeclarNavegacao(evento: KeyboardEvent<HTMLElement>) {
    if (evento.ctrlKey || evento.altKey || evento.metaKey) return;
    if (evento.key === "+" || evento.key === "=") {
      evento.preventDefault();
      aplicarZoomCentro(1.25);
      return;
    }
    if (evento.key === "-" || evento.key === "_") {
      evento.preventDefault();
      aplicarZoomCentro(0.8);
      return;
    }
    if (evento.key === "0") {
      evento.preventDefault();
      enquadrarTudo();
      return;
    }
    if (
      evento.key === "ArrowDown" ||
      evento.key === "ArrowUp" ||
      evento.key === "ArrowRight" ||
      evento.key === "ArrowLeft" ||
      evento.key === "Home" ||
      evento.key === "End"
    ) {
      const proximo = proximoNoNaLista(nosOrdenados, noSelecionadoId, evento.key);
      if (proximo !== null) {
        evento.preventDefault();
        selecionarECentralizarNo(proximo);
      }
      return;
    }
    if (evento.key === "Enter" && noSelecionadoId !== null) {
      const atual = nosOrdenados.find((n) => n.id === noSelecionadoId);
      if (atual && (atual.tipo === "nota" || atual.tipo === "anexo")) {
        evento.preventDefault();
        abrirNo(atual);
      }
    }
  }

  const noSelecionado = useMemo(
    () => (noSelecionadoId === null ? null : (nosOrdenados.find((n) => n.id === noSelecionadoId) ?? null)),
    [nosOrdenados, noSelecionadoId],
  );

  return (
    <div className="tela-grafo">
      <div className="grafo-area" ref={areaRef}>
        <canvas
          ref={canvasRef}
          tabIndex={0}
          aria-label="Grafo do cofre. Use as setas para percorrer os nós, Enter para abrir a nota selecionada, + e - para zoom e 0 para enquadrar."
          onKeyDown={aoTeclarNavegacao}
          onPointerDown={aoPressionar}
          onPointerMove={aoMover}
          onPointerUp={aoSoltar}
          onPointerCancel={aoSoltar}
          onPointerLeave={aoSairDoCanvas}
        />
        <PainelFiltrosGrafo
          opcoes={opcoes}
          aoMudar={mudar}
          aoRestaurar={restaurar}
          aoAnimar={animar}
          ultimaNota={ultimaNota}
          nomeDaUltimaNota={ultimaNota === null ? null : nomeDaNota(ultimaNota)}
        />
        <div className="grafo-controles" role="toolbar" aria-label="Controles do mapa">
          <button
            type="button"
            className="grafo-controle-botao"
            aria-label="Aproximar o mapa (+)"
            title="Aproximar (+)"
            onClick={() => aplicarZoomCentro(1.25)}
          >
            <ZoomIn aria-hidden />
          </button>
          <button
            type="button"
            className="grafo-controle-botao"
            aria-label="Afastar o mapa (-)"
            title="Afastar (-)"
            onClick={() => aplicarZoomCentro(0.8)}
          >
            <ZoomOut aria-hidden />
          </button>
          <button
            type="button"
            className="grafo-controle-botao"
            aria-label="Enquadrar todos os nós (0)"
            title="Enquadrar todos os nós (0)"
            onClick={enquadrarTudo}
          >
            <Maximize2 aria-hidden />
          </button>
          {ultimaNota !== null && (
            <button
              type="button"
              className="grafo-controle-botao"
              aria-label={`Centralizar em ${nomeDaNota(ultimaNota)}`}
              title={`Centralizar em ${nomeDaNota(ultimaNota)}`}
              onClick={centralizarNaNotaAberta}
            >
              <LocateFixed aria-hidden />
            </button>
          )}
          <button
            type="button"
            className={listaAberta ? "grafo-controle-botao grafo-controle-botao-ativo" : "grafo-controle-botao"}
            aria-expanded={listaAberta}
            aria-label={listaAberta ? "Ocultar lista de nós" : "Mostrar lista de nós navegável por teclado"}
            title={listaAberta ? "Ocultar lista de nós" : "Lista de nós (acessível por teclado)"}
            onClick={() => setListaAberta((v) => !v)}
          >
            <List aria-hidden />
          </button>
        </div>
        {listaAberta && (
          <div className="grafo-lista-painel" role="region" aria-label="Lista de nós do grafo">
            <div className="grafo-lista-topo">
              <h3>Nós no grafo ({nosOrdenados.length})</h3>
              <span className="legenda">Setas navegam, Enter abre</span>
            </div>
            {nosOrdenados.length === 0 ? (
              <p className="legenda">Nenhum nó visível.</p>
            ) : (
              <ul
                className="grafo-lista-nos"
                role="listbox"
                tabIndex={0}
                aria-label="Nós visíveis no grafo"
                aria-activedescendant={
                  noSelecionado !== null ? `grafo-no-${encodeURIComponent(noSelecionado.id)}` : undefined
                }
                onKeyDown={aoTeclarNavegacao}
              >
                {nosOrdenados.map((no) => {
                  const selecionado = no.id === noSelecionadoId;
                  return (
                    <li
                      key={no.id}
                      id={`grafo-no-${encodeURIComponent(no.id)}`}
                      role="option"
                      aria-selected={selecionado}
                      className={selecionado ? "grafo-item-no grafo-item-no-selecionado" : "grafo-item-no"}
                      onClick={() => selecionarECentralizarNo(no)}
                      onDoubleClick={() => abrirNo(no)}
                    >
                      <span className="grafo-item-rotulo" title={no.id}>
                        {no.rotulo}
                      </span>
                      <span className="legenda">
                        {no.grau} {no.grau === 1 ? "ligação" : "ligações"}
                      </span>
                      {(no.tipo === "nota" || no.tipo === "anexo") && (
                        <button
                          type="button"
                          className="botao-link grafo-item-abrir"
                          aria-label={`Abrir ${no.rotulo}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            abrirNo(no);
                          }}
                        >
                          Abrir
                        </button>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        )}
        <div className="grafo-aviso">
          {carregando && <p role="status">Carregando o grafo...</p>}
          {erro !== null && (
            <p className="erro" role="alert">
              {erro}
            </p>
          )}
          {!carregando && erro === null && contagem.nos === 0 && (
            <p role="status">Nenhum nó para mostrar com estas opções.</p>
          )}
          {contagem.nos > 0 && (
            <p>
              {contagem.notas} {contagem.notas === 1 ? "nota" : "notas"}, {contagem.ligacoes}{" "}
              {contagem.ligacoes === 1 ? "ligação" : "ligações"}
            </p>
          )}
          {noSelecionado !== null && (
            <p role="status" aria-live="polite">
              Selecionado: {noSelecionado.rotulo} ({noSelecionado.grau}{" "}
              {noSelecionado.grau === 1 ? "ligação" : "ligações"})
            </p>
          )}
          {truncado && <p role="status">Grafo truncado: só os 5000 nós mais ligados aparecem.</p>}
        </div>
      </div>
    </div>
  );
}
