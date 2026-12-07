// Helpers compartilhados de formatação e exibição para os componentes do módulo Git.

const CLASSES_LETRA_STATUS: Record<string, string> = {
  "!": "git-letra-conflito",
  M: "git-letra-M",
  A: "git-letra-A",
  U: "git-letra-A",
  D: "git-letra-D",
  R: "git-letra-R",
  C: "git-letra-R",
};

/**
 * Classe CSS da letra de status de arquivo no Git (`!`, `M`, `A`, `U`, `D`, `R`, `C`).
 * Quando `fallback === "M"`, códigos desconhecidos assumem estilo de modificado (histórico de commit).
 */
export function classeLetraStatus(codigo: string, fallback: "neutro" | "M" = "neutro"): string {
  const extra = CLASSES_LETRA_STATUS[codigo] ?? (fallback === "M" ? "git-letra-M" : "");
  return extra ? `git-letra-estado ${extra}` : "git-letra-estado";
}

/** Formata uma data ISO de forma compacta (`dd/mm/aa` ou `dd/mm/aaaa, hh:mm` com `comHora`). */
export function formatarDataCurta(iso: string, opcoes?: { comHora?: boolean }): string {
  if (!iso) return "";
  const data = new Date(iso);
  if (Number.isNaN(data.getTime())) {
    return opcoes?.comHora ? iso.slice(0, 16) : iso;
  }
  if (opcoes?.comHora) {
    return data.toLocaleString("pt-BR", {
      day: "2-digit",
      month: "2-digit",
      year: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }
  return data.toLocaleDateString("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    year: "2-digit",
  });
}

/** Formata uma data ISO completa no padrão local. */
export function formatarDataCompleta(iso: string): string {
  if (!iso) return "";
  const data = new Date(iso);
  if (Number.isNaN(data.getTime())) return iso;
  return data.toLocaleString("pt-BR");
}

/** Formata um timestamp em milissegundos para exibição em listas de versões. */
export function formatarDataMs(ms: number): string {
  const data = new Date(ms);
  if (Number.isNaN(data.getTime())) return "";
  return data.toLocaleString("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    year: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** Formata tamanho de arquivo em bytes, KB ou MB. */
export function formatarTamanho(bytes: number): string {
  const num = (v: number) => v.toLocaleString("pt-BR", { maximumFractionDigits: 1 });
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${num(bytes / 1024)} KB`;
  return `${num(bytes / (1024 * 1024))} MB`;
}

/** Separa um caminho relativo em nome do arquivo e pasta pai. */
export function dividirCaminho(caminho: string): { nome: string; pasta: string } {
  const idx = caminho.lastIndexOf("/");
  if (idx < 0) return { nome: caminho, pasta: "" };
  return { nome: caminho.slice(idx + 1), pasta: caminho.slice(0, idx) };
}
