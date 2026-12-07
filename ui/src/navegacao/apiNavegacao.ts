// Cliente dos comandos de navegação do cofre (src-tauri/src/navegacao.rs).
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ResultadoSalvar } from "../editor/apiNotas";

/** Pasta ou arquivo do cofre. */
export interface EntradaArvore {
  /** Caminho relativo ao cofre, com "/". */
  caminho: string;
  nome: string;
  extensao: string;
  eh_pasta: boolean;
  tamanho: number;
  mtime_ms: number;
}

/** Mudanças incrementais na árvore do cofre. */
export interface DeltaArvore {
  atualizadas: EntradaArvore[];
  removidas: string[];
}

/** Resultado da busca de notas; `linha` conta a partir de 1. */
export interface ResultadoBusca {
  caminho: string;
  nome: string;
  linha: number | null;
  trecho: string | null;
  secao_titulo: string | null;
}

/** Tag e quantas notas a usam (ela ou uma subtag). */
export interface TagContagem {
  tag: string;
  total: number;
}

/** Ponto da nota de origem que aponta para a nota; `linha` conta a partir de 1. */
export interface Ocorrencia {
  linha: number | null;
  texto: string;
}

/** Nota que menciona outra, com as ocorrências. */
export interface Mencao {
  origem: string;
  ocorrencias: Ocorrencia[];
}

/** Link que sai da nota; `destino` é null quando não resolve. */
export interface LinkSaida {
  link: string;
  destino: string | null;
  linha: number | null;
}

/** Cabeçalho da nota. */
export interface CabecalhoNota {
  nivel: number;
  titulo: string;
  /** Linha a partir de 0, como o parser. */
  linha: number;
}

/** Opções do grafo; `centro` com `profundidade` (1 a 5) monta o grafo local. */
export interface OpcoesGrafo {
  incluir_anexos: boolean;
  incluir_tags: boolean;
  incluir_orfas: boolean;
  incluir_nao_resolvidos: boolean;
  filtro_caminho: string | null;
  centro: string | null;
  profundidade: number;
}

/** Nó do grafo. */
export interface NoGrafo {
  id: string;
  rotulo: string;
  tipo: "nota" | "anexo" | "tag" | "nao-resolvido";
  grau: number;
}

/** Ligação de `de` para `para` (ids de nós). */
export interface ArestaGrafo {
  de: string;
  para: string;
}

/** Grafo de ligações do cofre; `truncado` indica que passou do limite de nós. */
export interface Grafo {
  nos: NoGrafo[];
  arestas: ArestaGrafo[];
  truncado: boolean;
}

/** Arquivo que mudou de caminho. */
export interface ArquivoMovido {
  de: string;
  para: string;
}

/** O que aconteceu ao renomear ou mover um arquivo ou pasta. */
export interface RelatorioRenomeacao {
  de: string;
  para: string;
  eh_pasta: boolean;
  movidos: ArquivoMovido[];
  links_atualizados: number;
  notas_atualizadas: string[];
  notas_com_conflito: string[];
  notas_com_erro: string[];
}

/** Versão guardada no histórico de um arquivo. */
export interface VersaoHistorico {
  id: string;
  momento_ms: number;
  tamanho: number;
}

/** Arquivo favorito. */
export interface Favorito {
  caminho: string;
  titulo: string | null;
}

/** O que mudou no cofre; `tudo` é true quando os caminhos não são conhecidos. */
export interface MudancaCofre {
  caminhos: string[];
  tudo: boolean;
}

/** Pastas e arquivos do cofre. */
export function cofreArvore(): Promise<EntradaArvore[]> {
  return invoke<EntradaArvore[]>("cofre_arvore");
}

/** Mudanças incrementais na árvore do cofre para os caminhos informados. */
export function cofreArvoreDelta(caminhos: string[]): Promise<DeltaArvore> {
  return invoke<DeltaArvore>("cofre_arvore_delta", { caminhos });
}

/** Caminho absoluto da pasta do cofre no sistema de arquivos. */
export function cofreCaminho(): Promise<string> {
  return invoke<string>("cofre_caminho");
}

/** Busca notas por texto. */
export function cofreBuscar(
  consulta: string,
  limite: number,
): Promise<ResultadoBusca[]> {
  return invoke<ResultadoBusca[]>("cofre_buscar", { consulta, limite });
}

/** Tags do cofre com a contagem de notas. */
export function cofreTags(): Promise<TagContagem[]> {
  return invoke<TagContagem[]>("cofre_tags");
}

/** Notas que têm a tag ou uma subtag dela. */
export function cofreNotasDaTag(tag: string): Promise<string[]> {
  return invoke<string[]>("cofre_notas_da_tag", { tag });
}

/** Notas que mencionam a nota. */
export function notaMencoes(caminho: string): Promise<Mencao[]> {
  return invoke<Mencao[]>("nota_mencoes", { caminho });
}

/** Links que saem da nota. */
export function notaLinksSaida(caminho: string): Promise<LinkSaida[]> {
  return invoke<LinkSaida[]>("nota_links_saida", { caminho });
}

/** Cabeçalhos da nota. */
export function notaCabecalhos(caminho: string): Promise<CabecalhoNota[]> {
  return invoke<CabecalhoNota[]>("nota_cabecalhos", { caminho });
}

/** Grafo de ligações do cofre. */
export function cofreGrafo(opcoes: OpcoesGrafo): Promise<Grafo> {
  return invoke<Grafo>("cofre_grafo", { opcoes });
}

/** Renomeia ou move um arquivo ou pasta, atualizando os links das outras notas. */
export function arquivoRenomear(
  de: string,
  para: string,
): Promise<RelatorioRenomeacao> {
  return invoke<RelatorioRenomeacao>("arquivo_renomear", { de, para });
}

/** Cria uma pasta; devolve o caminho normalizado. */
export function pastaCriar(caminho: string): Promise<string> {
  return invoke<string>("pasta_criar", { caminho });
}

/** Move um arquivo ou pasta para a lixeira do cofre; devolve o caminho dentro da lixeira. */
export function arquivoExcluir(caminho: string): Promise<string> {
  return invoke<string>("arquivo_excluir", { caminho });
}

/** Versões guardadas de um arquivo, da mais nova para a mais antiga. */
export function historicoListar(caminho: string): Promise<VersaoHistorico[]> {
  return invoke<VersaoHistorico[]>("historico_listar", { caminho });
}

/** Conteúdo de uma versão guardada. */
export function historicoLer(caminho: string, id: string): Promise<string> {
  return invoke<string>("historico_ler", { caminho, id });
}

/** Volta o arquivo para uma versão guardada. */
export function historicoRestaurar(
  caminho: string,
  id: string,
): Promise<ResultadoSalvar> {
  return invoke<ResultadoSalvar>("historico_restaurar", { caminho, id });
}

/** Favoritos do app (importa os do Obsidian na primeira leitura). */
export function favoritosLer(): Promise<Favorito[]> {
  return invoke<Favorito[]>("favoritos_ler");
}

/** Salva a lista de favoritos; devolve a lista limpa. */
export function favoritosSalvar(itens: Favorito[]): Promise<Favorito[]> {
  return invoke<Favorito[]>("favoritos_salvar", { itens });
}

/** Abre a nota diária do dia (cria pelo molde se não existir); devolve o caminho. */
export function notaDiaria(): Promise<string> {
  return invoke<string>("nota_diaria");
}

/** Evento que avisa de mudanças nos arquivos do cofre. */
export const EVENTO_COFRE = "cofre-mudou";

/** Chama `callback` a cada mudança no cofre. */
export function aoMudarCofre(
  callback: (m: MudancaCofre) => void,
): Promise<UnlistenFn> {
  return listen<MudancaCofre>(EVENTO_COFRE, (evento) => callback(evento.payload));
}
