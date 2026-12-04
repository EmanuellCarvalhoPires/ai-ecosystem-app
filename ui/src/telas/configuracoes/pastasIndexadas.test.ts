import { describe, expect, it } from "vitest";
import type { EstadoPastaIndexada } from "../../api";
import {
  algumaIndexando,
  descreverStatusPasta,
  detalheDaPasta,
  EXCLUSOES_FIXAS,
  textoArquivos,
  totalArquivos,
  validarNovaPasta,
} from "./pastasIndexadas";

function pasta(parcial: Partial<EstadoPastaIndexada> = {}): EstadoPastaIndexada {
  return {
    caminho: "C:\\Projetos\\app",
    status: "pronto",
    arquivos: 10,
    erro: null,
    ultima_atualizacao: null,
    ...parcial,
  };
}

describe("pastas indexadas", () => {
  it("cada status tem rótulo e classe de selo, com cor só de estado", () => {
    expect(descreverStatusPasta("pronto")).toEqual({ rotulo: "Pronto", classe: "selo-situacao selo-situacao-ok" });
    expect(descreverStatusPasta("indexando").classe).toContain("selo-situacao-alerta");
    expect(descreverStatusPasta("limite").rotulo).toBe("Incompleto");
    expect(descreverStatusPasta("erro").classe).toContain("selo-acao-negar");
    expect(descreverStatusPasta("aguardando")).toEqual({ rotulo: "Aguardando", classe: "selo-situacao" });
  });

  it("conta arquivos no singular e no plural, com separador de milhar", () => {
    expect(textoArquivos(1)).toBe("1 arquivo");
    expect(textoArquivos(0)).toBe("0 arquivos");
    expect(textoArquivos(12345)).toBe("12.345 arquivos");
    expect(totalArquivos([pasta({ arquivos: 3 }), pasta({ arquivos: 4 })])).toBe(7);
  });

  it("sabe quando alguma pasta ainda está indexando", () => {
    expect(algumaIndexando([pasta(), pasta({ status: "indexando" })])).toBe(true);
    expect(algumaIndexando([pasta(), pasta({ status: "erro" })])).toBe(false);
    expect(algumaIndexando([])).toBe(false);
  });

  it("mostra o erro da pasta ou explica o status", () => {
    expect(detalheDaPasta(pasta({ status: "erro", erro: "A pasta não existe" }))).toBe("A pasta não existe");
    expect(detalheDaPasta(pasta({ status: "aguardando" }))).toContain("destravado");
    expect(detalheDaPasta(pasta({ status: "indexando" }))).toContain("segundo plano");
    expect(detalheDaPasta(pasta())).toBeNull();
  });

  it("valida a pasta nova: vazia, relativa, repetida ou dentro de outra", () => {
    const existentes = [pasta({ caminho: "C:\\Projetos\\app" })];
    expect(validarNovaPasta("  ", existentes)).toBe("Escolha uma pasta.");
    expect(validarNovaPasta("Projetos\\x", existentes)).toContain("caminho completo");
    expect(validarNovaPasta("c:/projetos/APP/", existentes)).toContain("já é indexada");
    expect(validarNovaPasta("C:\\Projetos\\app\\src", existentes)).toContain("já é indexada");
    expect(validarNovaPasta("C:\\Projetos\\app2", existentes)).toBeNull();
    expect(validarNovaPasta("\\\\servidor\\compartilhada", [])).toBeNull();
  });

  it("as exclusões fixas são as do núcleo", () => {
    expect([...EXCLUSOES_FIXAS]).toEqual(["node_modules", ".git", "target", "dist", "build"]);
  });
});
