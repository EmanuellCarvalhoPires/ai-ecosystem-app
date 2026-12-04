// Registro dos editores de nota abertos, por caminho. A casca usa o registro
// para salvar uma nota antes de fechar a aba ou todas antes de sair, para levar
// o editor a um destino dentro da nota e para acompanhar o sumário ao vivo.
import type { ItemSumario } from "../navegacao/sumario";
import type { Situacao } from "./salvamento";

/** Destino dentro de uma nota: linha (a partir de 1), título ou id de bloco. */
export interface DestinoNota {
  /** Linha a partir de 1. */
  linha?: number;
  titulo?: string;
  bloco?: string;
}

/** O que a casca pode pedir a um editor aberto. Os três últimos só existem no editor de notas. */
export interface ControleEditor {
  /** Salva já; devolve true se a nota ficou salva. */
  salvarAgora(): Promise<boolean>;
  situacao(): Situacao;
  focar(): void;
  /** Leva a seleção e a rolagem ao destino; false se o destino não existe. */
  irPara(destino: DestinoNota): boolean;
  /** Texto atual do editor (inclui o que ainda não foi salvo). */
  lerTexto?(): string;
  /** Insere o texto no cursor (ou no lugar da seleção) e devolve o foco ao editor. */
  inserirNoCursor?(texto: string): void;
  /**
   * Liga a prévia visual (valores só na tela, edição pausada) ou a desliga com `null`.
   * Nunca altera o texto da nota.
   */
  definirPrevia?(valores: ReadonlyMap<string, string> | null): void;
}

const editores = new Map<string, ControleEditor>();
/** Destinos pedidos antes de o editor da nota existir, por caminho. */
const destinosPendentes = new Map<string, DestinoNota>();
/** Último sumário publicado de cada nota. */
const sumarios = new Map<string, ItemSumario[]>();
/** Quem acompanha o sumário de cada nota. */
const assinantesSumario = new Map<string, Set<(itens: ItemSumario[]) => void>>();
/** Último texto publicado de cada nota (para o painel lateral contar as variáveis). */
const textos = new Map<string, string>();
/** Quem acompanha o texto de cada nota. */
const assinantesTexto = new Map<string, Set<(texto: string) => void>>();

/**
 * Registra o editor de uma nota. Devolve a função que cancela o registro; ela
 * só remove se o controle registrado ainda for este (outro editor do mesmo
 * caminho pode ter se registrado depois).
 */
export function registrarEditor(
  caminho: string,
  controle: ControleEditor,
): () => void {
  editores.set(caminho, controle);
  return () => {
    if (editores.get(caminho) === controle) editores.delete(caminho);
  };
}

/** Editor registrado para o caminho, se houver. */
export function obterEditor(caminho: string): ControleEditor | undefined {
  return editores.get(caminho);
}

/** Salva a nota antes de fechar; sem editor aberto não há o que salvar. */
export function salvarAntesDeFechar(caminho: string): Promise<boolean> {
  const controle = editores.get(caminho);
  if (!controle) return Promise.resolve(true);
  return controle.salvarAgora();
}

/** Salva todos os editores em paralelo; true só se todos ficaram salvos. */
export async function salvarTodos(): Promise<boolean> {
  const resultados = await Promise.all(
    [...editores.values()].map((controle) =>
      controle.salvarAgora().catch(() => false),
    ),
  );
  return resultados.every((ok) => ok);
}

/**
 * Leva a nota ao destino: com o editor aberto, já; senão o destino fica
 * pendente (substituindo o anterior do mesmo caminho) até o editor pedir.
 */
export function pedirDestino(caminho: string, destino: DestinoNota): void {
  const controle = editores.get(caminho);
  if (controle) {
    controle.irPara(destino);
    return;
  }
  destinosPendentes.set(caminho, destino);
}

/** Devolve e apaga o destino pendente da nota, se houver. */
export function retirarDestinoPendente(caminho: string): DestinoNota | undefined {
  const destino = destinosPendentes.get(caminho);
  destinosPendentes.delete(caminho);
  return destino;
}

/** Guarda o sumário mais recente da nota e avisa quem o acompanha. */
export function publicarSumario(caminho: string, itens: ItemSumario[]): void {
  sumarios.set(caminho, itens);
  const assinantes = assinantesSumario.get(caminho);
  if (!assinantes) return;
  for (const cb of [...assinantes]) cb(itens);
}

/** Último sumário publicado da nota (vazio se não houver). */
export function sumarioAtual(caminho: string): ItemSumario[] {
  return sumarios.get(caminho) ?? [];
}

/**
 * Acompanha o sumário da nota: chama `cb` já com o atual, se houver, e a cada
 * nova publicação. Devolve a função que cancela a assinatura.
 */
export function assinarSumario(
  caminho: string,
  cb: (itens: ItemSumario[]) => void,
): () => void {
  let assinantes = assinantesSumario.get(caminho);
  if (!assinantes) {
    assinantes = new Set();
    assinantesSumario.set(caminho, assinantes);
  }
  assinantes.add(cb);
  const atual = sumarios.get(caminho);
  if (atual) cb(atual);
  return () => {
    const conjunto = assinantesSumario.get(caminho);
    if (!conjunto) return;
    conjunto.delete(cb);
    if (conjunto.size === 0) assinantesSumario.delete(caminho);
  };
}

/** Apaga o sumário e o texto guardados da nota (o editor dela foi desmontado). */
export function esquecerSumario(caminho: string): void {
  sumarios.delete(caminho);
  textos.delete(caminho);
  for (const cb of [...(assinantesTexto.get(caminho) ?? [])]) cb("");
}

/** Guarda o texto mais recente da nota e avisa quem o acompanha. */
export function publicarTexto(caminho: string, texto: string): void {
  textos.set(caminho, texto);
  for (const cb of [...(assinantesTexto.get(caminho) ?? [])]) cb(texto);
}

/** Último texto publicado da nota ("" se não houver). */
export function textoPublicado(caminho: string): string {
  return textos.get(caminho) ?? "";
}

/** Acompanha o texto da nota: chama `cb` já com o atual, se houver, e a cada publicação. */
export function assinarTexto(caminho: string, cb: (texto: string) => void): () => void {
  let assinantes = assinantesTexto.get(caminho);
  if (!assinantes) {
    assinantes = new Set();
    assinantesTexto.set(caminho, assinantes);
  }
  assinantes.add(cb);
  const atual = textos.get(caminho);
  if (atual !== undefined) cb(atual);
  return () => {
    const conjunto = assinantesTexto.get(caminho);
    if (!conjunto) return;
    conjunto.delete(cb);
    if (conjunto.size === 0) assinantesTexto.delete(caminho);
  };
}
