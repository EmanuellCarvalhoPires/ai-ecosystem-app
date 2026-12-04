// Ícones Lucide do menu de referências do Environment Keys (AIE-53). Os nós são os do pacote
// lucide (mesmos desenhos do lucide-react) e viram SVG por createElementNS, nunca por innerHTML,
// para servir tanto ao menu do CodeMirror quanto ao menu dos campos simples.
import type { IconePlaceholder } from "./placeholdersNucleo";

/** Nó de um ícone Lucide: tag SVG e atributos. */
export type NoSvg = [string, Record<string, string>];
type No = NoSvg;

const NOS: Record<IconePlaceholder, No[]> = {
  "key-round": [
    [
      "path",
      {
        d: "M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z",
      },
    ],
    ["circle", { cx: "16.5", cy: "7.5", r: ".5", fill: "currentColor" }],
  ],
  "user-round-key": [
    ["path", { d: "M19 11v6" }],
    ["path", { d: "M19 13h2" }],
    ["path", { d: "M2 21a8 8 0 0 1 12.868-6.349" }],
    ["circle", { cx: "10", cy: "8", r: "5" }],
    ["circle", { cx: "19", cy: "19", r: "2" }],
  ],
  "shield-check": [
    [
      "path",
      {
        d: "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z",
      },
    ],
    ["path", { d: "m9 12 2 2 4-4" }],
  ],
  variable: [
    ["path", { d: "M8 21s-4-3-4-9 4-9 4-9" }],
    ["path", { d: "M16 3s4 3 4 9-4 9-4 9" }],
    ["line", { x1: "15", x2: "9", y1: "9", y2: "15" }],
    ["line", { x1: "9", x2: "15", y1: "9", y2: "15" }],
  ],
  layers: [
    [
      "path",
      {
        d: "M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z",
      },
    ],
    [
      "path",
      {
        d: "M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12",
      },
    ],
    [
      "path",
      {
        d: "M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17",
      },
    ],
  ],
  lock: [
    ["rect", { width: "18", height: "11", x: "3", y: "11", rx: "2", ry: "2" }],
    ["path", { d: "M7 11V7a5 5 0 0 1 10 0v4" }],
  ],
  "id-card": [
    ["path", { d: "M13 19a4 4 0 00-8 0" }],
    ["path", { d: "M16 10h2" }],
    ["path", { d: "M16 14h2" }],
    ["circle", { cx: "9", cy: "12", r: "3" }],
    ["rect", { x: "2", y: "5", width: "20", height: "14", rx: "2" }],
  ],
  eye: [
    [
      "path",
      {
        d: "M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0",
      },
    ],
    ["circle", { cx: "12", cy: "12", r: "3" }],
  ],
  funnel: [
    [
      "path",
      {
        d: "M10 20a1 1 0 0 0 .553.895l2 1A1 1 0 0 0 14 21v-7a2 2 0 0 1 .517-1.341L21.74 4.67A1 1 0 0 0 21 3H3a1 1 0 0 0-.742 1.67l7.225 7.989A2 2 0 0 1 10 14z",
      },
    ],
  ],
};

const NAMESPACE_SVG = "http://www.w3.org/2000/svg";

function elementoSvg(
  doc: Document,
  nome: string,
  atributos: Record<string, string>,
): SVGElement {
  const elemento = doc.createElementNS(NAMESPACE_SVG, nome);
  for (const [chave, valor] of Object.entries(atributos))
    elemento.setAttribute(chave, valor);
  return elemento;
}

/** Cria um ícone Lucide (traço 1,75) a partir dos nós do pacote lucide, por createElementNS. */
export function criarIconeDeNos(
  nos: readonly NoSvg[],
  tamanho = 16,
  doc: Document = document,
): SVGElement {
  const svg = elementoSvg(doc, "svg", {
    xmlns: NAMESPACE_SVG,
    width: String(tamanho),
    height: String(tamanho),
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": "1.75",
    "stroke-linecap": "round",
    "stroke-linejoin": "round",
    "aria-hidden": "true",
  });
  svg.classList.add("lucide");
  for (const [tag, atributos] of nos)
    svg.appendChild(elementoSvg(doc, tag, atributos));
  return svg;
}

/** Cria o ícone Lucide de 16 px (traço 1,75) de uma opção do menu. */
export function criarIconePlaceholder(
  nome: IconePlaceholder,
  doc: Document = document,
): SVGElement {
  const svg = criarIconeDeNos(NOS[nome], 16, doc);
  svg.classList.add("aie-ref-icone");
  return svg;
}

/** Prefixo do `type` das opções do CodeMirror que levam ícone de referência. */
export const PREFIXO_TIPO_COMPLETION = "aie-ref-";
