/**
 * Valores dos formulários de Configurações (como texto, do jeito que o usuário digita),
 * conversões de/para a configuração do núcleo e validação por campo. Sem DOM: testável.
 */
import type {
  ConfigAnimacoes,
  ConfigKanban,
  ConfigLogs,
  ConfigScripts,
  ConfigTemplates,
  LinguagemScript,
  ModoLogs,
  SituacaoPastaProjeto,
} from "../api";
import type { ErrosCampos } from "../componentes/estadoFormulario";
import { idiomaPorCodigo } from "../formatoData";
import { PROMPTS_PADRAO, validarModeloPrompt, type AlvoAgente } from "./kanban/agentesKanban";

// ---------- validações reutilizáveis ----------

/** Confere um número inteiro digitado como texto, dentro de uma faixa. */
export function validarInteiroNaFaixa(texto: string, minimo: number, maximo: number, rotulo: string): string | null {
  const limpo = texto.trim();
  if (limpo === "") return `Informe ${rotulo}.`;
  if (!/^\d+$/.test(limpo)) return "Digite só números inteiros, sem vírgula nem sinal.";
  const numero = Number(limpo);
  if (numero < minimo || numero > maximo) return `Use um valor entre ${minimo} e ${maximo}.`;
  return null;
}

/** Nome de pasta simples dentro do cofre (sem "..", "\" nem ":"). */
export function validarNomePasta(valor: string, rotulo: string): string | null {
  if (valor.trim() === "") return `${rotulo} não pode ficar vazio.`;
  if (valor.includes("..") || valor.includes("\\") || valor.includes(":")) {
    return 'Não use "..", "\\" nem ":". Exemplo: Logs ou Conversas/IA.';
  }
  return null;
}

/** Pasta relativa ao cofre (usada nas pastas de scripts permitidas). */
export function validarPastaRelativa(valor: string): string | null {
  const limpo = valor.trim();
  if (limpo === "") return "A pasta não pode ficar vazia.";
  if (limpo.includes(":") || limpo.startsWith("/") || limpo.startsWith("\\")) {
    return "Use um caminho relativo ao cofre, como scripts ou Knowledge/Scripts (sem letra de unidade nem barra inicial).";
  }
  if (limpo.split(/[/\\]/).some((parte) => parte.trim() === "..")) return 'O caminho não pode conter "..".';
  return null;
}

/** Caminho absoluto do Windows (C:\... ou \\servidor\...). */
export function validarCaminhoAbsoluto(valor: string): string | null {
  if (!/^([A-Za-z]:[\\/]|\\\\)/.test(valor.trim())) {
    return "Use o caminho completo da pasta, começando pela unidade. Exemplo: C:\\Projetos\\meu-app.";
  }
  return null;
}

function contemCaracterInvalidoDeCaminho(valor: string): boolean {
  return /\p{Cc}/u.test(valor) || valor.includes("..") || /[\\:*?"<>|]/.test(valor);
}

function numeroOuNaN(texto: string): number {
  return /^\d+$/.test(texto.trim()) ? Number(texto.trim()) : Number.NaN;
}

// ---------- Logs ----------

export interface ValoresLogs {
  modo: ModoLogs;
  observarArquivos: boolean;
  debounce: string;
  dias: string;
  raizProjetos: string;
  pastaLogsProjeto: string;
  pastaClaude: string;
  pastasAcompanhadas: string[];
}

export const VALORES_LOGS_INICIAIS: ValoresLogs = {
  modo: "ativo",
  observarArquivos: true,
  debounce: "4",
  dias: "7",
  raizProjetos: "Projetos",
  pastaLogsProjeto: "Logs",
  pastaClaude: "",
  pastasAcompanhadas: [],
};

export const ORDEM_CAMPOS_LOGS = [
  "modo",
  "observarArquivos",
  "debounce",
  "dias",
  "raizProjetos",
  "pastaLogsProjeto",
  "pastaClaude",
  "pastasAcompanhadas",
] as const;

export function valoresDeLogs(cfg: ConfigLogs): ValoresLogs {
  return {
    modo: cfg.modo,
    observarArquivos: cfg.observar_arquivos,
    debounce: String(cfg.debounce_segundos),
    dias: String(cfg.reconciliar_ultimos_dias),
    raizProjetos: cfg.raiz_projetos,
    pastaLogsProjeto: cfg.pasta_logs_projeto,
    pastaClaude: cfg.pasta_claude ?? "",
    pastasAcompanhadas: cfg.pastas_acompanhadas,
  };
}

export function configDeLogs(v: ValoresLogs): ConfigLogs {
  return {
    modo: v.modo,
    observar_arquivos: v.observarArquivos,
    debounce_segundos: numeroOuNaN(v.debounce),
    pastas_acompanhadas: v.pastasAcompanhadas,
    raiz_projetos: v.raizProjetos.trim(),
    pasta_logs_projeto: v.pastaLogsProjeto.trim(),
    pasta_claude: v.pastaClaude.trim() || null,
    reconciliar_ultimos_dias: numeroOuNaN(v.dias),
  };
}

export function validarCamposLogs(v: ValoresLogs): ErrosCampos<keyof ValoresLogs> {
  const erros: ErrosCampos<keyof ValoresLogs> = {};
  const debounce = validarInteiroNaFaixa(v.debounce, 0, 300, "o tempo de espera em segundos");
  if (debounce) erros.debounce = debounce;
  const dias = validarInteiroNaFaixa(v.dias, 1, 365, "quantos dias reconciliar");
  if (dias) erros.dias = dias;
  const raiz = validarNomePasta(v.raizProjetos.trim(), "A raiz de projetos");
  if (raiz) erros.raizProjetos = raiz;
  const pasta = validarNomePasta(v.pastaLogsProjeto.trim(), "A pasta de logs");
  if (pasta) erros.pastaLogsProjeto = pasta;
  return erros;
}

// ---------- Scripts ----------

export const LINGUAGENS_INTERPRETADOR: readonly LinguagemScript[] = ["python", "node", "bash", "powershell"];

export interface ValoresScripts {
  restricoesLigadas: boolean;
  pastasPermitidas: string[];
  timeout: string;
  debounce: string;
  interpPython: string;
  interpNode: string;
  interpBash: string;
  interpPowershell: string;
  skillsAutomaticas: boolean;
  perfilAtivo: boolean;
  perfilPasta: string;
  perfilMoc: string;
  perfilExcluir: string[];
  limite: string;
}

/** Campo do formulário de cada interpretador. */
export const CAMPO_INTERPRETADOR: Record<
  LinguagemScript,
  "interpPython" | "interpNode" | "interpBash" | "interpPowershell"
> = {
  python: "interpPython",
  node: "interpNode",
  bash: "interpBash",
  powershell: "interpPowershell",
};

export const VALORES_SCRIPTS_INICIAIS: ValoresScripts = {
  restricoesLigadas: true,
  pastasPermitidas: [],
  timeout: "300",
  debounce: "3",
  interpPython: "",
  interpNode: "",
  interpBash: "",
  interpPowershell: "",
  skillsAutomaticas: true,
  perfilAtivo: true,
  perfilPasta: "Sobre mim",
  perfilMoc: "MOC - Sobre mim",
  perfilExcluir: [],
  limite: "30000",
};

export const ORDEM_CAMPOS_SCRIPTS = [
  "restricoesLigadas",
  "pastasPermitidas",
  "timeout",
  "debounce",
  "interpPython",
  "interpNode",
  "interpBash",
  "interpPowershell",
  "skillsAutomaticas",
  "perfilAtivo",
  "perfilPasta",
  "perfilMoc",
  "limite",
  "perfilExcluir",
] as const;

export function valoresDeScripts(cfg: ConfigScripts): ValoresScripts {
  return {
    restricoesLigadas: cfg.restricoes_ligadas,
    pastasPermitidas: cfg.pastas_permitidas,
    timeout: String(cfg.timeout_maximo_segundos),
    debounce: String(cfg.debounce_segundos),
    interpPython: cfg.interpretadores.python ?? "",
    interpNode: cfg.interpretadores.node ?? "",
    interpBash: cfg.interpretadores.bash ?? "",
    interpPowershell: cfg.interpretadores.powershell ?? "",
    skillsAutomaticas: cfg.skills_automaticas,
    perfilAtivo: cfg.perfil_ativo,
    perfilPasta: cfg.perfil_pasta,
    perfilMoc: cfg.perfil_moc,
    perfilExcluir: cfg.perfil_excluir,
    limite: String(cfg.perfil_limite_caracteres),
  };
}

export function configDeScripts(v: ValoresScripts): ConfigScripts {
  const interpretadores: Record<string, string> = {};
  for (const linguagem of LINGUAGENS_INTERPRETADOR) {
    const valor = v[CAMPO_INTERPRETADOR[linguagem]].trim();
    if (valor !== "") interpretadores[linguagem] = valor;
  }
  return {
    restricoes_ligadas: v.restricoesLigadas,
    pastas_permitidas: v.pastasPermitidas,
    timeout_maximo_segundos: numeroOuNaN(v.timeout),
    interpretadores,
    skills_automaticas: v.skillsAutomaticas,
    perfil_ativo: v.perfilAtivo,
    perfil_pasta: v.perfilPasta.trim(),
    perfil_moc: v.perfilMoc.trim(),
    perfil_excluir: v.perfilExcluir,
    perfil_limite_caracteres: numeroOuNaN(v.limite),
    debounce_segundos: numeroOuNaN(v.debounce),
    importou_do_plugin: true,
  };
}

export function validarCamposScripts(v: ValoresScripts): ErrosCampos<keyof ValoresScripts> {
  const erros: ErrosCampos<keyof ValoresScripts> = {};
  const timeout = validarInteiroNaFaixa(v.timeout, 1, 3600, "o tempo máximo em segundos");
  if (timeout) erros.timeout = timeout;
  const debounce = validarInteiroNaFaixa(v.debounce, 0, 300, "o tempo de espera em segundos");
  if (debounce) erros.debounce = debounce;
  const limite = validarInteiroNaFaixa(v.limite, 1000, 200000, "o limite de caracteres");
  if (limite) erros.limite = limite;
  const pasta = validarNomePasta(v.perfilPasta.trim(), "A pasta do perfil");
  if (pasta) erros.perfilPasta = pasta;
  if (v.perfilMoc.trim() === "") erros.perfilMoc = "O MOC do perfil não pode ficar vazio.";
  for (const pastaPermitida of v.pastasPermitidas) {
    const problema = validarPastaRelativa(pastaPermitida);
    if (problema) {
      erros.pastasPermitidas = `${pastaPermitida}: ${problema}`;
      break;
    }
  }
  return erros;
}

// ---------- Kanban ----------

export interface ValoresKanban {
  lerDadosDoPlugin: boolean;
  pastaDosCards: string;
  usuarioAtivo: string;
  /** Texto do botão "Agents" do ticket. O campo já mostra o texto padrão quando nada foi personalizado. */
  promptTicket: string;
  promptColuna: string;
  promptBoard: string;
}

export const VALORES_KANBAN_INICIAIS: ValoresKanban = {
  lerDadosDoPlugin: true,
  pastaDosCards: "",
  usuarioAtivo: "",
  promptTicket: PROMPTS_PADRAO.ticket,
  promptColuna: PROMPTS_PADRAO.coluna,
  promptBoard: PROMPTS_PADRAO.board,
};

export const ORDEM_CAMPOS_KANBAN = [
  "lerDadosDoPlugin",
  "pastaDosCards",
  "usuarioAtivo",
  "promptTicket",
  "promptColuna",
  "promptBoard",
] as const;

/** Campo de prompt e o alvo do botão "Agents" a que ele pertence. */
export const CAMPOS_PROMPT_KANBAN = [
  { campo: "promptTicket", alvo: "ticket" },
  { campo: "promptColuna", alvo: "coluna" },
  { campo: "promptBoard", alvo: "board" },
] as const satisfies readonly { campo: keyof ValoresKanban; alvo: AlvoAgente }[];

export function valoresDeKanban(cfg: ConfigKanban): ValoresKanban {
  return {
    lerDadosDoPlugin: cfg.ler_dados_do_plugin,
    pastaDosCards: cfg.pasta_dos_cards ?? "",
    usuarioAtivo: cfg.usuario_ativo ?? "",
    promptTicket: cfg.prompt_agente_ticket ?? PROMPTS_PADRAO.ticket,
    promptColuna: cfg.prompt_agente_coluna ?? PROMPTS_PADRAO.coluna,
    promptBoard: cfg.prompt_agente_board ?? PROMPTS_PADRAO.board,
  };
}

/** Texto igual ao padrão do app (ou em branco) não é gravado: vira "usar o padrão". */
function promptOuNulo(texto: string, alvo: AlvoAgente): string | null {
  const limpo = texto.trim();
  return limpo === "" || limpo === PROMPTS_PADRAO[alvo] ? null : limpo;
}

/** Campo em branco (ou só com espaços) vira "usar o padrão do plugin". */
export function configDeKanban(v: ValoresKanban): ConfigKanban {
  const pasta = v.pastaDosCards.trim();
  const usuario = v.usuarioAtivo.trim();
  return {
    pasta_dos_cards: pasta === "" ? null : pasta,
    usuario_ativo: usuario === "" ? null : usuario,
    ler_dados_do_plugin: v.lerDadosDoPlugin,
    prompt_agente_ticket: promptOuNulo(v.promptTicket, "ticket"),
    prompt_agente_coluna: promptOuNulo(v.promptColuna, "coluna"),
    prompt_agente_board: promptOuNulo(v.promptBoard, "board"),
  };
}

/** Mostra como ficaria a pasta dos cards trocando {{boardName}} pelo nome de um quadro de exemplo. */
export function previaPastaDosCards(pasta: string): string | null {
  const limpa = pasta.trim();
  if (limpa === "" || !limpa.includes("{{boardName}}")) return null;
  return limpa.split("{{boardName}}").join("Projetos");
}

export function validarCamposKanban(v: ValoresKanban): ErrosCampos<keyof ValoresKanban> {
  const erros: ErrosCampos<keyof ValoresKanban> = {};
  const pasta = v.pastaDosCards.trim();
  if (pasta !== "") {
    if (pasta.startsWith("/") || pasta.startsWith("~")) {
      erros.pastaDosCards = "Use um caminho dentro do cofre, sem barra nem ~ no início. Exemplo: Kanban/Cards.";
    } else if (contemCaracterInvalidoDeCaminho(pasta)) {
      erros.pastaDosCards = 'Não use "..", "\\", ":" nem os caracteres * ? " < > |. Exemplo: Kanban/Cards.';
    }
  }
  const usuario = v.usuarioAtivo.trim();
  if (usuario !== "" && (usuario.includes("/") || contemCaracterInvalidoDeCaminho(usuario))) {
    erros.usuarioAtivo = 'O nome não pode ter "/", "\\", ":", ".." nem os caracteres * ? " < > |.';
  }
  for (const { campo, alvo } of CAMPOS_PROMPT_KANBAN) {
    const problema = validarModeloPrompt(v[campo] as string, alvo);
    if (problema) erros[campo] = problema;
  }
  return erros;
}

// ---------- Moldes ----------

export interface ValoresMoldes {
  lerDadosDoPlugin: boolean;
  pastaDosMoldes: string;
  regraDeColisao: string;
  limiteBase64: string;
  linksMarkdown: string;
  formatoDataPadrao: string;
  idiomaDatas: string;
  sobrescreverPastasImagem: boolean;
  pastasDeImagem: string[];
}

export const VALORES_MOLDES_INICIAIS: ValoresMoldes = {
  lerDadosDoPlugin: true,
  pastaDosMoldes: "",
  regraDeColisao: "",
  limiteBase64: "",
  linksMarkdown: "",
  formatoDataPadrao: "",
  idiomaDatas: "",
  sobrescreverPastasImagem: false,
  pastasDeImagem: [],
};

export const ORDEM_CAMPOS_MOLDES = [
  "lerDadosDoPlugin",
  "pastaDosMoldes",
  "regraDeColisao",
  "limiteBase64",
  "linksMarkdown",
  "formatoDataPadrao",
  "idiomaDatas",
  "sobrescreverPastasImagem",
  "pastasDeImagem",
] as const;

export function valoresDeMoldes(cfg: ConfigTemplates): ValoresMoldes {
  return {
    lerDadosDoPlugin: cfg.ler_dados_do_plugin,
    pastaDosMoldes: cfg.pasta_dos_moldes ?? "",
    regraDeColisao: cfg.regra_de_colisao ?? "",
    limiteBase64: cfg.limite_base64_mb !== null ? String(cfg.limite_base64_mb).replace(".", ",") : "",
    linksMarkdown: cfg.links_markdown_classicos === null ? "" : cfg.links_markdown_classicos ? "sim" : "nao",
    formatoDataPadrao: cfg.formato_data_padrao ?? "",
    idiomaDatas: cfg.idioma_datas ?? "",
    sobrescreverPastasImagem: cfg.pastas_de_imagem !== null,
    pastasDeImagem: cfg.pastas_de_imagem ?? [],
  };
}

/** Número do limite de base64: aceita vírgula ou ponto; NaN se não for número. */
export function numeroDoLimiteBase64(texto: string): number {
  const limpo = texto.trim().replace(",", ".");
  return /^\d+(?:\.\d+)?$/.test(limpo) ? Number(limpo) : Number.NaN;
}

export function configDeMoldes(v: ValoresMoldes): ConfigTemplates {
  const pasta = v.pastaDosMoldes.trim();
  const limite = v.limiteBase64.trim();
  return {
    pasta_dos_moldes: pasta === "" ? null : pasta,
    regra_de_colisao: v.regraDeColisao === "" ? null : v.regraDeColisao,
    pastas_de_imagem: v.sobrescreverPastasImagem ? v.pastasDeImagem : null,
    limite_base64_mb: limite === "" ? null : numeroDoLimiteBase64(limite),
    links_markdown_classicos: v.linksMarkdown === "" ? null : v.linksMarkdown === "sim",
    formato_data_padrao: v.formatoDataPadrao === "" ? null : v.formatoDataPadrao,
    idioma_datas: v.idiomaDatas === "" ? null : v.idiomaDatas,
    ler_dados_do_plugin: v.lerDadosDoPlugin,
  };
}

export function validarCamposMoldes(v: ValoresMoldes): ErrosCampos<keyof ValoresMoldes> {
  const erros: ErrosCampos<keyof ValoresMoldes> = {};
  const pasta = v.pastaDosMoldes.trim();
  if (pasta !== "") {
    if (pasta.startsWith("/") || pasta.startsWith("\\") || pasta.includes(":") || pasta.startsWith("~")) {
      erros.pastaDosMoldes = "Use um caminho relativo ao cofre, sem barra inicial. Exemplo: Templates/AI.";
    } else if (pasta.split(/[/\\]/).some((parte) => parte.trim() === "..") || contemCaracterInvalidoDeCaminho(pasta)) {
      erros.pastaDosMoldes = 'Não use "..", ":" nem os caracteres * ? " < > |.';
    }
  }
  if (v.limiteBase64.trim() !== "") {
    const numero = numeroDoLimiteBase64(v.limiteBase64);
    if (!Number.isFinite(numero)) erros.limiteBase64 = "Digite um número, como 2 ou 0,5.";
    else if (numero < 0.1 || numero > 50) erros.limiteBase64 = "Use um valor entre 0,1 e 50 MB.";
  }
  if (v.formatoDataPadrao !== "" && v.formatoDataPadrao.trim() === "") {
    erros.formatoDataPadrao = "O formato não pode ser só espaços. Deixe vazio para usar o padrão.";
  }
  if (v.idiomaDatas !== "" && idiomaPorCodigo(v.idiomaDatas) === undefined) {
    erros.idiomaDatas = "Escolha pt-BR ou en.";
  }
  if (v.sobrescreverPastasImagem && v.pastasDeImagem.some((p) => p.trim() === "" || /\p{Cc}/u.test(p))) {
    erros.pastasDeImagem = "A lista de pastas de imagem não pode ter itens vazios.";
  }
  return erros;
}

// ---------- Senha ----------

export interface ValoresSenha {
  atual: string;
  nova: string;
  confirmacao: string;
}

export const VALORES_SENHA_INICIAIS: ValoresSenha = { atual: "", nova: "", confirmacao: "" };

export const ORDEM_CAMPOS_SENHA = ["atual", "nova", "confirmacao"] as const;

/** Tamanho mínimo da senha, em caracteres (o mesmo de `validarSenha`). */
export const MINIMO_CARACTERES_SENHA = 8;

/** Quantos caracteres a senha tem (acentos e emoji contam como um). */
export function contarCaracteres(texto: string): number {
  return [...texto].length;
}

export function validarCamposSenha(v: ValoresSenha): ErrosCampos<keyof ValoresSenha> {
  const erros: ErrosCampos<keyof ValoresSenha> = {};
  if (v.atual === "") erros.atual = "Digite a senha atual.";
  if (contarCaracteres(v.nova) < MINIMO_CARACTERES_SENHA) {
    erros.nova = `A nova senha precisa ter pelo menos ${MINIMO_CARACTERES_SENHA} caracteres.`;
  }
  if (v.confirmacao !== v.nova) erros.confirmacao = "A confirmação não é igual à nova senha.";
  return erros;
}

// ---------- Pastas de projeto ----------

export interface ValoresPastas {
  automatico: boolean;
  pastas: string[];
}

export const ORDEM_CAMPOS_PASTAS = ["automatico", "pastas"] as const;

export function validarCamposPastas(v: ValoresPastas): ErrosCampos<keyof ValoresPastas> {
  if (v.automatico) return {};
  if (v.pastas.length === 0) return { pastas: "Adicione ao menos uma pasta ou marque Automático." };
  const vistas = new Set<string>();
  for (const pasta of v.pastas) {
    const problema = validarCaminhoAbsoluto(pasta);
    if (problema) return { pastas: `${pasta}: ${problema}` };
    const chave = pasta.toLowerCase();
    if (vistas.has(chave)) return { pastas: `Pasta repetida: ${pasta}` };
    vistas.add(chave);
  }
  return {};
}

/** Rótulo e classe de estilo para a situação inspecionada de uma pasta de projeto. */
export function descreverSituacaoPastaProjeto(
  situacao: Pick<SituacaoPastaProjeto, "existe" | "eh_diretorio" | "tem_git"> | undefined,
): { rotulo: string; classe: string } | null {
  if (situacao === undefined) return null;
  if (!situacao.existe) {
    return { rotulo: "Pasta não encontrada", classe: "selo-situacao selo-acao-negar" };
  }
  if (!situacao.eh_diretorio) {
    return { rotulo: "Não é um diretório", classe: "selo-situacao selo-acao-negar" };
  }
  if (situacao.tem_git) {
    return { rotulo: "Repositório Git", classe: "selo-situacao selo-situacao-ok" };
  }
  return { rotulo: "Pasta sem .git", classe: "selo-situacao selo-situacao-alerta" };
}

// ---------- Políticas ----------

export interface ValoresRegra {
  tool: string;
  projeto: string;
  acao: "permitir" | "aprovar" | "negar";
  descricao: string;
}

export function validarCamposRegra(v: ValoresRegra): ErrosCampos<keyof ValoresRegra> {
  const erros: ErrosCampos<keyof ValoresRegra> = {};
  if (v.tool.trim() === "") erros.tool = "Informe o nome da tool. Use * para valer para todas.";
  return erros;
}

/**
 * Texto de aviso quando a regra é ampla demais: curinga "*" em todas as tools com ação Negar.
 * Devolve null para as demais regras.
 */
export function avisoRegraAmpla(v: Pick<ValoresRegra, "tool" | "projeto" | "acao">): string | null {
  if (v.acao !== "negar" || v.tool.trim() !== "*") return null;
  const projeto = v.projeto.trim();
  if (projeto === "" || projeto === "*") {
    return "Esta regra nega todas as tools para todos os agentes e em todos os projetos, inclusive as que pedem aprovação. Nenhum agente conseguirá usar o app até você removê-la.";
  }
  return `Esta regra nega todas as tools para todos os agentes no projeto "${projeto}". Qualquer chamada nesse projeto será recusada.`;
}

// ---------- Documentação ----------

export type SituacaoDocumentacao = "atualizado" | "sem-mudanca" | "problema";

/** Classifica o texto de situação devolvido pelo gerador do catálogo. */
export function classificarSituacaoDocumentacao(situacao: string): SituacaoDocumentacao {
  const texto = situacao.trim().toLowerCase();
  if (texto === "atualizado") return "atualizado";
  if (texto === "sem mudança") return "sem-mudanca";
  return "problema";
}

/** Último trecho de um caminho do Windows ou POSIX. */
export function nomeDoCaminho(caminho: string): string {
  const partes = caminho.split(/[\\/]/).filter((p) => p.length > 0);
  return partes[partes.length - 1] ?? caminho;
}

/** Verdadeiro quando o arquivo existe mas ainda não possui os marcadores do catálogo. */
export function ehSemMarcadores(situacao: string): boolean {
  return situacao.trim().toLowerCase().startsWith("sem marcadores");
}

/** Frase de resumo do resultado da geração, em linguagem comum. */
export function resumoDaGeracao(resultados: readonly { situacao: string }[]): string {
  const total = resultados.length;
  if (total === 0) return "Nenhum arquivo de instruções foi encontrado.";
  const classes = resultados.map((r) => classificarSituacaoDocumentacao(r.situacao));
  const atualizados = classes.filter((c) => c === "atualizado").length;
  const semMudanca = classes.filter((c) => c === "sem-mudanca").length;
  const problemas = classes.filter((c) => c === "problema").length;
  const base = `${atualizados} de ${total} ${total === 1 ? "arquivo atualizado" : "arquivos atualizados"}`;
  if (atualizados === 0 && semMudanca === 0) return `${base}: todos tiveram problema.`;
  const partes = [base];
  if (semMudanca > 0) partes.push(`${semMudanca} já estava${semMudanca === 1 ? "" : "m"} em dia`);
  if (problemas > 0) partes.push(`${problemas} com problema`);
  return `${partes.join(", ")}.`;
}

/** Formata a duração em milissegundos de uma reindexação para exibição legível. */
export function formatarDuracaoIndice(ms: number): string {
  const valor = Math.max(0, Math.round(ms));
  if (valor < 1000) return `${valor} ms`;
  if (valor < 60_000) {
    const segundos = (valor / 1000).toFixed(1).replace(".", ",");
    return `${segundos} s`;
  }
  const minutos = Math.floor(valor / 60_000);
  const restoSegundos = Math.round((valor % 60_000) / 1000);
  return restoSegundos > 0 ? `${minutos} min ${restoSegundos} s` : `${minutos} min`;
}

/** Marcadores que delimitam o bloco do catálogo nos arquivos de instruções. */
export const MARCADORES_CATALOGO = "<!-- ai-ecosystem-2:catalogo:inicio -->\n<!-- ai-ecosystem-2:catalogo:fim -->";

// ---------- Animações ----------

export interface ValoresAnimacoes {
  global: boolean;
  kanban: boolean;
  busca: boolean;
  notas: boolean;
  toolKanban: boolean;
  api: boolean;
  scripts: boolean;
  outrasTools: boolean;
}

export const VALORES_ANIMACOES_INICIAIS: ValoresAnimacoes = {
  global: true,
  kanban: true,
  busca: true,
  notas: true,
  toolKanban: true,
  api: true,
  scripts: true,
  outrasTools: true,
};

export const ORDEM_CAMPOS_ANIMACOES = [
  "global",
  "kanban",
  "busca",
  "notas",
  "toolKanban",
  "api",
  "scripts",
  "outrasTools",
] as const;

export function valoresDeAnimacoes(cfg: ConfigAnimacoes): ValoresAnimacoes {
  return {
    global: cfg.global,
    kanban: cfg.kanban,
    busca: cfg.busca,
    notas: cfg.notas,
    toolKanban: cfg.tool_kanban,
    api: cfg.api,
    scripts: cfg.scripts,
    outrasTools: cfg.outras_tools,
  };
}

export function configDeAnimacoes(v: ValoresAnimacoes): ConfigAnimacoes {
  return {
    global: v.global,
    kanban: v.kanban,
    busca: v.busca,
    notas: v.notas,
    tool_kanban: v.toolKanban,
    api: v.api,
    scripts: v.scripts,
    outras_tools: v.outrasTools,
  };
}
