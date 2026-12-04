import { normalizarBusca } from "./buscaAproximada";
import { listarComandos, type Comando } from "./comandos";

/** Grupos exibidos na tela de Atalhos, na ordem de apresentação. */
export type GrupoAtalho =
  | "Geral"
  | "Abas"
  | "Árvore de arquivos"
  | "Editor de notas"
  | "Histórico"
  | "Canvas"
  | "Grafo";

export const ORDEM_GRUPOS_ATALHOS: readonly GrupoAtalho[] = [
  "Geral",
  "Abas",
  "Árvore de arquivos",
  "Editor de notas",
  "Histórico",
  "Canvas",
  "Grafo",
];

/** Um atalho registrado no sistema (global ou contextual). */
export interface DefinicaoAtalho {
  id: string;
  acao: string;
  atalho: string;
  grupo: GrupoAtalho;
}

/** Atalhos globais despachados pela Casca e listados na Paleta de comandos. */
export const ATALHOS_COMANDOS_GLOBAIS: readonly DefinicaoAtalho[] = [
  { id: "abrir-paleta", acao: "Abrir paleta de comandos", atalho: "Ctrl+P", grupo: "Geral" },
  { id: "abrir-nota", acao: "Abrir nota", atalho: "Ctrl+O", grupo: "Geral" },
  { id: "nova-nota", acao: "Nova nota", atalho: "Ctrl+N", grupo: "Geral" },
  { id: "buscar-no-arquivo", acao: "Localizar no arquivo atual", atalho: "Ctrl+F", grupo: "Geral" },
  { id: "buscar-no-cofre", acao: "Buscar no cofre", atalho: "Ctrl+Shift+F", grupo: "Geral" },
  { id: "ditado-handy", acao: "Ditar com o Handy (IA local) no campo em foco", atalho: "F9", grupo: "Geral" },
  { id: "ditado-sistema", acao: "Ditar sem IA (ditado do Windows) no campo em foco", atalho: "Shift+F9", grupo: "Geral" },
  { id: "fechar-aba", acao: "Fechar aba", atalho: "Ctrl+W", grupo: "Abas" },
  { id: "reabrir-aba", acao: "Reabrir aba fechada", atalho: "Ctrl+Shift+T", grupo: "Abas" },
  { id: "proxima-aba", acao: "Próxima aba", atalho: "Ctrl+Tab", grupo: "Abas" },
  { id: "aba-anterior", acao: "Aba anterior", atalho: "Ctrl+Shift+Tab", grupo: "Abas" },
];

/** Atalhos da árvore de arquivos no painel esquerdo (ArvoreArquivos.tsx). */
export const ATALHOS_ARVORE: readonly DefinicaoAtalho[] = [
  { id: "arvore-abrir", acao: "Abrir arquivo ou expandir pasta", atalho: "Enter", grupo: "Árvore de arquivos" },
  { id: "arvore-renomear", acao: "Renomear arquivo ou pasta", atalho: "F2", grupo: "Árvore de arquivos" },
  { id: "arvore-excluir", acao: "Excluir arquivo ou pasta", atalho: "Delete", grupo: "Árvore de arquivos" },
  { id: "arvore-menu", acao: "Abrir menu de ações do item", atalho: "Shift+F10", grupo: "Árvore de arquivos" },
];

/** Atalhos do editor de notas (editor/formatacao.ts e EditorNota.tsx). */
export const ATALHOS_EDITOR_NOTAS: readonly DefinicaoAtalho[] = [
  { id: "editor-negrito", acao: "Negrito", atalho: "Ctrl+B", grupo: "Editor de notas" },
  { id: "editor-italico", acao: "Itálico", atalho: "Ctrl+I", grupo: "Editor de notas" },
  { id: "editor-tachado", acao: "Tachado", atalho: "Ctrl+Shift+X", grupo: "Editor de notas" },
  { id: "editor-destaque", acao: "Destaque", atalho: "Ctrl+Shift+H", grupo: "Editor de notas" },
  { id: "editor-link", acao: "Link", atalho: "Ctrl+K", grupo: "Editor de notas" },
  { id: "editor-titulo-1", acao: "Título 1", atalho: "Ctrl+Alt+1", grupo: "Editor de notas" },
  { id: "editor-titulo-2", acao: "Título 2", atalho: "Ctrl+Alt+2", grupo: "Editor de notas" },
  { id: "editor-titulo-3", acao: "Título 3", atalho: "Ctrl+Alt+3", grupo: "Editor de notas" },
  { id: "editor-lista", acao: "Lista", atalho: "Ctrl+Shift+8", grupo: "Editor de notas" },
  { id: "editor-lista-numerada", acao: "Lista numerada", atalho: "Ctrl+Shift+7", grupo: "Editor de notas" },
  { id: "editor-tarefa", acao: "Tarefa", atalho: "Ctrl+Shift+9", grupo: "Editor de notas" },
  { id: "editor-citacao", acao: "Citação", atalho: "Ctrl+Shift+.", grupo: "Editor de notas" },
  {
    id: "editor-alternar-modo",
    acao: "Alternar visualização e código-fonte",
    atalho: "Ctrl+E",
    grupo: "Editor de notas",
  },
  { id: "editor-desfazer", acao: "Desfazer", atalho: "Ctrl+Z", grupo: "Editor de notas" },
  { id: "editor-refazer", acao: "Refazer", atalho: "Ctrl+Y", grupo: "Editor de notas" },
];

/** Atalhos do histórico de ações do usuário (AIE-51): Kanban e notas, fora de campos de texto. */
export const ATALHOS_HISTORICO: readonly DefinicaoAtalho[] = [
  { id: "historico-desfazer", acao: "Desfazer a última ação", atalho: "Ctrl+Z", grupo: "Histórico" },
  { id: "historico-refazer", acao: "Refazer a ação desfeita", atalho: "Ctrl+Shift+Z", grupo: "Histórico" },
  { id: "historico-refazer-y", acao: "Refazer a ação desfeita", atalho: "Ctrl+Y", grupo: "Histórico" },
];

/** Atalhos do visualizador/editor de Canvas (TelaCanvas.tsx). */
export const ATALHOS_CANVAS: readonly DefinicaoAtalho[] = [
  { id: "canvas-selecionar-tudo", acao: "Selecionar todos os itens", atalho: "Ctrl+A", grupo: "Canvas" },
  { id: "canvas-excluir", acao: "Excluir itens selecionados", atalho: "Delete", grupo: "Canvas" },
  { id: "canvas-desfazer", acao: "Desfazer no canvas", atalho: "Ctrl+Z", grupo: "Canvas" },
  { id: "canvas-refazer", acao: "Refazer no canvas", atalho: "Ctrl+Y", grupo: "Canvas" },
  { id: "canvas-limpar-selecao", acao: "Limpar seleção", atalho: "Esc", grupo: "Canvas" },
];

/** Atalhos da tela do Grafo (TelaGrafo.tsx). */
export const ATALHOS_GRAFO: readonly DefinicaoAtalho[] = [
  { id: "grafo-aproximar", acao: "Aproximar o mapa", atalho: "+", grupo: "Grafo" },
  { id: "grafo-afastar", acao: "Afastar o mapa", atalho: "-", grupo: "Grafo" },
  { id: "grafo-enquadrar", acao: "Enquadrar todos os nós", atalho: "0", grupo: "Grafo" },
  { id: "grafo-navegar-nos", acao: "Navegar entre os nós do grafo", atalho: "Setas", grupo: "Grafo" },
  { id: "grafo-abrir-no", acao: "Abrir a nota ou arquivo do nó selecionado", atalho: "Enter", grupo: "Grafo" },
];

/** Registro único com todos os atalhos do app, da árvore, do editor, do canvas e do grafo. */
export const REGISTRO_ATALHOS: readonly DefinicaoAtalho[] = [
  ...ATALHOS_COMANDOS_GLOBAIS,
  { id: "geral-fechar-modal", acao: "Fechar janela de diálogo ou sair do modo foco", atalho: "Esc", grupo: "Geral" },
  ...ATALHOS_ARVORE,
  ...ATALHOS_EDITOR_NOTAS,
  ...ATALHOS_HISTORICO,
  ...ATALHOS_CANVAS,
  ...ATALHOS_GRAFO,
];

const MAPA_ATALHO_POR_ID: ReadonlyMap<string, string> = new Map(
  REGISTRO_ATALHOS.map((item) => [item.id, item.atalho]),
);

/** Devolve o atalho registrado para um id de comando global. */
export function atalhoDoComando(id: string): string | undefined {
  return MAPA_ATALHO_POR_ID.get(id);
}

/** Dados mínimos de um KeyboardEvent para conferir se casa com um atalho. */
export interface EventoTeclaSimples {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

/** Confere se o evento de teclado corresponde à combinação descrita em `atalho` (ex.: "Ctrl+Shift+F"). */
export function casaEventoTeclado(atalho: string, evento: EventoTeclaSimples): boolean {
  const partes = partesDoAtalho(atalho);
  if (partes.length === 0) return false;
  let pedeCtrl = false;
  let pedeShift = false;
  let pedeAlt = false;
  let teclaAlvo = "";
  for (const parte of partes) {
    const p = parte.toLowerCase();
    if (p === "ctrl" || p === "control") pedeCtrl = true;
    else if (p === "shift") pedeShift = true;
    else if (p === "alt") pedeAlt = true;
    else teclaAlvo = p;
  }
  if (teclaAlvo === "") return false;
  if (evento.metaKey) return false;
  if (evento.ctrlKey !== pedeCtrl || evento.shiftKey !== pedeShift || evento.altKey !== pedeAlt) {
    return false;
  }
  const teclaEvento = evento.key.toLowerCase();
  if (teclaAlvo === "esc") return teclaEvento === "escape" || teclaEvento === "esc";
  return teclaEvento === teclaAlvo;
}

/** Procura entre os comandos registrados aquele cujo atalho casa com o evento de teclado. */
export function comandoDoEventoTeclado(
  comandos: readonly Comando[],
  evento: EventoTeclaSimples,
): Comando | undefined {
  for (const comando of comandos) {
    if (comando.atalho !== undefined && comando.atalho !== "" && casaEventoTeclado(comando.atalho, evento)) {
      return comando;
    }
  }
  return undefined;
}

function grupoDeComando(grupo: string | undefined): GrupoAtalho {
  if (grupo === "Abas") return "Abas";
  return "Geral";
}

/**
 * Lista completa dos atalhos: parte do registro único e atualiza/acrescenta
 * qualquer comando com atalho registrado na paleta (`listarComandos()`).
 */
export function listarTodosAtalhos(comandosRegistrados: readonly Comando[] = listarComandos()): DefinicaoAtalho[] {
  const porId = new Map<string, DefinicaoAtalho>();
  for (const item of REGISTRO_ATALHOS) {
    porId.set(item.id, item);
  }
  for (const cmd of comandosRegistrados) {
    if (cmd.atalho === undefined || cmd.atalho.trim() === "") continue;
    const existente = porId.get(cmd.id);
    porId.set(cmd.id, {
      id: cmd.id,
      acao: cmd.rotulo,
      atalho: cmd.atalho,
      grupo: existente?.grupo ?? grupoDeComando(cmd.grupo),
    });
  }
  return [...porId.values()];
}

/** Separa um atalho como "Ctrl+Shift+." nas teclas individuais ["Ctrl", "Shift", "."]. */
export function partesDoAtalho(atalho: string): string[] {
  const limpo = atalho.trim();
  if (limpo === "") return [];
  if (limpo === "+") return ["+"];
  const partes: string[] = [];
  for (const pedaco of limpo.split("+")) {
    const p = pedaco.trim();
    if (p !== "") partes.push(p);
  }
  return partes;
}

/** Filtra os atalhos por ação, tecla ou grupo (sem diferenciar maiúsculas nem acentos). */
export function filtrarAtalhos(lista: readonly DefinicaoAtalho[], consulta: string): DefinicaoAtalho[] {
  const termo = normalizarBusca(consulta).trim();
  if (termo === "") return [...lista];
  return lista.filter(
    (item) =>
      normalizarBusca(item.acao).includes(termo) ||
      normalizarBusca(item.atalho).includes(termo) ||
      normalizarBusca(item.grupo).includes(termo),
  );
}

/** Agrupa os atalhos na ordem canônica dos grupos, omitindo grupos vazios. */
export function agruparAtalhos(
  lista: readonly DefinicaoAtalho[],
): { grupo: GrupoAtalho; itens: DefinicaoAtalho[] }[] {
  const resultado: { grupo: GrupoAtalho; itens: DefinicaoAtalho[] }[] = [];
  for (const grupo of ORDEM_GRUPOS_ATALHOS) {
    const itens = lista.filter((item) => item.grupo === grupo);
    if (itens.length > 0) resultado.push({ grupo, itens });
  }
  return resultado;
}
