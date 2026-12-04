import { createLucideIcon } from "lucide-react";

/**
 * Ícone próprio da Busca com IA (AIE-61), no desenho do Lucide (24×24, traço do tema): a lupa do
 * `search` com o brilho de quatro pontas do `sparkles` dentro da lente. A lupa diz "buscar"; o
 * brilho, o mesmo sinal de IA das propostas da IA (`AiProposal`), diz que quem busca é a IA.
 */
export const IconeBuscaIa = createLucideIcon("busca-ia", [
  ["circle", { cx: "11", cy: "11", r: "8", key: "lente" }],
  ["path", { d: "m21 21-4.3-4.3", key: "cabo" }],
  [
    "path",
    {
      d: "M11 7c.3 2.1 1.4 3.4 3.5 4-2.1.6-3.2 1.9-3.5 4-.3-2.1-1.4-3.4-3.5-4 2.1-.6 3.2-1.9 3.5-4z",
      key: "brilho",
    },
  ],
]);
