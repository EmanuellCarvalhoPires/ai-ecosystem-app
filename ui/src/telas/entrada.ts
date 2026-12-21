// Textos, estado e regras puras das telas de entrada e recuperação (testáveis sem DOM).
import type { Agente, EstadoServico, TipoAgente } from "../api";
import { TAMANHO_MINIMO_SENHA, validarSenha } from "../validacao";

export type PassoAssistente = 1 | 2 | 3 | 4;
export type CampoPassoSenha = "senha" | "confirmacao";
export type CampoRecuperacao = "codigo" | "novaSenha" | "confirmacao";

export const AVISO_TOKENS_PLUGIN_ANTES =
  "Atenção: ao redefinir a senha, os tokens antigos de agentes serão descartados e será preciso reconectar os agentes em Configurações.";

/** Mapeia o nome exibido por `listarAgentes()` para o identificador `TipoAgente`. */
export function tipoDoAgente(nome: string): TipoAgente | null {
  if (nome === "Claude Code") return "claude-code";
  if (nome === "Antigravity") return "antigravity";
  if (nome === "Grok Build") return "grok-build";
  if (nome === "Codex") return "codex";
  return null;
}

/** Seleção inicial no Passo 3: todos os agentes detectados vêm marcados por padrão. */
export function selecaoInicialAgentes(agentes: Agente[]): Record<TipoAgente, boolean> {
  const mapa: Record<TipoAgente, boolean> = {
    "claude-code": false,
    antigravity: false,
    "grok-build": false,
    codex: false,
  };
  for (const a of agentes) {
    const tipo = tipoDoAgente(a.nome);
    if (tipo && a.encontrado) mapa[tipo] = true;
  }
  return mapa;
}

export interface ResultadoConexaoAgentes {
  conectados: string[];
  falhas: Array<{ nome: string; erro: string }>;
}

/**
 * Conecta em 1 clique os agentes selecionados no Passo 3 (MCP + hooks), sem interromper os demais
 * nem bloquear a conclusão do assistente caso um arquivo esteja aberto/travado.
 */
export async function conectarAgentesSelecionados(
  agentes: Agente[],
  selecao: Record<TipoAgente, boolean>,
  acoes: {
    conectarMcp: (tipo: TipoAgente) => Promise<unknown>;
    instalarHook: (tipo: TipoAgente) => Promise<unknown>;
    formatarErro: (erro: unknown) => string;
  },
): Promise<ResultadoConexaoAgentes> {
  const conectados: string[] = [];
  const falhas: Array<{ nome: string; erro: string }> = [];
  for (const a of agentes) {
    const tipo = tipoDoAgente(a.nome);
    if (!tipo || !a.encontrado || !selecao[tipo]) continue;
    try {
      await acoes.conectarMcp(tipo);
      await acoes.instalarHook(tipo);
      conectados.push(a.nome);
    } catch (e) {
      falhas.push({ nome: a.nome, erro: acoes.formatarErro(e) });
    }
  }
  return { conectados, falhas };
}

export const ROTULO_CONFIRMACAO_CODIGO = "Guardei este código em um lugar seguro";

/** Último trecho do caminho (o nome da pasta), aceitando "\" e "/" e ignorando barra no fim. */
export function nomeDaPasta(caminho: string): string {
  const partes = caminho.split(/[\\/]+/).filter((p) => p.length > 0);
  return partes.length === 0 ? caminho : partes[partes.length - 1];
}

/** Dica ao vivo da senha: quantos caracteres faltam, ou `null` quando já tem o mínimo. */
export function dicaSenha(senha: string): string | null {
  const faltam = TAMANHO_MINIMO_SENHA - [...senha].length;
  if (faltam <= 0) return null;
  return faltam === 1 ? "Falta 1 caractere." : `Faltam ${faltam} caracteres.`;
}

export type NivelForcaSenha = "vazia" | "curta" | "minima" | "boa" | "forte";

export interface ResultadoForcaSenha {
  nivel: NivelForcaSenha;
  proporcao: number;
  rotulo: string;
  texto: string;
}

/** Avalia comprimento e variedade da senha para o indicador visual + textual. */
export function avaliarForcaSenha(senha: string): ResultadoForcaSenha {
  const tamanho = [...senha].length;
  if (tamanho === 0) {
    return {
      nivel: "vazia",
      proporcao: 0,
      rotulo: "Mínimo de 8 caracteres",
      texto: "Pelo menos 8 caracteres.",
    };
  }
  const dica = dicaSenha(senha);
  if (dica !== null) {
    return {
      nivel: "curta",
      proporcao: Math.min(0.32, tamanho / (TAMANHO_MINIMO_SENHA * 2.5)),
      rotulo: "Muito curta",
      texto: `Pelo menos 8 caracteres. ${dica}`,
    };
  }
  let pontos = 0;
  if (tamanho >= 12) pontos += 1;
  if (tamanho >= 16) pontos += 1;
  if (/[a-z]/.test(senha) && /[A-Z]/.test(senha)) pontos += 1;
  if (/\d/.test(senha) || /[^A-Za-z0-9]/.test(senha)) pontos += 1;

  if (pontos === 0) {
    return {
      nivel: "minima",
      proporcao: 0.5,
      rotulo: "Mínimo atingido",
      texto: "Mínimo atingido. Use mais caracteres ou misture letras e números para fortalecer.",
    };
  }
  if (pontos <= 2) {
    return {
      nivel: "boa",
      proporcao: 0.78,
      rotulo: "Senha boa",
      texto: "Senha boa.",
    };
  }
  return {
    nivel: "forte",
    proporcao: 1,
    rotulo: "Senha forte",
    texto: "Senha forte.",
  };
}

/** Valida os dois campos de senha e indica qual campo deve receber o foco em caso de erro. */
export function validarSenhasComCampo(
  senha: string,
  confirmacao: string,
): { erro: string; campo: CampoPassoSenha } | null {
  const erro = validarSenha(senha, confirmacao);
  if (!erro) return null;
  const campo: CampoPassoSenha = [...senha].length < TAMANHO_MINIMO_SENHA ? "senha" : "confirmacao";
  return { erro, campo };
}

/** Decide se o app deve exibir o assistente inicial (virgem ou aguardando confirmação do código). */
export function deveExibirAssistente(estado: Pick<EstadoServico, "configurado" | "codigo_pendente">): boolean {
  return !estado.configurado || estado.codigo_pendente;
}

/** Passo em que o assistente deve abrir ao montar (passo 4 quando o código ainda aguarda confirmação). */
export function passoInicialDoAssistente(
  estado?: Pick<EstadoServico, "configurado" | "codigo_pendente"> | null,
): PassoAssistente {
  if (estado?.configurado && estado.codigo_pendente) return 4;
  return 1;
}

/** Traduz o erro da recuperação de senha, que vem com jargão do backend ("módulo", "cofre"). */
export function mensagemRecuperacao(erro: string): string {
  if (/n[ãa]o confere/i.test(erro)) {
    return "O código não confere. Confira se copiou tudo, sem espaços no começo ou no fim.";
  }
  return erro.replace(/^N[ãa]o consegui abrir o m[óo]dulo:\s*/i, "");
}

/** Mensagem exibida depois da recuperação quando havia tokens antigos armazenados. */
export function avisoTokensDescartadosDepois(descartados: number): string {
  if (descartados === 1) {
    return "1 token antigo foi descartado; reconecte seus agentes em Configurações se necessário.";
  }
  return `${descartados} tokens antigos foram descartados; reconecte seus agentes em Configurações se necessário.`;
}

export interface EstadoFormularioRecuperacao {
  codigo: string;
  novaSenha: string;
  confirmacao: string;
  erro: string | null;
  campoFoco: CampoRecuperacao | null;
}

export function estadoRecuperacaoInicial(): EstadoFormularioRecuperacao {
  return {
    codigo: "",
    novaSenha: "",
    confirmacao: "",
    erro: null,
    campoFoco: null,
  };
}

/** Valida os campos de recuperação antes de chamar o backend. */
export function validarFormularioRecuperacao(
  codigo: string,
  novaSenha: string,
  confirmacao: string,
): { erro: string; campo: CampoRecuperacao } | null {
  if (codigo.trim() === "") {
    return { erro: "Informe o código de recuperação.", campo: "codigo" };
  }
  const erroSenha = validarSenhasComCampo(novaSenha, confirmacao);
  if (erroSenha) {
    return {
      erro: erroSenha.erro,
      campo: erroSenha.campo === "senha" ? "novaSenha" : "confirmacao",
    };
  }
  return null;
}

/**
 * Aplica falha da chamada de recuperação ao backend:
 * mantém o código digitado (para conferência ao colar), limpa apenas os campos de senha
 * e traduz a mensagem para linguagem comum.
 */
export function aplicarErroRecuperacao(
  atual: Pick<EstadoFormularioRecuperacao, "codigo">,
  erroBruto: string,
): EstadoFormularioRecuperacao {
  const erro = mensagemRecuperacao(erroBruto);
  return {
    codigo: atual.codigo,
    novaSenha: "",
    confirmacao: "",
    erro,
    campoFoco: /c[óo]digo/i.test(erro) ? "codigo" : "novaSenha",
  };
}

/** Confere se a confirmação do código de recuperação já permite avançar/fechar. */
export function podeConfirmarCodigoGuardado(
  codigo: string | null,
  guardadoConfirmado: boolean,
  ocupado = false,
): boolean {
  return Boolean(codigo && codigo.trim().length > 0 && guardadoConfirmado && !ocupado);
}
