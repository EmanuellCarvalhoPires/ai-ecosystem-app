import { idiomaPorCodigo } from "./formatoData";
import type {
  ConfigCaminhosCofre,
  ConfigKanban,
  ConfigLogs,
  ConfigScripts,
  ConfigTemplates,
  ValidacaoPasta,
} from "./api";
import { validarModeloPrompt, type AlvoAgente } from "./telas/kanban/agentesKanban";

export const PORTA_PADRAO = 28457;
export const TAMANHO_MINIMO_SENHA = 8;

/** Confere a senha e a confirmação. Devolve a mensagem de erro ou null se estiver tudo certo. */
export function validarSenha(senha: string, confirmacao: string): string | null {
  // Conta caracteres (não bytes UTF-16), para acentos e emoji não contarem em dobro.
  if ([...senha].length < TAMANHO_MINIMO_SENHA) {
    return "A senha precisa ter pelo menos 8 caracteres.";
  }
  if (senha !== confirmacao) {
    return "As senhas não são iguais.";
  }
  return null;
}

/** Confere o número da porta digitado como texto. */
export function validarPorta(texto: string): string | null {
  const limpo = texto.trim();
  if (!/^\d+$/.test(limpo)) {
    return "Digite só números.";
  }
  const numero = Number(limpo);
  if (numero < 1024 || numero > 65535) {
    return "Use um número entre 1024 e 65535.";
  }
  return null;
}

/** Confere a pasta escolhida. `validacao` é o resultado de inspecionarPasta, ou null se ainda não houve. */
export function validarPastaCofre(caminho: string, validacao: ValidacaoPasta | null): string | null {
  if (caminho.trim() === "") {
    return "Escolha a pasta do cofre.";
  }
  if (validacao !== null && !validacao.existe) {
    return "Essa pasta não existe.";
  }
  return null;
}

/** Confere a lista de pastas de projeto. Devolve a mensagem de erro ou null se estiver tudo certo. */
export function validarPastasProjeto(pastas: string[]): string | null {
  if (pastas.length === 0) {
    return "Informe ao menos uma pasta ou marque Automático.";
  }
  const vistas = new Set<string>();
  for (const pasta of pastas) {
    if (!/^([A-Za-z]:[\\/]|\\\\)/.test(pasta)) {
      return `Use caminhos absolutos: ${pasta}`;
    }
    const chave = pasta.toLowerCase();
    if (vistas.has(chave)) {
      return `Pasta repetida: ${pasta}`;
    }
    vistas.add(chave);
  }
  return null;
}

/** Pastas sem `.obsidian` são aceitas normalmente sem aviso (LANC-5). */
export function avisoPastaCofre(validacao: ValidacaoPasta | null): string | null {
  void validacao;
  return null;
}

/** Valida um caminho relativo ao cofre (AIE-165 / LANC-6): sem vazio, `..`, drive ou barra inicial. */
export function validarCaminhoRelativoCofre(rotulo: string, valor: string): string | null {
  const normalizado = valor.trim().replaceAll("\\", "/");
  const limpo = normalizado.replace(/^\/+|\/+$/g, "");
  if (limpo === "") {
    return `${rotulo} não pode ficar vazio.`;
  }
  if (
    normalizado.startsWith("/") ||
    normalizado.startsWith("\\") ||
    limpo.includes(":") ||
    limpo.split("/").some((seg) => seg === "" || seg === "." || seg === "..")
  ) {
    return `${rotulo} precisa ser um caminho relativo dentro do cofre (sem "..", drive ou barra inicial).`;
  }
  return null;
}

/** Valida todos os caminhos relativos do cofre configurados em `config.json`. */
export function validarCaminhosCofre(caminhos: ConfigCaminhosCofre): string | null {
  const campos: Array<[string, string]> = [
    ["Pasta de projetos", caminhos.projetos],
    ["Pasta de logs", caminhos.logs],
    ["Pasta de anexos", caminhos.anexos],
    ["Pasta do perfil", caminhos.perfil_pasta],
    ["MOC do perfil", caminhos.perfil_moc],
    ["Nota de prefixos Jira", caminhos.prefixos_jira],
  ];
  for (const [rotulo, valor] of campos) {
    const erro = validarCaminhoRelativoCofre(rotulo, valor);
    if (erro) return erro;
  }
  return null;
}

/** Confere o identificador de um segredo ou valor. */
export function validarNomeSegredo(nome: string): string | null {
  if (!/^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(nome)) {
    return "O nome deve começar com letra ou sublinhado e conter até 64 caracteres alfanuméricos.";
  }
  return null;
}

/** Confere um padrão de host permitido (ex.: api.exemplo.com ou *.exemplo.com). */
export function validarHostPermitido(padrao: string): string | null {
  if (padrao.trim() === "") {
    return "O host não pode ser vazio.";
  }
  if (/\s/.test(padrao)) {
    return "O host não pode conter espaços.";
  }
  if (padrao.slice(1).includes("*")) {
    return "O asterisco só pode ser usado no início do host.";
  }
  return null;
}

function validarNomePastaLogs(rotulo: string, valor: string): string | null {
  if (valor.trim() === "") {
    return `${rotulo} não pode ficar vazio.`;
  }
  if (valor.includes("..") || valor.includes("\\") || valor.includes(":")) {
    return `${rotulo} não pode conter "..", "\\" nem ":".`;
  }
  return null;
}

/** Confere faixas numéricas e nomes de pasta da configuração de logs (sem depender do disco). */
export function validarConfigLogs(config: ConfigLogs): string | null {
  if (
    !Number.isInteger(config.debounce_segundos) ||
    config.debounce_segundos < 0 ||
    config.debounce_segundos > 300
  ) {
    return "O debounce precisa ficar entre 0 e 300 segundos.";
  }
  if (
    !Number.isInteger(config.reconciliar_ultimos_dias) ||
    config.reconciliar_ultimos_dias < 1 ||
    config.reconciliar_ultimos_dias > 365
  ) {
    return "Os dias de reconciliação precisam ficar entre 1 e 365.";
  }
  const erroRaiz = validarNomePastaLogs("A raiz de projetos", config.raiz_projetos);
  if (erroRaiz) return erroRaiz;
  return validarNomePastaLogs("A pasta de logs do projeto", config.pasta_logs_projeto);
}

const CHAVES_INTERPRETADORES_VALIDAS = new Set(["python", "node", "bash", "powershell"]);

/** Confere faixas numéricas, pastas e perfil da configuração de scripts (sem depender do disco). */
export function validarConfigScripts(config: ConfigScripts): string | null {
  if (
    !Number.isInteger(config.timeout_maximo_segundos) ||
    config.timeout_maximo_segundos < 1 ||
    config.timeout_maximo_segundos > 3600
  ) {
    return "O timeout máximo precisa ficar entre 1 e 3600 segundos.";
  }
  if (
    !Number.isInteger(config.debounce_segundos) ||
    config.debounce_segundos < 0 ||
    config.debounce_segundos > 300
  ) {
    return "O debounce precisa ficar entre 0 e 300 segundos.";
  }
  if (
    !Number.isInteger(config.perfil_limite_caracteres) ||
    config.perfil_limite_caracteres < 1000 ||
    config.perfil_limite_caracteres > 200000
  ) {
    return "O limite de caracteres do perfil precisa ficar entre 1000 e 200000.";
  }
  for (const pasta of config.pastas_permitidas) {
    const limpo = pasta.trim();
    if (limpo === "") {
      return "A pasta permitida não pode ficar vazia.";
    }
    if (limpo.includes(":") || limpo.startsWith("/") || limpo.startsWith("\\")) {
      return `A pasta permitida precisa ser relativa ao cofre: ${pasta}.`;
    }
    if (limpo.split(/[/\\]/).some((parte) => parte.trim() === "..")) {
      return `A pasta permitida não pode conter "..": ${pasta}.`;
    }
  }
  const erroPastaPerfil = validarNomePastaLogs("A pasta do perfil", config.perfil_pasta);
  if (erroPastaPerfil) return erroPastaPerfil;
  if (config.perfil_moc.trim() === "") {
    return "O MOC do perfil não pode ficar vazio.";
  }
  if (config.perfil_excluir.some((item) => item.trim() === "")) {
    return "A lista de notas excluídas do perfil não pode ter itens vazios.";
  }
  for (const [chave, caminho] of Object.entries(config.interpretadores)) {
    if (!CHAVES_INTERPRETADORES_VALIDAS.has(chave)) {
      return `Interpretador desconhecido: ${chave}.`;
    }
    if (caminho.trim() === "") {
      return `O caminho do interpretador ${chave} não pode ficar vazio.`;
    }
  }
  return null;
}

const REGRAS_COLISAO_VALIDAS = new Set(["incremental", "overwrite", "error"]);

function contemCaracterInvalidoDeCaminho(valor: string): boolean {
  return /\p{Cc}/u.test(valor) || valor.includes("..") || /[\\:*?"<>|]/.test(valor);
}

/** Confere as sobreposições de configuração do Kanban (quando preenchidas). */
export function validarConfigKanban(config: ConfigKanban): string | null {
  if (config.pasta_dos_cards !== null) {
    const limpo = config.pasta_dos_cards.trim();
    if (limpo === "") {
      return "A pasta dos cards não pode ficar vazia.";
    }
    if (limpo.startsWith("/") || limpo.startsWith("~") || contemCaracterInvalidoDeCaminho(limpo)) {
      return "A pasta dos cards contém caminho ou caracteres inválidos.";
    }
  }
  if (config.usuario_ativo !== null) {
    const limpo = config.usuario_ativo.trim();
    if (limpo === "") {
      return "O usuário ativo não pode ficar vazio.";
    }
    if (limpo.includes("/") || contemCaracterInvalidoDeCaminho(limpo)) {
      return "O usuário ativo contém caracteres inválidos de caminho.";
    }
  }
  const prompts: [AlvoAgente, string | null][] = [
    ["ticket", config.prompt_agente_ticket],
    ["coluna", config.prompt_agente_coluna],
    ["board", config.prompt_agente_board],
  ];
  for (const [alvo, texto] of prompts) {
    if (texto === null) continue;
    const problema = validarModeloPrompt(texto, alvo);
    if (problema) return `Prompt do agente para ${alvo}: ${problema}`;
  }
  return null;
}

/** Confere as sobreposições e limites da configuração de moldes (AI Templates). */
export function validarConfigTemplates(config: ConfigTemplates): string | null {
  if (config.pasta_dos_moldes !== null) {
    const limpo = config.pasta_dos_moldes.trim();
    if (limpo === "") {
      return "A pasta dos moldes não pode ficar vazia.";
    }
    if (limpo.startsWith("/") || limpo.startsWith("\\") || limpo.includes(":") || limpo.startsWith("~")) {
      return "A pasta dos moldes precisa ser relativa ao cofre e sem barra inicial.";
    }
    if (limpo.split(/[/\\]/).some((parte) => parte.trim() === "..") || contemCaracterInvalidoDeCaminho(limpo)) {
      return "A pasta dos moldes contém \"..\" ou caracteres inválidos.";
    }
  }
  if (config.regra_de_colisao !== null && !REGRAS_COLISAO_VALIDAS.has(config.regra_de_colisao)) {
    return "A regra de colisão precisa ser incremental, overwrite ou error.";
  }
  if (config.pastas_de_imagem !== null) {
    if (config.pastas_de_imagem.some((pasta) => pasta.trim() === "" || /\p{Cc}/u.test(pasta))) {
      return "A lista de pastas de imagem não pode ter itens vazios.";
    }
  }
  if (config.limite_base64_mb !== null) {
    if (
      typeof config.limite_base64_mb !== "number" ||
      !Number.isFinite(config.limite_base64_mb) ||
      config.limite_base64_mb < 0.1 ||
      config.limite_base64_mb > 50
    ) {
      return "O limite de base64 precisa ficar entre 0,1 e 50 MB.";
    }
  }
  if (config.formato_data_padrao !== null && config.formato_data_padrao.trim() === "") {
    return "O formato de data padrão não pode ficar vazio.";
  }
  if (config.idioma_datas !== null && idiomaPorCodigo(config.idioma_datas) === undefined) {
    return "O idioma das datas precisa ser pt-BR ou en.";
  }
  return null;
}
