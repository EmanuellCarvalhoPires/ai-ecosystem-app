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
  /** Rótulo curto para o selo do cartão/modal (ex.: "Ação destrutiva", "Chamada externa"). */
  rotuloCartao: string;
  /** Indica se a ação é irreversível (porta de mão única destrutiva). */
  irreversivel: boolean;
  /** Indica se exige hierarquia de decisão segura (destrutivo, externo ou indefinido). */
  ehPortaMaoUnica: boolean;
  /** Rótulo do acordeão recolhido de detalhes técnicos. */
  rotuloDetalhes: string;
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

const ROTULOS_CARTAO: Record<Risco, string> = {
  leitura: "Só leitura",
  gravacao: "Altera dados",
  externo: "Chamada externa",
  destrutivo: "Ação destrutiva",
  indefinido: "Revisar ação",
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
    rotuloCartao: ROTULOS_CARTAO[risco],
    irreversivel: risco === "destrutivo",
    ehPortaMaoUnica: risco === "destrutivo" || risco === "externo" || risco === "indefinido",
    rotuloDetalhes:
      risco === "externo"
        ? "Ver detalhes técnicos (payload HTTP sanitizado)"
        : "Ver detalhes técnicos (argumentos JSON)",
    nomeLegivel,
  };
}

/** Contexto humano extraído dos argumentos de um pedido, sem expor valores secretos. */
export interface ContextoArgumentos {
  host: string | null;
  destino: string | null;
  metodo: string | null;
}

const CHAVES_URL = ["url", "endpoint", "base_url", "uri"];
const CHAVES_HOST = ["host", "hostname", "domain", "dominio"];
const CHAVES_DESTINO = ["path", "caminho", "file", "arquivo", "nota", "note", "target", "repo", "repository", "branch"];
const CHAVES_METODO = ["method", "metodo", "http_method"];

const PADRAO_CHAVE_SENSIVEL =
  /(token|secret|password|passwd|senha|authorization|api[_-]?key|cookie|credential|private[_-]?key|bearer|access[_-]?key)/i;

function extrairHostDeUrl(valor: string): string | null {
  const limpo = valor.trim();
  if (!limpo) return null;
  try {
    const url = new URL(limpo.includes("://") ? limpo : `https://${limpo}`);
    return url.hostname || null;
  } catch {
    return null;
  }
}

function primeiroTexto(obj: Record<string, unknown>, chaves: string[]): string | null {
  for (const chave of chaves) {
    const val = obj[chave];
    if (typeof val === "string" && val.trim().length > 0) {
      return val.trim();
    }
  }
  return null;
}

/** Extrai host, destino/caminho e método HTTP dos argumentos JSON, sem nunca retornar credenciais. */
export function extrairContextoArgumentos(resumo: string): ContextoArgumentos {
  const texto = resumo.trim();
  if (!texto) return { host: null, destino: null, metodo: null };
  try {
    const valor: unknown = JSON.parse(texto);
    if (valor === null || typeof valor !== "object" || Array.isArray(valor)) {
      return { host: null, destino: null, metodo: null };
    }
    const obj = valor as Record<string, unknown>;
    const urlBruta = primeiroTexto(obj, CHAVES_URL);
    const hostBruto = primeiroTexto(obj, CHAVES_HOST);
    const host = (urlBruta ? extrairHostDeUrl(urlBruta) : null) ?? (hostBruto ? extrairHostDeUrl(hostBruto) : null);
    const destino = primeiroTexto(obj, CHAVES_DESTINO);
    const metodoBruto = primeiroTexto(obj, CHAVES_METODO);
    const metodo = metodoBruto ? metodoBruto.toUpperCase() : null;
    return { host, destino, metodo };
  } catch {
    return { host: null, destino: null, metodo: null };
  }
}

function sanitizarValor(valor: unknown): unknown {
  if (Array.isArray(valor)) return valor.map(sanitizarValor);
  if (valor !== null && typeof valor === "object") {
    const resultado: Record<string, unknown> = {};
    for (const [chave, val] of Object.entries(valor as Record<string, unknown>)) {
      if (PADRAO_CHAVE_SENSIVEL.test(chave)) {
        // Placeholders do cofre (ex.: {{secret:NOME}}) são seguros; valores literais são mascarados.
        if (typeof val === "string" && /^\{\{(secret|basic|bearer):[^}]+\}\}$/.test(val.trim())) {
          resultado[chave] = val;
        } else {
          resultado[chave] = "[protegido]";
        }
      } else {
        resultado[chave] = sanitizarValor(val);
      }
    }
    return resultado;
  }
  return valor;
}

/** Mascara credenciais e tokens conhecidos em texto livre ou JSON truncado/inválido. */
export function mascararTextoLivre(texto: string): string {
  return texto
    .replace(
      /\b(Bearer|Basic)(\s+)(?!\{\{(?:secret|basic|bearer):[^}]+\}\})([^\s"',;}\]]+)/gi,
      "$1$2[REDIGIDO]",
    )
    .replace(/\bsk-[A-Za-z0-9_-]{8,}\b/g, "[REDIGIDO]")
    .replace(/\bgh[pousr]_[A-Za-z0-9_]{8,}\b/g, "[REDIGIDO]")
    .replace(/\bATATT[A-Za-z0-9_=-]{8,}/g, "[REDIGIDO]")
    .replace(
      /\b((?:access[_-]?|refresh[_-]?|id[_-]?)?token|password|passwd|senha|secret|api[_-]?key|authorization)(\s*=\s*)(?!\{\{(?:secret|basic|bearer):[^}]+\}\})([^\s&"',;}\]]+)/gi,
      "$1$2[REDIGIDO]",
    )
    .replace(
      /("(?:[^"]*(?:token|password|passwd|senha|secret|api[_-]?key|authorization)[^"]*)"\s*:\s*")((?!\{\{(?:secret|basic|bearer):[^}]+\}\})[^"\\]*(?:\\.[^"\\]*)*)/gi,
      "$1[REDIGIDO]",
    );
}

/** Argumentos do pedido para exibir: JSON com recuo quando for válido; senão texto mascarado. */
export function formatarArgumentos(resumo: string): string {
  const texto = resumo.trim();
  if (texto === "") return "(sem argumentos)";
  try {
    const valor: unknown = JSON.parse(texto);
    if (valor !== null && typeof valor === "object" && Object.keys(valor).length === 0) return "(sem argumentos)";
    return JSON.stringify(sanitizarValor(valor), null, 2);
  } catch {
    return mascararTextoLivre(texto);
  }
}

/** Gera frase humana de efeito combinando a descrição da tool e o contexto extraído dos argumentos. */
export function descreverEfeitoHumano(tool: string, resumoArgs: string): string {
  const descricao = descreverPedido(tool);
  const contexto = extrairContextoArgumentos(resumoArgs);
  if (descricao.risco === "destrutivo" && contexto.destino) {
    return `Remove ${contexto.destino}. Esta operação pode ser irreversível.`;
  }
  if (descricao.risco === "externo" && contexto.host) {
    const verbo = contexto.metodo ? `Envia ${contexto.metodo} para` : "Envia dados para";
    return `${verbo} ${contexto.host}. Pode usar segredos protegidos do cofre.`;
  }
  if (descricao.risco === "gravacao" && contexto.destino) {
    return `Altera ou cria ${contexto.destino}.`;
  }
  return descricao.efeito;
}

/** Só permite "Aprovar sempre para este host" em chamadas externas com host identificado; nunca em ações destrutivas. */
export function podeAprovarSempreNoHost(risco: Risco, host: string | null): boolean {
  return risco === "externo" && Boolean(host && host.trim().length > 0);
}

/** Evento da janela disparado depois de decidir ou adiar um pedido, para a casca atualizar o selo do sino. */
export const EVENTO_APROVACOES_MUDARAM = "aprovacoes-mudaram";

/** Avisa a casca de que a fila de aprovações mudou. */
export function avisarMudancaDeAprovacoes(): void {
  window.dispatchEvent(new Event(EVENTO_APROVACOES_MUDARAM));
}
