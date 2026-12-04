import { describe, expect, it } from "vitest";
import {
  caminhoParaCriar,
  extensaoDoArquivo,
  montarItensBusca,
  nomeParaExibir,
  sugestaoDoRecente,
} from "./AbrirNota";
import type { SugestaoNota } from "../editor/apiNotas";

function sugestao(caminho: string, nome: string, pasta = ""): SugestaoNota {
  return { caminho, nome, pasta, alias: null };
}

describe("AbrirNota", () => {
  it("identifica extensão e nome de exibição de notas, canvas e bases", () => {
    expect(extensaoDoArquivo("Projetos/Canvas - AI Ecosystem 2.0.canvas")).toBe("canvas");
    expect(extensaoDoArquivo("Tarefas.BASE")).toBe("base");
    expect(extensaoDoArquivo("Notas/v1.0.md")).toBe("md");
    expect(extensaoDoArquivo("SemExtensao")).toBe("");

    expect(nomeParaExibir("Projetos/Canvas - AI Ecosystem 2.0.canvas")).toBe("Canvas - AI Ecosystem 2.0");
    expect(nomeParaExibir("Tarefas.base")).toBe("Tarefas");
    expect(nomeParaExibir("Notas/v1.0.md")).toBe("v1.0");
    expect(sugestaoDoRecente("Projetos/Quadro.canvas")).toEqual({
      caminho: "Projetos/Quadro.canvas",
      nome: "Quadro",
      pasta: "Projetos",
      alias: null,
    });
  });

  it("preserva a criação de notas .md", () => {
    expect(caminhoParaCriar("  Minha\\Nota  ")).toBe("Minha/Nota.md");
    expect(caminhoParaCriar("Pasta/Já.md")).toBe("Pasta/Já.md");
  });

  it("inclui .canvas e .base nos resultados sem bloquear criação de .md homônima", () => {
    const resultados = [
      sugestao("Projetos/Quadro.canvas", "Quadro", "Projetos"),
      sugestao("Tarefas.base", "Tarefas"),
    ];

    const comNome = montarItensBusca({
      consulta: "Quadro",
      consultaRespondida: "Quadro",
      recentes: [],
      resultados,
    });
    expect(comNome.map((i) => i.tipo)).toEqual(["nota", "nota", "criar"]);

    // Se já existe Quadro.md, não oferece criar de novo.
    const comNotaMd = montarItensBusca({
      consulta: "Quadro",
      consultaRespondida: "Quadro",
      recentes: [],
      resultados: [...resultados, sugestao("Quadro.md", "Quadro")],
    });
    expect(comNotaMd.map((i) => i.tipo)).toEqual(["nota", "nota", "nota"]);
  });

  it("não oferece criar nota .md quando a consulta termina em .canvas ou .base", () => {
    const itensCanvas = montarItensBusca({
      consulta: "Novo.canvas",
      consultaRespondida: "Novo.canvas",
      recentes: [],
      resultados: [],
    });
    expect(itensCanvas).toEqual([]);

    const itensFiltroBase = montarItensBusca({
      consulta: ".base",
      consultaRespondida: ".base",
      recentes: [],
      resultados: [sugestao("Tarefas.base", "Tarefas")],
    });
    expect(itensFiltroBase.map((i) => i.tipo)).toEqual(["nota"]);
  });

  it("deduplica recentes com resultados na consulta vazia", () => {
    const itens = montarItensBusca({
      consulta: "",
      consultaRespondida: "",
      recentes: ["Projetos/Quadro.canvas", "Nota.md"],
      resultados: [
        sugestao("Projetos/Quadro.canvas", "Quadro", "Projetos"),
        sugestao("Tarefas.base", "Tarefas"),
      ],
    });
    expect(itens.map((i) => (i.tipo === "nota" ? i.sugestao.caminho : ""))).toEqual([
      "Projetos/Quadro.canvas",
      "Nota.md",
      "Tarefas.base",
    ]);
  });
});
