// Lógica pura da seção "Gerar documento" (preenchimento de arquivos modelo com agrupamentos).
// Sem DOM, window ou @tauri-apps/api, para ser testada em ambiente node no Vitest.
import type { ResultadoValidacaoModelo } from "../../editor/apiExportacao";
import { caminhoCurto } from "../../editor/variaveisNota";

export type FormatoModelo = "md" | "txt" | "html" | "json" | "docx" | "xlsx";
export type FormatoSaidaDocumento = FormatoModelo | "pdf";

export const EXTENSOES_MODELO: readonly FormatoModelo[] = [
  "html",
  "md",
  "txt",
  "json",
  "docx",
  "xlsx",
];

/**
 * Identifica o formato de modelo aceito a partir do caminho do arquivo.
 * Devolve `null` para arquivos sem extensão ou com extensão não suportada.
 */
export function detectarFormatoModelo(caminho: string): FormatoModelo | null {
  const limpo = caminho.trim();
  if (limpo === "") return null;
  const ultimoSep = Math.max(limpo.lastIndexOf("/"), limpo.lastIndexOf("\\"));
  const nome = limpo.slice(ultimoSep + 1);
  const ponto = nome.lastIndexOf(".");
  if (ponto <= 0 || ponto === nome.length - 1) return null;
  const ext = nome.slice(ponto + 1).toLowerCase();
  if (ext === "htm" || ext === "html") return "html";
  if (ext === "md" || ext === "txt" || ext === "json" || ext === "docx" || ext === "xlsx") {
    return ext;
  }
  return null;
}

/**
 * Formatos de saída suportados pelo motor (`crates/vault/src/substituicao.rs`) para cada origem.
 */
export function formatosSaidaPara(origem: FormatoModelo | null): FormatoSaidaDocumento[] {
  if (origem === null) return [];
  switch (origem) {
    case "md":
      return ["md", "docx", "pdf", "html", "txt"];
    case "html":
      return ["html", "pdf"];
    case "txt":
    case "json":
    case "docx":
    case "xlsx":
      return [origem];
  }
}

export function rotuloFormatoDocumento(formato: FormatoSaidaDocumento): string {
  return formato.toUpperCase();
}

/** Nome base sem extensão a partir do caminho do arquivo modelo. */
export function nomeBaseDoModelo(caminho: string): string {
  const limpo = caminho.trim();
  if (limpo === "") return "documento";
  const ultimoSep = Math.max(limpo.lastIndexOf("/"), limpo.lastIndexOf("\\"));
  const nome = limpo.slice(ultimoSep + 1);
  const ponto = nome.lastIndexOf(".");
  const base = ponto > 0 ? nome.slice(0, ponto) : nome;
  return base.trim() === "" ? "documento" : base.trim();
}

/** Caminho resumido de saída exibido na tela antes da geração. */
export function caminhoPrevistoDocumento(params: {
  caminhoModelo: string;
  nomeArquivo: string;
  pastaDestino: string | null;
  formatoSaida: FormatoSaidaDocumento | null;
  proteger: boolean;
}): string {
  const base = params.nomeArquivo.trim() || nomeBaseDoModelo(params.caminhoModelo);
  const ext = params.proteger ? "7z" : (params.formatoSaida ?? "documento");
  const nomeFinal = `${base}.${ext}`;
  if (params.pastaDestino === null || params.pastaDestino.trim() === "") {
    return `…\\${nomeFinal}`;
  }
  const pasta = params.pastaDestino.trim();
  const sep = pasta.includes("/") && !pasta.includes("\\") ? "/" : "\\";
  const pastaSemBarra = pasta.replace(/[\\/]+$/, "");
  return `${caminhoCurto(pastaSemBarra)}${sep}${nomeFinal}`;
}

export function podeValidarModelo(params: {
  caminhoModelo: string;
  formatoOrigem: FormatoModelo | null;
}): { pode: boolean; motivo: string | null } {
  if (params.caminhoModelo.trim() === "") {
    return { pode: false, motivo: "Escolha um arquivo modelo para validar." };
  }
  if (params.formatoOrigem === null) {
    return {
      pode: false,
      motivo: "Formato não suportado. Use .html, .md, .txt, .json, .docx ou .xlsx.",
    };
  }
  return { pode: true, motivo: null };
}

export function podeGerarDocumento(params: {
  caminhoModelo: string;
  formatoOrigem: FormatoModelo | null;
  formatoSaida: FormatoSaidaDocumento | null;
  pastaDestino: string | null;
  validacao: ResultadoValidacaoModelo | null;
}): { pode: boolean; motivo: string | null } {
  const base = podeValidarModelo({
    caminhoModelo: params.caminhoModelo,
    formatoOrigem: params.formatoOrigem,
  });
  if (!base.pode) return base;

  if (params.formatoSaida === null) {
    return { pode: false, motivo: "Escolha o formato de saída." };
  }
  if (params.pastaDestino === null || params.pastaDestino.trim() === "") {
    return { pode: false, motivo: "Escolha a pasta de destino." };
  }
  if (params.validacao !== null && !params.validacao.valido) {
    return {
      pode: false,
      motivo: "Corrija os problemas nas referências do modelo antes de gerar.",
    };
  }
  return { pode: true, motivo: null };
}

export function resumirValidacaoModelo(resultado: ResultadoValidacaoModelo): string {
  if (!resultado.valido) {
    const n = resultado.problemas.length;
    return n === 1
      ? "1 problema encontrado nas referências do modelo."
      : `${n} problemas encontrados nas referências do modelo.`;
  }
  if (resultado.total_referencias === 0) {
    return "Modelo válido. Nenhuma referência de agrupamento encontrada.";
  }
  const refs =
    resultado.total_referencias === 1
      ? "1 referência encontrada"
      : `${resultado.total_referencias} referências encontradas`;
  const campos =
    resultado.chaves_usadas.length === 1
      ? "1 campo distinto"
      : `${resultado.chaves_usadas.length} campos distintos`;
  return `Modelo válido: ${refs} (${campos}).`;
}
