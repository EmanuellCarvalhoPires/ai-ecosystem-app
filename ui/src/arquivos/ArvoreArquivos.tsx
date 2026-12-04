// Árvore de arquivos do cofre no painel esquerdo: navegar, abrir, criar,
// renomear, mover (arrastando ou pelo modal), copiar o caminho, favoritar e
// excluir, com menu de contexto e teclado.
import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type DragEvent,
  type KeyboardEvent,
  type MouseEvent,
} from "react";
import {
  AppWindow,
  BookmarkMinus,
  BookmarkPlus,
  ChevronDown,
  ChevronRight,
  ChevronsDownUp,
  Copy,
  Crosshair,
  ExternalLink,
  File,
  FileClock,
  FileImage,
  FilePlus,
  FileText,
  Folder,
  FolderInput,
  FolderOpen,
  FolderPlus,
  LayoutDashboard,
  Pencil,
  RefreshCw,
  Search,
  SquareKanban,
  Table,
  Trash,
} from "lucide-react";
import "./arvore.css";
import { mensagemDeErro } from "../api";
import { LogoGraphify } from "../componentes/LogoGraphify";
import { Modal } from "../componentes/Modal";
import {
  aoMudarGraphify,
  graphifyAbrirPastaSaida,
  graphifyAtualizar,
  graphifyLer,
  graphifyStatusArvore,
  tooltipResumoGraphify,
  type ResumoGraphifyArvore,
} from "../telas/graphify/apiGraphify";
import { notaCriar } from "../editor/apiNotas";
import { salvarAntesDeFechar, salvarTodos } from "../editor/registroEditores";
import { MenuContexto, type ItemMenu } from "../casca/MenuContexto";
import {
  arquivoAbrirNoExplorer,
  arquivoAbrirNoSistema,
  executarAcaoExterna,
  itensMenuAbrirNota,
  temVisualizadorInterno,
} from "../casca/menuAbrirNota";
import { kanbanQuadros } from "../telas/kanban/apiKanban";
import { ModalNovoCanvas, ModalNovoKanban } from "./ModaisNovoItem";
import { cliqueNaAreaVazia, itensMenuRaiz } from "./menuRaiz";
import { normalizarCaminho } from "../telas/kanban/quadrosConhecidos";
import {
  aoMudarCofre,
  arquivoExcluir,
  arquivoRenomear,
  cofreArvore,
  cofreCaminho,
  favoritosLer,
  favoritosSalvar,
  pastaCriar,
  type EntradaArvore,
} from "../navegacao/apiNavegacao";
import {
  ancestrais,
  caminhoAbsoluto,
  caminhoRenomeado,
  CHAVE_EXPANDIDAS,
  destinoDeMover,
  erroDeNome,
  lerExpandidas,
  linhasVisiveis,
  montarArvore,
  nomeLivre,
  pastaDe,
  pastasParaMostrar,
  renomearNoConjunto,
  serializarExpandidas,
  visivelNaArvore,
  type NoArvore,
  type PedidoDestaqueArvore,
} from "./arvore";
import { destacarElemento, rolarAteElemento } from "../interfaceIa/destaque";
import {
  SELECAO_VAZIA,
  alternarSelecao,
  destinoLoteValido,
  filtrarRaizesSelecionadas,
  podarSelecao,
  selecaoParaMenuContexto,
  selecionarIntervalo,
  selecionarUnico,
  type EstadoSelecao,
} from "./selecaoArvore";

/** Atraso para juntar vários avisos de mudança do cofre numa só recarga. */
const ATRASO_RECARGA_MS = 400;
/** Extensões mostradas com o ícone de imagem. */
const EXTENSOES_IMAGEM: ReadonlySet<string> = new Set(["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"]);
/** Quanto tempo o aviso de sucesso fica na tela. */
const DURACAO_AVISO_MS = 6000;
/** Mensagem quando a nota aberta não pôde ser salva antes de renomear ou mover. */
const MENSAGEM_SALVAR_ANTES = "Salve a nota antes de renomear.";

/**
 * Último pedido da IA já atendido (AIE-72). Fica fora do componente porque a árvore se remonta ao
 * trocar de visão, e o destaque não pode se repetir a cada volta para ela.
 */
let ultimoDestaqueAtendido = 0;

/** Junta a pasta e o nome ("" é a raiz). */
function juntar(pasta: string, nome: string): string {
  return pasta === "" ? nome : `${pasta}/${nome}`;
}

/** Último segmento de um caminho. */
function ultimoSegmento(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1);
}

/** Indica se o caminho é o alvo ou está dentro dele (quando o alvo é pasta). */
function afetado(caminho: string, alvo: string, ehPasta: boolean): boolean {
  return caminho === alvo || (ehPasta && caminho.startsWith(`${alvo}/`));
}

/** Lê as pastas expandidas salvas; sem armazenamento, nenhuma. */
function expandidasSalvas(): Set<string> {
  try {
    return lerExpandidas(localStorage.getItem(CHAVE_EXPANDIDAS));
  } catch {
    return new Set();
  }
}

/** Ícone do arquivo pela extensão ou pelo tipo de quadro Kanban. */
function IconeArquivo({ no, ehKanban }: { no: NoArvore; ehKanban: boolean }) {
  if (no.extensao === "graphify") return <LogoGraphify tamanho={16} />;
  if (no.extensao === "md") {
    return ehKanban ? (
      <SquareKanban aria-hidden className="arvore-icone-kanban" />
    ) : (
      <FileText aria-hidden />
    );
  }
  if (no.extensao === "canvas") return <LayoutDashboard aria-hidden className="arvore-icone-canvas" />;
  if (no.extensao === "base") return <Table aria-hidden />;
  if (EXTENSOES_IMAGEM.has(no.extensao)) return <FileImage aria-hidden />;
  return <File aria-hidden />;
}

/** Modal "Mover para...": filtra as pastas e escolhe o destino (um ou vários itens). */
function ModalMoverPara({
  origens,
  pastas,
  aoEscolher,
  aoFechar,
}: {
  origens: NoArvore[];
  pastas: string[];
  aoEscolher: (pasta: string) => void;
  aoFechar: () => void;
}) {
  const [filtro, setFiltro] = useState("");
  // -1: nenhum destino escolhido. Sem filtro, o usuário precisa escolher (setas ou mouse) antes
  // de confirmar; com filtro, o primeiro resultado vem destacado, então Enter nunca cai na raiz
  // por engano.
  const [selecionado, setSelecionado] = useState(-1);
  const listaRef = useRef<HTMLUListElement>(null);
  const idLista = useId();

  // Sem filtro, a raiz ("") vem primeiro; com filtro, só entra se o termo combinar com "raiz".
  const opcoes = useMemo(() => {
    const termo = filtro.trim().toLowerCase();
    const filtradas = pastas.filter((p) => termo === "" || p.toLowerCase().includes(termo));
    const comRaiz = termo === "" || "(raiz do cofre)".includes(termo);
    return comRaiz ? ["", ...filtradas] : filtradas;
  }, [filtro, pastas]);

  // Mantém o item selecionado à vista.
  useEffect(() => {
    if (selecionado >= 0) listaRef.current?.children.item(selecionado)?.scrollIntoView({ block: "nearest" });
  }, [selecionado, opcoes]);

  function escolher(pasta: string | undefined) {
    if (pasta === undefined) return; // Nenhum destino explícito: não faz nada.
    if (!destinoLoteValido(origens, pasta)) return;
    aoEscolher(pasta);
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>) {
    if (evento.key === "ArrowDown") {
      evento.preventDefault();
      setSelecionado((i) => Math.min(i + 1, opcoes.length - 1));
    } else if (evento.key === "ArrowUp") {
      evento.preventDefault();
      setSelecionado((i) => Math.max(i - 1, 0));
    } else if (evento.key === "Enter") {
      evento.preventDefault();
      escolher(opcoes[selecionado]);
    }
  }

  const idOpcao = (indice: number) => `${idLista}-${indice}`;
  const rotuloModal =
    origens.length === 1 ? `Mover ${origens[0].rotulo} para` : `Mover ${origens.length} itens para`;

  return (
    <Modal rotulo={rotuloModal} aoFechar={aoFechar} topo fecharNoFundo classeModal="modal-busca-nota">
      <div onKeyDown={aoTeclar} className="busca-nota-conteudo">
        <div className="busca-nota-campo">
          <Search aria-hidden />
          <input
            type="text"
            className="campo"
            autoFocus
            aria-label="Filtrar pastas"
            placeholder="Filtrar pastas"
            aria-controls={idLista}
            aria-activedescendant={selecionado >= 0 && selecionado < opcoes.length ? idOpcao(selecionado) : undefined}
            value={filtro}
            onChange={(e) => {
              setFiltro(e.target.value);
              // Com filtro, o primeiro resultado vem destacado; sem filtro, nada.
              setSelecionado(e.target.value.trim() === "" ? -1 : 0);
            }}
          />
        </div>
        <ul id={idLista} className="lista-busca-nota" role="listbox" aria-label="Pastas de destino" ref={listaRef}>
          {opcoes.map((pasta, indice) => {
            const invalida = !destinoLoteValido(origens, pasta);
            return (
              <li
                key={pasta === "" ? "(raiz)" : pasta}
                id={idOpcao(indice)}
                role="option"
                aria-selected={indice === selecionado}
                aria-disabled={invalida ? true : undefined}
                className="item-busca-nota"
                title={pasta === "" ? "(raiz do cofre)" : pasta}
                onMouseDown={(e) => e.preventDefault()}
                onMouseMove={() => setSelecionado(indice)}
                onClick={() => escolher(pasta)}
              >
                <span className={invalida ? "item-busca-esmaecido" : undefined}>
                  {pasta === "" ? "(raiz do cofre)" : pasta}
                </span>
              </li>
            );
          })}
        </ul>
      </div>
    </Modal>
  );
}

/** Modal de confirmação da exclusão (um ou vários itens). */
function ModalExcluir({
  itens,
  aoConfirmar,
  aoFechar,
}: {
  itens: NoArvore[];
  aoConfirmar: () => void;
  aoFechar: () => void;
}) {
  const idTitulo = useId();
  const unico = itens.length === 1 ? itens[0] : null;

  return (
    <Modal papel="alertdialog" idTitulo={idTitulo} aoFechar={aoFechar} fecharNoFundo>
      <div className="modal-excluir-conteudo">
        <h2 id={idTitulo}>
          {unico !== null
            ? unico.ehPasta
              ? "Excluir pasta"
              : "Excluir arquivo"
            : `Excluir ${itens.length} itens`}
        </h2>
        <p className="descricao">
          {unico !== null
            ? unico.ehPasta
              ? `A pasta "${unico.rotulo}" e tudo o que está dentro dela vão para a lixeira do cofre.`
              : `O arquivo "${unico.rotulo}" vai para a lixeira do cofre.`
            : `${itens.length} itens selecionados vão para a lixeira do cofre.`}
        </p>
        <div className="linha-botoes">
          <button type="button" className="botao" data-foco-inicial onClick={aoFechar}>
            Cancelar
          </button>
          <button type="button" className="botao botao-perigo" onClick={aoConfirmar}>
            Excluir
          </button>
        </div>
      </div>
    </Modal>
  );
}

/** Menu de contexto aberto: ponto, item alvo, seleção e estado de favorito (null enquanto lê). */
interface MenuAberto {
  x: number;
  y: number;
  no: NoArvore;
  alvos: NoArvore[];
  favorito: boolean | null;
}

/** Árvore de arquivos do cofre. */
export function ArvoreArquivos({
  pastaCofre = null,
  arquivoAtivo,
  pedidoRevelar,
  pedidoDestaque = null,
  aoAbrirArquivo,
  aoRenomeado,
  aoExcluido,
  aoAbrirHistorico,
  aoErro,
}: {
  /** Caminho absoluto da pasta do cofre no sistema de arquivos. */
  pastaCofre?: string | null;
  /** Caminho do arquivo da aba ativa, se houver. */
  arquivoAtivo: string | null;
  /** Contador: cada aumento (acima de 0) revela o arquivo ativo. */
  pedidoRevelar: number;
  /** AIE-72: a IA pediu para mostrar um arquivo ou pasta (expande, rola e destaca por um instante). */
  pedidoDestaque?: PedidoDestaqueArvore | null;
  aoAbrirArquivo: (caminho: string, novaAba?: boolean) => void;
  aoRenomeado: (de: string, para: string, ehPasta: boolean) => void;
  aoExcluido: (caminho: string, ehPasta: boolean) => void;
  aoAbrirHistorico?: (caminho: string) => void;
  aoErro: (mensagem: string | null) => void;
}) {
  const [entradas, setEntradas] = useState<EntradaArvore[] | null>(null);
  const [quadros, setQuadros] = useState<ReadonlySet<string>>(() => new Set());
  const [resumosGraphify, setResumosGraphify] = useState<ReadonlyMap<string, ResumoGraphifyArvore>>(
    () => new Map(),
  );
  const [erroCarga, setErroCarga] = useState<string | null>(null);
  const [expandidas, setExpandidas] = useState<Set<string>>(expandidasSalvas);
  const [selecao, setSelecao] = useState<EstadoSelecao>(SELECAO_VAZIA);
  const selecionados = selecao.selecionados;
  const selecionado = selecao.foco;
  const [renomeando, setRenomeando] = useState<{ no: NoArvore; valor: string } | null>(null);
  const [menu, setMenu] = useState<MenuAberto | null>(null);
  // Menu de contexto da área vazia da árvore (AIE-85): criação na raiz do cofre.
  const [menuRaiz, setMenuRaiz] = useState<{ x: number; y: number } | null>(null);
  const [movendo, setMovendo] = useState<NoArvore[] | null>(null);
  const [excluindo, setExcluindo] = useState<NoArvore[] | null>(null);
  // Diálogo de "Criar board Kanban" ou "Criar canvas" aberto numa pasta ("" é a raiz).
  const [criandoItem, setCriandoItem] = useState<{ tipo: "kanban" | "canvas"; pasta: string } | null>(null);
  // Pasta sob o cursor ao arrastar ("" é a raiz).
  const [alvoSoltar, setAlvoSoltar] = useState<string | null>(null);
  // Erro do nome digitado ao renomear (mostrado junto do campo) e aviso do que acabou de acontecer.
  const [erroNome, setErroNome] = useState<string | null>(null);
  const [aviso, setAviso] = useState<string | null>(null);

  const idErroNome = useId();
  const montadoRef = useRef(false);
  const linhasRef = useRef(new Map<string, HTMLDivElement>());
  // Linha a rolar (e focar) depois da próxima renderização em que ela exista.
  const pedidoFocoRef = useRef<{ caminho: string; focar: boolean; destacar?: boolean } | null>(null);
  // AIE-72: o último pedido da IA para o qual a árvore foi relida.
  const destaqueRecarregadoRef = useRef(0);
  const arrastandoRef = useRef<NoArvore[]>([]);
  // Nota recém-criada que só abre depois de nomeada (ou de o nome padrão ser aceito).
  const abrirAposNomearRef = useRef<string | null>(null);
  // Evita confirmar a mesma renomeação duas vezes (Enter seguido do blur).
  const confirmandoRef = useRef(false);

  const raiz = useMemo(() => montarArvore(entradas ?? []), [entradas]);
  const linhas = useMemo(() => linhasVisiveis(raiz, expandidas), [raiz, expandidas]);
  const nos = useMemo(() => {
    const mapa = new Map<string, NoArvore>();
    const visitar = (lista: NoArvore[]) => {
      for (const no of lista) {
        mapa.set(no.caminho, no);
        if (no.ehPasta) visitar(no.filhos);
      }
    };
    visitar(raiz);
    return mapa;
  }, [raiz]);
  const pastas = useMemo(
    () =>
      [...nos.values()]
        .filter((no) => no.ehPasta)
        .map((no) => no.caminho)
        .sort((a, b) => a.localeCompare(b, "pt-BR", { sensitivity: "base", numeric: true })),
    [nos],
  );

  /** Busca a árvore e os quadros Kanban de novo; o erro fica na própria árvore. */
  const recarregar = useCallback(async () => {
    try {
      const [lista, listaQuadros, listaGraphify] = await Promise.all([
        cofreArvore(),
        kanbanQuadros().catch(() => null),
        graphifyStatusArvore().catch(() => null),
      ]);
      if (!montadoRef.current) return;
      setEntradas(lista);
      if (listaQuadros !== null) {
        setQuadros(new Set(listaQuadros.quadros.map((q) => normalizarCaminho(q.filePath))));
      }
      if (listaGraphify !== null) {
        setResumosGraphify(
          new Map(listaGraphify.map((g) => [normalizarCaminho(g.caminho), g])),
        );
      }
      setErroCarga(null);
    } catch (e) {
      if (montadoRef.current) setErroCarga(mensagemDeErro(e));
    }
  }, []);

  // Carrega ao montar e recarrega no cofre-mudou, juntando os avisos num só
  // (400 ms). Com a janela oculta, a recarga espera ela voltar a ser visível.
  useEffect(() => {
    montadoRef.current = true;
    let ativo = true;
    let parar: (() => void) | null = null;
    let pararGraphify: (() => void) | null = null;
    let espera: number | undefined;
    let pendente = false;

    function agendar() {
      window.clearTimeout(espera);
      espera = window.setTimeout(() => {
        if (!ativo) return;
        if (document.hidden) {
          pendente = true;
          return;
        }
        void recarregar();
      }, ATRASO_RECARGA_MS);
    }

    function aoMudarVisibilidade() {
      if (ativo && pendente && !document.hidden) {
        pendente = false;
        void recarregar();
      }
    }

    function aoFocarJanela() {
      if (!ativo) return;
      pendente = false;
      agendar();
    }

    void recarregar();
    aoMudarCofre(() => {
      if (ativo) agendar();
    })
      .then((p) => {
        if (ativo) {
          parar = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);
    aoMudarGraphify(() => {
      if (ativo) agendar();
    })
      .then((p) => {
        if (ativo) {
          pararGraphify = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);
    document.addEventListener("visibilitychange", aoMudarVisibilidade);
    window.addEventListener("focus", aoFocarJanela);

    return () => {
      ativo = false;
      montadoRef.current = false;
      window.clearTimeout(espera);
      parar?.();
      pararGraphify?.();
      document.removeEventListener("visibilitychange", aoMudarVisibilidade);
      window.removeEventListener("focus", aoFocarJanela);
    };
  }, [recarregar]);

  // Grava as pastas expandidas a cada mudança.
  useEffect(() => {
    try {
      localStorage.setItem(CHAVE_EXPANDIDAS, serializarExpandidas(expandidas));
    } catch {
      // Sem armazenamento: segue só em memória.
    }
  }, [expandidas]);

  // Rola (e foca, se pedido) a linha pendente assim que ela existir.
  useEffect(() => {
    const pedido = pedidoFocoRef.current;
    if (pedido === null) return;
    const elemento = linhasRef.current.get(pedido.caminho);
    if (!elemento) return;
    pedidoFocoRef.current = null;
    if (pedido.destacar === true) {
      rolarAteElemento(elemento);
      destacarElemento(elemento);
    } else {
      elemento.scrollIntoView({ block: "nearest" });
    }
    if (pedido.focar) elemento.focus({ preventScroll: true });
  });

  // O aviso some sozinho depois de alguns segundos.
  useEffect(() => {
    if (aviso === null) return;
    const espera = window.setTimeout(() => setAviso(null), DURACAO_AVISO_MS);
    return () => window.clearTimeout(espera);
  }, [aviso]);

  // Remove da seleção itens que deixaram de existir após recarga da árvore.
  useEffect(() => {
    setSelecao((atual) => podarSelecao(atual, nos));
  }, [nos]);

  /** Expande as pastas que contêm o arquivo ativo, seleciona e rola até ele. */
  function revelar() {
    if (arquivoAtivo === null) return;
    const caminho = arquivoAtivo;
    setExpandidas((atual) => {
      const faltam = ancestrais(caminho).filter((p) => !atual.has(p));
      return faltam.length === 0 ? atual : new Set([...atual, ...faltam]);
    });
    setSelecao(selecionarUnico(caminho));
    pedidoFocoRef.current = { caminho, focar: false };
  }

  // Cada novo pedido de revelar (contador acima de 0) revela o arquivo ativo.
  useEffect(() => {
    if (pedidoRevelar > 0) revelar();
    // Só reage ao contador; o arquivo ativo é lido no momento do pedido.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pedidoRevelar]);

  // AIE-72: a IA pediu para mostrar um item. Espera a árvore carregar; se o item é mais novo que a
  // árvore, relê uma vez antes de desistir. Expande as pastas, seleciona, rola e destaca.
  useEffect(() => {
    if (pedidoDestaque === null || pedidoDestaque.n <= ultimoDestaqueAtendido) return;
    if (entradas === null) return;
    const { caminho, abrirPasta, n } = pedidoDestaque;
    if (!nos.has(caminho)) {
      if (destaqueRecarregadoRef.current !== n) {
        destaqueRecarregadoRef.current = n;
        void recarregar();
        return;
      }
      ultimoDestaqueAtendido = n;
      aoErro("A IA mostrou um item que não está na árvore (talvez já tenha sido movido ou apagado).");
      return;
    }
    ultimoDestaqueAtendido = n;
    expandir(pastasParaMostrar(caminho, abrirPasta));
    setSelecao(selecionarUnico(caminho));
    pedidoFocoRef.current = { caminho, focar: false, destacar: true };
    // `expandir` e `recarregar` são recriadas a cada renderização; o pedido só reage ao que muda.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pedidoDestaque, entradas, nos]);

  /** Seleciona a linha e pede o foco nela. */
  function focarLinha(caminho: string) {
    setSelecao(selecionarUnico(caminho));
    pedidoFocoRef.current = { caminho, focar: true };
  }

  function expandir(caminhos: string[]) {
    setExpandidas((atual) => {
      const faltam = caminhos.filter((p) => p !== "" && !atual.has(p));
      return faltam.length === 0 ? atual : new Set([...atual, ...faltam]);
    });
  }

  function alternar(caminho: string) {
    setExpandidas((atual) => {
      const novo = new Set(atual);
      if (novo.has(caminho)) novo.delete(caminho);
      else novo.add(caminho);
      return novo;
    });
  }

  /** Pasta onde criar: a selecionada, a do arquivo selecionado ou a raiz. */
  function pastaAlvo(): string {
    if (selecionado === null) return "";
    const no = nos.get(selecionado);
    if (!no) return "";
    return no.ehPasta ? no.caminho : pastaDe(no.caminho);
  }

  /** Nomes (último segmento) do que já existe na pasta. */
  function nomesNaPasta(pasta: string): Set<string> {
    const nomes = new Set<string>();
    for (const entrada of entradas ?? []) {
      if (pastaDe(entrada.caminho) === pasta) nomes.add(ultimoSegmento(entrada.caminho));
    }
    return nomes;
  }

  /** Cria uma nota "Sem título" na pasta e já entra no modo renomear; a nota abre depois do nome. */
  async function novaNota(pasta: string) {
    const caminho = juntar(pasta, nomeLivre("Sem título", ".md", nomesNaPasta(pasta)));
    try {
      const nota = await notaCriar(caminho, "");
      expandir(ancestrais(nota.caminho));
      await recarregar();
      if (!montadoRef.current) {
        aoAbrirArquivo(nota.caminho, true);
        return;
      }
      const no: NoArvore = {
        caminho: nota.caminho,
        rotulo: ultimoSegmento(nota.caminho).replace(/\.md$/i, ""),
        ehPasta: false,
        extensao: "md",
        filhos: [],
      };
      setSelecao(selecionarUnico(nota.caminho));
      pedidoFocoRef.current = { caminho: nota.caminho, focar: false };
      abrirAposNomearRef.current = nota.caminho;
      confirmandoRef.current = false;
      setErroNome(null);
      setRenomeando({ no, valor: no.rotulo });
    } catch (e) {
      aoErro(mensagemDeErro(e));
    }
  }

  /** Cria uma pasta "Nova pasta" e já entra no modo renomear nela. */
  async function novaPasta(pasta: string) {
    const caminho = juntar(pasta, nomeLivre("Nova pasta", "", nomesNaPasta(pasta)));
    try {
      const criada = await pastaCriar(caminho);
      expandir(ancestrais(criada));
      await recarregar();
      if (!montadoRef.current) return;
      const no: NoArvore = { caminho: criada, rotulo: ultimoSegmento(criada), ehPasta: true, extensao: "", filhos: [] };
      setSelecao(selecionarUnico(criada));
      pedidoFocoRef.current = { caminho: criada, focar: false };
      confirmandoRef.current = false;
      setRenomeando({ no, valor: no.rotulo });
    } catch (e) {
      aoErro(mensagemDeErro(e));
    }
  }

  /** Depois de criar um board ou canvas pelo menu da pasta: mostra o item na árvore e o abre numa aba. */
  async function aoItemCriado(caminho: string) {
    setCriandoItem(null);
    expandir(ancestrais(caminho));
    await recarregar();
    if (montadoRef.current) {
      setSelecao(selecionarUnico(caminho));
      pedidoFocoRef.current = { caminho, focar: false };
    }
    aoAbrirArquivo(caminho, true);
  }

  /**
   * Renomeia ou move: salva antes (a nota aberta, ou todas se é pasta), chama o
   * backend, avisa a casca e informa as notas cujos links não foram atualizados.
   * Devolve true se a renomeação aconteceu.
   */
  async function executarRenomeacao(de: string, para: string, ehPasta: boolean): Promise<boolean> {
    let salvo: boolean;
    try {
      salvo = ehPasta ? await salvarTodos() : await salvarAntesDeFechar(de);
    } catch {
      salvo = false;
    }
    if (!salvo) {
      aoErro(MENSAGEM_SALVAR_ANTES);
      return false;
    }
    try {
      const relatorio = await arquivoRenomear(de, para);
      aoRenomeado(de, para, ehPasta);
      setExpandidas((atual) => new Set(renomearNoConjunto(atual, de, para, ehPasta)));
      if (pastaDe(de) === pastaDe(para)) {
        // Renomeação na mesma pasta: o item continua onde estava, selecionado.
        setSelecao(selecionarUnico(para));
        pedidoFocoRef.current = { caminho: para, focar: false };
      } else {
        // Mover não mexe na árvore (AIE-42): a pasta destino não abre e nada rola.
        // O item só segue selecionado se já aparece no destino.
        if (visivelNaArvore(para, expandidas)) {
          setSelecao(selecionarUnico(para));
        } else {
          setSelecao(SELECAO_VAZIA);
          if (pedidoFocoRef.current?.caminho === para) pedidoFocoRef.current = null;
        }
        const destinoPasta = pastaDe(para);
        setAviso(`Movido para ${destinoPasta === "" ? "a raiz do cofre" : destinoPasta}.`);
      }
      const problemas = [...relatorio.notas_com_conflito, ...relatorio.notas_com_erro];
      if (problemas.length > 0) {
        aoErro(
          `Links atualizados em ${relatorio.notas_atualizadas.length} notas; ${problemas.length} notas não foram atualizadas porque mudaram ou não puderam ser lidas: ${problemas.join(", ")}.`,
        );
      } else {
        aoErro(null);
      }
      await recarregar();
      return true;
    } catch (e) {
      aoErro(mensagemDeErro(e));
      return false;
    }
  }

  /** Move um ou vários itens para `pasta`, mantendo os destinos selecionados. */
  async function moverEmLote(origens: NoArvore[], pasta: string) {
    const raizes = filtrarRaizesSelecionadas(origens);
    if (!destinoLoteValido(raizes, pasta)) return;
    if (raizes.length === 1) {
      const unico = raizes[0];
      const destino = destinoDeMover(unico.caminho, pasta);
      if (destino !== null) await executarRenomeacao(unico.caminho, destino, unico.ehPasta);
      return;
    }

    let salvo: boolean;
    try {
      salvo = await salvarTodos();
    } catch {
      salvo = false;
    }
    if (!salvo) {
      aoErro(MENSAGEM_SALVAR_ANTES);
      return;
    }

    const movidos: string[] = [];
    const problemas: string[] = [];
    let linksAtualizados = 0;

    try {
      for (const no of raizes) {
        const destino = destinoDeMover(no.caminho, pasta);
        if (destino === null) continue;
        const relatorio = await arquivoRenomear(no.caminho, destino);
        aoRenomeado(no.caminho, destino, no.ehPasta);
        setExpandidas((atual) => new Set(renomearNoConjunto(atual, no.caminho, destino, no.ehPasta)));
        movidos.push(destino);
        linksAtualizados += relatorio.notas_atualizadas.length;
        problemas.push(...relatorio.notas_com_conflito, ...relatorio.notas_com_erro);
      }
      if (movidos.length > 0) {
        // Mover não mexe na árvore (AIE-42): a pasta destino não abre; a seleção
        // só acompanha os itens se o destino já está visível.
        const visiveis = movidos.filter((c) => visivelNaArvore(c, expandidas));
        setSelecao(
          visiveis.length === 0
            ? SELECAO_VAZIA
            : { selecionados: new Set(visiveis), ancora: visiveis[0], foco: visiveis[visiveis.length - 1] },
        );
        setAviso(`${movidos.length} itens movidos para ${pasta === "" ? "a raiz do cofre" : pasta}.`);
      }
      if (problemas.length > 0) {
        aoErro(
          `Links atualizados em ${linksAtualizados} notas; ${problemas.length} notas não foram atualizadas porque mudaram ou não puderam ser lidas: ${problemas.join(", ")}.`,
        );
      } else {
        aoErro(null);
      }
      await recarregar();
    } catch (e) {
      aoErro(mensagemDeErro(e));
      await recarregar();
    }
  }

  function iniciarRenomear(no: NoArvore) {
    confirmandoRef.current = false;
    setErroNome(null);
    setSelecao(selecionarUnico(no.caminho));
    setRenomeando({ no, valor: no.rotulo });
  }

  function cancelarRenomear() {
    const atual = renomeando;
    // O blur que vem quando o campo some não pode confirmar depois do cancelamento.
    confirmandoRef.current = true;
    setRenomeando(null);
    setErroNome(null);
    if (atual) focarLinha(atual.no.caminho);
    abrirNotaPendente(atual?.no.caminho ?? null);
  }

  /** Abre a nota recém-criada quando o nome dela foi decidido. */
  function abrirNotaPendente(caminho: string | null) {
    if (caminho === null || abrirAposNomearRef.current === null) return;
    abrirAposNomearRef.current = null;
    aoAbrirArquivo(caminho, true);
  }

  function confirmarRenomear() {
    if (renomeando === null || confirmandoRef.current) return;
    const { no, valor } = renomeando;
    if (valor === no.rotulo) {
      cancelarRenomear();
      return;
    }
    const erro = erroDeNome(valor);
    if (erro !== null) {
      // O erro aparece junto do campo, que continua aberto.
      setErroNome(erro);
      return;
    }
    const para = caminhoRenomeado(no.caminho, valor, no.ehPasta);
    confirmandoRef.current = true;
    setRenomeando(null);
    setErroNome(null);
    aoErro(null);
    if (para === no.caminho) {
      focarLinha(no.caminho);
      abrirNotaPendente(no.caminho);
      return;
    }
    pedidoFocoRef.current = { caminho: para, focar: true };
    void executarRenomeacao(no.caminho, para, no.ehPasta).then((ok) => {
      if (!ok && montadoRef.current) focarLinha(no.caminho);
      abrirNotaPendente(ok ? para : no.caminho);
    });
  }

  async function excluir(itens: NoArvore[]) {
    setExcluindo(null);
    const raizes = filtrarRaizesSelecionadas(itens);
    if (raizes.length === 0) return;
    let concluidos = 0;
    try {
      for (const no of raizes) {
        await arquivoExcluir(no.caminho);
        aoExcluido(no.caminho, no.ehPasta);
        setExpandidas((atual) => new Set([...atual].filter((p) => !afetado(p, no.caminho, no.ehPasta))));
        setSelecao((atual) => {
          const restante = new Set([...atual.selecionados].filter((c) => !afetado(c, no.caminho, no.ehPasta)));
          const ancora = atual.ancora !== null && afetado(atual.ancora, no.caminho, no.ehPasta) ? null : atual.ancora;
          const foco = atual.foco !== null && afetado(atual.foco, no.caminho, no.ehPasta) ? null : atual.foco;
          return { selecionados: restante, ancora, foco };
        });
        concluidos += 1;
      }
      setAviso(
        raizes.length === 1
          ? `"${raizes[0].rotulo}" foi para a lixeira do cofre.`
          : `${concluidos} itens foram para a lixeira do cofre.`,
      );
      await recarregar();
    } catch (e) {
      aoErro(mensagemDeErro(e));
      if (concluidos > 0) await recarregar();
    }
  }

  function copiarCaminhos(caminhos: string[]) {
    navigator.clipboard.writeText(caminhos.join("\n")).catch((e: unknown) => aoErro(mensagemDeErro(e)));
  }

  function copiarCaminhosAbsolutos(caminhos: string[]) {
    const resolver = pastaCofre ? Promise.resolve(pastaCofre) : cofreCaminho();
    resolver
      .then((pasta) => navigator.clipboard.writeText(caminhos.map((c) => caminhoAbsoluto(pasta, c)).join("\n")))
      .catch((e: unknown) => aoErro(mensagemDeErro(e)));
  }

  async function alternarFavoritos(caminhos: string[], removerTodos: boolean) {
    try {
      const lista = await favoritosLer();
      const conjunto = new Set(caminhos);
      if (removerTodos) {
        await favoritosSalvar(lista.filter((f) => !conjunto.has(f.caminho)));
      } else {
        const existentes = new Set(lista.map((f) => f.caminho));
        const novos = caminhos.filter((c) => !existentes.has(c)).map((caminho) => ({ caminho, titulo: null }));
        await favoritosSalvar([...lista, ...novos]);
      }
    } catch (e) {
      aoErro(mensagemDeErro(e));
    }
  }

  /** Ordena os nós selecionados pela ordem em que aparecem na árvore visível (ou por caminho). */
  function nosDaSelecao(conjunto: ReadonlySet<string>): NoArvore[] {
    const ordenados: NoArvore[] = [];
    const vistos = new Set<string>();
    for (const { no } of linhas) {
      if (conjunto.has(no.caminho)) {
        ordenados.push(no);
        vistos.add(no.caminho);
      }
    }
    for (const caminho of conjunto) {
      if (vistos.has(caminho)) continue;
      const no = nos.get(caminho);
      if (no) ordenados.push(no);
    }
    return ordenados;
  }

  function abrirMenu(no: NoArvore, x: number, y: number, estadoBase: EstadoSelecao = selecao) {
    const proxima = selecaoParaMenuContexto(estadoBase, no.caminho);
    setSelecao(proxima);
    const alvos = nosDaSelecao(proxima.selecionados);
    const alvosEfetivos = alvos.length > 0 ? alvos : [no];
    const arquivos = alvosEfetivos.filter((item) => !item.ehPasta);
    setMenu({ x, y, no, alvos: alvosEfetivos, favorito: arquivos.length === 0 ? false : null });
    if (arquivos.length === 0) return;
    const definir = (favorito: boolean) =>
      setMenu((atual) => (atual !== null && atual.no.caminho === no.caminho ? { ...atual, favorito } : atual));
    favoritosLer()
      .then((lista) => {
        const favs = new Set(lista.map((f) => f.caminho));
        definir(arquivos.every((a) => favs.has(a.caminho)));
      })
      .catch(() => definir(false));
  }

  const fecharMenu = useCallback(() => setMenu(null), []);
  const fecharMenuRaiz = useCallback(() => setMenuRaiz(null), []);

  /** Clique direito na área vazia: abre as opções de criação na raiz e suprime o menu nativo. */
  function aoMenuContextoArvore(evento: MouseEvent<HTMLDivElement>) {
    // Sempre suprime o menu nativo do navegador; as linhas já tratam o próprio clique.
    evento.preventDefault();
    if (!cliqueNaAreaVazia(evento.target, evento.currentTarget) || renomeando !== null) return;
    setMenu(null);
    setMenuRaiz({ x: evento.clientX, y: evento.clientY });
  }

  function itensDoMenu(aberto: MenuAberto): ItemMenu[] {
    const { no, alvos } = aberto;
    if (alvos.length > 1) {
      const arquivos = alvos.filter((item) => !item.ehPasta);
      const raizes = filtrarRaizesSelecionadas(alvos);
      const itens: ItemMenu[] = [];
      if (arquivos.length > 0) {
        itens.push(
          {
            id: "abrir",
            rotulo: `Abrir (${arquivos.length})`,
            icone: ExternalLink,
            acao: () => {
              for (const arquivo of arquivos) {
                if (temVisualizadorInterno(arquivo.caminho)) {
                  aoAbrirArquivo(arquivo.caminho, true);
                } else {
                  executarAcaoExterna(() => arquivoAbrirNoSistema(arquivo.caminho), (m) => aoErro(m));
                }
              }
            },
          },
          {
            id: "abrir-app-padrao",
            rotulo: `Abrir no app padrão (${arquivos.length})`,
            icone: AppWindow,
            acao: () => {
              for (const arquivo of arquivos) {
                executarAcaoExterna(() => arquivoAbrirNoSistema(arquivo.caminho), (m) => aoErro(m));
              }
            },
          },
        );
      }
      itens.push(
        {
          id: "mover",
          rotulo: `Mover para... (${raizes.length})`,
          icone: FolderInput,
          acao: () => setMovendo(raizes),
        },
        {
          id: "copiar",
          rotulo: "Copiar caminhos relativos",
          icone: Copy,
          acao: () => copiarCaminhos(alvos.map((item) => item.caminho)),
        },
        {
          id: "copiar-absoluto",
          rotulo: "Copiar caminhos absolutos",
          icone: Copy,
          acao: () => copiarCaminhosAbsolutos(alvos.map((item) => item.caminho)),
        },
      );
      if (arquivos.length > 0) {
        itens.push({
          id: "favorito",
          rotulo: aberto.favorito === true ? "Remover dos favoritos" : "Adicionar aos favoritos",
          icone: aberto.favorito === true ? BookmarkMinus : BookmarkPlus,
          desabilitado: aberto.favorito === null,
          acao: () =>
            void alternarFavoritos(
              arquivos.map((a) => a.caminho),
              aberto.favorito === true,
            ),
        });
      }
      itens.push({
        id: "excluir",
        rotulo: `Excluir (${raizes.length})`,
        icone: Trash,
        atalho: "Delete",
        perigo: true,
        separadorAntes: true,
        acao: () => setExcluindo(raizes),
      });
      return itens;
    }

    if (no.ehPasta) {
      return [
        { id: "nova-nota", rotulo: "Nova nota aqui", icone: FilePlus, acao: () => void novaNota(no.caminho) },
        { id: "nova-pasta", rotulo: "Nova pasta aqui", icone: FolderPlus, acao: () => void novaPasta(no.caminho) },
        {
          id: "novo-kanban",
          rotulo: "Criar Board Kanban",
          icone: SquareKanban,
          acao: () => setCriandoItem({ tipo: "kanban", pasta: no.caminho }),
        },
        {
          id: "novo-canvas",
          rotulo: "Criar Canvas",
          icone: LayoutDashboard,
          acao: () => setCriandoItem({ tipo: "canvas", pasta: no.caminho }),
        },
        {
          id: "abrir-explorer",
          rotulo: "Abrir no Explorer",
          icone: FolderOpen,
          acao: () => executarAcaoExterna(() => arquivoAbrirNoExplorer(no.caminho), (m) => aoErro(m)),
        },
        { id: "renomear", rotulo: "Renomear", icone: Pencil, atalho: "F2", acao: () => iniciarRenomear(no) },
        { id: "mover", rotulo: "Mover para...", icone: FolderInput, acao: () => setMovendo([no]) },
        { id: "copiar", rotulo: "Copiar caminho relativo", icone: Copy, acao: () => copiarCaminhos([no.caminho]) },
        {
          id: "copiar-absoluto",
          rotulo: "Copiar caminho absoluto",
          icone: Copy,
          acao: () => copiarCaminhosAbsolutos([no.caminho]),
        },
        {
          id: "excluir",
          rotulo: "Excluir",
          icone: Trash,
          atalho: "Delete",
          perigo: true,
          separadorAntes: true,
          acao: () => setExcluindo([no]),
        },
      ];
    }
    const itens: ItemMenu[] = [
      ...itensMenuAbrirNota(
        () => aoAbrirArquivo(no.caminho),
        () => aoAbrirArquivo(no.caminho, true),
        {
          caminho: no.caminho,
          aoErro: (mensagem) => aoErro(mensagem),
        },
      ),
    ];
    if (no.extensao === "graphify") {
      itens.push(
        {
          id: "graphify-atualizar",
          rotulo: "Atualizar grafo",
          icone: RefreshCw,
          separadorAntes: true,
          acao: () => {
            setAviso(`Atualizando "${no.rotulo}"…`);
            void graphifyAtualizar(no.caminho)
              .then(() => {
                if (!montadoRef.current) return;
                setAviso(`"${no.rotulo}" atualizado.`);
                void recarregar();
              })
              .catch((e) => aoErro(mensagemDeErro(e)));
          },
        },
        {
          id: "graphify-explorer",
          rotulo: "Abrir graphify-out no Explorer",
          icone: FolderOpen,
          acao: () => executarAcaoExterna(() => graphifyAbrirPastaSaida(no.caminho), (m) => aoErro(m)),
        },
        {
          id: "graphify-nota-projeto",
          rotulo: "Abrir nota do projeto",
          icone: FileText,
          acao: () => {
            void graphifyLer(no.caminho)
              .then((dados) => {
                if (dados.nota_projeto) aoAbrirArquivo(dados.nota_projeto);
                else aoErro("Nenhuma nota de projeto encontrada nesta pasta.");
              })
              .catch((e) => aoErro(mensagemDeErro(e)));
          },
        },
      );
    }
    itens.push(
      { id: "renomear", rotulo: "Renomear", icone: Pencil, atalho: "F2", separadorAntes: no.extensao === "graphify", acao: () => iniciarRenomear(no) },
      { id: "mover", rotulo: "Mover para...", icone: FolderInput, acao: () => setMovendo([no]) },
      { id: "copiar", rotulo: "Copiar caminho relativo", icone: Copy, acao: () => copiarCaminhos([no.caminho]) },
      {
        id: "copiar-absoluto",
        rotulo: "Copiar caminho absoluto",
        icone: Copy,
        acao: () => copiarCaminhosAbsolutos([no.caminho]),
      },
      {
        id: "favorito",
        rotulo: aberto.favorito === true ? "Remover dos favoritos" : "Adicionar aos favoritos",
        icone: aberto.favorito === true ? BookmarkMinus : BookmarkPlus,
        desabilitado: aberto.favorito === null,
        acao: () => void alternarFavoritos([no.caminho], aberto.favorito === true),
      },
    );
    if (aoAbrirHistorico) {
      itens.push({
        id: "historico",
        rotulo: "Histórico de versão",
        icone: FileClock,
        acao: () => aoAbrirHistorico(no.caminho),
      });
    }
    itens.push({
      id: "excluir",
      rotulo: "Excluir",
      icone: Trash,
      atalho: "Delete",
      perigo: true,
      separadorAntes: true,
      acao: () => setExcluindo([no]),
    });
    return itens;
  }

  function clicarLinha(no: NoArvore, evento: MouseEvent<HTMLDivElement>) {
    const modCtrl = evento.ctrlKey || evento.metaKey;
    if (evento.shiftKey) {
      setSelecao((atual) => selecionarIntervalo(atual, linhas, no.caminho, modCtrl));
      return;
    }
    if (modCtrl) {
      setSelecao((atual) => alternarSelecao(atual, no.caminho));
      return;
    }
    setSelecao(selecionarUnico(no.caminho));
    if (no.ehPasta) alternar(no.caminho);
    else aoAbrirArquivo(no.caminho);
  }

  function moverFocoTeclado(destino: NoArvore, comShift: boolean) {
    if (comShift) {
      setSelecao((atual) => selecionarIntervalo(atual, linhas, destino.caminho));
      pedidoFocoRef.current = { caminho: destino.caminho, focar: true };
    } else {
      focarLinha(destino.caminho);
    }
  }

  function aoTeclarArvore(evento: KeyboardEvent<HTMLDivElement>) {
    if (renomeando !== null || linhas.length === 0) return;
    const indice = selecionado === null ? -1 : linhas.findIndex((l) => l.no.caminho === selecionado);
    const linha = indice >= 0 ? linhas[indice] : undefined;
    const { key } = evento;

    if ((evento.ctrlKey || evento.metaKey) && !evento.altKey && !evento.shiftKey && key.toLowerCase() === "a") {
      evento.preventDefault();
      setSelecao({
        selecionados: new Set(linhas.map((l) => l.no.caminho)),
        ancora: linhas[0].no.caminho,
        foco: linha?.no.caminho ?? linhas[linhas.length - 1].no.caminho,
      });
      return;
    }

    if (evento.ctrlKey || evento.altKey || evento.metaKey) return;

    if ((key === "F10" && evento.shiftKey) || key === "ContextMenu") {
      if (!linha) return;
      evento.preventDefault();
      const caixa = linhasRef.current.get(linha.no.caminho)?.getBoundingClientRect();
      abrirMenu(linha.no, caixa ? caixa.left + 24 : 0, caixa ? caixa.bottom : 0);
      return;
    }

    switch (key) {
      case "Escape": {
        if (selecionados.size > 1) {
          evento.preventDefault();
          setSelecao(linha ? selecionarUnico(linha.no.caminho) : SELECAO_VAZIA);
        }
        break;
      }
      case "ArrowDown": {
        evento.preventDefault();
        const proxima = linhas[Math.min(indice + 1, linhas.length - 1)];
        if (proxima) moverFocoTeclado(proxima.no, evento.shiftKey);
        break;
      }
      case "ArrowUp": {
        evento.preventDefault();
        const anterior = linhas[Math.max(indice - 1, 0)];
        if (anterior) moverFocoTeclado(anterior.no, evento.shiftKey);
        break;
      }
      case "Home": {
        evento.preventDefault();
        moverFocoTeclado(linhas[0].no, evento.shiftKey);
        break;
      }
      case "End": {
        evento.preventDefault();
        moverFocoTeclado(linhas[linhas.length - 1].no, evento.shiftKey);
        break;
      }
      case "ArrowRight": {
        if (evento.shiftKey || !linha || !linha.no.ehPasta) return;
        evento.preventDefault();
        if (!expandidas.has(linha.no.caminho)) {
          alternar(linha.no.caminho);
        } else {
          const filho = linhas[indice + 1];
          if (filho && filho.nivel > linha.nivel) focarLinha(filho.no.caminho);
        }
        break;
      }
      case "ArrowLeft": {
        if (evento.shiftKey || !linha) return;
        evento.preventDefault();
        if (linha.no.ehPasta && expandidas.has(linha.no.caminho)) {
          alternar(linha.no.caminho);
        } else {
          const pai = pastaDe(linha.no.caminho);
          if (pai !== "") focarLinha(pai);
        }
        break;
      }
      case "Enter": {
        if (evento.shiftKey || !linha) return;
        evento.preventDefault();
        if (linha.no.ehPasta) alternar(linha.no.caminho);
        else aoAbrirArquivo(linha.no.caminho);
        break;
      }
      case "F2": {
        if (evento.shiftKey || !linha) return;
        evento.preventDefault();
        iniciarRenomear(linha.no);
        break;
      }
      case "Delete": {
        if (evento.shiftKey) return;
        const alvos =
          selecionados.size > 1 ? nosDaSelecao(selecionados) : linha ? [linha.no] : [];
        if (alvos.length === 0) return;
        evento.preventDefault();
        setExcluindo(filtrarRaizesSelecionadas(alvos));
        break;
      }
    }
  }

  // ---- Arrastar e soltar ----

  function aoIniciarArraste(evento: DragEvent<HTMLDivElement>, no: NoArvore) {
    const alvos =
      selecionados.has(no.caminho) && selecionados.size > 1 ? nosDaSelecao(selecionados) : [no];
    arrastandoRef.current = filtrarRaizesSelecionadas(alvos);
    evento.dataTransfer.effectAllowed = "move";
    evento.dataTransfer.setData("text/plain", arrastandoRef.current.map((item) => item.caminho).join("\n"));
  }

  function aoTerminarArraste() {
    arrastandoRef.current = [];
    setAlvoSoltar(null);
  }

  /** Aceita o arraste sobre a pasta se o destino é válido. */
  function aceitarSobre(evento: DragEvent<HTMLDivElement>, pasta: string): boolean {
    const origens = arrastandoRef.current;
    if (!destinoLoteValido(origens, pasta)) return false;
    evento.preventDefault();
    evento.dataTransfer.dropEffect = "move";
    if (alvoSoltar !== pasta) setAlvoSoltar(pasta);
    return true;
  }

  function soltarEm(evento: DragEvent<HTMLDivElement>, pasta: string) {
    evento.preventDefault();
    const origens = arrastandoRef.current;
    arrastandoRef.current = [];
    setAlvoSoltar(null);
    if (origens.length === 0) return;
    void moverEmLote(origens, pasta);
  }

  function aoArrastarSobreArvore(evento: DragEvent<HTMLDivElement>) {
    // Só a área vazia da árvore (fora das linhas) vale como raiz.
    if (evento.target !== evento.currentTarget) return;
    if (!aceitarSobre(evento, "") && alvoSoltar !== null) setAlvoSoltar(null);
  }

  function aoSairDaArvore(evento: DragEvent<HTMLDivElement>) {
    const destino = evento.relatedTarget;
    if (destino instanceof Node && evento.currentTarget.contains(destino)) return;
    setAlvoSoltar(null);
  }

  // ---- Renderização ----

  const focavel = selecionado !== null && nos.has(selecionado) ? selecionado : linhas[0]?.no.caminho;

  function renderizarLinha(no: NoArvore, nivel: number) {
    const expandida = no.ehPasta && expandidas.has(no.caminho);
    const emRenomeio = renomeando !== null && renomeando.no.caminho === no.caminho;
    const ehKanban = !no.ehPasta && no.extensao === "md" && quadros.has(normalizarCaminho(no.caminho));
    const ehGraphify = !no.ehPasta && no.extensao === "graphify";
    const resumoGraphify = ehGraphify ? resumosGraphify.get(normalizarCaminho(no.caminho)) : undefined;
    const seloTipo = ehKanban
      ? "KANBAN"
      : !no.ehPasta && no.extensao === "canvas"
        ? "CANVAS"
        : !no.ehPasta && no.extensao === "base"
          ? "BASE"
          : resumoGraphify?.desconectado
            ? "DESCONECTADO"
            : resumoGraphify?.desatualizado
              ? "DESATUALIZADO"
              : null;
    const classeSeloTipo = ehKanban
      ? "arvore-selo-tipo arvore-selo-kanban"
      : resumoGraphify?.desconectado
        ? "arvore-selo-tipo arvore-selo-graphify-erro"
        : resumoGraphify?.desatualizado
          ? "arvore-selo-tipo arvore-selo-graphify-alerta"
          : "arvore-selo-tipo";
    const dicaLinha = resumoGraphify ? tooltipResumoGraphify(resumoGraphify) : no.caminho;
    const estaSelecionado = selecionados.has(no.caminho);
    const classes = ["arvore-linha"];
    if (estaSelecionado && selecionados.size > 1) classes.push("arvore-multi-selecionada");
    if (no.ehPasta && alvoSoltar === no.caminho) classes.push("arvore-alvo-soltar");

    return (
      <div
        key={no.caminho}
        ref={(elemento) => {
          if (elemento) linhasRef.current.set(no.caminho, elemento);
          else linhasRef.current.delete(no.caminho);
        }}
        role="treeitem"
        className={classes.join(" ")}
        aria-level={nivel + 1}
        aria-expanded={no.ehPasta ? expandida : undefined}
        aria-selected={estaSelecionado}
        aria-current={arquivoAtivo === no.caminho ? "true" : undefined}
        tabIndex={focavel === no.caminho ? 0 : -1}
        title={dicaLinha}
        style={{ "--nivel": nivel } as CSSProperties}
        draggable={!emRenomeio}
        onClick={(evento) => {
          if (!emRenomeio) clicarLinha(no, evento);
        }}
        onMouseDown={(evento) => {
          if (!no.ehPasta && evento.button === 1) evento.preventDefault();
        }}
        onAuxClick={(evento) => {
          if (!no.ehPasta && !emRenomeio && evento.button === 1) {
            evento.preventDefault();
            setSelecao(selecionarUnico(no.caminho));
            aoAbrirArquivo(no.caminho, true);
          }
        }}
        onContextMenu={(evento) => {
          evento.preventDefault();
          evento.stopPropagation();
          if (!emRenomeio) abrirMenu(no, evento.clientX, evento.clientY);
        }}
        onDragStart={(evento) => aoIniciarArraste(evento, no)}
        onDragEnd={aoTerminarArraste}
        onDragEnter={(evento) => {
          const destino = no.ehPasta ? no.caminho : pastaDe(no.caminho);
          evento.stopPropagation();
          aceitarSobre(evento, destino);
        }}
        onDragOver={(evento) => {
          const destino = no.ehPasta ? no.caminho : pastaDe(no.caminho);
          evento.stopPropagation();
          if (!aceitarSobre(evento, destino) && alvoSoltar !== null) setAlvoSoltar(null);
        }}
        onDrop={(evento) => {
          const destino = no.ehPasta ? no.caminho : pastaDe(no.caminho);
          evento.stopPropagation();
          soltarEm(evento, destino);
        }}
      >
        {no.ehPasta ? (
          <>
            {expandida ? <ChevronDown aria-hidden /> : <ChevronRight aria-hidden />}
            {expandida ? <FolderOpen aria-hidden /> : <Folder aria-hidden />}
          </>
        ) : (
          <>
            <span className="arvore-sem-seta" aria-hidden />
            <IconeArquivo no={no} ehKanban={ehKanban} />
          </>
        )}
        {emRenomeio ? (
          <input
            type="text"
            className="campo arvore-campo"
            aria-label={`Novo nome de ${no.rotulo}`}
            aria-invalid={erroNome !== null ? true : undefined}
            aria-describedby={erroNome !== null ? idErroNome : undefined}
            autoFocus
            value={renomeando.valor}
            onFocus={(e) => e.currentTarget.select()}
            onClick={(e) => e.stopPropagation()}
            onChange={(e) => {
              const valor = e.target.value;
              setErroNome(null);
              setRenomeando((atual) => (atual === null ? atual : { ...atual, valor }));
            }}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Enter") {
                e.preventDefault();
                confirmarRenomear();
              } else if (e.key === "Escape") {
                e.preventDefault();
                cancelarRenomear();
              }
            }}
            onBlur={confirmarRenomear}
          />
        ) : (
          <>
            {ehGraphify && no.rotulo.toLowerCase().endsWith(".graphify") ? (
              <span className="arvore-rotulo arvore-rotulo-graphify">
                <span className="arvore-rotulo-graphify-nome">
                  {no.rotulo.slice(0, -".graphify".length)}
                </span>
                <span className="arvore-rotulo-graphify-ext">.graphify</span>
              </span>
            ) : (
              <span className="arvore-rotulo">{no.rotulo}</span>
            )}
            {seloTipo !== null && <span className={classeSeloTipo}>{seloTipo}</span>}
            {resumoGraphify !== undefined &&
              !resumoGraphify.desatualizado &&
              !resumoGraphify.desconectado && (
                <span
                  className="arvore-status-graphify arvore-status-graphify-ok"
                  aria-label="Grafo atualizado"
                />
              )}
          </>
        )}
        {emRenomeio && erroNome !== null && (
          <div id={idErroNome} className="arvore-erro-nome" role="alert">
            {erroNome}
          </div>
        )}
      </div>
    );
  }

  const classesArvore = alvoSoltar === "" ? "arvore arvore-alvo-soltar" : "arvore";

  return (
    <>
      <div className="arvore-barra" role="toolbar" aria-label="Ações da árvore de arquivos">
        <button
          type="button"
          className="arvore-botao"
          aria-label="Nova nota"
          title="Nova nota"
          onClick={() => void novaNota(pastaAlvo())}
        >
          <FilePlus aria-hidden />
        </button>
        <button
          type="button"
          className="arvore-botao"
          aria-label="Nova pasta"
          title="Nova pasta"
          onClick={() => void novaPasta(pastaAlvo())}
        >
          <FolderPlus aria-hidden />
        </button>
        <button
          type="button"
          className="arvore-botao"
          aria-label="Recolher tudo"
          title="Recolher tudo"
          onClick={() => setExpandidas(new Set())}
        >
          <ChevronsDownUp aria-hidden />
        </button>
        <button
          type="button"
          className="arvore-botao"
          aria-label="Revelar arquivo ativo"
          title="Revelar arquivo ativo"
          disabled={arquivoAtivo === null}
          onClick={revelar}
        >
          <Crosshair aria-hidden />
        </button>
      </div>
      {erroCarga !== null && (
        <p className="legenda" role="alert">
          {erroCarga}
        </p>
      )}
      {aviso !== null && (
        <p className="legenda arvore-aviso" role="status">
          {aviso}
        </p>
      )}
      {selecionados.size > 1 && (
        <div className="arvore-barra-selecao" role="status">
          <span className="arvore-barra-selecao-texto">{selecionados.size} itens selecionados</span>
          <button
            type="button"
            className="arvore-barra-selecao-limpar"
            onClick={() => setSelecao(selecionado !== null ? selecionarUnico(selecionado) : SELECAO_VAZIA)}
          >
            Limpar
          </button>
        </div>
      )}
      <div
        className={classesArvore}
        role="tree"
        aria-multiselectable="true"
        aria-label="Arquivos do cofre"
        onKeyDown={aoTeclarArvore}
        onContextMenu={aoMenuContextoArvore}
        onDragEnter={aoArrastarSobreArvore}
        onDragOver={aoArrastarSobreArvore}
        onDragLeave={aoSairDaArvore}
        onDrop={(evento) => {
          if (evento.target === evento.currentTarget) soltarEm(evento, "");
          else aoTerminarArraste();
        }}
      >
        {linhas.map(({ no, nivel }) => renderizarLinha(no, nivel))}
      </div>
      {entradas === null && erroCarga === null && (
        // O índice do cofre carrega em segundo plano depois do desbloqueio.
        <p className="legenda" role="status">
          Carregando o cofre...
        </p>
      )}
      {entradas !== null && linhas.length === 0 && erroCarga === null && (
        <p className="legenda">O cofre está vazio.</p>
      )}
      {menu !== null && <MenuContexto x={menu.x} y={menu.y} itens={itensDoMenu(menu)} aoFechar={fecharMenu} />}
      {menuRaiz !== null && (
        <MenuContexto
          x={menuRaiz.x}
          y={menuRaiz.y}
          itens={itensMenuRaiz({
            novaNota: () => void novaNota(""),
            novaPasta: () => void novaPasta(""),
            novoKanban: () => setCriandoItem({ tipo: "kanban", pasta: "" }),
            novoCanvas: () => setCriandoItem({ tipo: "canvas", pasta: "" }),
          })}
          aoFechar={fecharMenuRaiz}
        />
      )}
      {movendo !== null && (
        <ModalMoverPara
          origens={movendo}
          pastas={pastas}
          aoEscolher={(pasta) => {
            const origens = movendo;
            setMovendo(null);
            void moverEmLote(origens, pasta);
          }}
          aoFechar={() => setMovendo(null)}
        />
      )}
      {excluindo !== null && (
        <ModalExcluir itens={excluindo} aoConfirmar={() => void excluir(excluindo)} aoFechar={() => setExcluindo(null)} />
      )}
      {criandoItem?.tipo === "kanban" && (
        <ModalNovoKanban
          pasta={criandoItem.pasta}
          nomesNaPasta={nomesNaPasta(criandoItem.pasta)}
          aoCriado={(caminho) => void aoItemCriado(caminho)}
          aoFechar={() => setCriandoItem(null)}
        />
      )}
      {criandoItem?.tipo === "canvas" && (
        <ModalNovoCanvas
          pasta={criandoItem.pasta}
          nomesNaPasta={nomesNaPasta(criandoItem.pasta)}
          aoCriado={(caminho) => void aoItemCriado(caminho)}
          aoFechar={() => setCriandoItem(null)}
        />
      )}
    </>
  );
}
