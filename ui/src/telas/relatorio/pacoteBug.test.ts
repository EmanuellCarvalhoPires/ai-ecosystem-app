import { describe, expect, it } from "vitest";
import {
  formatarTamanho,
  inserirNoCursor,
  montarPacote,
  nomePrint,
  nomeUnico,
  referenciaPrint,
  removerReferencia,
  sanitizarNome,
  validarRascunho,
} from "./pacoteBug";

describe("nomes de arquivo", () => {
  it("troca caracteres proibidos e tira pontos das pontas", () => {
    expect(sanitizarNome('..a:b*c?"d<e>|f.txt.')).toBe("a-b-c--d-e--f.txt");
    expect(sanitizarNome("   ")).toBe("arquivo");
  });

  it("corta nomes longos preservando a extensão", () => {
    const nome = sanitizarNome(`${"x".repeat(200)}.png`);
    expect(nome.length).toBe(120);
    expect(nome.endsWith(".png")).toBe(true);
  });

  it("não repete nomes, sem diferenciar maiúsculas", () => {
    expect(nomeUnico("log.txt", ["LOG.txt"])).toBe("log-2.txt");
    expect(nomeUnico("log.txt", ["log.txt", "log-2.txt"])).toBe("log-3.txt");
    expect(nomeUnico("novo.txt", ["log.txt"])).toBe("novo.txt");
  });

  it("numera os prints colados pelo tipo da imagem", () => {
    expect(nomePrint("image/png", [])).toBe("print-1.png");
    expect(nomePrint("image/jpeg", ["print-1.png"])).toBe("print-2.jpg");
  });
});

describe("referências no texto", () => {
  it("insere no cursor em linha própria e remove depois", () => {
    const ref = referenciaPrint("print-1.png");
    const { texto, cursor } = inserirNoCursor("Antes depois", 5, 5, ref);
    expect(texto).toBe(`Antes\n${ref} depois`);
    expect(cursor).toBe(6 + ref.length);
    expect(removerReferencia(texto, "print-1.png")).toBe("Antes depois");
  });

  it("codifica espaços no caminho da imagem", () => {
    expect(referenciaPrint("meu print.png")).toBe("![meu print.png](arquivos/meu%20print.png)");
  });
});

describe("validação", () => {
  it("pede título e respeita os limites de tamanho", () => {
    expect(validarRascunho("  ", "", [])).toMatch(/título/);
    expect(validarRascunho("Ok", "", [])).toBeNull();
    const grande = { nome: "video.mp4", arquivo: { size: 51 * 1024 * 1024 } as Blob };
    expect(validarRascunho("Ok", "", [grande])).toMatch(/50 MB/);
    const medio = { nome: "a", arquivo: { size: 40 * 1024 * 1024 } as Blob };
    expect(validarRascunho("Ok", "", [medio, { ...medio, nome: "b" }, { ...medio, nome: "c" }])).toMatch(/100 MB/);
  });

  it("formata tamanhos", () => {
    expect(formatarTamanho(512)).toBe("512 B");
    expect(formatarTamanho(1536)).toBe("1,5 KB");
  });
});

describe("pacote binário", () => {
  it("traz o tamanho do JSON, o JSON e os bytes dos arquivos em ordem", async () => {
    const pacote = await montarPacote(" Título ", "texto", [
      { id: "1", nome: "a.txt", tipo: "anexo", arquivo: new Blob([new Uint8Array([1, 2])]) },
      { id: "2", nome: "print-1.png", tipo: "print", arquivo: new Blob([new Uint8Array([3])]) },
    ]);
    const tamanho = new DataView(pacote.buffer).getUint32(0, true);
    const meta = JSON.parse(new TextDecoder().decode(pacote.slice(4, 4 + tamanho))) as {
      titulo: string;
      arquivos: { nome: string; tamanho: number }[];
    };
    expect(meta.titulo).toBe("Título");
    expect(meta.arquivos.map((a) => a.tamanho)).toEqual([2, 1]);
    expect(Array.from(pacote.slice(4 + tamanho))).toEqual([1, 2, 3]);
  });
});
