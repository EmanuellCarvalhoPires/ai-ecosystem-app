function requerido(nome) {
  const valor = process.env[nome];
  if (!valor) {
    console.error(`Defina a variável de ambiente ${nome} (caminho local necessário para este oráculo).`);
    process.exit(2);
  }
  return valor;
}

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";

const pastaCofre = process.argv[2];
const caminhoSaida = process.argv[3];

if (!pastaCofre || !caminhoSaida) {
  console.error("Uso: node kanban-tools.mjs <pasta-cofre> <saida.json>");
  process.exit(2);
}

const raizPlugin =
  requerido("AIE_PLUGIN_KANBAN");
const require = createRequire(path.join(raizPlugin, "package.json"));
const esbuild = require("esbuild");

const OriginalDate = globalThis.Date;
const agoraIso = process.env.AIE_AGORA_ISO || "2026-11-15T12:00:00.000Z";
const agoraMs = OriginalDate.parse(agoraIso);
if (Number.isNaN(agoraMs)) {
  console.error(`AIE_AGORA_ISO inválido: ${agoraIso}`);
  process.exit(2);
}

class FakeDate extends OriginalDate {
  constructor(...args) {
    if (args.length === 0) {
      super(agoraMs);
    } else {
      super(...args);
    }
  }
  static now() {
    return agoraMs;
  }
}
globalThis.Date = FakeDate;

function coletarMarkdowns(raiz, atual, itens) {
  const entradas = fs.readdirSync(atual, { withFileTypes: true });
  for (const ent of entradas) {
    if (ent.name.startsWith(".")) continue;
    const completo = path.join(atual, ent.name);
    if (ent.isDirectory()) {
      coletarMarkdowns(raiz, completo, itens);
    } else if (ent.isFile() && ent.name.toLowerCase().endsWith(".md")) {
      const rel = path.relative(raiz, completo).replace(/\\/g, "/");
      itens.push([rel, fs.readFileSync(completo, "utf8")]);
    }
  }
}

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "aie-kanban-tools-oraculo-"));
try {
  const bundlePath = path.join(tmpDir, "kanban-tools-bundle.mjs");
  const entrySrc = [
    'export { buildTools } from "./src/tools/kanban-module.ts";',
    'export { KanbanService } from "./src/tools/kanban-service.ts";',
    'export { SkillCatalog } from "./src/skills/skill-catalog.ts";',
    'export { DEFAULT_SETTINGS } from "./src/types/kanban-types.ts";',
    'export { MemoryVaultPort } from "./tests/mocks/memory-vault.ts";',
  ].join("\n");

  await esbuild.build({
    stdin: {
      contents: entrySrc,
      resolveDir: raizPlugin,
      loader: "ts",
    },
    bundle: true,
    platform: "node",
    format: "esm",
    outfile: bundlePath,
    banner: {
      js: 'import { createRequire as __aieCreateRequire } from "node:module"; const require = __aieCreateRequire(import.meta.url);',
    },
    alias: {
      obsidian: path.join(raizPlugin, "tests", "mocks", "obsidian.ts"),
    },
    logLevel: "silent",
  });

  const plugin = await import(pathToFileURL(bundlePath).href);
  const vault = new plugin.MemoryVaultPort();
  const itens = [];
  coletarMarkdowns(pastaCofre, pastaCofre, itens);
  itens.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
  for (const [rel, conteudo] of itens) {
    vault.files.set(rel, conteudo);
  }

  let settings = { ...plugin.DEFAULT_SETTINGS };
  const dataJsonPath = path.join(pastaCofre, ".obsidian", "plugins", "ai-kanban", "data.json");
  if (fs.existsSync(dataJsonPath)) {
    const bruto = fs.readFileSync(dataJsonPath, "utf8").replace(/^\uFEFF/, "");
    settings = { ...settings, ...JSON.parse(bruto) };
  }

  const skillCatalog = new plugin.SkillCatalog(async () => ({
    home: os.homedir(),
    vaultRoot: pastaCofre,
  }));
  const service = new plugin.KanbanService(vault, () => settings, undefined, skillCatalog);
  const tools = plugin.buildTools(service);
  const chamar = async (nome, args) => {
    const found = tools.find((t) => t.name === nome);
    try {
      const res = await found.handler(args, {
        client: { id: "oraculo", name: "Oráculo" },
        moduleId: "ai-kanban",
        clientKind: "other",
      });
      const texto = (res.content || [])
        .filter((c) => c.type === "text")
        .map((c) => c.text)
        .join("\n");
      return { tool: nome, args, texto, erro: Boolean(res.isError) };
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      return { tool: nome, args, texto: `Error: ${msg}`, erro: true };
    }
  };

  const saida = [];
  const resLista = await chamar("kanban_list_boards", {});
  saida.push(resLista);

  const listaJson = JSON.parse(resLista.texto);
  const ticketsVistos = new Set();

  for (const b of listaJson.boards || []) {
    const resQuadro = await chamar("kanban_get_board", { board_path: b.filePath });
    saida.push(resQuadro);

    if (resQuadro.erro) continue;
    const quadroJson = JSON.parse(resQuadro.texto);

    for (const col of quadroJson.columns || []) {
      const resCol = await chamar("kanban_get_column", {
        board_path: b.filePath,
        column: col.name,
      });
      saida.push(resCol);

      for (const card of col.cards || []) {
        if (!card.isTicket || !card.notePath) continue;
        const ticketPath = vault.resolvePath(card.notePath, b.filePath);
        if (!vault.files.has(ticketPath)) continue;
        const chave = `${b.filePath}|${card.notePath}`;
        if (ticketsVistos.has(chave)) continue;
        ticketsVistos.add(chave);
        saida.push(
          await chamar("kanban_get_ticket", {
            ticket_path: card.notePath,
            board_path: b.filePath,
          }),
        );
      }
    }

    for (const arq of quadroJson.archived || []) {
      if (!arq.notePath) continue;
      const ticketPath = vault.resolvePath(arq.notePath, b.filePath);
      if (!vault.files.has(ticketPath)) continue;
      const chave = `${b.filePath}|${arq.notePath}`;
      if (ticketsVistos.has(chave)) continue;
      ticketsVistos.add(chave);
      saida.push(
        await chamar("kanban_get_ticket", {
          ticket_path: arq.notePath,
          board_path: b.filePath,
        }),
      );
    }
  }

  fs.writeFileSync(caminhoSaida, JSON.stringify(saida, null, 2), "utf8");
} finally {
  fs.rmSync(tmpDir, { recursive: true, force: true });
}
