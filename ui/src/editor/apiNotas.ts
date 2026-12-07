// Cliente dos comandos do editor de notas (src-tauri/src/notas.rs).
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** Fim de linha do arquivo da nota. */
export type FimDeLinha = "lf" | "crlf" | "misto";

/** Nota lida do cofre, pronta para o editor. */
export interface NotaLida {
  caminho: string;
  texto: string;
  fim_de_linha: FimDeLinha;
  bom: boolean;
  versao: string;
  tamanho: number;
  mtime_ms: number;
  somente_leitura: boolean;
  motivo_somente_leitura: string | null;
}

/** Resultado de salvar: gravado ou conflito com o arquivo em disco. */
export type ResultadoSalvar =
  | { resultado: "gravado"; versao: string; mtime_ms: number }
  | { resultado: "conflito"; versao_disco: string | null };

/** Versão atual de uma nota no disco. */
export interface VersaoNota {
  versao: string;
  mtime_ms: number;
}

/** Sugestão de nota para o seletor de notas. */
export interface SugestaoNota {
  caminho: string;
  nome: string;
  pasta: string;
  alias: string | null;
}

/** Sugestão de link para o autocompletar de `[[`. */
export interface SugestaoLink {
  texto_link: string;
  exibicao: string;
  caminho: string;
  pasta: string;
  alias: string | null;
}

/** Título (cabeçalho Markdown) de uma nota. */
export interface TituloNota {
  nivel: number;
  texto: string;
}

/** Valor tipado de uma propriedade do frontmatter. */
export type ValorPropriedade =
  | { tipo: "texto"; valor: string }
  | { tipo: "numero"; valor: number }
  | { tipo: "booleano"; valor: boolean }
  | { tipo: "lista"; valor: string[] }
  | { tipo: "data"; valor: string }
  | { tipo: "data_hora"; valor: string }
  | { tipo: "nulo" }
  | { tipo: "complexo"; valor: unknown };

/** Uma propriedade de topo do frontmatter. */
export interface Propriedade {
  chave: string;
  valor: ValorPropriedade;
}

/** Propriedades lidas de um texto. */
export interface Propriedades {
  existe: boolean;
  valida: boolean;
  erro: string | null;
  itens: Propriedade[];
}

/** Edição de uma propriedade do frontmatter. */
export type EdicaoPropriedade =
  | { acao: "definir"; chave: string; valor: ValorPropriedade }
  | { acao: "remover"; chave: string }
  | { acao: "renomear"; de: string; para: string };

/** Proposta de novo texto para uma nota, feita por um agente. */
export interface Proposta {
  id: string;
  caminho: string;
  texto_proposto: string;
  versao_base: string;
  origem: string;
  motivo: string | null;
  criada_em: string;
}

/** Arquivo copiado para a pasta de anexos do cofre. */
export interface AnexoCriado {
  /** Caminho relativo ao cofre, com "/" (ex.: "Anexos/foto.png"). */
  caminho: string;
  nome: string;
  tamanho: number;
  /** Indica se o anexo entra como embed (`![[...]]`). */
  eh_midia: boolean;
}

/** TTL curto para a semente de nota recém-criada (evita um segundo IPC `nota_ler` imediato). */
const TTL_NOTA_INICIAL_MS = 10_000;

interface SementeNota {
  nota: NotaLida;
  expiraEm: number;
}

const sementesNotaInicial = new Map<string, SementeNota>();

/**
 * Guarda em memória uma `NotaLida` recém-criada para que o `EditorNota` renderize no mesmo frame
 * sem esperar um segundo `nota_ler`. Uso único, com expiração curta.
 */
export function semearNotaInicial(nota: NotaLida): void {
  sementesNotaInicial.set(nota.caminho, {
    nota,
    expiraEm: Date.now() + TTL_NOTA_INICIAL_MS,
  });
}

/**
 * Consome (uma única vez) a `NotaLida` recém-criada para `caminho`, se ainda válida.
 */
export function consumirNotaInicial(caminho: string): NotaLida | null {
  const semente = sementesNotaInicial.get(caminho);
  if (!semente) return null;
  sementesNotaInicial.delete(caminho);
  if (Date.now() > semente.expiraEm) return null;
  return semente.nota;
}

/** Lê uma nota do cofre. */
export function notaLer(caminho: string): Promise<NotaLida> {
  return invoke<NotaLida>("nota_ler", { caminho });
}

/** Salva uma nota se o disco ainda estiver na versão base. */
export function notaSalvar(
  caminho: string,
  texto: string,
  fimDeLinha: FimDeLinha,
  bom: boolean,
  versaoBase: string,
): Promise<ResultadoSalvar> {
  return invoke<ResultadoSalvar>("nota_salvar", {
    caminho,
    texto,
    fimDeLinha,
    bom,
    versaoBase,
  });
}

/** Normaliza o fim de linha de uma nota (padrão LF), salva no disco e devolve a nota liberada para edição. */
export function notaNormalizarFimDeLinha(
  caminho: string,
  versaoBase: string,
  fimDeLinha: Exclude<FimDeLinha, "misto"> = "lf",
): Promise<NotaLida> {
  return invoke<NotaLida>("nota_normalizar_fim_de_linha", {
    caminho,
    fimDeLinha,
    versaoBase,
  });
}

/** Versão atual da nota no disco, ou null se ela não existe. */
export function notaVersao(caminho: string): Promise<VersaoNota | null> {
  return invoke<VersaoNota | null>("nota_versao", { caminho });
}

/** Localiza no cofre uma nota que foi movida ou renomeada fora do editor. */
export function notaLocalizarMovida(
  caminhoAntigo: string,
  versaoBase: string,
  textoAtual: string,
): Promise<string | null> {
  return invoke<string | null>("nota_localizar_movida", {
    caminhoAntigo,
    versaoBase,
    textoAtual,
  });
}

/** Cria uma nota nova com o texto inicial. */
export function notaCriar(
  caminho: string,
  textoInicial: string,
): Promise<NotaLida> {
  return invoke<NotaLida>("nota_criar", { caminho, textoInicial });
}

/** Cria uma nota vazia chamada "Sem título" na raiz do cofre. */
export function notaNova(): Promise<NotaLida> {
  return invoke<NotaLida>("nota_nova");
}

/** Tamanho máximo de anexo aceito pelo backend (200 MB). */
export const LIMITE_ANEXO_BYTES = 200 * 1024 * 1024;

/** Copia o arquivo `origem` para a pasta de anexos do cofre, sem sobrescrever. */
export function notaAnexar(origem: string): Promise<AnexoCriado> {
  return invoke<AnexoCriado>("nota_anexar", { origem });
}

/** Grava um arquivo enviado em memória para a pasta de anexos do cofre, sem sobrescrever. */
export async function notaAnexarBytes(arquivo: File): Promise<AnexoCriado> {
  if (arquivo.size > LIMITE_ANEXO_BYTES) {
    throw new Error("O arquivo ultrapassa o limite de 200 MB para anexos.");
  }
  const bytes = new Uint8Array(await arquivo.arrayBuffer());
  if (bytes.byteLength > LIMITE_ANEXO_BYTES) {
    throw new Error("O arquivo ultrapassa o limite de 200 MB para anexos.");
  }
  return invoke<AnexoCriado>("nota_anexar_bytes", bytes, {
    headers: {
      "x-nome": encodeURIComponent(arquivo.name || "anexo"),
    },
  });
}

/** Sugere notas pelo nome. */
export function notasSugerir(
  consulta: string,
  limite: number,
): Promise<SugestaoNota[]> {
  return invoke<SugestaoNota[]>("notas_sugerir", { consulta, limite });
}

/** Sugere links para o autocompletar de `[[`. */
export function linksSugerir(
  consulta: string,
  origem: string,
  limite: number,
): Promise<SugestaoLink[]> {
  return invoke<SugestaoLink[]>("links_sugerir", { consulta, origem, limite });
}

/** Resolve um link para o caminho da nota, ou null se não existir. */
export function linkResolver(
  link: string,
  origem: string,
): Promise<string | null> {
  return invoke<string | null>("link_resolver", { link, origem });
}

/** Lista os títulos de uma nota. */
export function notaTitulos(caminho: string): Promise<TituloNota[]> {
  return invoke<TituloNota[]>("nota_titulos", { caminho });
}

/** Propriedade que existe no cofre, para sugerir ao criar uma nova. */
export interface PropriedadeConhecida {
  chave: string;
  /** "texto", "lista", "numero", "booleano", "data" ou "data_hora". */
  tipo: string;
  usos: number;
}

/** Todas as propriedades do cofre (das notas e do types.json do Obsidian), em ordem alfabética. */
export function propriedadesConhecidas(): Promise<PropriedadeConhecida[]> {
  return invoke<PropriedadeConhecida[]>("propriedades_conhecidas");
}

/** Lê as propriedades do frontmatter de um texto. */
export function propriedadesLer(texto: string): Promise<Propriedades> {
  return invoke<Propriedades>("propriedades_ler", { texto });
}

/** Aplica uma edição de propriedade ao texto e devolve o texto novo. */
export function propriedadesAplicar(
  texto: string,
  edicao: EdicaoPropriedade,
): Promise<string> {
  return invoke<string>("propriedades_aplicar", { texto, edicao });
}

/** Lista as propostas pendentes, de uma nota ou de todas. */
export function propostasListar(caminho?: string | null): Promise<Proposta[]> {
  return invoke<Proposta[]>("propostas_listar", { caminho: caminho ?? null });
}

/** Evento da janela que avisa que a lista de propostas pendentes mudou (AIE-57). */
export const EVENTO_PROPOSTAS_MUDARAM = "aie:propostas-mudaram";

/** Avisa a casca (sino de Aprovações) que uma proposta foi aceita ou recusada. */
export function avisarMudancaDePropostas(): void {
  if (typeof window !== "undefined") window.dispatchEvent(new Event(EVENTO_PROPOSTAS_MUDARAM));
}

/** Descarta uma proposta (aceita ou recusada); devolve se ela existia. */
export async function propostaDescartar(id: string): Promise<boolean> {
  try {
    return await invoke<boolean>("proposta_descartar", { id });
  } finally {
    avisarMudancaDePropostas();
  }
}

/** Total de notas do cofre no índice. */
export function cofreNotasTotal(): Promise<number> {
  return invoke<number>("cofre_notas_total");
}

/** Nome do evento que avisa de uma proposta nova. */
export const EVENTO_PROPOSTA = "proposta-pedida";

/** Escuta as propostas novas; devolve a função que cancela a escuta. */
export function aoPedirProposta(
  callback: (proposta: Proposta) => void,
): Promise<UnlistenFn> {
  return listen<Proposta>(EVENTO_PROPOSTA, (evento) =>
    callback(evento.payload),
  );
}
