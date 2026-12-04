// Lógica pura do modal e da seção de Skills do ticket (espelho de `skill-list.ts` do plugin).
import type {
  HarnessSkill,
  OrigemSkill,
  SkillDescoberta,
  SkillsFavoritas,
  SkillTicket,
} from "../apiKanban";

/** Ordem das abas de agentes no modal de skills. */
export const HARNESSES_SKILL: readonly HarnessSkill[] = ["claude", "antigravity"];

/** Item exibido na lista de skills de um agente. */
export interface ItemListaSkill {
  harness: HarnessSkill;
  name: string;
  description: string;
  origin?: OrigemSkill;
  plugin?: string;
  path?: string;
  ativa: boolean;
  ausente: boolean;
}

/** Nome exibido do agente (nomes próprios não traduzidos). */
export function rotuloHarness(harness: HarnessSkill): string {
  return harness === "claude" ? "Claude" : "Antigravity";
}

/** Passa para minúsculas e remove acentos para que "acao" case com "Ação". */
export function dobrarTexto(texto: string): string {
  return texto.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
}

/** Compara dois nomes de skill ignorando espaços extras e caixa. */
export function mesmoNomeSkill(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase();
}

/** Indica se a skill está marcada como favorita para o agente informado. */
export function ehFavorita(
  favoritas: SkillsFavoritas,
  harness: HarnessSkill,
  nome: string,
): boolean {
  return (favoritas[harness] ?? []).some((n) => mesmoNomeSkill(n, nome));
}

/**
 * Monta a lista de skills de `harness`: todas as descobertas no disco mais as
 * ativas do ticket ausentes do disco (`ausente: true`), preservadas sem descarte.
 */
export function construirListaDeSkills(
  descobertas: readonly SkillDescoberta[],
  ativas: readonly SkillTicket[],
  harness: HarnessSkill,
): ItemListaSkill[] {
  const ativasDoHarness = ativas.filter((s) => s.harness === harness);
  const estaAtiva = (nome: string) => ativasDoHarness.some((s) => mesmoNomeSkill(s.name, nome));

  const itens: ItemListaSkill[] = descobertas
    .filter((s) => s.harness === harness)
    .map((s) => ({
      harness,
      name: s.name,
      description: s.description,
      origin: s.origin,
      plugin: s.plugin,
      path: s.path,
      ativa: estaAtiva(s.name),
      ausente: false,
    }));

  for (const skill of ativasDoHarness) {
    if (itens.some((i) => mesmoNomeSkill(i.name, skill.name))) continue;
    itens.push({
      harness,
      name: skill.name,
      description: "",
      ativa: true,
      ausente: true,
    });
  }

  return itens;
}

/** Filtra por "Só ativadas" e por busca (ignora acentos/caixa; todas as palavras precisam casar). */
export function filtrarSkills(
  lista: readonly ItemListaSkill[],
  consulta: string,
  soAtivas: boolean,
): ItemListaSkill[] {
  const palavras = dobrarTexto(consulta).split(/\s+/).filter(Boolean);
  return lista.filter((item) => {
    if (soAtivas && !item.ativa) return false;
    if (palavras.length === 0) return true;
    const alvo = dobrarTexto(`${item.name} ${item.description}`);
    return palavras.every((p) => alvo.includes(p));
  });
}

function nomeCasaComPalavras(item: ItemListaSkill, palavras: readonly string[]): boolean {
  const nome = dobrarTexto(item.name);
  return palavras.every((p) => nome.includes(p));
}

/**
 * Ordena: favoritas primeiro; durante busca, quem casa no nome vem antes de
 * quem casa só na descrição; depois ordenação alfabética por nome.
 */
export function ordenarSkills(
  lista: readonly ItemListaSkill[],
  favoritas: SkillsFavoritas,
  consulta = "",
): ItemListaSkill[] {
  const palavras = dobrarTexto(consulta).split(/\s+/).filter(Boolean);
  const rank = (item: ItemListaSkill) =>
    palavras.length > 0 && nomeCasaComPalavras(item, palavras) ? 0 : 1;

  return [...lista].sort((a, b) => {
    const favA = ehFavorita(favoritas, a.harness, a.name);
    const favB = ehFavorita(favoritas, b.harness, b.name);
    if (favA !== favB) return favA ? -1 : 1;

    const porRank = rank(a) - rank(b);
    if (porRank !== 0) return porRank;

    return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  });
}

/** Aplica filtro e ordenação para exibição no modal de skills. */
export function skillsVisiveis(
  lista: readonly ItemListaSkill[],
  favoritas: SkillsFavoritas,
  consulta: string,
  soAtivas: boolean,
): ItemListaSkill[] {
  return ordenarSkills(filtrarSkills(lista, consulta, soAtivas), favoritas, consulta);
}
