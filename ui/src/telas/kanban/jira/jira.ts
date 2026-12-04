// Lógica pura da integração Jira no Kanban (resumos, prefixos e identificação de linhas).
import type {
  LinhaReferenciaJira,
  ResultadoAtualizacaoJira,
  Ticket,
} from "../apiKanban";

/** Resultado agregado de uma execução de importação no diálogo Jira. */
export interface ResultadoImportacaoJira {
  created: Ticket[];
  existing: Ticket[];
  failed: number;
  total: number;
}

/** Aviso e ação opcional resultantes de uma importação do Jira. */
export interface ResumoImportacaoJira {
  mensagem: string | null;
  tipo: "sucesso" | "info" | "aviso";
  abrirTicketCaminho: string | null;
}

/** Aviso resultante da atualização em lote dos tickets do Jira no quadro. */
export interface ResumoAtualizacaoJira {
  mensagem: string;
  tipo: "info" | "sucesso" | "aviso";
  duracaoMs?: number;
}

function chaveDoTicket(ticket: Pick<Ticket, "jira" | "key">): string {
  return ticket.jira?.key ?? ticket.key ?? "";
}

/** Monta a mensagem e eventual abertura de card após importar tickets do Jira (fiel a `board-view.ts`). */
export function resumoDaImportacao(resultados: ResultadoImportacaoJira): ResumoImportacaoJira {
  const { created, existing, failed, total } = resultados;

  if (total === 1 && existing.length === 1) {
    return {
      mensagem: `O ticket ${chaveDoTicket(existing[0])} já está no quadro. Abrindo o card.`,
      tipo: "info",
      abrirTicketCaminho: existing[0].filePath,
    };
  }

  if (total === 1 && created.length === 1) {
    return {
      mensagem: `Ticket ${chaveDoTicket(created[0])} importado do Jira.`,
      tipo: "sucesso",
      abrirTicketCaminho: null,
    };
  }

  if (created.length + existing.length > 0) {
    if (failed === 0 && existing.length === 0) {
      return {
        mensagem:
          created.length === 1
            ? "1 ticket importado do Jira."
            : `${created.length} tickets importados do Jira.`,
        tipo: "sucesso",
        abrirTicketCaminho: null,
      };
    }

    return {
      mensagem: `${created.length} importados, ${existing.length} já estavam no quadro, ${failed} com erro.`,
      tipo: failed > 0 ? "aviso" : "sucesso",
      abrirTicketCaminho: null,
    };
  }

  return {
    mensagem: null,
    tipo: "info",
    abrirTicketCaminho: null,
  };
}

/** Monta o aviso após atualizar todos os tickets do Jira do quadro (fiel a `board-view.ts`). */
export function resumoDaAtualizacaoJira(
  resultado: ResultadoAtualizacaoJira,
): ResumoAtualizacaoJira {
  if (resultado.updated + resultado.failed.length === 0) {
    return {
      mensagem: "Este quadro não tem tickets do Jira.",
      tipo: "info",
    };
  }

  if (resultado.failed.length === 0) {
    return {
      mensagem:
        resultado.updated === 1
          ? "1 ticket atualizado do Jira."
          : `${resultado.updated} tickets atualizados do Jira.`,
      tipo: "sucesso",
    };
  }

  const chaves = resultado.failed.map((f) => f.key);
  const exibidas = chaves.slice(0, 5).join(", ") + (chaves.length > 5 ? ", ..." : "");
  return {
    mensagem: `${resultado.updated} atualizados, ${chaves.length} com erro: ${exibidas}`,
    tipo: "aviso",
    duracaoMs: 10000,
  };
}

/** Prefixo do projeto de uma chave Jira ("ATL-437" -> "ATL"). */
export function prefixoDaChave(chave: string): string {
  const idx = chave.lastIndexOf("-");
  return (idx >= 0 ? chave.slice(0, idx) : chave).toUpperCase();
}

/** Identificador estável da linha no diálogo de importação para preservar escolha e estado. */
export function idDaLinhaJira(linha: LinhaReferenciaJira): string {
  if (linha.status === "erro" && !linha.instancia) {
    return `erro|${linha.chave}|${linha.erro ?? ""}`;
  }
  if (linha.status === "escolher") {
    return `escolher|${linha.chave}`;
  }
  return `resolvida|${linha.instancia ?? ""}|${linha.chave}`;
}
