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

const pastaArg = process.argv[2];
const caminhoSaida = process.argv[3];
if (!pastaArg || !caminhoSaida) {
  console.error("Uso: node moldes-leitura.mjs <pastaDeMoldes> <saida.json>");
  process.exit(2);
}

const pluginDir =
  requerido("AIE_PLUGIN_TEMPLATES");
const cofreReal = requerido("AIE_COFRE_REAL");
const agoraIso = process.env.AIE_AGORA_ISO || "2026-11-15T12:00:00.000Z";

const reqPlugin = createRequire(path.join(pluginDir, "package.json"));
const esbuild = reqPlugin("esbuild");

const pastaTmp = fs.mkdtempSync(path.join(os.tmpdir(), "aie-oraculo-moldes-"));
const arquivoBundle = path.join(pastaTmp, "bundle.cjs");

class MemoryVault {
  constructor(configDir = ".obsidian") {
    this.configDir = configDir;
    this.files = new Map();
    this.binaries = new Map();
    this.folders = new Set();
  }

  kind(p) {
    if (this.files.has(p) || this.binaries.has(p)) return "file";
    if (this.folders.has(p)) return "folder";
    return undefined;
  }

  async createFolder(p) {
    if (this.kind(p) !== undefined) throw new Error(`Already exists: ${p}`);
    this.folders.add(p);
  }

  async createText(p, content) {
    if (this.kind(p) !== undefined) throw new Error(`Already exists: ${p}`);
    this.files.set(p, content);
  }

  async writeText(p, content) {
    this.files.set(p, content);
  }

  async processText(p, fn) {
    const text = this.files.get(p);
    if (text === undefined) throw new Error(`File not found: ${p}`);
    this.files.set(p, fn(text));
  }

  async readText(p) {
    const text = this.files.get(p);
    if (text === undefined) throw new Error(`File not found: ${p}`);
    return text;
  }

  async createBinary(p, data) {
    this.binaries.set(p, new Uint8Array(data));
  }

  async availableAttachmentPath(filename) {
    return `Attachments/${filename}`;
  }

  findFile(linkpath) {
    const clean = linkpath.replace(/\\/g, "/");
    if (this.files.has(clean) || this.binaries.has(clean)) return clean;
    return undefined;
  }

  linkTextFor(p) {
    const slash = p.lastIndexOf("/");
    return slash === -1 ? p : p.slice(slash + 1);
  }

  listMarkdown(folder) {
    const prefix = folder === "" ? "" : `${folder}/`;
    return [...this.files.keys()]
      .filter((p) => p.endsWith(".md") && (prefix === "" || p.startsWith(prefix)))
      .sort();
  }
}

function coletarMarkdown(raiz, atual, acumulador) {
  const entradas = fs.readdirSync(atual, { withFileTypes: true });
  for (const entrada of entradas) {
    const completo = path.join(atual, entrada.name);
    if (entrada.isDirectory()) {
      if (entrada.name.startsWith(".")) continue;
      coletarMarkdown(raiz, completo, acumulador);
    } else if (entrada.isFile() && entrada.name.endsWith(".md")) {
      const relativo = path.relative(raiz, completo).split(path.sep).join("/");
      acumulador.push({ caminho: completo, relativo });
    }
  }
}

try {
  const resultadoBuild = esbuild.buildSync({
    stdin: {
      contents: `
        export { TemplateEngine } from "./src/engine/template-engine.ts";
        export { TemplateLoader } from "./src/templates/template-loader.ts";
        export { buildSchema } from "./src/templates/schema.ts";
        export { validateData } from "./src/templates/field-data.ts";
        export { buildTools } from "./src/tools/templates-module.ts";
      `,
      resolveDir: pluginDir,
      loader: "ts",
      sourcefile: "oraculo-moldes-entry.ts",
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
  const { TemplateEngine, TemplateLoader, buildSchema, validateData, buildTools } = mod;

  const agoraFixo = new Date(agoraIso);
  if (Number.isNaN(agoraFixo.getTime())) {
    throw new Error(`AIE_AGORA_ISO inválido: ${agoraIso}`);
  }

  const pastaResolvida = path.resolve(pastaArg);
  const cofreResolvido = path.resolve(cofreReal);
  const relCofre = path.relative(cofreResolvido, pastaResolvida).split(path.sep).join("/");
  let folderVault = "Templates/AI";
  if (process.env.AIE_PASTA_MOLDES_REL) {
    folderVault = process.env.AIE_PASTA_MOLDES_REL;
  } else if (relCofre === "" || (!relCofre.startsWith("..") && !path.isAbsolute(relCofre))) {
    folderVault = relCofre;
  }

  const vault = new MemoryVault(".obsidian");
  if (fs.existsSync(pastaResolvida)) {
    const arquivos = [];
    coletarMarkdown(pastaResolvida, pastaResolvida, arquivos);
    for (const item of arquivos) {
      const vaultPath = folderVault === "" ? item.relativo : `${folderVault}/${item.relativo}`;
      const conteudo = fs.readFileSync(item.caminho, "utf8");
      await vault.createText(vaultPath, conteudo);
    }
  }

  const engine = new TemplateEngine({
    now: () => new Date(agoraFixo.getTime()),
    classicMarkdownLinks: () => false,
  });
  const loader = new TemplateLoader({
    vault,
    engine,
    getFolder: () => folderVault,
  });
  const tools = buildTools(
    {
      listTemplates: () => loader.list(),
    },
    loader,
  );
  const listTool = tools.find((t) => t.name === "list_templates");
  if (!listTool) throw new Error("Tool list_templates não encontrada");

  const listToolRes = await listTool.handler(
    {},
    { client: { id: "oraculo", name: "Oraculo" }, moduleId: "ai-templates" },
  );
  if (listToolRes.isError) {
    throw new Error(`list_templates falhou: ${JSON.stringify(listToolRes)}`);
  }
  const listResult = listToolRes.structuredContent;

  const casos = [];
  for (const resumo of listResult.templates) {
    const def = await loader.require(resumo.id);
    const schema = buildSchema(def, "incremental");
    const imageFields = new Set(def.fields.filter((f) => f.type === "image").map((f) => f.name));
    const entradaDados = {};
    for (const [k, v] of Object.entries(schema.example)) {
      if (imageFields.has(k)) continue;
      entradaDados[k] = v;
    }
    const validacao = validateData(def.fields, entradaDados, {
      now: () => new Date(agoraFixo.getTime()),
    });
    casos.push({
      id: resumo.id,
      schema,
      validacao: {
        dados: validacao.data,
        avisos: validacao.warnings,
        erros: validacao.errors,
      },
    });
  }

  fs.mkdirSync(path.dirname(path.resolve(caminhoSaida)), { recursive: true });
  fs.writeFileSync(
    caminhoSaida,
    JSON.stringify(
      {
        folder_vault: folderVault,
        list_result: listResult,
        casos,
      },
      null,
      2,
    ),
    "utf8",
  );
} finally {
  fs.rmSync(pastaTmp, { recursive: true, force: true });
}
