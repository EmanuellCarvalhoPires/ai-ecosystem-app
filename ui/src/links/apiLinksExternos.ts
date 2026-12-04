import { invoke } from "@tauri-apps/api/core";
import { mensagemDeErro } from "../api";
import { avisar } from "../telas/comum/avisos";
import { dominioDaUrl } from "./urls";

/** Prévia de um link externo devolvida pelo app (comando `link_previa`). */
export interface PreviaLink {
  url: string;
  dominio: string;
  titulo: string | null;
}

/** Cache da sessão da interface: cada URL é pedida uma vez só. */
const cachePrevias = new Map<string, Promise<PreviaLink>>();
/** Prévias já resolvidas, para desenhar o card sem esperar. */
const previasProntas = new Map<string, PreviaLink>();

/** Prévia já carregada (ou undefined), sem disparar requisição. */
export function previaEmCache(url: string): PreviaLink | undefined {
  return previasProntas.get(url);
}

/** Busca (uma vez) o domínio e o título da página. Nunca rejeita: sem título, só o domínio. */
export function buscarPreviaLink(url: string): Promise<PreviaLink> {
  const existente = cachePrevias.get(url);
  if (existente) return existente;
  const promessa = invoke<PreviaLink>("link_previa", { url })
    .catch((): PreviaLink => ({ url, dominio: dominioDaUrl(url), titulo: null }))
    .then((previa) => {
      previasProntas.set(url, previa);
      return previa;
    });
  cachePrevias.set(url, promessa);
  return promessa;
}

/** Abre o link no navegador (ou cliente de e-mail) padrão do sistema. */
export function abrirLinkExterno(url: string): Promise<void> {
  return invoke<void>("link_abrir_externo", { url });
}

/** Abre o link e mostra um aviso de erro se o sistema recusar. */
export function abrirLinkExternoComAviso(url: string): void {
  abrirLinkExterno(url).catch((erro: unknown) => {
    avisar(`Não foi possível abrir o link: ${mensagemDeErro(erro)}`, { tipo: "erro" });
  });
}
