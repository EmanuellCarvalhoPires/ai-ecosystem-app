/*
 * Ícones SVG para widgets do CodeMirror (que não usam React). Os caminhos são os
 * do lucide; cada elemento é criado por createElementNS e setAttribute, nunca
 * por innerHTML.
 */

import type { CategoriaEmbed } from "./tiposEmbed";

const NAMESPACE_SVG = "http://www.w3.org/2000/svg";

type Atributos = Record<string, string>;

function elementoSvg(nome: string, atributos: Atributos): SVGElement {
  const elemento = document.createElementNS(NAMESPACE_SVG, nome);
  for (const [chave, valor] of Object.entries(atributos)) elemento.setAttribute(chave, valor);
  return elemento;
}

/** Cria o <svg> base de 16 px no estilo do lucide, já com os filhos. */
function criarIcone(filhos: SVGElement[]): SVGElement {
  const svg = elementoSvg("svg", {
    xmlns: NAMESPACE_SVG,
    width: "16",
    height: "16",
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": "1.75",
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
    "aria-hidden": "true",
  });
  svg.classList.add("lucide");
  for (const filho of filhos) svg.appendChild(filho);
  return svg;
}

/** Ícone "copy" do lucide. */
export function criarIconeCopiar(): SVGElement {
  return criarIcone([
    elementoSvg("rect", { width: "14", height: "14", x: "8", y: "8", rx: "2", ry: "2" }),
    elementoSvg("path", { d: "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" }),
  ]);
}

/** Ícone "globe" do lucide (mini card de link externo). */
export function criarIconeGlobo(): SVGElement {
  return criarIcone([
    elementoSvg("circle", { cx: "12", cy: "12", r: "10" }),
    elementoSvg("path", { d: "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" }),
    elementoSvg("path", { d: "M2 12h20" }),
  ]);
}

/** Ícone "mail" do lucide (mini card de e-mail). */
export function criarIconeEmail(): SVGElement {
  return criarIcone([
    elementoSvg("rect", { width: "20", height: "16", x: "2", y: "4", rx: "2" }),
    elementoSvg("path", { d: "m22 7-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7" }),
  ]);
}

/** Ícone "refresh-cw" do lucide. */
export function criarIconeAtualizar(): SVGElement {
  return criarIcone([
    elementoSvg("path", { d: "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" }),
    elementoSvg("path", { d: "M21 3v5h-5" }),
    elementoSvg("path", { d: "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" }),
    elementoSvg("path", { d: "M8 16H3v5" }),
  ]);
}

/** Ícone "plus" do lucide. */
export function criarIconeMais(): SVGElement {
  return criarIcone([
    elementoSvg("path", { d: "M5 12h14" }),
    elementoSvg("path", { d: "M12 5v14" }),
  ]);
}

/** Ícone "grip" do lucide (nove pontos), usado no canto que seleciona a tabela. */
export function criarIconeGrade(): SVGElement {
  const pontos: [string, string][] = [];
  for (const cy of ["5", "12", "19"]) for (const cx of ["5", "12", "19"]) pontos.push([cx, cy]);
  return criarIcone(pontos.map(([cx, cy]) => elementoSvg("circle", { cx, cy, r: "1" })));
}

/** Ícone "check" do lucide. */
export function criarIconeCheck(): SVGElement {
  return criarIcone([elementoSvg("path", { d: "M20 6 9 17l-5-5" })]);
}

/** Ícone "chevron-down" do lucide. */
export function criarIconeChevronBaixo(): SVGElement {
  return criarIcone([elementoSvg("path", { d: "m6 9 6 6 6-6" })]);
}

/** Ícone "chevron-right" do lucide. */
export function criarIconeChevronDireita(): SVGElement {
  return criarIcone([elementoSvg("path", { d: "m9 18 6-6-6-6" })]);
}

/** Ícone "file-text" do lucide (nota). */
export function criarIconeNota(): SVGElement {
  return criarIcone([
    elementoSvg("path", { d: "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" }),
    elementoSvg("path", { d: "M14 2v4a2 2 0 0 0 2 2h4" }),
    elementoSvg("path", { d: "M10 9H8" }),
    elementoSvg("path", { d: "M16 13H8" }),
    elementoSvg("path", { d: "M16 17H8" }),
  ]);
}

/** Ícone "image-off" do lucide (imagem não encontrada). */
export function criarIconeImagemAusente(): SVGElement {
  return criarIcone([
    elementoSvg("line", { x1: "2", x2: "22", y1: "2", y2: "22" }),
    elementoSvg("path", { d: "M10.41 10.41a2 2 0 1 1-2.83-2.83" }),
    elementoSvg("line", { x1: "13.5", x2: "6", y1: "13.5", y2: "21" }),
    elementoSvg("line", { x1: "18", x2: "21", y1: "12", y2: "15" }),
    elementoSvg("path", { d: "M3.59 3.59A1.99 1.99 0 0 0 3 5v14a2 2 0 0 0 2 2h14c.55 0 1.052-.22 1.41-.59" }),
    elementoSvg("path", { d: "M21 15V5a2 2 0 0 0-2-2H9" }),
  ]);
}

/** Ícone do callout pelo tipo (info, warning, danger, success, tip, question, quote, bug, example, todo, note). */
export function criarIconeCallout(tipo: string): SVGElement {
  const t = tipo.toLowerCase();
  if (t === "warning" || t === "caution" || t === "attention") {
    return criarIcone([
      elementoSvg("path", { d: "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3" }),
      elementoSvg("path", { d: "M12 9v4" }),
      elementoSvg("path", { d: "M12 17h.01" }),
    ]);
  }
  if (t === "danger" || t === "error" || t === "failure" || t === "fail" || t === "missing") {
    return criarIcone([
      elementoSvg("circle", { cx: "12", cy: "12", r: "10" }),
      elementoSvg("path", { d: "m15 9-6 6" }),
      elementoSvg("path", { d: "m9 9 6 6" }),
    ]);
  }
  if (t === "bug") {
    return criarIcone([
      elementoSvg("path", { d: "m8 2 1.88 1.88" }),
      elementoSvg("path", { d: "M14.12 3.88 16 2" }),
      elementoSvg("path", { d: "M9 7.13v-1a3.003 3.003 0 1 1 6 0v1" }),
      elementoSvg("path", { d: "M12 20c-3.3 0-6-2.7-6-6v-3a4 4 0 0 1 4-4h4a4 4 0 0 1 4 4v3c0 3.3-2.7 6-6 6" }),
      elementoSvg("path", { d: "M12 20v-9" }),
    ]);
  }
  if (t === "success" || t === "check" || t === "done" || t === "todo") {
    return criarIcone([
      elementoSvg("circle", { cx: "12", cy: "12", r: "10" }),
      elementoSvg("path", { d: "m9 12 2 2 4-4" }),
    ]);
  }
  if (t === "tip" || t === "hint" || t === "important") {
    return criarIcone([
      elementoSvg("path", { d: "M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5" }),
      elementoSvg("path", { d: "M9 18h6" }),
      elementoSvg("path", { d: "M10 22h4" }),
    ]);
  }
  if (t === "question" || t === "help" || t === "faq") {
    return criarIcone([
      elementoSvg("circle", { cx: "12", cy: "12", r: "10" }),
      elementoSvg("path", { d: "M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3" }),
      elementoSvg("path", { d: "M12 17h.01" }),
    ]);
  }
  if (t === "quote" || t === "cite") {
    return criarIcone([
      elementoSvg("path", { d: "M16 3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2 1 1 0 0 1 1 1v1a2 2 0 0 1-2 2 1 1 0 0 0-1 1v2a1 1 0 0 0 1 1 6 6 0 0 0 6-6V5a2 2 0 0 0-2-2z" }),
      elementoSvg("path", { d: "M5 3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2 1 1 0 0 1 1 1v1a2 2 0 0 1-2 2 1 1 0 0 0-1 1v2a1 1 0 0 0 1 1 6 6 0 0 0 6-6V5a2 2 0 0 0-2-2z" }),
    ]);
  }
  if (t === "example") {
    return criarIcone([
      elementoSvg("line", { x1: "8", x2: "21", y1: "6", y2: "6" }),
      elementoSvg("line", { x1: "8", x2: "21", y1: "12", y2: "12" }),
      elementoSvg("line", { x1: "8", x2: "21", y1: "18", y2: "18" }),
      elementoSvg("line", { x1: "3", x2: "3.01", y1: "6", y2: "6" }),
      elementoSvg("line", { x1: "3", x2: "3.01", y1: "12", y2: "12" }),
      elementoSvg("line", { x1: "3", x2: "3.01", y1: "18", y2: "18" }),
    ]);
  }
  return criarIcone([
    elementoSvg("circle", { cx: "12", cy: "12", r: "10" }),
    elementoSvg("path", { d: "M12 16v-4" }),
    elementoSvg("path", { d: "M12 8h.01" }),
  ]);
}

/** Ícone "external-link" do lucide (abrir arquivo/anexo). */
export function criarIconeAbrirExterno(): SVGElement {
  return criarIcone([
    elementoSvg("path", { d: "M15 3h6v6" }),
    elementoSvg("path", { d: "M10 14 21 3" }),
    elementoSvg("path", { d: "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" }),
  ]);
}

/** Ícone "app-window" do lucide (abrir no aplicativo padrão). */
export function criarIconeAppPadrao(): SVGElement {
  return criarIcone([
    elementoSvg("rect", { x: "2", y: "4", width: "20", height: "16", rx: "2" }),
    elementoSvg("path", { d: "M10 4v4" }),
    elementoSvg("path", { d: "M2 8h20" }),
    elementoSvg("path", { d: "M6 4v4" }),
  ]);
}

/** Ícone Lucide correspondente à categoria do arquivo/anexo. */
export function criarIconeCategoriaAnexo(categoria: CategoriaEmbed): SVGElement {
  switch (categoria) {
    case "imagem":
      return criarIcone([
        elementoSvg("rect", { width: "18", height: "18", x: "3", y: "3", rx: "2", ry: "2" }),
        elementoSvg("circle", { cx: "9", cy: "9", r: "2" }),
        elementoSvg("path", { d: "m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21" }),
      ]);
    case "pdf":
    case "documento":
    case "nota":
      return criarIconeNota();
    case "planilha":
      return criarIcone([
        elementoSvg("path", { d: "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" }),
        elementoSvg("path", { d: "M14 2v4a2 2 0 0 0 2 2h4" }),
        elementoSvg("path", { d: "M8 13h2" }),
        elementoSvg("path", { d: "M14 13h2" }),
        elementoSvg("path", { d: "M8 17h2" }),
        elementoSvg("path", { d: "M14 17h2" }),
      ]);
    case "apresentacao":
      return criarIcone([
        elementoSvg("path", { d: "M2 3h20" }),
        elementoSvg("path", { d: "M21 3v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V3" }),
        elementoSvg("path", { d: "m7 21 5-5 5 5" }),
      ]);
    case "arquivoCompactado":
      return criarIcone([
        elementoSvg("path", { d: "M16 22h2a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v18" }),
        elementoSvg("path", { d: "M14 2v4a2 2 0 0 0 2 2h4" }),
        elementoSvg("circle", { cx: "10", cy: "20", r: "2" }),
        elementoSvg("path", { d: "M10 7V6" }),
        elementoSvg("path", { d: "M10 12v-1" }),
        elementoSvg("path", { d: "M10 18v-2" }),
      ]);
    case "audio":
      return criarIcone([
        elementoSvg("path", { d: "M17.5 22h.5a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v3" }),
        elementoSvg("path", { d: "M14 2v4a2 2 0 0 0 2 2h4" }),
        elementoSvg("path", { d: "M2 19a2 2 0 1 1 4 0v1a2 2 0 1 1-4 0v-4a6 6 0 0 1 12 0v4a2 2 0 1 1-4 0v-1a2 2 0 1 1 4 0" }),
      ]);
    case "video":
      return criarIcone([
        elementoSvg("path", { d: "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" }),
        elementoSvg("path", { d: "M14 2v4a2 2 0 0 0 2 2h4" }),
        elementoSvg("path", { d: "m10 11 5 3-5 3v-6Z" }),
      ]);
    case "codigo":
      return criarIcone([
        elementoSvg("path", { d: "M10 12.5 8 15l2 2.5" }),
        elementoSvg("path", { d: "m14 12.5 2 2.5-2 2.5" }),
        elementoSvg("path", { d: "M14 2v4a2 2 0 0 0 2 2h4" }),
        elementoSvg("path", { d: "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" }),
      ]);
    default:
      return criarIcone([
        elementoSvg("path", { d: "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" }),
        elementoSvg("path", { d: "M14 2v4a2 2 0 0 0 2 2h4" }),
      ]);
  }
}
