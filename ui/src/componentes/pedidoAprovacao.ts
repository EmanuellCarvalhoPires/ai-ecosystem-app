// Lógica pura dos pedidos de aprovação: prazo até a recusa automática, efeito e risco da tool,
// argumentos legíveis. Sem DOM nem Tauri, para poder ser testada.

/** Tempo que o porteiro espera uma decisão antes de recusar sozinho (`ESPERA_APROVACAO_PADRAO`, 120 s). */
export const PRAZO_APROVACAO_SEGUNDOS = 120;

/** Segundos que faltam para a recusa automática (nunca negativo). Data inválida conta como prazo cheio. */
export function segundosRestantes(
  criadoEm: string,
  agora: number,
  prazoSegundos: number = PRAZO_APROVACAO_SEGUNDOS,
): number {
  const criado = new Date(criadoEm).getTime();
  if (Number.isNaN(criado)) return prazoSegundos;
  const restante = Math.ceil((criado + prazoSegundos * 1000 - agora) / 1000);
  return Math.max(0, Math.min(prazoSegundos, restante));
}

/** "1:50" para 110 segundos; "0:05" para 5. */
export function formatarContagem(segundos: number): string {
  const total = Math.max(0, Math.floor(segundos));
  const minutos = Math.floor(total / 60);
  const resto = total % 60;
  return `${minutos}:${String(resto).padStart(2, "0")}`;
}

/** Fração do prazo que ainda resta, de 0 a 1. */
export function fracaoRestante(segundos: number, prazoSegundos: number = PRAZO_APROVACAO_SEGUNDOS): number {
  if (prazoSegundos <= 0) return 0;
  return Math.max(0, Math.min(1, segundos / prazoSegundos));
}

/** Limite de tempo que merece aviso falado para leitores de tela (60, 30, 10 ou 0), ou `null`. */
export function limiteDeAnuncio(segundos: number): number | null {
  for (const limite of [0, 10, 30, 60]) {
    if (segundos <= limite) return limite;
  }
  return null;
}

/** Frase do aviso falado para um limite de tempo. */
export function frasePrazo(limite: number): string {
  if (limite <= 0) return "O prazo acabou. A chamada foi recusada.";
  return `Faltam menos de ${limite} segundos para a recusa automática.`;
}

/** Quanto uma tool pode mexer fora do app. */
export type Risco = "leitura" | "gravacao" | "externo" | "destrutivo" | "indefinido";

/** Descrição legível de um pedido. */
export interface DescricaoPedido {
  /** Continuação de "{agente} quer ...": "gravar uma nota". */
  acao: string;
  /** O que acontece se aprovar. */
  efeito: string;
  risco: Risco;
  rotuloRisco: string;
  /** Nome da tool para humanos: "obsidian write note" vira "Obsidian write note". */
  nomeLegivel: string;
}

const ROTULOS_RISCO: Record<Risco, string> = {
  leitura: "Só leitura",
  gravacao: "Altera dados",
  externo: "Envia para fora",
  destrutivo: "Pode apagar",
  indefinido: "Efeito desconhecido",
};

const EFEITOS_RISCO: Record<Risco, string> = {
  leitura: "Só lê informações. Não altera nada.",
  gravacao: "Pode criar ou alterar notas, arquivos ou configurações.",
  externo: "Envia dados a um serviço fora deste computador e pode usar segredos do cofre.",
  destrutivo: "Pode apagar ou remover dados, e talvez não haja como desfazer.",
  indefinido: "O app não sabe classificar esta tool. Confira os detalhes técnicos antes de aprovar.",
};

interface ToolConhecida {
  acao: string;
  risco: Risco;
  efeito?: string;
}

/** Tools que o app conhece pelo nome; as demais são classificadas pelas palavras do nome. */
const TOOLS_CONHECIDAS: Record<string, ToolConhecida> = {
  http_request: {
    acao: "fazer uma chamada HTTP",
    risco: "externo",
    efeito: "Envia uma requisição a um servidor da internet, podendo usar segredos do cofre.",
  },
  run_command: { acao: "executar um comando no computador", risco: "destrutivo", efeito: "Roda um comando no seu computador, que pode alterar ou apagar qualquer coisa." },
  ecosystem_run_script: { acao: "executar um script do cofre", risco: "destrutivo", efeito: "Roda um script no seu computador, que pode alterar ou apagar arquivos." },
  run_ai_script: { acao: "executar um script do cofre", risco: "destrutivo", efeito: "Roda um script no seu computador, que pode alterar ou apagar arquivos." },
  write_to_file: { acao: "gravar um arquivo", risco: "gravacao" },
  write_file: { acao: "gravar um arquivo", risco: "gravacao" },
  edit_file: { acao: "editar um arquivo", risco: "gravacao" },
  replace_file_content: { acao: "editar um arquivo", risco: "gravacao" },
  multi_replace_file_content: { acao: "editar um arquivo", risco: "gravacao" },
  view_file: { acao: "ler um arquivo", risco: "leitura" },
  propor_edicao_nota: { acao: "propor uma edição de nota", risco: "gravacao", efeito: "Propõe uma mudança numa nota. Nada é gravado até você aceitar a proposta no editor." },
  create_note_from_template: { acao: "criar uma nota a partir de um molde", risco: "gravacao" },
  write_note: { acao: "gravar uma nota", risco: "gravacao" },
  obsidian_write_note: { acao: "gravar uma nota", risco: "gravacao" },
  obsidian_delete_note: { acao: "apagar uma nota", risco: "destrutivo" },
  delete_note: { acao: "apagar uma nota", risco: "destrutivo" },
  list_secrets: { acao: "listar os nomes dos segredos", risco: "leitura", efeito: "Lê só os nomes e os hosts permitidos dos segredos. Nenhum valor é mostrado." },
};

const PALAVRAS_DESTRUTIVAS = ["delete", "remove", "trash", "destroy", "drop", "erase", "purge", "wipe", "kill", "apagar", "excluir", "remover", "deletar", "lixeira"];
const PALAVRAS_EXTERNAS = ["http", "request", "send", "post", "push", "publish", "upload", "webhook", "telegram", "email", "mail", "enviar", "publicar"];
const PALAVRAS_GRAVACAO = [
  "write", "create", "update", "edit", "set", "add", "move", "rename", "replace", "patch", "save", "commit", "merge",
  "run", "exec", "execute", "command", "script", "install", "apply", "insert", "append", "put", "import",
  "gravar", "criar", "editar", "mover", "renomear", "executar", "salvar", "atualizar",
];
const PALAVRAS_LEITURA = ["get", "read", "list", "find", "search", "view", "query", "status", "describe", "show", "fetch", "recent", "open", "ler", "listar", "buscar"];

function palavrasDoNome(tool: string): string[] {
  return tool
    .toLowerCase()
    .split(/[^a-z0-9à-ÿ]+/)
    .filter((p) => p.length > 0);
}

function contem(palavras: string[], lista: string[]): boolean {
  return palavras.some((p) => lista.includes(p));
}

/** Classifica a tool pelas palavras do nome. Sem nenhuma pista conhecida, devolve "indefinido". */
export function classificarRisco(tool: string): Risco {
  const conhecida = TOOLS_CONHECIDAS[tool];
  if (conhecida) return conhecida.risco;
  const palavras = palavrasDoNome(tool);
  if (contem(palavras, PALAVRAS_DESTRUTIVAS)) return "destrutivo";
  if (contem(palavras, PALAVRAS_EXTERNAS)) return "externo";
  if (contem(palavras, PALAVRAS_GRAVACAO)) return "gravacao";
  if (contem(palavras, PALAVRAS_LEITURA)) return "leitura";
  return "indefinido";
}

/** Nome da tool sem sublinhados, com a primeira letra maiúscula. */
export function nomeLegivelDaTool(tool: string): string {
  const texto = palavrasDoNome(tool).join(" ");
  if (texto === "") return tool;
  return texto.charAt(0).toUpperCase() + texto.slice(1);
}

/** Descreve o pedido em linguagem comum: o que o agente quer fazer, o efeito e o risco. */
export function descreverPedido(tool: string): DescricaoPedido {
  const conhecida = TOOLS_CONHECIDAS[tool];
  const risco = classificarRisco(tool);
  const nomeLegivel = nomeLegivelDaTool(tool);
  const acaoGenerica: Record<Risco, string> = {
    leitura: `ler informações (${nomeLegivel})`,
    gravacao: `alterar dados (${nomeLegivel})`,
    externo: `enviar dados para fora (${nomeLegivel})`,
    destrutivo: `apagar ou remover dados (${nomeLegivel})`,
    indefinido: `usar a tool ${nomeLegivel}`,
  };
  return {
    acao: conhecida?.acao ?? acaoGenerica[risco],
    efeito: conhecida?.efeito ?? EFEITOS_RISCO[risco],
    risco,
    rotuloRisco: ROTULOS_RISCO[risco],
    nomeLegivel,
  };
}

/** Argumentos do pedido para exibir: JSON com recuo quando for válido; senão o texto como veio. */
export function formatarArgumentos(resumo: string): string {
  const texto = resumo.trim();
  if (texto === "") return "(sem argumentos)";
  try {
    const valor: unknown = JSON.parse(texto);
    if (valor !== null && typeof valor === "object" && Object.keys(valor).length === 0) return "(sem argumentos)";
    return JSON.stringify(valor, null, 2);
  } catch {
    return texto;
  }
}

/** Evento da janela disparado depois de decidir ou adiar um pedido, para a casca atualizar o selo do sino. */
export const EVENTO_APROVACOES_MUDARAM = "aprovacoes-mudaram";

/** Avisa a casca de que a fila de aprovações mudou. */
export function avisarMudancaDeAprovacoes(): void {
  window.dispatchEvent(new Event(EVENTO_APROVACOES_MUDARAM));
}
