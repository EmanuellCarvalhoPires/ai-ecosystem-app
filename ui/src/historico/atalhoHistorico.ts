// Atalhos globais do histórico de ações (AIE-51): Ctrl+Z desfaz; Ctrl+Shift+Z e Ctrl+Y refazem.
// Dentro de um campo de texto com foco vale o desfazer nativo do campo; o histórico de
// ações só responde quando o foco está fora de qualquer campo editável.
import { ErroHistorico, historicoApp, type GerenciadorHistorico, type SentidoHistorico } from "./historicoAcoes";

/** Dados mínimos de um KeyboardEvent para reconhecer o atalho. */
export interface EventoTeclaHistorico {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
}

/** Que operação o evento de teclado pede (ou `null` quando não é atalho do histórico). */
export function acaoDoEventoHistorico(evento: EventoTeclaHistorico): "desfazer" | "refazer" | null {
  if (evento.altKey || evento.metaKey || !evento.ctrlKey) return null;
  const tecla = evento.key.toLowerCase();
  if (tecla === "z") return evento.shiftKey ? "refazer" : "desfazer";
  if (tecla === "y" && !evento.shiftKey) return "refazer";
  return null;
}

const TIPOS_INPUT_SEM_TEXTO = new Set([
  "button",
  "checkbox",
  "color",
  "file",
  "image",
  "radio",
  "range",
  "reset",
  "submit",
]);

/** Se o elemento é um campo em que o usuário digita (input de texto, textarea, contenteditable, CodeMirror). */
/** Parte de `Element` que a verificação usa (permite testar sem DOM). */
export interface ElementoFocavel {
  tagName: string;
  getAttribute: (nome: string) => string | null;
  isContentEditable?: boolean;
}

export function ehCampoEditavel(elemento: ElementoFocavel | null): boolean {
  if (elemento === null) return false;
  const tag = elemento.tagName.toLowerCase();
  if (tag === "textarea") return true;
  if (tag === "input") {
    const tipo = (elemento.getAttribute("type") ?? "text").toLowerCase();
    return !TIPOS_INPUT_SEM_TEXTO.has(tipo);
  }
  if (tag === "select") return false;
  if (elemento.isContentEditable === true) return true;
  const atributo = elemento.getAttribute("contenteditable");
  return atributo !== null && atributo.toLowerCase() !== "false";
}

/** Texto do aviso discreto depois de desfazer ou refazer. */
export function textoAvisoHistorico(sentido: SentidoHistorico, rotulo: string): string {
  return `${sentido === "desfeito" ? "Desfeito" : "Refeito"}: ${rotulo}`;
}

export interface DependenciasAtalhoHistorico {
  gerenciador?: GerenciadorHistorico;
  elementoFocado: ElementoFocavel | null;
  /** Há um diálogo ou menu aberto por cima da tela. */
  haCamadaAberta: boolean;
  avisar: (texto: string, opcoes?: { tipo?: "info" | "aviso" | "erro"; duracaoMs?: number }) => void;
  mensagemDeErro: (erro: unknown) => string;
}

/**
 * Trata o atalho. Devolve `true` quando o evento foi consumido (o chamador chama
 * `preventDefault`); a execução em si é assíncrona e avisa o resultado.
 */
export function tratarAtalhoHistorico(
  evento: EventoTeclaHistorico,
  deps: DependenciasAtalhoHistorico,
): boolean {
  const operacao = acaoDoEventoHistorico(evento);
  if (operacao === null) return false;
  if (ehCampoEditavel(deps.elementoFocado) || deps.haCamadaAberta) return false;
  const gerenciador = deps.gerenciador ?? historicoApp;
  const contexto = gerenciador.contextoAtivo();
  if (contexto === null) return false;

  const execucao = operacao === "desfazer" ? gerenciador.desfazer(contexto) : gerenciador.refazer(contexto);
  void execucao
    .then((resultado) => {
      if (resultado === null) {
        deps.avisar(operacao === "desfazer" ? "Nada para desfazer." : "Nada para refazer.", {
          tipo: "info",
          duracaoMs: 1800,
        });
        return;
      }
      deps.avisar(textoAvisoHistorico(resultado.sentido, resultado.rotulo), { tipo: "info", duracaoMs: 2200 });
    })
    .catch((erro: unknown) => {
      const base = erro instanceof ErroHistorico ? erro.causa : erro;
      const verbo = operacao === "desfazer" ? "desfazer" : "refazer";
      const rotulo = erro instanceof ErroHistorico ? ` (${erro.rotulo})` : "";
      deps.avisar(`Não foi possível ${verbo}${rotulo}: ${deps.mensagemDeErro(base)}`, { tipo: "erro" });
    });
  return true;
}
