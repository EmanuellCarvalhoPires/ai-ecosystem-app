// Regras puras do formulário de bug: nomes de arquivo, referências de print no texto, validação e o
// pacote binário enviado ao backend (4 bytes com o tamanho do JSON, o JSON e os arquivos).

/** Tamanho máximo de cada print ou anexo (o mesmo do backend). */
export const LIMITE_ARQUIVO_BYTES = 50 * 1024 * 1024;
/** Soma máxima dos arquivos de um bug (a mesma do backend). */
export const LIMITE_TOTAL_BYTES = 100 * 1024 * 1024;
export const LIMITE_TITULO = 200;
export const LIMITE_TEXTO = 20_000;

/** Print ou anexo ainda no rascunho. */
export interface ArquivoRascunho {
  /** Id local, só para a lista da tela. */
  id: string;
  nome: string;
  tipo: "print" | "anexo";
  arquivo: Blob;
}

const PROIBIDOS = new Set(["\\", "/", ":", "*", "?", '"', "<", ">", "|"]);
const TAMANHO_MAXIMO_NOME = 120;

/** Troca caracteres proibidos no Windows, tira pontos das pontas e limita a 120 caracteres. */
export function sanitizarNome(nome: string): string {
  const trocado = Array.from(nome, (c) => (PROIBIDOS.has(c) || c.charCodeAt(0) < 0x20 ? "-" : c)).join("");
  let limpo = trocado.trim().replace(/^\.+/, "").replace(/\.+$/, "");
  if (limpo.length === 0) limpo = "arquivo";
  if (limpo.length <= TAMANHO_MAXIMO_NOME) return limpo;
  const ponto = limpo.lastIndexOf(".");
  const extensao = ponto > 0 && limpo.length - ponto <= 10 ? limpo.slice(ponto) : "";
  return limpo.slice(0, TAMANHO_MAXIMO_NOME - extensao.length) + extensao;
}

/** Nome sem repetir (sem diferenciar maiúsculas): acrescenta `-2`, `-3`... antes da extensão. */
export function nomeUnico(nome: string, existentes: readonly string[]): string {
  const base = sanitizarNome(nome);
  const usados = new Set(existentes.map((n) => n.toLowerCase()));
  if (!usados.has(base.toLowerCase())) return base;
  const ponto = base.lastIndexOf(".");
  const raiz = ponto > 0 ? base.slice(0, ponto) : base;
  const extensao = ponto > 0 ? base.slice(ponto) : "";
  for (let n = 2; ; n++) {
    const candidato = `${raiz}-${n}${extensao}`;
    if (!usados.has(candidato.toLowerCase())) return candidato;
  }
}

/** Extensão de imagem pelo tipo MIME (png quando não reconhece). */
export function extensaoDeImagem(mime: string): string {
  const tipo = mime.toLowerCase();
  if (tipo.includes("jpeg") || tipo.includes("jpg")) return "jpg";
  if (tipo.includes("gif")) return "gif";
  if (tipo.includes("webp")) return "webp";
  if (tipo.includes("bmp")) return "bmp";
  return "png";
}

/** Nome do próximo print colado: `print-1.png`, `print-2.png`... sem repetir os existentes. */
export function nomePrint(mime: string, existentes: readonly string[]): string {
  const prints = existentes.filter((n) => /^print-\d+\./i.test(n)).length;
  return nomeUnico(`print-${prints + 1}.${extensaoDeImagem(mime)}`, existentes);
}

/** Referência Markdown de um print no texto do bug. */
export function referenciaPrint(nome: string): string {
  return `![${nome}](arquivos/${encodeURI(nome)})`;
}

function escaparRegex(texto: string): string {
  return texto.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** Tira do texto a referência de um print removido (e a quebra de linha que sobrar). */
export function removerReferencia(texto: string, nome: string): string {
  const alvo = escaparRegex(referenciaPrint(nome));
  return texto.replace(new RegExp(`\\n?${alvo}`, "g"), "").replace(/^\n+/, "");
}

/** Insere um texto na posição do cursor e devolve o novo texto e o novo cursor. */
export function inserirNoCursor(
  texto: string,
  inicio: number,
  fim: number,
  insercao: string,
): { texto: string; cursor: number } {
  const a = Math.max(0, Math.min(inicio, texto.length));
  const b = Math.max(a, Math.min(fim, texto.length));
  const antes = texto.slice(0, a);
  const prefixo = antes.length > 0 && !antes.endsWith("\n") ? "\n" : "";
  const novo = `${antes}${prefixo}${insercao}${texto.slice(b)}`;
  return { texto: novo, cursor: a + prefixo.length + insercao.length };
}

/** Mensagem do primeiro problema do rascunho, ou `null` se pode enviar. */
export function validarRascunho(
  titulo: string,
  texto: string,
  arquivos: readonly Pick<ArquivoRascunho, "nome" | "arquivo">[],
): string | null {
  if (titulo.trim().length === 0) return "Escreva um título para o bug.";
  if (titulo.trim().length > LIMITE_TITULO) return `O título passa de ${LIMITE_TITULO} caracteres.`;
  if (texto.length > LIMITE_TEXTO) return `O texto passa de ${LIMITE_TEXTO.toLocaleString("pt-BR")} caracteres.`;
  const grande = arquivos.find((a) => a.arquivo.size > LIMITE_ARQUIVO_BYTES);
  if (grande) return `${grande.nome} tem mais de 50 MB.`;
  const total = arquivos.reduce((soma, a) => soma + a.arquivo.size, 0);
  if (total > LIMITE_TOTAL_BYTES) return "Os arquivos somam mais de 100 MB.";
  return null;
}

/** Tamanho legível: `512 B`, `1,5 KB`, `2,3 MB`. */
export function formatarTamanho(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toLocaleString("pt-BR", { maximumFractionDigits: 1 })} KB`;
  return `${(kb / 1024).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} MB`;
}

/** Monta o pacote binário do bug: u32 little-endian com o tamanho do JSON, o JSON e os arquivos. */
export async function montarPacote(
  titulo: string,
  texto: string,
  arquivos: readonly ArquivoRascunho[],
): Promise<Uint8Array> {
  const conteudos = await Promise.all(arquivos.map(async (a) => new Uint8Array(await a.arquivo.arrayBuffer())));
  const meta = {
    titulo: titulo.trim(),
    texto,
    arquivos: arquivos.map((a, i) => ({ nome: a.nome, tipo: a.tipo, tamanho: conteudos[i].byteLength })),
  };
  const json = new TextEncoder().encode(JSON.stringify(meta));
  const total = 4 + json.byteLength + conteudos.reduce((s, c) => s + c.byteLength, 0);
  const pacote = new Uint8Array(total);
  new DataView(pacote.buffer).setUint32(0, json.byteLength, true);
  pacote.set(json, 4);
  let posicao = 4 + json.byteLength;
  for (const c of conteudos) {
    pacote.set(c, posicao);
    posicao += c.byteLength;
  }
  return pacote;
}
