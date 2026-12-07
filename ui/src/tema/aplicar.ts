import { EVENTO_APARENCIA, lerAparencia } from "../api";
import type { AparenciaAtiva, ModoTema } from "../api";
import { escutarEventoTauri } from "../estado/armazem";
import { sincronizarBarraDeTitulo } from "./barraTitulo";
import { resolverModo } from "./variaveis";

export const ID_ESTILO_TEMA = "aie-tema";
export const ATRIBUTO_TRECHO = "data-aie-trecho";

let modoAtual: ModoTema = "sistema";
let consulta: MediaQueryList | null = null;
let assinado = false;

/** Cria sob demanda a consulta do sistema, com um único ouvinte. */
function consultaDoSistema(): MediaQueryList {
  if (consulta === null) {
    consulta = window.matchMedia("(prefers-color-scheme: dark)");
    consulta.addEventListener("change", () => {
      if (modoAtual === "sistema") aplicarModo(modoAtual);
    });
  }
  return consulta;
}

/** Define o modo (claro, escuro ou do sistema) no atributo data-theme do <html>. */
export function aplicarModo(modo: ModoTema): void {
  modoAtual = modo;
  document.documentElement.dataset.theme = resolverModo(modo, consultaDoSistema().matches);
  sincronizarBarraDeTitulo();
}

/** Segue o tema do Windows até a aparência escolhida ser carregada. */
export function aplicarModoInicial(): void {
  aplicarModo("sistema");
}

/**
 * Põe o CSS do tema e dos trechos no documento. Ordem final no head:
 * estilos do app, tema, trechos (o que vem depois vence).
 */
export function aplicarAparencia(ativa: AparenciaAtiva): void {
  let estiloTema = document.getElementById(ID_ESTILO_TEMA);
  if (estiloTema === null) {
    estiloTema = document.createElement("style");
    estiloTema.id = ID_ESTILO_TEMA;
  }
  estiloTema.textContent = ativa.css_tema;
  document.head.appendChild(estiloTema); // cria ou move para o fim

  document.head.querySelectorAll(`style[${ATRIBUTO_TRECHO}]`).forEach((no) => no.remove());
  for (const trecho of ativa.trechos) {
    const estilo = document.createElement("style");
    estilo.setAttribute(ATRIBUTO_TRECHO, trecho.nome);
    estilo.textContent = trecho.css;
    document.head.appendChild(estilo);
  }

  aplicarModo(ativa.aparencia.modo);
}

/** Carrega a aparência escolhida e acompanha as mudanças; nunca lança. */
export async function iniciarTema(): Promise<void> {
  try {
    aplicarAparencia(await lerAparencia());
  } catch {
    // mantém o modo do sistema
  }
  if (assinado) return;
  assinado = true;
  escutarEventoTauri<AparenciaAtiva>(EVENTO_APARENCIA, aplicarAparencia);
}
