// Máquina de estados do salvamento automático de uma nota aberta no editor.
// Tudo aqui é puro e imutável: o componente chama estas funções e executa as
// ações que elas pedem (salvar, recarregar, mostrar conflito).
import { extrairFrontmatter } from "./frontmatter";

/** Situação do salvamento de uma nota. */
export type Situacao =
  | "limpo"
  | "sujo"
  | "salvando"
  | "conflito"
  | "erro"
  | "somente-leitura"
  | "apagada";

/** Estado do salvamento de uma nota. */
export interface EstadoSalvamento {
  situacao: Situacao;
  /** Versão do disco sobre a qual o texto salvo foi gravado ou lido. */
  versaoBase: string;
  /** Último texto que sabemos estar no disco. */
  textoSalvo: string;
  /** Versão que o disco tem quando difere da base (conflito). */
  versaoDisco: string | null;
  /** Mensagem do último erro de salvamento. */
  mensagem: string | null;
}

/** Resultado de uma tentativa de salvar, já traduzido do backend. */
export type ResultadoDoSalvamento =
  | { tipo: "gravado"; versao: string; textoEnviado: string }
  | { tipo: "conflito"; versaoDisco: string | null }
  | { tipo: "erro"; mensagem: string };

/** O que o componente deve fazer depois de ver a versão do disco. */
export type AcaoDisco = "nada" | "recarregar" | "conflito" | "apagada";

/** Estado logo depois de ler a nota do disco. */
export function estadoInicial(
  versao: string,
  texto: string,
  somenteLeitura: boolean,
): EstadoSalvamento {
  return {
    situacao: somenteLeitura ? "somente-leitura" : "limpo",
    versaoBase: versao,
    textoSalvo: texto,
    versaoDisco: null,
    mensagem: null,
  };
}

/** Reavalia o estado depois de o texto do editor mudar. */
export function aposEdicao(
  e: EstadoSalvamento,
  textoAtual: string,
): EstadoSalvamento {
  // Estas situações só mudam por salvamento, recarga ou escolha do usuário.
  if (e.situacao !== "limpo" && e.situacao !== "sujo" && e.situacao !== "erro") {
    return e;
  }
  if (textoAtual === e.textoSalvo) {
    if (e.situacao === "limpo") return e;
    return { ...e, situacao: "limpo", mensagem: null };
  }
  if (e.situacao === "limpo") return { ...e, situacao: "sujo" };
  return e;
}

/** Há algo a salvar: o texto difere do salvo e a situação permite gravar. */
export function podeSalvar(e: EstadoSalvamento, textoAtual: string): boolean {
  return (
    (e.situacao === "sujo" || e.situacao === "erro") &&
    textoAtual !== e.textoSalvo
  );
}

/** Marca o início de um envio ao disco. */
export function iniciarSalvamento(e: EstadoSalvamento): EstadoSalvamento {
  return { ...e, situacao: "salvando", mensagem: null };
}

/** Aplica o resultado de um envio; textoAtual é o texto do editor agora. */
export function aposSalvar(
  e: EstadoSalvamento,
  r: ResultadoDoSalvamento,
  textoAtual: string,
): EstadoSalvamento {
  switch (r.tipo) {
    case "gravado":
      return {
        situacao: textoAtual === r.textoEnviado ? "limpo" : "sujo",
        versaoBase: r.versao,
        textoSalvo: r.textoEnviado,
        versaoDisco: null,
        mensagem: null,
      };
    case "conflito":
      if (r.versaoDisco === null) {
        return { ...e, situacao: "apagada", versaoDisco: null, mensagem: null };
      }
      return {
        ...e,
        situacao: "conflito",
        versaoDisco: r.versaoDisco,
        mensagem: null,
      };
    case "erro":
      return { ...e, situacao: "erro", mensagem: r.mensagem };
  }
}

/** Decide o que fazer com a versão que o disco tem agora (null = arquivo sumiu). */
export function aoVerVersaoDoDisco(
  e: EstadoSalvamento,
  versaoDisco: string | null,
  textoAtual: string,
): { estado: EstadoSalvamento; acao: AcaoDisco } {
  // A versão lida durante um envio pode ser a anterior ou a nova: ignore.
  if (e.situacao === "salvando") return { estado: e, acao: "nada" };

  if (e.situacao === "somente-leitura") {
    if (versaoDisco === e.versaoBase) return { estado: e, acao: "nada" };
    if (versaoDisco !== null) return { estado: e, acao: "recarregar" };
    return { estado: { ...e, situacao: "apagada" }, acao: "apagada" };
  }

  if (versaoDisco === null) {
    return {
      estado:
        e.situacao === "apagada" ? e : { ...e, situacao: "apagada", versaoDisco: null },
      acao: "apagada",
    };
  }

  if (versaoDisco === e.versaoBase) {
    if (e.situacao === "apagada" || e.situacao === "conflito") {
      return {
        estado: {
          ...e,
          situacao: textoAtual === e.textoSalvo ? "limpo" : "sujo",
          versaoDisco: null,
          mensagem: null,
        },
        acao: "nada",
      };
    }
    return { estado: e, acao: "nada" };
  }

  // O disco mudou fora do app.
  if (textoAtual === e.textoSalvo) return { estado: e, acao: "recarregar" };
  if (e.situacao === "conflito" && e.versaoDisco === versaoDisco) {
    return { estado: e, acao: "conflito" };
  }
  return {
    estado: { ...e, situacao: "conflito", versaoDisco, mensagem: null },
    acao: "conflito",
  };
}

/** Estado depois de recarregar a nota do disco. */
export function aposRecarregar(nota: {
  versao: string;
  texto: string;
  somenteLeitura: boolean;
}): EstadoSalvamento {
  return estadoInicial(nota.versao, nota.texto, nota.somenteLeitura);
}

/** Resolve o conflito mantendo o texto do editor: a próxima gravação vence o disco. */
export function resolverMantendoMinha(e: EstadoSalvamento): EstadoSalvamento {
  return {
    ...e,
    versaoBase: e.versaoDisco ?? e.versaoBase,
    versaoDisco: null,
    situacao: "sujo",
    mensagem: null,
  };
}

/** Tira o estado de "apagada" quando a nota é localizada em outro caminho do cofre. */
export function aoLocalizarMovida(
  e: EstadoSalvamento,
  textoAtual: string,
): EstadoSalvamento {
  if (e.situacao !== "apagada") return e;
  return {
    ...e,
    situacao: textoAtual === e.textoSalvo ? "limpo" : "sujo",
    versaoDisco: null,
    mensagem: null,
  };
}

/** Texto curto da situação, para o rodapé. */
export function rotuloDeSituacao(e: EstadoSalvamento): string {
  switch (e.situacao) {
    case "limpo":
      return "Salvo";
    case "sujo":
      return "Alterações não salvas";
    case "salvando":
      return "Salvando...";
    case "conflito":
      return "Conflito: a nota mudou no disco";
    case "erro":
      return "Erro ao salvar";
    case "somente-leitura":
      return "Somente leitura";
    case "apagada":
      return "Nota apagada ou movida";
  }
}

/** Conta as palavras do corpo da nota (sem o frontmatter). */
export function contarPalavras(texto: string): number {
  const fm = extrairFrontmatter(texto);
  const corpo = fm ? texto.slice(fm.fim) : texto;
  let total = 0;
  for (const parte of corpo.split(/\s+/)) {
    if (/[\p{L}\p{N}]/u.test(parte)) total++;
  }
  return total;
}
