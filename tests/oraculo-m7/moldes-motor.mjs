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

const caminhoSaida = process.argv[2];
if (!caminhoSaida) {
  console.error("Uso: node moldes-motor.mjs <saida.json> [pastaTemplates]");
  process.exit(2);
}

const pluginDir =
  requerido("AIE_PLUGIN_TEMPLATES");
const cofreReal = requerido("AIE_COFRE_REAL");
const pastaTemplates = process.argv[3] || path.join(cofreReal, "Templates", "AI");
const agoraIso = process.env.AIE_AGORA_ISO || "2026-11-15T12:00:00.000Z";
const linksClassicos = process.env.AIE_LINKS_CLASSICOS === "true";

const reqPlugin = createRequire(path.join(pluginDir, "package.json"));
const esbuild = reqPlugin("esbuild");

const pastaTmp = fs.mkdtempSync(path.join(os.tmpdir(), "aie-oraculo-motor-"));
const arquivoBundle = path.join(pastaTmp, "bundle.cjs");

function coletarMarkdown(raiz, atual, acumulador) {
  const entradas = fs.readdirSync(atual, { withFileTypes: true });
  entradas.sort((a, b) => a.name.localeCompare(b.name, "en"));
  for (const entrada of entradas) {
    const completo = path.join(atual, entrada.name);
    if (entrada.isDirectory()) {
      coletarMarkdown(raiz, completo, acumulador);
    } else if (entrada.isFile() && entrada.name.toLowerCase().endsWith(".md")) {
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
        export { ImageValue } from "./src/engine/image-value.ts";
        export { formatDate } from "./src/engine/clock.ts";
        export { parseTemplateNote } from "./src/templates/template-parser.ts";
        export { buildSchema } from "./src/templates/schema.ts";
      `,
      resolveDir: pluginDir,
      loader: "ts",
      sourcefile: "oraculo-entry.ts",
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
  const { TemplateEngine, ImageValue, formatDate, parseTemplateNote, buildSchema } = mod;

  const agoraFixo = new Date(agoraIso);
  if (Number.isNaN(agoraFixo.getTime())) {
    throw new Error(`AIE_AGORA_ISO inválido: ${agoraIso}`);
  }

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
          emitter.write(formatDate(this_now(), format));
        },
      });
    }
    return liquid;
  };
  const this_now = () => new Date(agoraFixo.getTime());

  const engine = new TemplateEngine({
    now: this_now,
    classicMarkdownLinks: () => linksClassicos,
  });

  const arquivos = [];
  if (fs.existsSync(pastaTemplates)) {
    coletarMarkdown(pastaTemplates, pastaTemplates, arquivos);
  }
  arquivos.sort((a, b) => a.relativo.localeCompare(b.relativo, "en"));

  const moldes = [];
  const ignorados = [];

  for (const item of arquivos) {
    const conteudo = fs.readFileSync(item.caminho, "utf8");
    const parsed = parseTemplateNote(item.relativo, conteudo);
    if (!parsed.isTemplate || !parsed.definition) {
      ignorados.push({
        arquivo: item.relativo,
        isTemplate: parsed.isTemplate,
        problems: parsed.problems,
      });
      continue;
    }

    const def = parsed.definition;
    const schema = buildSchema(def, "incremental");
    const dadosTs = {};
    const dadosJson = {};

    for (const [k, v] of Object.entries(schema.example)) {
      const spec = def.fields.find((f) => f.name === k);
      if (spec && spec.type === "image") {
        dadosTs[k] = new ImageValue("Anexos/exemplo.png", "exemplo.png");
        dadosJson[k] = {
          __aie: "imagem",
          vaultPath: "Anexos/exemplo.png",
          linkText: "exemplo.png",
        };
      } else {
        dadosTs[k] = v;
        dadosJson[k] = v;
      }
    }

    const validacao = engine.validate(def.body);
    let obsidian = null;
    let telegram = null;
    let erroRenderObsidian = null;
    let erroRenderTelegram = null;
    let targetObsidian = null;
    let erroTargetObsidian = null;

    if (validacao.ok) {
      moldeAtualBug = def.id;
      try {
        obsidian = engine.render(def.body, dadosTs, "obsidian");
      } catch (err) {
        erroRenderObsidian = err && err.message ? String(err.message) : String(err);
      }
      try {
        telegram = engine.render(def.body, dadosTs, "telegram");
      } catch (err) {
        erroRenderTelegram = err && err.message ? String(err.message) : String(err);
      }
      if (def.targetPath) {
        try {
          targetObsidian = engine.render(def.targetPath, dadosTs, "obsidian");
        } catch (err) {
          erroTargetObsidian = err && err.message ? String(err.message) : String(err);
        }
      }
      moldeAtualBug = "";
    }

    moldes.push({
      id: def.id,
      arquivo: item.relativo,
      body: def.body,
      target_path: def.targetPath ?? null,
      dados: dadosJson,
      variaveis: validacao.ok ? validacao.variables : null,
      erro_validacao: validacao.ok ? null : validacao.error.message,
      obsidian,
      telegram,
      erro_render_obsidian: erroRenderObsidian,
      erro_render_telegram: erroRenderTelegram,
      target_obsidian: targetObsidian,
      erro_target_obsidian: erroTargetObsidian,
    });
  }

  fs.mkdirSync(path.dirname(path.resolve(caminhoSaida)), { recursive: true });
  fs.writeFileSync(
    caminhoSaida,
    JSON.stringify(
      {
        agora_iso: agoraFixo.toISOString(),
        links_classicos: linksClassicos,
        pasta_templates: pastaTemplates,
        arquivos_lidos: arquivos.length,
        ts_now_bug_contornado: moldesComBugNow.size,
        moldes_ts_now_bug: [...moldesComBugNow],
        ignorados,
        moldes,
      },
      null,
      2,
    ),
    "utf8",
  );
} finally {
  fs.rmSync(pastaTmp, { recursive: true, force: true });
}
