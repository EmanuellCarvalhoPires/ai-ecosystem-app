// Valores e validação do formulário de Configurações > Sticky Notes e Foco. Sem DOM nem Tauri.
import type { ErrosCampos } from "../../componentes/estadoFormulario";
import type { ConfigSticky } from "./apiSticky";

/** Texto da notificação ao zerar o timer, quando o usuário não mudou. */
export const TEXTO_NOTIFICACAO_PADRAO = "Tempo esgotado: {tarefa} ({duracao})";

/** Variáveis aceitas no texto da notificação. */
export const VARIAVEIS_NOTIFICACAO = ["{tarefa}", "{duracao}"] as const;

/** Exemplo usado na prévia da notificação. */
export const TAREFA_DE_EXEMPLO = "Revisar o PR do Clonador (DEVAT-52)";
export const DURACAO_DE_EXEMPLO_MIN = 60;

/** Opções de duração padrão do formulário (`null` = sem timer). */
export const DURACOES_PADRAO: readonly (number | null)[] = [null, 15, 30, 45, 60];

export interface ValoresSticky {
  /** Pasta no cofre, sem barra no fim. */
  pasta: string;
  fixarPadrao: boolean;
  protecaoPadrao: boolean;
  restaurarJanelas: boolean;
  abrirFocoAoIniciar: boolean;
  duracaoPadraoMin: number | null;
  somAoZerar: boolean;
  notificacaoAoZerar: boolean;
  textoNotificacao: string;
}

export const VALORES_STICKY_INICIAIS: ValoresSticky = {
  pasta: "Sticky Notes",
  fixarPadrao: true,
  protecaoPadrao: true,
  restaurarJanelas: true,
  abrirFocoAoIniciar: true,
  duracaoPadraoMin: null,
  somAoZerar: false,
  notificacaoAoZerar: true,
  textoNotificacao: TEXTO_NOTIFICACAO_PADRAO,
};

export const ORDEM_CAMPOS_STICKY: readonly (keyof ValoresSticky & string)[] = ["pasta", "textoNotificacao"];

/** Pasta como o cofre guarda: com "/", sem barras nas pontas. */
export function normalizarPastaSticky(pasta: string): string {
  return pasta.trim().replace(/\\/g, "/").replace(/^\/+|\/+$/g, "");
}

export function valoresDeSticky(c: ConfigSticky): ValoresSticky {
  return {
    pasta: normalizarPastaSticky(c.pasta),
    fixarPadrao: c.fixar_padrao,
    protecaoPadrao: c.protecao_padrao,
    restaurarJanelas: c.restaurar_janelas,
    abrirFocoAoIniciar: c.abrir_foco_ao_iniciar,
    duracaoPadraoMin: c.duracao_padrao_min,
    somAoZerar: c.som_ao_zerar,
    notificacaoAoZerar: c.notificacao_ao_zerar,
    textoNotificacao: c.texto_notificacao,
  };
}

export function configDeSticky(v: ValoresSticky): ConfigSticky {
  return {
    pasta: normalizarPastaSticky(v.pasta),
    fixar_padrao: v.fixarPadrao,
    protecao_padrao: v.protecaoPadrao,
    restaurar_janelas: v.restaurarJanelas,
    abrir_foco_ao_iniciar: v.abrirFocoAoIniciar,
    duracao_padrao_min: v.duracaoPadraoMin,
    som_ao_zerar: v.somAoZerar,
    notificacao_ao_zerar: v.notificacaoAoZerar,
    texto_notificacao: v.textoNotificacao.trim() === "" ? TEXTO_NOTIFICACAO_PADRAO : v.textoNotificacao.trim(),
  };
}

export function validarCamposSticky(v: ValoresSticky): ErrosCampos<keyof ValoresSticky> {
  const erros: ErrosCampos<keyof ValoresSticky> = {};
  const pasta = normalizarPastaSticky(v.pasta);
  if (pasta === "") {
    erros.pasta = "Escolha a pasta das notas dentro do cofre.";
  } else if (/^[A-Za-z]:/.test(pasta) || pasta.startsWith("~")) {
    erros.pasta = "Use uma pasta dentro do cofre, sem a letra da unidade. Exemplo: Sticky Notes.";
  } else if (pasta.split("/").some((parte) => parte === ".." || parte === "." || parte === "")) {
    erros.pasta = 'O caminho não pode ter "..", "." nem barras repetidas.';
  } else if (/[*?"<>|:]/.test(pasta)) {
    erros.pasta = 'Não use ":" nem os caracteres * ? " < > | no nome da pasta.';
  }
  if (v.notificacaoAoZerar && v.textoNotificacao.trim() === "") {
    erros.textoNotificacao = "Escreva o texto da notificação ou use Restaurar padrão.";
  }
  return erros;
}

/** Insere `insercao` no lugar da seleção [inicio, fim) e devolve o texto novo e a posição do cursor. */
export function inserirNoTexto(
  texto: string,
  inicio: number,
  fim: number,
  insercao: string,
): { texto: string; cursor: number } {
  const a = Math.max(0, Math.min(inicio, texto.length));
  const b = Math.max(a, Math.min(fim, texto.length));
  return { texto: texto.slice(0, a) + insercao + texto.slice(b), cursor: a + insercao.length };
}
