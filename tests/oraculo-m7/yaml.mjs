function requerido(nome) {
  const valor = process.env[nome];
  if (!valor) {
    console.error(`Defina a variável de ambiente ${nome} (caminho local necessário para este oráculo).`);
    process.exit(2);
  }
  return valor;
}

import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";

const modo = process.argv[2];
const caminhoEntrada = process.argv[3];
const caminhoSaida = process.argv[4];

if (!modo || !caminhoEntrada || !caminhoSaida || (modo !== "emitir" && modo !== "parsear")) {
  console.error("Uso: node yaml.mjs <emitir|parsear> <entrada.json> <saida.json>");
  process.exit(2);
}

const raizPlugin =
  requerido("AIE_PLUGIN_KANBAN");
const require = createRequire(path.join(raizPlugin, "package.json"));
const { parse, stringify } = require("yaml");

const entrada = JSON.parse(fs.readFileSync(caminhoEntrada, "utf8"));
const saida = entrada.map((item) => {
  if (modo === "emitir") {
    return {
      nome: item.nome,
      yaml: stringify(item.valor).trim(),
    };
  }
  try {
    const valor = parse(item.yaml);
    return {
      nome: item.nome,
      valor: valor === undefined ? null : valor,
    };
  } catch (erro) {
    return {
      nome: item.nome,
      erro: erro && erro.message ? String(erro.message) : String(erro),
    };
  }
});

fs.writeFileSync(caminhoSaida, JSON.stringify(saida, null, 2), "utf8");
