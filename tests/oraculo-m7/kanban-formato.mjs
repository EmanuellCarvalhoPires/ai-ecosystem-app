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

const modo = process.argv[2];
const caminhoEntrada = process.argv[3];
const caminhoSaida = process.argv[4];

const MODOS_VALIDOS = new Set([
  "parse-quadro",
  "parse-ticket",
  "serializar-quadro",
  "serializar-ticket",
]);

if (!modo || !caminhoEntrada || !caminhoSaida || !MODOS_VALIDOS.has(modo)) {
  console.error(
    "Uso: node kanban-formato.mjs <parse-quadro|parse-ticket|serializar-quadro|serializar-ticket> <entrada.json> <saida.json>",
  );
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

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "aie-kanban-oraculo-"));
try {
  const bundlePath = path.join(tmpDir, "kanban-bundle.mjs");
  const entrySrc = [
    'export { parseBoard } from "./src/board/board-parser.ts";',
    'export { serializeBoard } from "./src/board/board-writer.ts";',
    'export { parseTicket } from "./src/board/ticket-parser.ts";',
    'export { serializeTicket } from "./src/board/ticket-writer.ts";',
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
  const entrada = JSON.parse(fs.readFileSync(caminhoEntrada, "utf8"));

  const saida = entrada.map((item) => {
    const caminho = item.caminho ?? "";
    const conteudo = item.conteudo ?? "";
    switch (modo) {
      case "parse-quadro":
        return {
          caminho,
          resultado: plugin.parseBoard(conteudo, caminho),
        };
      case "parse-ticket":
        return {
          caminho,
          resultado: plugin.parseTicket(conteudo, caminho),
        };
      case "serializar-quadro":
        return {
          caminho,
          texto: plugin.serializeBoard(plugin.parseBoard(conteudo, caminho)),
        };
      case "serializar-ticket":
        return {
          caminho,
          texto: plugin.serializeTicket(plugin.parseTicket(conteudo, caminho)),
        };
      default:
        throw new Error(`Modo desconhecido: ${modo}`);
    }
  });

  fs.writeFileSync(caminhoSaida, JSON.stringify(saida, null, 2), "utf8");
} finally {
  fs.rmSync(tmpDir, { recursive: true, force: true });
}
