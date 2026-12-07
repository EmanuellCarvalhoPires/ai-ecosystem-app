// Cliente dos comandos de Sticky Notes e Foco (src-tauri/src/sticky_notes.rs).
// Contrato: docs/adr/0016-sticky-notes-e-foco.md.
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { chamarComando, mensagemDeErro, type OpcoesComando } from "../../transporte/ipc";

const ID_MODULO_STICKY = "sticky-foco-ditado";

function comandoSticky<T>(
  comando: string,
  argumentos: Record<string, unknown> = {},
  opcoes?: OpcoesComando<T>,
): Promise<T> {
  return chamarComando<T>(
    "modulo_ui_comando",
    { id: ID_MODULO_STICKY, comando, argumentos },
    opcoes,
  );
}

/** Cor da nota: 0 é a superfície padrão; 1 a 6 derivam de canvas-1 a canvas-6. */
export type CorNota = 0 | 1 | 2 | 3 | 4 | 5 | 6;

/** Nota adesiva: um arquivo .md na pasta configurada do cofre. */
export interface NotaAdesiva {
  /** Nome do arquivo sem .md. */
  id: string;
  /** Primeira linha não vazia do corpo, sem #. */
  titulo: string;
  /** Caminho relativo ao cofre. */
  caminho: string;
  cor: CorNota;
  arquivada: boolean;
  criada_em: string;
  atualizada_em: string;
  /** Markdown sem o frontmatter. */
  corpo: string;
}

/** Tarefa pendente da Fila de Foco (a primeira é a atual). */
export interface TarefaFoco {
  titulo: string;
  duracao_min: number | null;
  /** Horário opcional do dia, `HH:MM` (24 h, relógio local). */
  horario: string | null;
}

/** Tarefa concluída, com data/hora e tempo gasto. */
export interface TarefaConcluida {
  titulo: string;
  concluida_em: string;
  gasto_min: number;
  duracao_min: number | null;
  /** Horário que a tarefa tinha, quando havia. */
  horario?: string | null;
}

/** Timer da tarefa atual. iniciado_em_ms nulo = pausado. */
export interface EstadoTimer {
  titulo: string;
  duracao_seg: number;
  acumulado_seg: number;
  iniciado_em_ms: number | null;
  esgotado_avisado: boolean;
}

/** Fila e timer, com a hora do backend para calcular o restante. */
export interface EstadoFoco {
  fila: { pendentes: TarefaFoco[]; concluidas: TarefaConcluida[] };
  timer: EstadoTimer | null;
  agora_ms: number;
}

/** Configuração do módulo (Configurações > Sticky Notes e Foco). */
export interface ConfigSticky {
  pasta: string;
  fixar_padrao: boolean;
  protecao_padrao: boolean;
  restaurar_janelas: boolean;
  /** Abre o widget de Foco junto com o app, mesmo que na última sessão estivesse fechado. */
  abrir_foco_ao_iniciar: boolean;
  duracao_padrao_min: number | null;
  som_ao_zerar: boolean;
  notificacao_ao_zerar: boolean;
  texto_notificacao: string;
}

/** Estado de uma janela flutuante. */
export interface EstadoJanela {
  rotulo: string;
  tipo: "nota" | "foco";
  nota_id: string | null;
  x: number;
  y: number;
  largura: number;
  altura: number;
  monitor: string | null;
  aberta: boolean;
  fixada: boolean;
  protegida: boolean;
  /** false quando o Windows não permite esconder a janela da captura. */
  protecao_suportada: boolean;
  bolinha: boolean;
}

export type AcaoTimer = "iniciar" | "pausar" | "reiniciar" | "estender" | "definir";

/** Erros de concorrência começam com este prefixo. */
export const PREFIXO_CONFLITO = "conflito:";

export function ehConflito(erro: unknown): boolean {
  return mensagemDeErro(erro).startsWith(PREFIXO_CONFLITO);
}

/** Segundos restantes do timer (negativo = tempo esgotado), na hora local `agoraMs`. */
export function restanteSeg(timer: EstadoTimer, agoraMs: number): number {
  const corrido =
    timer.acumulado_seg + (timer.iniciado_em_ms === null ? 0 : (agoraMs - timer.iniciado_em_ms) / 1000);
  return Math.round(timer.duracao_seg - corrido);
}

function ehListaNotas(valor: unknown): valor is NotaAdesiva[] {
  return (
    Array.isArray(valor) &&
    valor.every((n) => typeof n === "object" && n !== null && typeof (n as Partial<NotaAdesiva>).id === "string")
  );
}

function ehEstadoFoco(valor: unknown): valor is EstadoFoco {
  if (typeof valor !== "object" || valor === null) return false;
  const f = valor as Partial<EstadoFoco>;
  return (
    typeof f.fila === "object" &&
    f.fila !== null &&
    Array.isArray(f.fila.pendentes) &&
    Array.isArray(f.fila.concluidas) &&
    typeof f.agora_ms === "number"
  );
}

// ---- Notas adesivas ----
export const stickyListar = () =>
  comandoSticky<NotaAdesiva[]>("sticky_listar", {}, {
    validar: ehListaNotas,
    mensagemFormatoInvalido: "O módulo Sticky Notes retornou uma resposta inválida. Atualize-o no Catálogo de módulos.",
  });
export const stickyCriar = (cor?: CorNota) => comandoSticky<NotaAdesiva>("sticky_criar", { cor });
export const stickySalvar = (id: string, corpo: string, versaoEsperada?: string) =>
  comandoSticky<NotaAdesiva>("sticky_salvar", { id, corpo, versao_esperada: versaoEsperada });
export const stickyDefinirCor = (id: string, cor: CorNota) =>
  comandoSticky<NotaAdesiva>("sticky_definir_cor", { id, cor });
export const stickyArquivar = (id: string, arquivada: boolean) =>
  comandoSticky<NotaAdesiva>("sticky_arquivar", { id, arquivada });
export const stickyExcluir = async (id: string): Promise<void> => {
  await comandoSticky<void>("sticky_excluir", { id });
  await janelaFlutuanteFechar(`nota-${id}`).catch(() => undefined);
};

// ---- Fila de Foco e timer ----
export const focoLer = () =>
  comandoSticky<EstadoFoco>("foco_ler", {}, {
    validar: ehEstadoFoco,
    mensagemFormatoInvalido: "O módulo Sticky Notes retornou um estado de Foco inválido. Atualize-o no Catálogo de módulos.",
  });
export const focoAdicionar = (titulo: string, duracaoMin?: number | null, horario?: string | null) =>
  comandoSticky<EstadoFoco>("foco_adicionar", { titulo, duracao_min: duracaoMin, horario });
/** `horario` nulo ou ausente remove o horário da tarefa. */
export const focoEditar = (
  indice: number,
  tituloEsperado: string,
  titulo: string,
  duracaoMin?: number | null,
  horario?: string | null,
) =>
  comandoSticky<EstadoFoco>("foco_editar", {
    indice,
    titulo_esperado: tituloEsperado,
    titulo,
    duracao_min: duracaoMin,
    horario,
  });
export const focoRemover = (indice: number, tituloEsperado: string) =>
  comandoSticky<EstadoFoco>("foco_remover", { indice, titulo_esperado: tituloEsperado });
export const focoMover = (de: number, para: number, tituloEsperado: string) =>
  comandoSticky<EstadoFoco>("foco_mover", { de, para, titulo_esperado: tituloEsperado });
export const focoPular = (tituloEsperado: string) =>
  comandoSticky<EstadoFoco>("foco_pular", { titulo_esperado: tituloEsperado });
export const focoConcluir = (tituloEsperado: string) =>
  comandoSticky<EstadoFoco>("foco_concluir", { titulo_esperado: tituloEsperado });
export const focoTimer = (acao: AcaoTimer, minutos?: number) =>
  comandoSticky<EstadoFoco>("foco_timer", { acao, minutos });

// ---- Configuração ----
export const stickyConfigLer = () => chamarComando<ConfigSticky>("sticky_config_ler");
export const stickyConfigSalvar = (config: ConfigSticky) =>
  chamarComando<ConfigSticky>("sticky_config_salvar", { config });

// ---- Janelas flutuantes ----
export const janelaNotaAbrir = (notaId: string) => chamarComando<EstadoJanela>("janela_nota_abrir", { notaId });
export const janelaFocoAbrir = () => chamarComando<EstadoJanela>("janela_foco_abrir");
export const janelaFlutuanteFechar = (rotulo: string) => chamarComando<void>("janela_flutuante_fechar", { rotulo });
export const janelaFlutuanteFixar = (rotulo: string, fixada: boolean) =>
  chamarComando<EstadoJanela>("janela_flutuante_fixar", { rotulo, fixada });
export const janelaFlutuanteProteger = (rotulo: string, protegida: boolean) =>
  chamarComando<EstadoJanela>("janela_flutuante_proteger", { rotulo, protegida });
export const janelaFlutuanteBolinha = (rotulo: string, bolinha: boolean) =>
  chamarComando<EstadoJanela>("janela_flutuante_bolinha", { rotulo, bolinha });
/** Canto da janela que fica parado quando ela muda de tamanho. */
export const ANCORA_JANELA = "cima-direita";
/** O Rust mantém o canto superior direito: a janela cresce para baixo e para a esquerda. */
export const janelaFlutuanteTamanho = (rotulo: string, largura: number, altura: number) =>
  chamarComando<void>("janela_flutuante_tamanho", { rotulo, largura, altura, ancora: ANCORA_JANELA });
export const janelasFlutuantesListar = () => chamarComando<EstadoJanela[]>("janelas_flutuantes_listar");
export const janelasNotasMostrar = (visiveis: boolean) =>
  chamarComando<void>("janelas_notas_mostrar", { visiveis });

// ---- Eventos ----
export const EVENTO_STICKY_MUDOU = "sticky-mudou";
export const EVENTO_FOCO_MUDOU = "foco-mudou";
export const EVENTO_FOCO_TEMPO_ESGOTADO = "foco-tempo-esgotado";
export const EVENTO_FOCO_HORARIO_CHEGOU = "foco-horario-chegou";
export const EVENTO_JANELAS_FLUTUANTES_MUDOU = "janelas-flutuantes-mudou";

export interface HorarioChegou {
  titulo: string;
  indice: number;
}

export type MudancaSticky = { nota: NotaAdesiva } | { excluida: string };

export const aoMudarSticky = (cb: (m: MudancaSticky) => void): Promise<UnlistenFn> =>
  listen<MudancaSticky>(EVENTO_STICKY_MUDOU, (e) => cb(e.payload));
export const aoMudarFoco = (cb: (f: EstadoFoco) => void): Promise<UnlistenFn> =>
  listen<EstadoFoco>(EVENTO_FOCO_MUDOU, (e) => cb(e.payload));
export const aoEsgotarTempo = (cb: (d: { titulo: string }) => void): Promise<UnlistenFn> =>
  listen<{ titulo: string }>(EVENTO_FOCO_TEMPO_ESGOTADO, (e) => cb(e.payload));
/** Chegou o horário de uma tarefa pendente (`indice` na lista de pendentes). */
export const aoHorarioChegar = (cb: (d: HorarioChegou) => void): Promise<UnlistenFn> =>
  listen<HorarioChegou>(EVENTO_FOCO_HORARIO_CHEGOU, (e) => cb(e.payload));
export const aoMudarJanelas = (cb: (j: EstadoJanela[]) => void): Promise<UnlistenFn> =>
  listen<EstadoJanela[]>(EVENTO_JANELAS_FLUTUANTES_MUDOU, (e) => cb(e.payload));
