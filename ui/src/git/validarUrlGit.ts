// Validação pura (sem tráfego de rede) da sintaxe de URLs de repositórios remotos Git.
// Espelha as regras de `validar_url_remota_sintaxe` em `crates/git/src/cadastro.rs`.

const SEGMENTOS_INTERNOS = new Set([
  "tree",
  "blob",
  "pull",
  "pulls",
  "issues",
  "commits",
  "commit",
  "settings",
  "src",
  "branch",
  "branches",
  "pull-requests",
]);

function validarCaminhoRemoto(host: string, caminho: string): string | null {
  const segmentos = caminho.split("/").filter((s) => s.length > 0);
  if (segmentos.length === 0) {
    return "A URL precisa incluir o caminho do repositório (ex.: https://github.com/dono/repositorio.git).";
  }
  const hostMin = host.toLowerCase();
  if (
    hostMin === "github.com" ||
    hostMin === "www.github.com" ||
    hostMin === "bitbucket.org" ||
    hostMin === "www.bitbucket.org"
  ) {
    if (segmentos.length > 2 && SEGMENTOS_INTERNOS.has(segmentos[2].toLowerCase())) {
      const slug = segmentos[1].replace(/\.git$/i, "");
      return `Use a URL da raiz do repositório (ex.: https://${host}/${segmentos[0]}/${slug}.git), não um link de página interna.`;
    }
    if (segmentos.length !== 2) {
      const provedor = hostMin.includes("github") ? "GitHub" : "Bitbucket";
      return `A URL do ${provedor} precisa ter dono e repositório (ex.: https://${host}/dono/repositorio.git).`;
    }
    const slug = segmentos[1].replace(/\.git$/i, "");
    if (!segmentos[0] || !slug) {
      return "Informe dono e nome do repositório na URL.";
    }
  }
  return null;
}

/** Valida a sintaxe de uma URL de remoto Git. Retorna mensagem de erro ou `null` quando válida. */
export function validarSintaxeUrlRemota(url: string): string | null {
  const limpo = url.trim();
  if (!limpo) return "Informe a URL do repositório remoto.";
  if (limpo.startsWith("-")) {
    return 'URL do remoto inválida (não pode começar com "-").';
  }
  if (/\s/.test(limpo) || [...limpo].some((ch) => { const c = ch.charCodeAt(0); return c <= 0x1f || c === 0x7f; })) {
    return "URL do remoto inválida: não pode conter espaços nem quebras de linha.";
  }

  // Formato SCP SSH: git@github.com:dono/repositorio.git (evita drive Windows C:\...)
  const caminhoWindows = /^[A-Za-z]:[\\/]/.test(limpo);
  if (!caminhoWindows && !limpo.includes("://")) {
    const pos = limpo.indexOf(":");
    if (pos === -1) {
      return "URL inválida. Use HTTPS (ex.: https://github.com/dono/repositorio.git) ou SSH (ex.: git@github.com:dono/repositorio.git).";
    }
    const esquerda = limpo.slice(0, pos);
    const caminho = limpo.slice(pos + 1);
    let host = esquerda;
    if (esquerda.includes("@")) {
      const [usuario, h] = esquerda.split("@", 2);
      if (!usuario || usuario.includes("/")) {
        return "URL SSH inválida. Use o formato git@servidor:dono/repositorio.git.";
      }
      host = h;
    }
    if (!host || host.includes("/") || (!host.includes(".") && host.toLowerCase() !== "localhost")) {
      return "Servidor inválido na URL SSH. Use o formato git@github.com:dono/repositorio.git.";
    }
    return validarCaminhoRemoto(host, caminho);
  }

  let parsed: URL;
  try {
    parsed = new URL(limpo);
  } catch {
    return "URL inválida. Use HTTPS (ex.: https://github.com/dono/repositorio.git) ou SSH (ex.: git@github.com:dono/repositorio.git).";
  }

  const protocolo = parsed.protocol.replace(":", "").toLowerCase();
  if (protocolo === "https") {
    if (parsed.password) {
      return "Não coloque senha ou token na URL. Selecione uma secret do Environment Keys.";
    }
    const host = parsed.hostname;
    if (!host || (!host.includes(".") && host.toLowerCase() !== "localhost")) {
      return "Endereço do servidor inválido na URL HTTPS.";
    }
    return validarCaminhoRemoto(host, parsed.pathname);
  }

  if (protocolo === "http") {
    const host = parsed.hostname;
    if (host.toLowerCase() === "localhost" || host === "127.0.0.1") {
      if (parsed.password) {
        return "Não coloque senha ou token na URL. Selecione uma secret do Environment Keys.";
      }
      return validarCaminhoRemoto(host, parsed.pathname);
    }
    return "Use HTTPS em vez de HTTP na URL do repositório remoto (ex.: https://...).";
  }

  if (protocolo === "ssh") {
    if (parsed.password) {
      return "Não coloque senha na URL SSH. Use chaves SSH ou credencial do sistema.";
    }
    const host = parsed.hostname;
    if (!host || (!host.includes(".") && host.toLowerCase() !== "localhost")) {
      return "Servidor inválido na URL SSH.";
    }
    return validarCaminhoRemoto(host, parsed.pathname);
  }

  if (protocolo === "file") {
    if (!parsed.pathname.replace(/^\/+|\/+$/g, "")) {
      return "Caminho local inválido na URL file://.";
    }
    return null;
  }

  return `Protocolo "${protocolo}://" não suportado. Use https:// ou ssh (git@servidor:dono/repositorio.git).`;
}
