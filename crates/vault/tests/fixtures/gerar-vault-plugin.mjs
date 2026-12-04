import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { fileURLToPath, pathToFileURL } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const bundleArg = process.argv[2] || path.join(os.tmpdir(), "aie-vaultfile.mjs");
const bundleUrl = pathToFileURL(path.resolve(bundleArg)).href;

const vaultFile = await import(bundleUrl);

const SENHA_TESTE = "senha-de-teste-plugin";
const ITERACOES = 1000;

const payloadTeste = {
  secrets: [
    {
      id: "sec-teste-token-1",
      name: "TESTE_TOKEN",
      type: "token",
      value: "valor-de-teste-0000000000000001",
      description: "Token de teste",
      allowedHosts: ["api.exemplo.com"],
      allowAnyHost: false,
      fullAccess: false,
      allowHttpLocalhost: false,
      placement: { headers: true, url: false, body: false },
      approval: "never",
      createdAt: "2026-11-13T00:00:00.000Z",
      updatedAt: "2026-11-13T00:00:00.000Z",
    },
    {
      id: "sec-teste-basic-2",
      name: "TESTE_BASIC",
      type: "basic",
      username: "usuario@exemplo.com",
      value: "valor-de-teste-0000000000000002",
      description: "Basic auth de teste",
      allowedHosts: ["api.exemplo.com"],
      allowAnyHost: false,
      fullAccess: false,
      allowHttpLocalhost: false,
      placement: { headers: true, url: false, body: false },
      approval: "writes",
      createdAt: "2026-11-13T00:00:00.000Z",
      updatedAt: "2026-11-13T00:00:00.000Z",
    },
    {
      id: "sec-teste-bearer-3",
      name: "TESTE_BEARER",
      type: "bearer",
      value: "valor-de-teste-0000000000000003",
      description: "Bearer com allowAnyHost",
      allowedHosts: [],
      allowAnyHost: true,
      fullAccess: false,
      allowHttpLocalhost: false,
      placement: { headers: true, url: false, body: false },
      approval: "always",
      createdAt: "2026-11-13T00:00:00.000Z",
      updatedAt: "2026-11-13T00:00:00.000Z",
    },
  ],
  values: [
    {
      id: "val-teste-url-4",
      name: "TESTE_URL",
      kind: "url",
      value: "valor-de-teste-0000000000000004",
      description: "URL de teste",
      allowedHosts: ["api.exemplo.com"],
      createdBy: "teste",
      createdAt: "2026-11-13T00:00:00.000Z",
      updatedAt: "2026-11-13T00:00:00.000Z",
    },
    {
      id: "val-teste-senha-5",
      name: "TESTE_SENHA",
      kind: "senha",
      value: "valor-de-teste-0000000000000005",
      description: "Senha de teste",
      allowedHosts: ["api.exemplo.com"],
      createdBy: "teste",
      createdAt: "2026-11-13T00:00:00.000Z",
      updatedAt: "2026-11-13T00:00:00.000Z",
    },
  ],
};

async function gerarV2SemRecuperacao() {
  const derived = await vaultFile.deriveKey(SENHA_TESTE, {
    params: { iterations: ITERACOES },
  });
  return await vaultFile.encryptPayload(payloadTeste, derived);
}

async function gerarV2ComRecuperacao() {
  const recoveryKey = vaultFile.generateRecoveryKey();
  const derived = await vaultFile.deriveKey(SENHA_TESTE, {
    params: { iterations: ITERACOES },
  });
  const recoveryDerived = await vaultFile.deriveKey(
    vaultFile.normalizeRecoveryKey(recoveryKey),
    {
      params: { iterations: ITERACOES },
    }
  );
  const json = await vaultFile.encryptPayload(payloadTeste, derived, recoveryDerived);
  return { json, recoveryKey };
}

async function gerarV1() {
  const salt = vaultFile.randomBytes(16);
  const iv = vaultFile.randomBytes(12);
  const derived = await vaultFile.deriveKey(SENHA_TESTE, {
    kdf: "PBKDF2-SHA256",
    params: { iterations: ITERACOES },
    salt,
  });
  const plaintext = new TextEncoder().encode(JSON.stringify(payloadTeste));
  const ciphertextBuffer = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv },
    derived.key,
    plaintext
  );
  const envelope = {
    format: "environment-variables-vault",
    version: 1,
    kdf: {
      name: "PBKDF2",
      hash: "SHA-256",
      iterations: ITERACOES,
      salt: vaultFile.toBase64(salt),
    },
    cipher: {
      name: "AES-GCM",
      iv: vaultFile.toBase64(iv),
    },
    data: vaultFile.toBase64(new Uint8Array(ciphertextBuffer)),
  };
  return JSON.stringify(envelope, null, 2);
}

// 1. Gerar v2 sem recuperação
const v2Text = await gerarV2SemRecuperacao();
const v2Path = path.join(__dirname, "vault-v2.enc");
fs.writeFileSync(v2Path, v2Text, "utf8");

// Valida decifração com o plugin
const v2Dec = await vaultFile.decryptVault(v2Text, SENHA_TESTE);
if (v2Dec.payload.secrets.length !== 3) throw new Error("Falha ao validar v2");

// 2. Gerar v2 com recuperação
const { json: v2RecText, recoveryKey } = await gerarV2ComRecuperacao();
const v2RecPath = path.join(__dirname, "vault-v2-recuperacao.enc");
fs.writeFileSync(v2RecPath, v2RecText, "utf8");

// Valida decifração com senha e com recoveryKey
const v2RecDec1 = await vaultFile.decryptVault(v2RecText, SENHA_TESTE);
const v2RecDec2 = await vaultFile.decryptVault(v2RecText, recoveryKey);
if (v2RecDec1.payload.secrets.length !== 3 || v2RecDec2.payload.secrets.length !== 3) {
  throw new Error("Falha ao validar v2 com recuperação");
}

// 3. Gerar v1
const v1Text = await gerarV1();
const v1Path = path.join(__dirname, "vault-v1.enc");
fs.writeFileSync(v1Path, v1Text, "utf8");

// Valida decifração v1 com o plugin
const v1Dec = await vaultFile.decryptVault(v1Text, SENHA_TESTE);
if (v1Dec.payload.secrets.length !== 3) throw new Error("Falha ao validar v1");

console.log(`Fixtures geradas com sucesso!`);
console.log(`Senha de teste: ${SENHA_TESTE}`);
console.log(`Código de recuperação: ${recoveryKey}`);
