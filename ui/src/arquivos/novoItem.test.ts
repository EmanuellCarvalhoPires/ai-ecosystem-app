import { describe, expect, it } from "vitest";
import { analisarArquivoCanvas } from "../canvas/formatoCanvas";
import { sugerirChave, validarFormatoChave } from "../telas/kanban/chaveQuadro";
import {
  CANVAS_VAZIO,
  adicionarColuna,
  alternarConclusao,
  colunasIniciais,
  colunasParaEnvio,
  erroDeNomeNovo,
  errosDasColunas,
  moverColuna,
  nomeSemExtensao,
  removerColuna,
  renomearColuna,
} from "./novoItem";

describe("CANVAS_VAZIO", () => {
  it("é um canvas válido, no leiaute do Obsidian, sem nós nem ligações", () => {
    const canvas = analisarArquivoCanvas(CANVAS_VAZIO);
    expect(canvas.modo).toBe("obsidian");
    expect(canvas.nos).toHaveLength(0);
    expect(canvas.ligacoes).toHaveLength(0);
  });
});

describe("nomeSemExtensao", () => {
  it("tira a extensão digitada e apara o nome", () => {
    expect(nomeSemExtensao("  Plano.CANVAS ", ".canvas")).toBe("Plano");
    expect(nomeSemExtensao("Plano", ".canvas")).toBe("Plano");
    expect(nomeSemExtensao(".md", ".md")).toBe(".md");
  });
});

describe("erroDeNomeNovo", () => {
  const existentes = new Set(["Plano.canvas", "Notas"]);
  it("aceita nome livre", () => {
    expect(erroDeNomeNovo("Ideias", ".canvas", existentes, "um canvas")).toBeNull();
  });
  it("recusa vazio e caracteres inválidos", () => {
    expect(erroDeNomeNovo("   ", ".canvas", existentes, "um canvas")).not.toBeNull();
    expect(erroDeNomeNovo("a/b", ".md", existentes, "um quadro")).not.toBeNull();
  });
  it("recusa nome que já existe na pasta, sem diferenciar maiúsculas", () => {
    expect(erroDeNomeNovo("plano", ".canvas", existentes, "um canvas")).toBe(
      "Já existe um canvas com esse nome nesta pasta.",
    );
    expect(erroDeNomeNovo("Notas", ".md", existentes, "um quadro")).toBeNull();
  });
});

describe("editor de colunas", () => {
  it("começa com as três colunas e Concluído marcada", () => {
    const colunas = colunasIniciais();
    expect(colunas.map((c) => c.nome)).toEqual(["Backlog", "Em Andamento", "Concluído"]);
    expect(colunas.map((c) => c.concluida)).toEqual([false, false, true]);
  });

  it("adiciona, renomeia, remove e marca a conclusão sem mutar a lista", () => {
    const base = colunasIniciais();
    const com = adicionarColuna(base);
    expect(base).toHaveLength(3);
    expect(com).toHaveLength(4);
    expect(new Set(com.map((c) => c.id)).size).toBe(4);
    const nova = com[3];
    const renomeada = renomearColuna(com, nova.id, "Revisão");
    expect(renomeada[3].nome).toBe("Revisão");
    const marcada = alternarConclusao(renomeada, nova.id);
    expect(marcada[3].concluida).toBe(true);
    expect(marcada[2].concluida).toBe(true);
    expect(alternarConclusao(marcada, nova.id)[3].concluida).toBe(false);
    expect(removerColuna(marcada, nova.id)).toHaveLength(3);
  });

  it("não reaproveita o id de uma coluna removida do meio", () => {
    const semMeio = removerColuna(colunasIniciais(), 2);
    const com = adicionarColuna(semMeio);
    expect(com.map((c) => c.id)).toEqual([1, 3, 4]);
  });

  it("move para cima e para baixo respeitando os limites", () => {
    const base = colunasIniciais();
    expect(moverColuna(base, 2, -1).map((c) => c.id)).toEqual([2, 1, 3]);
    expect(moverColuna(base, 2, 1).map((c) => c.id)).toEqual([1, 3, 2]);
    expect(moverColuna(base, 1, -1).map((c) => c.id)).toEqual([1, 2, 3]);
    expect(moverColuna(base, 3, 1).map((c) => c.id)).toEqual([1, 2, 3]);
  });

  it("aponta nome vazio, repetido, reservado e lista vazia", () => {
    expect(errosDasColunas(colunasIniciais()).porId.size).toBe(0);
    let colunas = renomearColuna(colunasIniciais(), 2, "backlog");
    colunas = renomearColuna(colunas, 3, "  ");
    const erros = errosDasColunas(colunas);
    expect(erros.porId.get(2)).toBe("Já existe uma coluna com esse nome.");
    expect(erros.porId.get(3)).toBe("Informe o nome da coluna.");
    expect(erros.porId.has(1)).toBe(false);
    const reservada = renomearColuna(colunasIniciais(), 1, "Arquivados");
    expect(errosDasColunas(reservada).porId.get(1)).toContain("reservado");
    expect(errosDasColunas([]).geral).toBe("O quadro precisa de pelo menos uma coluna.");
  });

  it("monta o envio com nomes aparados e a marca de conclusão", () => {
    const colunas = renomearColuna(colunasIniciais(), 1, "  A fazer ");
    expect(colunasParaEnvio(colunas)).toEqual([
      { nome: "A fazer", concluida: false },
      { nome: "Em Andamento", concluida: false },
      { nome: "Concluído", concluida: true },
    ]);
  });
});

describe("chave do quadro", () => {
  it("valida o formato", () => {
    expect(validarFormatoChave(" pro ")).toEqual({ ok: true, chave: "PRO" });
    expect(validarFormatoChave("").ok).toBe(false);
    expect(validarFormatoChave("AB1").ok).toBe(false);
    expect(validarFormatoChave("ABCDEF").ok).toBe(false);
  });
  it("sugere a chave pelo nome", () => {
    expect(sugerirChave("Projetos")).toBe("PROJ");
    expect(sugerirChave("Meu Painel")).toBe("MEU");
    expect(sugerirChave("A B C D E")).toBe("ABCD");
    expect(sugerirChave("Ação rápida")).toBe("ACA");
    expect(sugerirChave("123")).toBe("KB");
  });
});
