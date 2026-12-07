// Tools de interface da busca com IA (AIE-72): a IA mostra as coisas na tela da pessoa. O backend
// valida tudo (credenciais, caminhos, quadros reais) e só então emite o evento `interface-ia` com a
// ação pronta; a casca ouve e executa. O mesmo evento vale para o botão "Mostrar de novo".
import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { chamarComando } from "../transporte/ipc";

export const EVENTO_INTERFACE_IA = "interface-ia";

/** Telas que a IA pode abrir: módulos da barra lateral e visões do painel de arquivos. */
export type NomeTela =
  | "status"
  | "grafo"
  | "inspector"
  | "segredos"
  | "templates"
  | "sessoes"
  | "stickynotes"
  | "relatorio"
  | "aprovacoes"
  | "configuracoes"
  | "aparencia"
  | "arquivos"
  | "busca"
  | "favoritos"
  | "tags";

const TELAS: readonly NomeTela[] = [
  "status",
  "grafo",
  "inspector",
  "segredos",
  "templates",
  "sessoes",
  "stickynotes",
  "relatorio",
  "aprovacoes",
  "configuracoes",
  "aparencia",
  "arquivos",
  "busca",
  "favoritos",
  "tags",
];

/** Visões do painel esquerdo; as outras telas são módulos da barra lateral. */
export const VISOES_DO_PAINEL: readonly NomeTela[] = ["arquivos", "busca", "favoritos", "tags"];

/** Ação já conferida pelo backend, como a casca a recebe. Caminhos são relativos ao cofre, com "/". */
export type AcaoInterfaceIa =
  | { acao: "destacar"; caminho: string; eh_pasta: boolean }
  | { acao: "abrir_arquivo"; caminho: string }
  | { acao: "abrir_pasta"; caminho: string }
  | { acao: "abrir_kanban"; quadro: string; ticket: string | null; coluna: string | null }
  | { acao: "abrir_tela"; tela: NomeTela }
  | { acao: "preencher_busca"; texto: string };

function texto(valor: unknown): string | null {
  return typeof valor === "string" && valor.trim() !== "" ? valor : null;
}

/** Valida o payload do evento (vem do backend, mas a casca não confia em forma nenhuma). */
export function lerAcaoInterface(payload: unknown): AcaoInterfaceIa | null {
  if (typeof payload !== "object" || payload === null) return null;
  const p = payload as Record<string, unknown>;
  switch (p.acao) {
    case "destacar": {
      const caminho = texto(p.caminho);
      return caminho === null ? null : { acao: "destacar", caminho, eh_pasta: p.eh_pasta === true };
    }
    case "abrir_arquivo": {
      const caminho = texto(p.caminho);
      return caminho === null ? null : { acao: "abrir_arquivo", caminho };
    }
    case "abrir_pasta": {
      const caminho = texto(p.caminho);
      return caminho === null ? null : { acao: "abrir_pasta", caminho };
    }
    case "abrir_kanban": {
      const quadro = texto(p.quadro);
      return quadro === null ? null : { acao: "abrir_kanban", quadro, ticket: texto(p.ticket), coluna: texto(p.coluna) };
    }
    case "abrir_tela":
      return typeof p.tela === "string" && (TELAS as readonly string[]).includes(p.tela)
        ? { acao: "abrir_tela", tela: p.tela as NomeTela }
        : null;
    case "preencher_busca": {
      const t = texto(p.texto);
      return t === null ? null : { acao: "preencher_busca", texto: t };
    }
    default:
      return null;
  }
}

let ultimoNumero = 0;

/**
 * Número de um pedido novo da IA para a interface. Cresce sempre, mesmo se a casca for montada de
 * novo, para a árvore e a busca (que guardam o último atendido) nunca tomarem um pedido novo por
 * velho.
 */
export function proximoNumeroDePedido(): number {
  ultimoNumero += 1;
  return ultimoNumero;
}

/** Ouve as ações que a IA pediu para mostrar na tela. */
export function ouvirAcoesInterface(aoReceber: (acao: AcaoInterfaceIa) => void): Promise<UnlistenFn> {
  return listen<unknown>(EVENTO_INTERFACE_IA, (e) => {
    const acao = lerAcaoInterface(e.payload);
    if (acao !== null) aoReceber(acao);
  });
}

/** Nomes das tools de interface, como a IA as chama (o botão "Mostrar de novo" vale para elas). */
export const TOOLS_DE_INTERFACE: readonly string[] = [
  "destacar_na_arvore",
  "abrir_arquivo",
  "abrir_pasta",
  "abrir_kanban",
  "abrir_tela",
  "preencher_busca",
  "abrir_no_windows",
];

export function ehToolDeInterface(tool: string): boolean {
  return TOOLS_DE_INTERFACE.includes(tool);
}

/**
 * Botão "Mostrar de novo": o módulo valida novamente a ação e emite `interface-ia` na casca.
 * Programas, scripts e documentos com macros nunca abrem por aqui, só pela proposta aprovada no chat.
 */
export async function interfaceMostrar(tool: string, args: unknown): Promise<string> {
  const resposta = await chamarComando<{ evento?: unknown; mensagem?: string }>("modulo_ui_comando", {
    id: "busca-ia-local",
    comando: "busca_interface_mostrar",
    argumentos: { tool, args },
  });
  if (resposta?.evento !== undefined) {
    await emit(EVENTO_INTERFACE_IA, resposta.evento);
  }
  return typeof resposta?.mensagem === "string" ? resposta.mensagem : "Ação exibida na tela.";
}
