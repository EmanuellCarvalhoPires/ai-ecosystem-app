import "./links.css";
import { criarIconeEmail, criarIconeGlobo } from "../editor/iconesWidget";
import { buscarPreviaLink, previaEmCache, type PreviaLink } from "./apiLinksExternos";
import { caminhoCurto, dominioDaUrl, ehUrlWeb } from "./urls";

/*
 * Mini card inline em DOM puro, para os widgets do CodeMirror. O componente React
 * (ChipLink.tsx) desenha o mesmo HTML com as mesmas classes.
 */

/** Texto da dica (title) do card: o título e a URL completa. */
export function dicaDoChip(url: string, titulo: string | null): string {
  return titulo ? `${titulo}\n${url}\nClique para abrir no navegador` : `${url}\nClique para abrir no navegador`;
}

/** Preenche o card com o que já se sabe da prévia. */
function preencher(chip: HTMLElement, url: string, previa: PreviaLink | null): void {
  const email = url.toLowerCase().startsWith("mailto:");
  const titulo = previa?.titulo ?? null;
  const dominio = email ? url.slice("mailto:".length) : (previa?.dominio ?? dominioDaUrl(url));

  const icone = document.createElement("span");
  icone.className = "aie-chip-link-icone";
  icone.appendChild(email ? criarIconeEmail() : criarIconeGlobo());

  const partes: HTMLElement[] = [icone];
  if (titulo) {
    const t = document.createElement("span");
    t.className = "aie-chip-link-titulo";
    t.textContent = titulo;
    partes.push(t);
  }
  const d = document.createElement("span");
  d.className = "aie-chip-link-dominio";
  d.textContent = titulo || email ? dominio : `${dominio}${caminhoCurto(url, 32)}`;
  partes.push(d);

  chip.classList.toggle("is-sem-titulo", !titulo);
  chip.classList.toggle("is-carregando", previa === null && ehUrlWeb(url));
  chip.title = dicaDoChip(url, titulo);
  chip.setAttribute("aria-label", `${titulo ?? dominio} (link externo)`);
  chip.replaceChildren(...partes);
}

/** Cria o card; o título chega depois, sem bloquear o desenho. */
export function criarChipLinkDom(url: string): HTMLElement {
  const chip = document.createElement("span");
  chip.className = "aie-chip-link";
  chip.setAttribute("role", "link");
  chip.setAttribute("data-href", url);
  chip.tabIndex = -1;
  const pronta = previaEmCache(url) ?? null;
  preencher(chip, url, pronta);
  if (pronta === null && ehUrlWeb(url)) {
    void buscarPreviaLink(url).then((previa) => {
      if (chip.isConnected || chip.parentNode !== null) preencher(chip, url, previa);
    });
  } else if (pronta === null) {
    chip.classList.remove("is-carregando");
  }
  return chip;
}
