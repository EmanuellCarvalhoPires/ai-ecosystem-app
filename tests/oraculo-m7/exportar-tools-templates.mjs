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

const caminhoSaida =
  process.argv[2] ||
  path.resolve("tools.json");

const pluginDir =
  requerido("AIE_PLUGIN_TEMPLATES");

const reqPlugin = createRequire(path.join(pluginDir, "package.json"));
const esbuild = reqPlugin("esbuild");

const pastaTmp = fs.mkdtempSync(path.join(os.tmpdir(), "aie-exportar-tools-tpl-"));
const arquivoBundle = path.join(pastaTmp, "bundle.cjs");

try {
  const resultadoBuild = esbuild.buildSync({
    stdin: {
      contents: `export { MODULE_ID, buildTools } from "./src/tools/templates-module.ts";`,
      resolveDir: pluginDir,
      loader: "ts",
      sourcefile: "exportar-tools-entry.ts",
    },
    bundle: true,
    write: false,
    format: "cjs",
    platform: "node",
    alias: {
      obsidian: path.join(pluginDir, "tests", "mocks", "obsidian.ts"),
    },
  });

  fs.writeFileSync(arquivoBundle, resultadoBuild.outputFiles[0].text, "utf8");
  const mod = reqPlugin(arquivoBundle);
  const { MODULE_ID, buildTools } = mod;

  const tools = buildTools({}, {});
  const itens = tools
    .map((t) => ({
      id: t.name,
      modulo: MODULE_ID,
      titulo: t.title ?? null,
      resumo: t.resumo ?? "",
      descricao: t.description ?? "",
      categoria: t.categoria ?? "",
      efeito: t.efeito ?? "",
      exposicao: t.exposicao ?? "",
      kind: "tool",
      schema: t.inputSchema ?? null,
    }))
    .sort((a, b) => a.id.localeCompare(b.id, "en"));

  fs.mkdirSync(path.dirname(path.resolve(caminhoSaida)), { recursive: true });
  fs.writeFileSync(caminhoSaida, `${JSON.stringify(itens, null, 2)}\n`, "utf8");
  console.log(`Exportadas ${itens.length} tools do módulo '${MODULE_ID}' para ${caminhoSaida}`);
} finally {
  fs.rmSync(pastaTmp, { recursive: true, force: true });
}
