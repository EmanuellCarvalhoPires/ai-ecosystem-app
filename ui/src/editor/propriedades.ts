// Funções puras do painel de propriedades e aplicação da edição no editor.
import type { EditorView } from "@codemirror/view";
import type { EdicaoPropriedade, ValorPropriedade } from "./apiNotas";
import { extrairFrontmatter } from "./frontmatter";

/** Alteração de texto no formato do CodeMirror. */
export interface Alteracao {
  from: number;
  to: number;
  insert: string;
}

/** Menor alteração que transforma `antes` em `depois`; null se forem iguais. */
export function calcularAlteracaoMinima(
  antes: string,
  depois: string,
): Alteracao | null {
  if (antes === depois) return null;
  const limite = Math.min(antes.length, depois.length);
  let p = 0;
  while (p < limite && antes.charCodeAt(p) === depois.charCodeAt(p)) p++;
  // Não corta um par substituto ao meio.
  if (p > 0) {
    const c = antes.charCodeAt(p - 1);
    if (c >= 0xd800 && c <= 0xdbff) p--;
  }
  const maxSufixo = limite - p;
  let s = 0;
  while (
    s < maxSufixo &&
    antes.charCodeAt(antes.length - 1 - s) ===
      depois.charCodeAt(depois.length - 1 - s)
  ) {
    s++;
  }
  if (s > 0) {
    const c = antes.charCodeAt(antes.length - s);
    if (c >= 0xdc00 && c <= 0xdfff) s--;
  }
  return {
    from: p,
    to: antes.length - s,
    insert: depois.slice(p, depois.length - s),
  };
}

/** Bloco de frontmatter do começo do texto (vazio se a nota não tiver). */
export function blocoFrontmatter(texto: string): {
  bloco: string;
  fim: number;
} {
  const fm = extrairFrontmatter(texto);
  if (!fm) return { bloco: "", fim: 0 };
  return { bloco: texto.slice(0, fm.fim), fim: fm.fim };
}

/** Tipos que o usuário pode escolher no painel. */
export const TIPOS_ESCOLHIVEIS = [
  "texto",
  "lista",
  "numero",
  "booleano",
  "data",
  "data_hora",
] as const;
export type TipoEscolhivel = (typeof TIPOS_ESCOLHIVEIS)[number];

/** Rótulo em português de um tipo de valor. */
export function rotuloDoTipo(tipo: ValorPropriedade["tipo"]): string {
  switch (tipo) {
    case "texto":
      return "Texto";
    case "lista":
      return "Lista";
    case "numero":
      return "Número";
    case "booleano":
      return "Caixa de seleção";
    case "data":
      return "Data";
    case "data_hora":
      return "Data e hora";
    case "nulo":
      return "Vazio";
    case "complexo":
      return "Avançado";
  }
}

/** Valor inicial de um tipo; `hoje` vem no formato AAAA-MM-DD. */
export function valorPadrao(tipo: TipoEscolhivel, hoje: string): ValorPropriedade {
  switch (tipo) {
    case "texto":
      return { tipo: "texto", valor: "" };
    case "lista":
      return { tipo: "lista", valor: [] };
    case "numero":
      return { tipo: "numero", valor: 0 };
    case "booleano":
      return { tipo: "booleano", valor: false };
    case "data":
      return { tipo: "data", valor: hoje };
    case "data_hora":
      return { tipo: "data_hora", valor: `${hoje}T00:00` };
  }
}

const PADRAO_DATA = /^\d{4}-\d{2}-\d{2}/;

/** Converte um valor para outro tipo, preservando o que der. */
export function converterValor(
  valor: ValorPropriedade,
  para: TipoEscolhivel,
  hoje: string,
): ValorPropriedade {
  if (valor.tipo === para) return valor;
  switch (valor.tipo) {
    case "texto": {
      const t = valor.valor;
      if (para === "lista") {
        return {
          tipo: "lista",
          valor: t
            .split(",")
            .map((i) => i.trim())
            .filter((i) => i !== ""),
        };
      }
      if (para === "numero") {
        const n = parseFloat(t.replace(",", "."));
        return { tipo: "numero", valor: Number.isFinite(n) ? n : 0 };
      }
      if (para === "booleano") {
        return {
          tipo: "booleano",
          valor: ["true", "sim", "1"].includes(t.trim().toLowerCase()),
        };
      }
      if (para === "data" || para === "data_hora") {
        if (!PADRAO_DATA.test(t)) return valorPadrao(para, hoje);
        const dia = t.slice(0, 10);
        if (para === "data") return { tipo: "data", valor: dia };
        return {
          tipo: "data_hora",
          valor: t.length > 10 ? t : `${dia}T00:00`,
        };
      }
      return valorPadrao(para, hoje);
    }
    case "lista":
      if (para === "texto") return { tipo: "texto", valor: valor.valor.join(", ") };
      return valorPadrao(para, hoje);
    case "numero":
      if (para === "texto") return { tipo: "texto", valor: String(valor.valor) };
      return valorPadrao(para, hoje);
    case "booleano":
      if (para === "texto") {
        return { tipo: "texto", valor: valor.valor ? "true" : "false" };
      }
      return valorPadrao(para, hoje);
    case "data":
      if (para === "data_hora") {
        return { tipo: "data_hora", valor: `${valor.valor}T00:00` };
      }
      if (para === "texto") return { tipo: "texto", valor: valor.valor };
      return valorPadrao(para, hoje);
    case "data_hora":
      if (para === "data") {
        return { tipo: "data", valor: valor.valor.split("T")[0] };
      }
      if (para === "texto") return { tipo: "texto", valor: valor.valor };
      return valorPadrao(para, hoje);
    default:
      return valorPadrao(para, hoje);
  }
}

/** Diz se o nome serve como chave de propriedade. */
export function ehChaveValida(chave: string): boolean {
  if (chave.length === 0 || chave.length > 100) return false;
  if (/[:#\r\n]/.test(chave)) return false;
  if (chave !== chave.trim()) return false;
  return !"-?[{&*!|>%@`\"'".includes(chave[0]);
}

/** Parte do backend usada para aplicar uma edição ao bloco. */
export interface ApiPropriedades {
  aplicar(texto: string, edicao: EdicaoPropriedade): Promise<string>;
}

export type ResultadoAplicacao = "aplicado" | "inalterado" | "documento-mudou";

/** Aplica a edição no editor trocando só o trecho do frontmatter que mudou. */
export async function aplicarEdicaoNoEditor(
  visao: EditorView,
  edicao: EdicaoPropriedade,
  api: ApiPropriedades,
): Promise<ResultadoAplicacao> {
  const doc = visao.state.doc.toString();
  const { bloco } = blocoFrontmatter(doc);
  const novo = await api.aplicar(bloco, edicao);
  if (visao.state.doc.toString() !== doc) return "documento-mudou";
  if (novo === bloco) return "inalterado";
  const alteracao = calcularAlteracaoMinima(bloco, novo);
  if (!alteracao) return "inalterado";
  // O bloco começa em 0, então as posições valem no documento inteiro.
  visao.dispatch({ changes: alteracao, userEvent: "input.propriedade" });
  return "aplicado";
}
