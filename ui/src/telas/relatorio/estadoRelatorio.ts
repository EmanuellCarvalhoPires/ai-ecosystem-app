// Estado compartilhado entre a lista de bugs (painel esquerdo) e a tela do relatório. Fica em
// memória: o rascunho sobrevive à troca de aba, mas não ao fechamento do app.
import { criarArmazem, useArmazem } from "../../estado/armazem";
import { mensagemDeErro } from "../../transporte/ipc";
import { relatorioBugsListar, type Bug } from "./apiRelatorio";
import type { ArquivoRascunho } from "./pacoteBug";

export interface RascunhoBug {
  titulo: string;
  texto: string;
  arquivos: ArquivoRascunho[];
}

export interface EstadoTelaRelatorio {
  bugs: Bug[] | null;
  erroLista: string | null;
  carregando: boolean;
  busca: string;
  /** Bug aberto na tela; `null` mostra o formulário de bug novo. */
  idEscolhido: string | null;
  /** Bug recém-enviado, para destacar na lista. */
  idNovo: string | null;
  rascunho: RascunhoBug;
}

export const RASCUNHO_VAZIO: RascunhoBug = { titulo: "", texto: "", arquivos: [] };

const armazem = criarArmazem<EstadoTelaRelatorio>({
  bugs: null,
  erroLista: null,
  carregando: false,
  busca: "",
  idEscolhido: null,
  idNovo: null,
  rascunho: RASCUNHO_VAZIO,
});

function atualizar(parcial: Partial<EstadoTelaRelatorio>) {
  armazem.definir((atual) => ({ ...atual, ...parcial }));
}

export function useEstadoRelatorio(): EstadoTelaRelatorio {
  return useArmazem(armazem);
}

export function carregarBugs() {
  if (armazem.ler().carregando) return;
  atualizar({ carregando: true });
  relatorioBugsListar()
    .then((bugs) => atualizar({ bugs, erroLista: null, carregando: false }))
    .catch((e: unknown) => atualizar({ erroLista: mensagemDeErro(e), carregando: false }));
}

export function escolherBug(id: string | null) {
  atualizar({ idEscolhido: id });
}

export function definirBuscaBugs(busca: string) {
  atualizar({ busca });
}

export function mudarRascunho(parcial: Partial<RascunhoBug>) {
  armazem.definir((atual) => ({ ...atual, rascunho: { ...atual.rascunho, ...parcial } }));
}

export function lerRascunho(): RascunhoBug {
  return armazem.ler().rascunho;
}

/** Depois do envio: limpa o rascunho, põe o bug no topo da lista e o destaca por um instante. */
export function bugEnviado(bug: Bug) {
  armazem.definir((atual) => ({
    ...atual,
    rascunho: RASCUNHO_VAZIO,
    bugs: [bug, ...(atual.bugs ?? []).filter((b) => b.id !== bug.id)],
    idNovo: bug.id,
  }));
  setTimeout(() => {
    if (armazem.ler().idNovo === bug.id) atualizar({ idNovo: null });
  }, 2400);
}

/** Bugs que combinam com a busca (título ou texto). */
export function filtrarBugs(bugs: readonly Bug[], busca: string): Bug[] {
  const termo = busca.trim().toLowerCase();
  if (!termo) return [...bugs];
  return bugs.filter((b) => b.titulo.toLowerCase().includes(termo) || b.texto.toLowerCase().includes(termo));
}

/** Data e hora curtas no formato do Brasil. */
export function formatarDataHora(momento: string | null | undefined): string {
  if (!momento) return "";
  const data = new Date(momento);
  if (Number.isNaN(data.getTime())) return "";
  return data.toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
}
