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
  console.error("Uso: node moldes-notas.mjs <pastaDeMoldes> <saida.json>");
  process.exit(2);
}

const pluginDir =
  requerido("AIE_PLUGIN_TEMPLATES");
const cofreReal = requerido("AIE_COFRE_REAL");
const agoraIso = process.env.AIE_AGORA_ISO || "2026-11-15T12:00:00.000Z";

const reqPlugin = createRequire(path.join(pluginDir, "package.json"));
const esbuild = reqPlugin("esbuild");

const pastaTmp = fs.mkdtempSync(path.join(os.tmpdir(), "aie-oraculo-notas-"));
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
        export { TemplateService } from "./src/templates/template-service.ts";
        export { TemplateLoader } from "./src/templates/template-loader.ts";
        export { TemplateCreator } from "./src/templates/template-creator.ts";
        export { buildSchema } from "./src/templates/schema.ts";
        export { NoteCreator } from "./src/storage/note-creator.ts";
        export { AttachmentService } from "./src/storage/attachment-service.ts";
        export { TemplateEngine } from "./src/engine/template-engine.ts";
        export { formatDate } from "./src/engine/clock.ts";
        export { DEFAULT_SETTINGS } from "./src/types/template-types.ts";
      `,
      resolveDir: pluginDir,
      loader: "ts",
      sourcefile: "oraculo-notas-entry.ts",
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
  const {
    TemplateService,
    TemplateLoader,
    TemplateCreator,
    buildSchema,
    NoteCreator,
    AttachmentService,
    TemplateEngine,
    formatDate,
    DEFAULT_SETTINGS,
  } = mod;

  const RealDate = globalThis.Date;
  const agoraFixo = new RealDate(agoraIso);
  if (Number.isNaN(agoraFixo.getTime())) {
    throw new Error(`AIE_AGORA_ISO inválido: ${agoraIso}`);
  }
  const fixedMs = agoraFixo.getTime();

  class FixedDate extends RealDate {
    constructor(...args) {
      if (args.length === 0) super(fixedMs);
      else super(...args);
    }
    static now() {
      return fixedMs;
    }
  }
  globalThis.Date = FixedDate;

  let moldeAtualBug = "";
  const moldesComBugNow = new Set();

  // Contorna no runner Node o defeito de date.ts:29 (`yield this.liquid.evalValue(...)`
  // retorna Promise não resolvida sob `renderSync`, ignorando o argumento de formato de {% now %}).
  const engineForOriginal = TemplateEngine.prototype.engineFor;
  TemplateEngine.prototype.engineFor = function patchedEngineFor(channel) {
    const jaExistia = this.engines && this.engines.has(channel);
    const liquid = engineForOriginal.call(this, channel);
    if (!jaExistia) {
      liquid.registerTag("now", {
        parse(token) {
          this.format = token.args.trim();
        },
        *render(ctx, emitter) {
          let format = "YYYY-MM-DD";
          const rawFormat = typeof this.format === "string" ? this.format : "";
          if (rawFormat !== "") {
            const evaluated = this.liquid.evalValueSync(rawFormat, ctx);
            if (typeof evaluated === "string" && evaluated !== "") {
              if (evaluated !== "YYYY-MM-DD" && moldeAtualBug !== "") {
                moldesComBugNow.add(moldeAtualBug);
              }
              format = evaluated;
            }
          }
          emitter.write(formatDate(new RealDate(fixedMs), format));
        },
      });
    }
    return liquid;
  };

  const pastaResolvida = path.resolve(pastaArg);
  const cofreResolvido = path.resolve(cofreReal);
  const relCofre = path.relative(cofreResolvido, pastaResolvida).split(path.sep).join("/");
  let folderVault = "Templates/AI";
  if (process.env.AIE_PASTA_MOLDES_REL) {
    folderVault = process.env.AIE_PASTA_MOLDES_REL;
  } else if (relCofre === "" || (!relCofre.startsWith("..") && !path.isAbsolute(relCofre))) {
    folderVault = relCofre;
  }

  const arquivosMoldes = [];
  if (fs.existsSync(pastaResolvida)) {
    coletarMarkdown(pastaResolvida, pastaResolvida, arquivosMoldes);
  }
  const textosMoldes = arquivosMoldes.map((item) => ({
    vaultPath: folderVault === "" ? item.relativo : `${folderVault}/${item.relativo}`,
    conteudo: fs.readFileSync(item.caminho, "utf8"),
  }));

  function criarAmbiente() {
    const vault = new MemoryVault(".obsidian");
    for (const m of textosMoldes) {
      vault.files.set(m.vaultPath, m.conteudo);
    }
    const settings = { ...DEFAULT_SETTINGS, templatesFolder: folderVault };
    const engine = new TemplateEngine({
      now: () => new RealDate(fixedMs),
      classicMarkdownLinks: () => settings.classicMarkdownLinks,
    });
    const notes = new NoteCreator(vault);
    const fsPort = {
      tmpdir: () => os.tmpdir(),
      realpath: async (p) => path.resolve(p),
      stat: async () => ({ isFile: true, size: 0 }),
      readFile: async () => new Uint8Array(),
    };
    const attachments = new AttachmentService({
      vault,
      fs: fsPort,
      getAllowedFolders: () => settings.allowedImageFolders,
      getBase64LimitMb: () => settings.base64LimitMb,
      ensureFolder: (dir) => notes.ensureFolder(dir),
    });
    const loader = new TemplateLoader({
      vault,
      engine,
      getFolder: () => settings.templatesFolder,
    });
    const creator = new TemplateCreator({
      vault,
      engine,
      loader,
      notes,
      getFolder: () => settings.templatesFolder,
    });
    const service = new TemplateService({
      vault,
      engine,
      loader,
      attachments,
      notes,
      creator,
      getSettings: () => settings,
      now: () => fixedMs,
    });
    return { vault, loader, service };
  }

  const inicial = criarAmbiente();
  const resumos = await inicial.loader.list();
  const notas = [];

  for (const resumo of resumos) {
    const env = criarAmbiente();
    const def = await env.loader.require(resumo.id);
    const schema = buildSchema(def, "incremental");
    const imageFields = new Set(def.fields.filter((f) => f.type === "image").map((f) => f.name));
    const entradaDados = {};
    for (const [k, v] of Object.entries(schema.example)) {
      if (imageFields.has(k)) continue;
      entradaDados[k] = v;
    }

    moldeAtualBug = resumo.id;
    let caminho = null;
    let conteudo = null;
    let erro = null;
    try {
      const criada = await env.service.createNote({
        templateId: resumo.id,
        data: entradaDados,
      });
      caminho = criada.filePath;
      conteudo = await env.vault.readText(criada.filePath);
    } catch (err) {
      erro = err instanceof Error ? err.message : String(err);
    }
    moldeAtualBug = "";

    notas.push({
      id: resumo.id,
      caminho,
      conteudo,
      erro,
    });
  }

  fs.mkdirSync(path.dirname(path.resolve(caminhoSaida)), { recursive: true });
  fs.writeFileSync(
    caminhoSaida,
    JSON.stringify(
      {
        agora_iso: agoraFixo.toISOString(),
        ts_now_bug_contornado: moldesComBugNow.size,
        notas,
      },
      null,
      2,
    ),
    "utf8",
  );
} finally {
  fs.rmSync(pastaTmp, { recursive: true, force: true });
}
