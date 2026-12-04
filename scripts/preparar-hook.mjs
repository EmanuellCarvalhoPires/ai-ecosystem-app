// Prepara o sidecar `ai-ecosystem-hook` para o Tauri (bundle.externalBin).
//
// O Tauri exige `src-tauri/binaries/ai-ecosystem-hook-<target-triple>[.exe]` já na hora de compilar
// o `src-tauri` (até em `cargo check`/`cargo test`), e instala o arquivo ao lado do executável
// principal com o nome sem o triple (`ai-ecosystem-hook.exe`), que é o que `caminho_exe_hook()` espera.
//
// Uso (na raiz do repositório):
//   node scripts/preparar-hook.mjs            -> compila em release (build do instalador)
//   node scripts/preparar-hook.mjs --debug    -> compila em debug (tauri dev, CI de testes)

import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

/** Extrai o target triple do host da saída de `rustc -vV`. */
export function triploDoHost(saidaRustc) {
  const linha = saidaRustc.split(/\r?\n/).find((l) => l.startsWith("host:"));
  const triplo = linha?.slice("host:".length).trim();
  if (!triplo) {
    throw new Error("Não achei a linha 'host:' na saída de `rustc -vV`.");
  }
  return triplo;
}

/** Nome do sidecar que o Tauri procura em `src-tauri/binaries`. */
export function nomeDoSidecar(triplo) {
  const extensao = triplo.includes("windows") ? ".exe" : "";
  return `ai-ecosystem-hook-${triplo}${extensao}`;
}

/** Nome do executável que o cargo gera. */
export function nomeDoBinarioCargo(triplo) {
  return triplo.includes("windows") ? "ai-ecosystem-hook.exe" : "ai-ecosystem-hook";
}

function executar(comando, args, opcoes = {}) {
  const resultado = spawnSync(comando, args, { stdio: "inherit", shell: false, ...opcoes });
  if (resultado.error) throw resultado.error;
  if (resultado.status !== 0) {
    throw new Error(`${comando} ${args.join(" ")} terminou com código ${resultado.status}`);
  }
}

function principal() {
  const raiz = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
  const debug = process.argv.includes("--debug");
  const perfil = debug ? "debug" : "release";

  const rustc = spawnSync("rustc", ["-vV"], { encoding: "utf8" });
  if (rustc.error || rustc.status !== 0) {
    throw new Error("Não consegui executar `rustc -vV`. O Rust está instalado e no PATH?");
  }
  const triplo = triploDoHost(rustc.stdout);

  const argsCargo = ["build", "-p", "ai-ecosystem-hook", ...(debug ? [] : ["--release"])];
  console.log(`[preparar-hook] cargo ${argsCargo.join(" ")}`);
  executar("cargo", argsCargo, { cwd: raiz });

  const pastaAlvo = process.env.CARGO_TARGET_DIR
    ? path.resolve(process.env.CARGO_TARGET_DIR)
    : path.join(raiz, "target");
  const origem = path.join(pastaAlvo, perfil, nomeDoBinarioCargo(triplo));
  const destinoPasta = path.join(raiz, "src-tauri", "binaries");
  const destino = path.join(destinoPasta, nomeDoSidecar(triplo));

  mkdirSync(destinoPasta, { recursive: true });
  copyFileSync(origem, destino);
  console.log(`[preparar-hook] ${origem} -> ${destino}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    principal();
  } catch (erro) {
    console.error(`[preparar-hook] ${erro.message}`);
    process.exit(1);
  }
}
