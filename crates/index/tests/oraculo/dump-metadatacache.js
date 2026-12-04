// Gera o dump do MetadataCache do cofre aberto, para o teste de oráculo do AI Ecosystem.
// Só lê o cofre; grava o JSON em %TEMP%\ai-ecosystem-oraculo\metadatacache.json.
(() => {
  const fs = window.require("fs");
  const path = window.require("path");
  const os = window.require("os");
  const pasta = path.join(os.tmpdir(), "ai-ecosystem-oraculo");
  fs.mkdirSync(pasta, { recursive: true });
  const pos = (p) => (p && p.position ? p.position.start.line : null);
  const link = (l) => ({ link: l.link, original: l.original, exibicao: l.displayText ?? null, linha: pos(l) });
  const arquivos = {};
  for (const f of app.vault.getMarkdownFiles()) {
    const c = app.metadataCache.getFileCache(f) || {};
    arquivos[f.path] = {
      mtime: f.stat.mtime,
      tamanho: f.stat.size,
      frontmatter: c.frontmatter ?? null,
      tags: (c.tags || []).map((t) => ({ tag: t.tag, linha: pos(t) })),
      links: (c.links || []).map(link),
      embeds: (c.embeds || []).map(link),
      links_frontmatter: (c.frontmatterLinks || []).map((l) => ({ link: l.link, chave: l.key ?? null })),
      cabecalhos: (c.headings || []).map((h) => ({ nivel: h.level, titulo: h.heading, linha: pos(h) })),
      blocos: Object.values(c.blocks || {}).map((b) => ({ id: b.id, linha: pos(b) })),
    };
  }
  const dump = {
    gerado_em: new Date().toISOString(),
    pasta_cofre: app.vault.adapter.getBasePath(),
    todos_arquivos: app.vault.getFiles().map((f) => f.path),
    arquivos,
    resolvidos: app.metadataCache.resolvedLinks,
    nao_resolvidos: app.metadataCache.unresolvedLinks,
  };
  const destino = path.join(pasta, "metadatacache.json");
  fs.writeFileSync(destino, JSON.stringify(dump));
  window.__aieOraculo = destino + " (" + Object.keys(arquivos).length + " notas)";
  return window.__aieOraculo;
})();
