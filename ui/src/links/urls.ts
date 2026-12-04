/*
 * Regras puras dos links externos (AIE-41): quais URLs abrem fora do app, o domínio
 * exibido no mini card e a divisão de um texto simples em trechos e links.
 */

/** URL que o app abre no navegador ou no cliente de e-mail do sistema. */
export function ehUrlExterna(url: string | null | undefined): url is string {
  if (!url) return false;
  return /^(https?:\/\/|mailto:)/i.test(url.trim());
}

/** URL http(s), a única que ganha mini card com título. */
export function ehUrlWeb(url: string | null | undefined): url is string {
  if (!url) return false;
  return /^https?:\/\//i.test(url.trim());
}

/**
 * Normaliza o texto de uma URL solta para abrir: "www.x.com" vira "https://www.x.com"
 * e um e-mail solto vira "mailto:". Devolve null quando não é um link externo.
 */
export function normalizarUrlSolta(bruta: string): string | null {
  const texto = bruta.trim();
  if (texto === "") return null;
  if (ehUrlExterna(texto)) return texto;
  if (/^www\./i.test(texto)) return `https://${texto}`;
  if (/^[^\s@/]+@[^\s@/]+\.[^\s@/]+$/.test(texto)) return `mailto:${texto}`;
  return null;
}

/** Domínio sem esquema, usuário, porta e "www." (ex.: "github.com"). */
export function dominioDaUrl(url: string): string {
  const semEsquema = url.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "");
  let host = semEsquema.split(/[/?#]/)[0] ?? "";
  const arroba = host.lastIndexOf("@");
  if (arroba >= 0) host = host.slice(arroba + 1);
  if (!host.startsWith("[")) host = host.split(":")[0] ?? host;
  host = host.toLowerCase();
  return host.startsWith("www.") ? host.slice(4) : host;
}

/** Caminho curto para a dica do card (ex.: "/browse/AIE-41"), sem a query. */
export function caminhoCurto(url: string, maximo = 48): string {
  const semEsquema = url.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "");
  const barra = semEsquema.indexOf("/");
  if (barra < 0) return "";
  const caminho = semEsquema.slice(barra).split(/[?#]/)[0] ?? "";
  if (caminho === "/") return "";
  return caminho.length > maximo ? `${caminho.slice(0, maximo - 1)}…` : caminho;
}

/** Pedaço de um texto simples: texto comum ou um link externo. */
export type TrechoTexto = { tipo: "texto"; texto: string } | { tipo: "link"; texto: string; url: string };

/** URLs soltas num texto simples (http, https e www.). */
const REGEX_URL_SOLTA = /\b(?:https?:\/\/|www\.)[^\s<>"'`]+/gi;

/** Pontuação final que quase sempre fecha a frase, e não a URL. */
function aparaPontuacaoFinal(url: string): string {
  let fim = url;
  for (;;) {
    const ultimo = fim.slice(-1);
    if (/[.,;:!?]/.test(ultimo)) {
      fim = fim.slice(0, -1);
      continue;
    }
    // Parêntese de fechamento só fica se houver um de abertura na URL.
    if (ultimo === ")") {
      const abre = (fim.match(/\(/g) ?? []).length;
      const fecha = (fim.match(/\)/g) ?? []).length;
      if (fecha > abre) {
        fim = fim.slice(0, -1);
        continue;
      }
    }
    return fim;
  }
}

/** Divide um texto simples em trechos de texto e de link (para comentários sem Markdown). */
export function dividirTextoEmLinks(texto: string): TrechoTexto[] {
  const trechos: TrechoTexto[] = [];
  let ultimo = 0;
  for (const achado of texto.matchAll(REGEX_URL_SOLTA)) {
    const inicio = achado.index ?? 0;
    const bruto = aparaPontuacaoFinal(achado[0]);
    const url = normalizarUrlSolta(bruto);
    if (url === null || bruto.length <= 4) continue;
    if (inicio > ultimo) trechos.push({ tipo: "texto", texto: texto.slice(ultimo, inicio) });
    trechos.push({ tipo: "link", texto: bruto, url });
    ultimo = inicio + bruto.length;
  }
  if (ultimo < texto.length) trechos.push({ tipo: "texto", texto: texto.slice(ultimo) });
  return trechos;
}

/**
 * URL externa sob a coluna de uma linha de texto bruto (modo Fonte ou trecho em edição):
 * o destino de um `[texto](url)` em que a coluna cai, ou uma URL solta. Null se não houver.
 */
export function urlExternaEm(linha: string, coluna: number): string | null {
  const regexLink = /\[[^\]\n]*\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)/g;
  for (const achado of linha.matchAll(regexLink)) {
    const inicio = achado.index ?? 0;
    if (coluna >= inicio && coluna <= inicio + achado[0].length) {
      const destino = achado[1] ?? "";
      return ehUrlExterna(destino) ? destino : null;
    }
  }
  let deslocamento = 0;
  for (const trecho of dividirTextoEmLinks(linha)) {
    const fim = deslocamento + trecho.texto.length;
    if (trecho.tipo === "link" && coluna >= deslocamento && coluna <= fim) return trecho.url;
    deslocamento = fim;
  }
  return null;
}

/**
 * Diz se um link Markdown é uma URL solta (autolink do GFM): o texto visível é a
 * própria URL, com ou sem o esquema. É esse caso que vira mini card.
 */
export function ehLinkSolto(href: string, textoVisivel: string): boolean {
  const texto = textoVisivel.trim();
  if (texto === "") return false;
  const h = href.trim();
  return texto === h || `https://${texto}` === h || `http://${texto}` === h || `mailto:${texto}` === h;
}
