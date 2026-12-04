// Paletas de cores vindas dos dados do Kanban (etiquetas, capas de ticket e avatares).

/** Etiqueta padrão do Kanban com nome e cor hex associada aos dados. */
export interface EtiquetaPadrao {
  nome: string;
  cor: string;
}

/** Etiquetas padrão oferecidas ao criar ou colorir etiquetas. */
export const ETIQUETAS_PADRAO: readonly EtiquetaPadrao[] = [
  { nome: "Bug", cor: "#eb5a46" },
  { nome: "Feature", cor: "#0079bf" },
  { nome: "Melhoria", cor: "#61bd4f" },
  { nome: "Urgente", cor: "#ff9f1a" },
  { nome: "Design", cor: "#c377e0" },
  { nome: "Documentação", cor: "#00c2e0" },
];

/** Cores de capa disponíveis nos dados do ticket. */
export const CORES_CAPA: readonly string[] = [
  "#2abb7f",
  "#e2b203",
  "#faa53d",
  "#f87168",
  "#9f8fef",
  "#579dff",
  "#6cc3e0",
  "#94c748",
  "#e774bb",
  "#8590a2",
];

/** Cores determinísticas de avatar de membros (contraste AA com texto claro). */
export const CORES_AVATAR: readonly string[] = [
  "#1f845a",
  "#0079bf",
  "#a35c00",
  "#b04632",
  "#89609e",
  "#b0407a",
  "#007a92",
];

/** Devolve uma cor estável da paleta de avatares para um nome de membro. */
export function corDoAvatar(nome: string): string {
  let hash = 0;
  for (let i = 0; i < nome.length; i++) {
    hash = nome.charCodeAt(i) + ((hash << 5) - hash);
  }
  return CORES_AVATAR[Math.abs(hash) % CORES_AVATAR.length];
}

/** Extrai até duas iniciais em maiúsculas de um nome de membro. */
export function iniciaisDoNome(nome: string): string {
  return (nome || "U")
    .trim()
    .split(/\s+/)
    .map((parte) => parte[0])
    .slice(0, 2)
    .join("")
    .toUpperCase();
}
