// Lógica pura dos diálogos "Criar Board Kanban" e "Criar Canvas" do menu de pasta da árvore
// (AIE-60): validação de nome, editor de colunas e o texto de um canvas vazio.
import { erroDeNome } from "./arvore";

/** Texto de um canvas vazio, no leiaute do Obsidian (tabulação, sem quebra no final). */
export const CANVAS_VAZIO = '{\n\t"nodes":[],\n\t"edges":[]\n}';

/** Nome reservado: a seção de arquivados do quadro usa este título. */
const COLUNA_RESERVADA = "arquivados";

/** Uma coluna no editor; `id` é só da tela (a chave do item na lista). */
export interface ColunaEditavel {
  id: number;
  nome: string;
  concluida: boolean;
}

/** Colunas que o quadro novo traz, com a de conclusão já marcada. */
export function colunasIniciais(): ColunaEditavel[] {
  return [
    { id: 1, nome: "Backlog", concluida: false },
    { id: 2, nome: "Em Andamento", concluida: false },
    { id: 3, nome: "Concluído", concluida: true },
  ];
}

/**
 * Erro do nome digitado para o arquivo novo, ou null. `existentes` são os nomes (com extensão) que
 * já estão na pasta; a comparação ignora maiúsculas, como o sistema de arquivos do Windows.
 */
export function erroDeNomeNovo(
  nome: string,
  extensao: string,
  existentes: ReadonlySet<string>,
  rotuloItem: string,
): string | null {
  const aparado = nome.trim();
  const erro = erroDeNome(aparado);
  if (erro !== null) return erro;
  const alvo = `${aparado}${extensao}`.toLowerCase();
  for (const existente of existentes) {
    if (existente.toLowerCase() === alvo) return `Já existe ${rotuloItem} com esse nome nesta pasta.`;
  }
  return null;
}

/** Nome sem a extensão, se o usuário a digitou (".md" ou ".canvas", sem diferenciar maiúsculas). */
export function nomeSemExtensao(nome: string, extensao: string): string {
  const aparado = nome.trim();
  return aparado.toLowerCase().endsWith(extensao.toLowerCase()) && aparado.length > extensao.length
    ? aparado.slice(0, -extensao.length)
    : aparado;
}

/** Próximo id livre para uma coluna nova. */
function proximoId(colunas: readonly ColunaEditavel[]): number {
  return colunas.reduce((maior, c) => Math.max(maior, c.id), 0) + 1;
}

/** Acrescenta uma coluna vazia no fim. */
export function adicionarColuna(colunas: readonly ColunaEditavel[]): ColunaEditavel[] {
  return [...colunas, { id: proximoId(colunas), nome: "", concluida: false }];
}

/** Remove a coluna. */
export function removerColuna(colunas: readonly ColunaEditavel[], id: number): ColunaEditavel[] {
  return colunas.filter((c) => c.id !== id);
}

/** Troca o nome da coluna. */
export function renomearColuna(
  colunas: readonly ColunaEditavel[],
  id: number,
  nome: string,
): ColunaEditavel[] {
  return colunas.map((c) => (c.id === id ? { ...c, nome } : c));
}

/** Liga ou desliga a marca de coluna de conclusão (pode haver várias). */
export function alternarConclusao(colunas: readonly ColunaEditavel[], id: number): ColunaEditavel[] {
  return colunas.map((c) => (c.id === id ? { ...c, concluida: !c.concluida } : c));
}

/** Move a coluna uma posição para cima (-1) ou para baixo (+1). */
export function moverColuna(
  colunas: readonly ColunaEditavel[],
  id: number,
  passo: -1 | 1,
): ColunaEditavel[] {
  const de = colunas.findIndex((c) => c.id === id);
  const para = de + passo;
  if (de < 0 || para < 0 || para >= colunas.length) return [...colunas];
  const copia = [...colunas];
  [copia[de], copia[para]] = [copia[para], copia[de]];
  return copia;
}

/** Resultado da conferência das colunas: erro de cada coluna (por id) e erro geral da lista. */
export interface ErrosColunas {
  porId: ReadonlyMap<number, string>;
  geral: string | null;
}

/** Confere nome vazio, repetido (sem diferenciar maiúsculas), reservado e lista vazia. */
export function errosDasColunas(colunas: readonly ColunaEditavel[]): ErrosColunas {
  const porId = new Map<number, string>();
  const vistos = new Set<string>();
  for (const coluna of colunas) {
    const nome = coluna.nome.trim();
    if (nome === "") {
      porId.set(coluna.id, "Informe o nome da coluna.");
      continue;
    }
    if (nome.toLowerCase() === COLUNA_RESERVADA) {
      porId.set(coluna.id, `"${nome}" é um nome reservado do quadro.`);
      continue;
    }
    const chave = nome.toLowerCase();
    if (vistos.has(chave)) {
      porId.set(coluna.id, "Já existe uma coluna com esse nome.");
    } else {
      vistos.add(chave);
    }
  }
  return { porId, geral: colunas.length === 0 ? "O quadro precisa de pelo menos uma coluna." : null };
}

/** Colunas no formato que o backend espera (nomes aparados). */
export function colunasParaEnvio(
  colunas: readonly ColunaEditavel[],
): { nome: string; concluida: boolean }[] {
  return colunas.map((c) => ({ nome: c.nome.trim(), concluida: c.concluida }));
}
