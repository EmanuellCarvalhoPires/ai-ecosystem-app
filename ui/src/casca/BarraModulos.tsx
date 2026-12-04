import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type MouseEvent,
  type PointerEvent,
} from "react";
import type { LucideIcon } from "lucide-react";
import { ArrowDown, ArrowUp, FileText, RotateCcw } from "lucide-react";
import { MenuContexto, type ItemMenu } from "./MenuContexto";
import { IconeBuscaIa } from "../telas/busca/IconeBuscaIa";
import { MODULOS, type IdModulo } from "./modulos";
import { pacoteVisivel, usePacotesInstalados } from "./pacotesInstalados";
import {
  aplicarOrdem,
  deslocamentosDoArraste,
  destinoDoArraste,
  ID_BUSCA_IA,
  ID_NOTAS,
  moverItem,
  ordemParaSalvar,
  ordemPersonalizada,
  posicionarNovoAntes,
  posicionarNovoDepois,
} from "./ordemModulos";

/** Distância, em px, que o ponteiro precisa andar para um clique virar arraste. */
const LIMITE_ARRASTE_PX = 4;
/** Duração da acomodação do ícone no lugar ao soltar (ms). Sem animação com movimento reduzido. */
const DURACAO_ACOMODAR_MS = 160;

type NomeGrupo = "topo" | "base";

/** Um botão da barra: o de Notas, o da Busca com IA ou o de um módulo. */
interface ItemBarra {
  id: string;
  rotulo: string;
  icone: LucideIcon;
  /** Id do módulo; os botões Notas e Busca com IA não têm. */
  modulo?: IdModulo;
}

const ITEM_NOTAS: ItemBarra = { id: ID_NOTAS, rotulo: "Notas", icone: FileText };
/** AIE-61: abre o chat da busca com IA por cima do app; não é módulo nem aba. */
const ITEM_BUSCA_IA: ItemBarra = { id: ID_BUSCA_IA, rotulo: "Busca com IA", icone: IconeBuscaIa };

const ITENS_TOPO: readonly ItemBarra[] = [
  ITEM_NOTAS,
  ITEM_BUSCA_IA,
  ...MODULOS.filter((m) => m.naBarra && m.posicao === "topo").map((m) => ({
    id: m.id,
    rotulo: m.rotulo,
    icone: m.icone,
    modulo: m.id,
  })),
];

const ITENS_BASE: readonly ItemBarra[] = MODULOS.filter((m) => m.naBarra && m.posicao === "base").map((m) => ({
  id: m.id,
  rotulo: m.rotulo,
  icone: m.icone,
  modulo: m.id,
}));

const IDS_TOPO = ITENS_TOPO.map((i) => i.id);
const IDS_BASE = ITENS_BASE.map((i) => i.id);

/** Arraste em curso: medidas tiradas no início e posição atual do ponteiro. */
interface Arraste {
  grupo: NomeGrupo;
  id: string;
  origem: number;
  destino: number;
  /** Deslocamento vertical do ícone arrastado, preso aos limites do grupo. */
  dy: number;
  /** Topo de cada ícone do grupo, na janela, antes do arraste. */
  topos: number[];
  centros: number[];
  /** Topo da barra na janela, para posicionar o indicador do destino. */
  topoBarra: number;
  altura: number;
  /** Ponteiro solto: o ícone está se acomodando no destino. */
  solto: boolean;
}

interface Pendente {
  pointerId: number;
  x: number;
  y: number;
  grupo: NomeGrupo;
  id: string;
}

interface MenuAberto {
  x: number;
  y: number;
  id: string | null;
}

function movimentoReduzido(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

/**
 * Barra vertical de módulos (ribbon), com Notas no topo, os módulos de topo e os de base.
 * Os ícones se reordenam arrastando (dentro do próprio grupo), com Alt+setas no ícone
 * focado ou pelo menu de contexto; a ordem vem e vai pelas configurações do app.
 */
export function BarraModulos({
  ativo,
  aoEscolher,
  aoEscolherNotas,
  selos = {},
  alertas = {},
  ordem = [],
  aoMudarOrdem,
  aoAbrirBusca,
  buscaAberta = false,
}: {
  ativo: IdModulo | null;
  aoEscolher: (id: IdModulo) => void;
  aoEscolherNotas: () => void;
  /** Abre o chat da busca com IA (AIE-61). Sem ele, o botão não aparece. */
  aoAbrirBusca?: () => void;
  /** O chat da busca com IA está aberto: o botão fica marcado. */
  buscaAberta?: boolean;
  /** Contagem mostrada num selo sobre o ícone do módulo (ex.: aprovações pendentes). */
  selos?: Partial<Record<IdModulo, number>>;
  /**
   * Módulos que pedem atenção (AIE-57): o ícone ganha a cor de aviso do tema e
   * balança (sem som) até o alerta sumir, por exemplo com edições propostas pendentes.
   */
  alertas?: Partial<Record<IdModulo, boolean>>;
  /** Ordem salva dos ícones (vazia: padrão). */
  ordem?: readonly string[];
  /** Pedido para salvar uma nova ordem; lista vazia restaura o padrão. Sem ele, a barra não reordena. */
  aoMudarOrdem?: (ordem: string[]) => void;
}) {
  const idDica = useId();
  const botoes = useRef(new Map<string, HTMLButtonElement>());
  const barra = useRef<HTMLElement | null>(null);
  const pendente = useRef<Pendente | null>(null);
  const suprimirClique = useRef(false);
  const focoPendente = useRef<string | null>(null);
  const temporizador = useRef<number | null>(null);
  const [arraste, setArraste] = useState<Arraste | null>(null);
  const [menu, setMenu] = useState<MenuAberto | null>(null);
  const [anuncio, setAnuncio] = useState("");

  const instalados = usePacotesInstalados();
  const reordenavel = aoMudarOrdem !== undefined;
  // AIE-61: numa ordem salva antes da Busca com IA, ela entra logo depois de Notas.
  const ordemTopo = posicionarNovoDepois(aplicarOrdem(IDS_TOPO, ordem), ordem, ID_BUSCA_IA, ID_NOTAS).filter(
    (id) => (id !== ID_BUSCA_IA || aoAbrirBusca !== undefined) && pacoteVisivel(id, instalados),
  );
  // AIE-64: o botão de reportar bug entra acima do sino mesmo numa ordem salva antes dele.
  const ordemBase = posicionarNovoAntes(aplicarOrdem(IDS_BASE, ordem), ordem, "relatorio", "aprovacoes").filter(
    (id) => pacoteVisivel(id, instalados),
  );
  const personalizada = ordemPersonalizada(ordem, IDS_TOPO, IDS_BASE);
  const itensPorId = new Map<string, ItemBarra>([...ITENS_TOPO, ...ITENS_BASE].map((i) => [i.id, i]));

  const listaDoGrupo = (grupo: NomeGrupo) => (grupo === "topo" ? ordemTopo : ordemBase);

  // Devolve o foco ao ícone que o teclado acabou de mover (o React reposiciona o nó).
  useLayoutEffect(() => {
    const id = focoPendente.current;
    if (id !== null) {
      focoPendente.current = null;
      botoes.current.get(id)?.focus({ preventScroll: true });
    }
  });

  useEffect(
    () => () => {
      if (temporizador.current !== null) window.clearTimeout(temporizador.current);
    },
    [],
  );

  // Esc cancela o arraste em curso e o ícone volta para onde estava.
  useEffect(() => {
    if (arraste === null || arraste.solto) return;
    function aoTeclar(evento: globalThis.KeyboardEvent) {
      if (evento.key !== "Escape") return;
      evento.preventDefault();
      pendente.current = null;
      suprimirClique.current = true;
      setArraste(null);
    }
    window.addEventListener("keydown", aoTeclar, true);
    return () => window.removeEventListener("keydown", aoTeclar, true);
  }, [arraste]);

  function salvar(topo: readonly string[], base: readonly string[]) {
    aoMudarOrdem?.(ordemParaSalvar(topo, base));
  }

  /** Move o ícone `delta` posições dentro do grupo (teclado e menu). */
  function moverPor(grupo: NomeGrupo, id: string, delta: -1 | 1) {
    const lista = listaDoGrupo(grupo);
    const de = lista.indexOf(id);
    const para = de + delta;
    if (de < 0 || para < 0 || para >= lista.length) return;
    const nova = moverItem(lista, de, para);
    focoPendente.current = id;
    if (grupo === "topo") salvar(nova, ordemBase);
    else salvar(ordemTopo, nova);
    setAnuncio(`${itensPorId.get(id)?.rotulo ?? id} movido para a posição ${para + 1} de ${lista.length}`);
  }

  function restaurarPadrao() {
    aoMudarOrdem?.([]);
    setAnuncio("Ordem padrão dos ícones restaurada");
  }

  function grupoDe(id: string): NomeGrupo {
    return IDS_TOPO.includes(id) ? "topo" : "base";
  }

  function aoPressionar(evento: PointerEvent<HTMLButtonElement>, grupo: NomeGrupo, id: string) {
    if (!reordenavel || evento.button !== 0 || !evento.isPrimary) return;
    pendente.current = { pointerId: evento.pointerId, x: evento.clientX, y: evento.clientY, grupo, id };
  }

  function iniciarArraste(evento: PointerEvent<HTMLButtonElement>, p: Pendente) {
    const lista = listaDoGrupo(p.grupo);
    const rects = lista.map((id) => botoes.current.get(id)?.getBoundingClientRect());
    if (rects.some((r) => r === undefined)) return;
    const medidas = rects as DOMRect[];
    const topos = medidas.map((r) => r.top);
    const centros = medidas.map((r) => r.top + r.height / 2);
    const origem = lista.indexOf(p.id);
    try {
      evento.currentTarget.setPointerCapture(evento.pointerId);
    } catch {
      // Ponteiro que já terminou: sem captura, o arraste segue pelos eventos do próprio botão.
    }
    setMenu(null);
    setArraste({
      grupo: p.grupo,
      id: p.id,
      origem,
      destino: origem,
      dy: 0,
      topos,
      centros,
      topoBarra: barra.current?.getBoundingClientRect().top ?? 0,
      altura: medidas[origem]?.height ?? 0,
      solto: false,
    });
  }

  function aoMover(evento: PointerEvent<HTMLButtonElement>) {
    const p = pendente.current;
    if (p === null || p.pointerId !== evento.pointerId) return;
    if (arraste === null) {
      if (Math.hypot(evento.clientX - p.x, evento.clientY - p.y) >= LIMITE_ARRASTE_PX) iniciarArraste(evento, p);
      return;
    }
    if (arraste.solto) return;
    const minimo = (arraste.topos[0] ?? 0) - (arraste.topos[arraste.origem] ?? 0);
    const maximo = (arraste.topos[arraste.topos.length - 1] ?? 0) - (arraste.topos[arraste.origem] ?? 0);
    const dy = Math.min(maximo, Math.max(minimo, evento.clientY - p.y));
    const destino = destinoDoArraste(arraste.centros, (arraste.centros[arraste.origem] ?? 0) + dy);
    setArraste({ ...arraste, dy, destino });
  }

  function aoSoltar(evento: PointerEvent<HTMLButtonElement>) {
    const p = pendente.current;
    if (p === null || p.pointerId !== evento.pointerId) return;
    pendente.current = null;
    if (arraste === null || arraste.solto) return;
    // O clique que o navegador dispara depois do arraste não abre o módulo.
    suprimirClique.current = true;
    window.setTimeout(() => {
      suprimirClique.current = false;
    }, 0);
    const final = arraste;
    const concluir = () => {
      temporizador.current = null;
      setArraste(null);
      if (final.destino !== final.origem) {
        const nova = moverItem(listaDoGrupo(final.grupo), final.origem, final.destino);
        focoPendente.current = final.id;
        if (final.grupo === "topo") salvar(nova, ordemBase);
        else salvar(ordemTopo, nova);
        setAnuncio(`${itensPorId.get(final.id)?.rotulo ?? final.id} movido para a posição ${final.destino + 1} de ${nova.length}`);
      }
    };
    if (movimentoReduzido() || (final.destino === final.origem && Math.abs(final.dy) < 1)) {
      concluir();
      return;
    }
    setArraste({ ...final, solto: true });
    temporizador.current = window.setTimeout(concluir, DURACAO_ACOMODAR_MS);
  }

  function aoCancelar(evento: PointerEvent<HTMLButtonElement>) {
    if (pendente.current?.pointerId !== evento.pointerId) return;
    pendente.current = null;
    setArraste(null);
  }

  function aoClicar(evento: MouseEvent<HTMLButtonElement>, item: ItemBarra) {
    if (suprimirClique.current) {
      suprimirClique.current = false;
      evento.preventDefault();
      return;
    }
    if (item.id === ID_BUSCA_IA) aoAbrirBusca?.();
    else if (item.modulo === undefined) aoEscolherNotas();
    else aoEscolher(item.modulo);
  }

  function aoTeclar(evento: KeyboardEvent<HTMLButtonElement>, grupo: NomeGrupo, id: string) {
    if (!reordenavel || !evento.altKey || evento.ctrlKey || evento.metaKey || evento.shiftKey) return;
    if (evento.key !== "ArrowUp" && evento.key !== "ArrowDown") return;
    evento.preventDefault();
    moverPor(grupo, id, evento.key === "ArrowUp" ? -1 : 1);
  }

  function aoAbrirMenu(evento: MouseEvent<HTMLElement>, id: string | null) {
    if (!reordenavel) return;
    // O menu é um portal: o clique direito nele sobe pela árvore do React até a barra.
    if (!(evento.target instanceof Node) || !barra.current?.contains(evento.target)) return;
    evento.preventDefault();
    evento.stopPropagation();
    setMenu({ x: evento.clientX, y: evento.clientY, id });
  }

  function itensDoMenu(id: string | null): ItemMenu[] {
    const itens: ItemMenu[] = [];
    if (id !== null) {
      const grupo = grupoDe(id);
      const lista = listaDoGrupo(grupo);
      const posicao = lista.indexOf(id);
      itens.push(
        {
          id: "subir",
          rotulo: "Mover para cima",
          icone: ArrowUp,
          atalho: "Alt+↑",
          desabilitado: posicao <= 0,
          acao: () => moverPor(grupo, id, -1),
        },
        {
          id: "descer",
          rotulo: "Mover para baixo",
          icone: ArrowDown,
          atalho: "Alt+↓",
          desabilitado: posicao < 0 || posicao >= lista.length - 1,
          acao: () => moverPor(grupo, id, 1),
        },
      );
    }
    itens.push({
      id: "restaurar",
      rotulo: "Restaurar ordem padrão",
      icone: RotateCcw,
      desabilitado: !personalizada,
      separadorAntes: id !== null,
      acao: restaurarPadrao,
    });
    return itens;
  }

  const fecharMenu = useCallback(() => setMenu(null), []);

  function botao(grupo: NomeGrupo, id: string, indice: number) {
    const item = itensPorId.get(id);
    if (item === undefined) return null;
    const { rotulo, icone: Icone, modulo } = item;
    const ehBusca = id === ID_BUSCA_IA;
    // Aparência é uma subtela de Configurações: marca o botão de Configurações.
    const marcado = ehBusca
      ? buscaAberta
      : modulo === undefined
        ? ativo === null
        : ativo === modulo || (modulo === "configuracoes" && ativo === "aparencia");
    const contagem = modulo === undefined ? 0 : (selos[modulo] ?? 0);
    const alerta = modulo !== undefined && alertas[modulo] === true;
    const nomeBase = contagem > 0 ? `${rotulo}, ${contagem === 1 ? "1 pendente" : `${contagem} pendentes`}` : rotulo;
    const nome = alerta ? `${nomeBase}, edição proposta esperando revisão` : nomeBase;

    const classes = ["botao-modulo"];
    if (alerta) classes.push("botao-modulo-alerta");
    const estilo: CSSProperties = {};
    if (arraste !== null && arraste.grupo === grupo) {
      if (arraste.id === id) {
        classes.push("botao-modulo-arrastado");
        if (arraste.solto) classes.push("botao-modulo-acomodando");
        const deslocamento = arraste.solto ? (arraste.topos[arraste.destino] ?? 0) - (arraste.topos[arraste.origem] ?? 0) : arraste.dy;
        estilo.transform = `translateY(${deslocamento}px)`;
      } else {
        classes.push("botao-modulo-cedendo");
        const desloc = deslocamentosDoArraste(arraste.topos, arraste.origem, arraste.destino)[indice] ?? 0;
        estilo.transform = desloc === 0 ? undefined : `translateY(${desloc}px)`;
      }
    }

    return (
      <button
        key={id}
        ref={(elemento) => {
          if (elemento) botoes.current.set(id, elemento);
          else botoes.current.delete(id);
        }}
        type="button"
        className={classes.join(" ")}
        style={estilo}
        aria-label={nome}
        title={nome}
        aria-current={!ehBusca && marcado ? "page" : undefined}
        aria-pressed={ehBusca ? marcado : undefined}
        aria-haspopup={ehBusca ? "dialog" : undefined}
        data-marcado={ehBusca && marcado ? "true" : undefined}
        aria-describedby={reordenavel ? idDica : undefined}
        aria-keyshortcuts={reordenavel ? "Alt+ArrowUp Alt+ArrowDown" : undefined}
        onClick={(evento) => aoClicar(evento, item)}
        onPointerDown={(evento) => aoPressionar(evento, grupo, id)}
        onPointerMove={aoMover}
        onPointerUp={aoSoltar}
        onPointerCancel={aoCancelar}
        onKeyDown={(evento) => aoTeclar(evento, grupo, id)}
        onContextMenu={(evento) => aoAbrirMenu(evento, id)}
      >
        <Icone aria-hidden />
        {contagem > 0 && (
          <span className="selo-contagem" aria-hidden="true">
            {contagem > 9 ? "9+" : contagem}
          </span>
        )}
      </button>
    );
  }

  const arrastando = arraste !== null;

  return (
    <nav
      ref={barra}
      className={arrastando ? "barra-modulos barra-modulos-arrastando" : "barra-modulos"}
      aria-label="Módulos"
      onContextMenu={(evento) => aoAbrirMenu(evento, null)}
    >
      {reordenavel && (
        <>
          <p id={idDica} className="so-leitor">
            Para reordenar, arraste o ícone ou use Alt com as setas para cima e para baixo.
          </p>
          <span className="so-leitor" role="status" aria-live="polite">
            {anuncio}
          </span>
        </>
      )}
      {ordemTopo.map((id, i) => botao("topo", id, i))}
      <span className="barra-modulos-espaco" />
      {ordemBase.map((id, i) => botao("base", id, i))}
      {arraste !== null && (
        <span
          className="slot-modulo"
          aria-hidden="true"
          style={{ top: (arraste.topos[arraste.destino] ?? 0) - arraste.topoBarra, height: arraste.altura }}
        />
      )}
      {menu !== null && <MenuContexto x={menu.x} y={menu.y} itens={itensDoMenu(menu.id)} aoFechar={fecharMenu} />}
    </nav>
  );
}
