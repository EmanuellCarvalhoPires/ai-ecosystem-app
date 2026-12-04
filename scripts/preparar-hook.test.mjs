// Testes do script de preparação do sidecar. Rode com: node --test scripts
import assert from "node:assert/strict";
import test from "node:test";
import { nomeDoBinarioCargo, nomeDoSidecar, triploDoHost } from "./preparar-hook.mjs";

const SAIDA_RUSTC = `rustc 1.90.0 (abc 2026-01-01)
binary: rustc
host: x86_64-pc-windows-msvc
release: 1.90.0
`;

test("lê o target triple do host na saída do rustc -vV (com CRLF também)", () => {
  assert.equal(triploDoHost(SAIDA_RUSTC), "x86_64-pc-windows-msvc");
  assert.equal(triploDoHost(SAIDA_RUSTC.replaceAll("\n", "\r\n")), "x86_64-pc-windows-msvc");
});

test("falha com mensagem clara quando não há linha host", () => {
  assert.throws(() => triploDoHost("rustc 1.90.0\n"), /host:/);
});

test("o sidecar leva o triple e a extensão .exe no Windows", () => {
  assert.equal(nomeDoSidecar("x86_64-pc-windows-msvc"), "ai-ecosystem-hook-x86_64-pc-windows-msvc.exe");
  assert.equal(nomeDoSidecar("x86_64-unknown-linux-gnu"), "ai-ecosystem-hook-x86_64-unknown-linux-gnu");
});

test("o binário gerado pelo cargo não leva o triple", () => {
  assert.equal(nomeDoBinarioCargo("x86_64-pc-windows-msvc"), "ai-ecosystem-hook.exe");
  assert.equal(nomeDoBinarioCargo("aarch64-apple-darwin"), "ai-ecosystem-hook");
});
