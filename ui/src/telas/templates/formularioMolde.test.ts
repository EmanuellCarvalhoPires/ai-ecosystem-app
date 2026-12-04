import { describe, expect, it } from "vitest";
import {
  camposFaltando,
  formularioMoldeModificado,
  mensagemCamposObrigatoriosPrevia,
  montarDados,
  rotuloCampoMolde,
  separarFrontmatterPrevia,
  valoresIniciais,
  type EspecDeCampo,
  type SchemaDeMolde,
} from "./formularioMolde";

function schemaCom(fields: EspecDeCampo[]): SchemaDeMolde {
  return { id: "m", description: "molde", collisionRule: "rename", fields, example: {}, notes: [] };
}

describe("formularioMolde", () => {
  it("valores iniciais usam o default", () => {
    const schema = schemaCom([
      { name: "titulo", type: "string", required: false, default: "Olá" },
      { name: "ativo", type: "boolean", required: false, default: true },
      { name: "itens", type: "list", required: false, default: ["a", "b"] },
      { name: "qtd", type: "number", required: false, default: 3 },
      { name: "vazio", type: "string", required: false },
      { name: "feito", type: "boolean", required: false },
      {
        name: "agenda",
        type: "table",
        required: false,
        columns: ["Hora", "Compromisso"],
        default: [{ Hora: "09:00", Compromisso: "Reunião" }],
      },
      { name: "tabela", type: "table", required: false, columns: ["A", "B"] },
    ]);
    expect(valoresIniciais(schema)).toEqual({
      titulo: "Olá",
      ativo: true,
      itens: "a\nb",
      qtd: "3",
      vazio: "",
      feito: false,
      agenda: [["09:00", "Reunião"]],
      tabela: [["", ""]],
    });
  });

  it("lista ignora linhas vazias", () => {
    const schema = schemaCom([{ name: "itens", type: "list", required: false }]);
    expect(montarDados(schema, { itens: "a\n\nb " })).toEqual({ dados: { itens: ["a", "b"] } });
    expect(montarDados(schema, { itens: " \n" })).toEqual({ dados: {} });
  });

  it("tabela ignora linhas vazias e usa as colunas", () => {
    const schema = schemaCom([
      { name: "agenda", type: "table", required: false, columns: ["Hora", "Compromisso"] },
    ]);
    const resultado = montarDados(schema, {
      agenda: [
        ["09:00 ", "Reunião"],
        ["", ""],
      ],
    });
    expect(resultado).toEqual({ dados: { agenda: [{ Hora: "09:00", Compromisso: "Reunião" }] } });
    expect(montarDados(schema, { agenda: [["", ""]] })).toEqual({ dados: {} });
  });

  it("número aceita vírgula", () => {
    const schema = schemaCom([{ name: "valor", type: "number", required: false }]);
    expect(montarDados(schema, { valor: "3,5" })).toEqual({ dados: { valor: 3.5 } });
  });

  it("número inválido dá erro com o nome do campo", () => {
    const schema = schemaCom([{ name: "valor", type: "number", required: false }]);
    expect(montarDados(schema, { valor: "abc" })).toEqual({ erro: "O campo valor precisa ser um número." });
  });

  it("objeto com JSON inválido dá erro", () => {
    const schema = schemaCom([{ name: "extra", type: "object", required: false }]);
    expect(montarDados(schema, { extra: "{x" })).toEqual({ erro: "O campo extra não é um JSON válido." });
    expect(montarDados(schema, { extra: '{"a":1}' })).toEqual({ dados: { extra: { a: 1 } } });
  });

  it("campos obrigatórios faltando", () => {
    const schema = schemaCom([
      { name: "titulo", type: "string", required: true },
      { name: "itens", type: "list", required: true },
      { name: "agenda", type: "table", required: true, columns: ["A"] },
      { name: "opcional", type: "string", required: false },
    ]);
    expect(camposFaltando(schema, { titulo: " ", itens: "", agenda: [[""]], opcional: "" })).toEqual([
      "titulo",
      "itens",
      "agenda",
    ]);
    expect(camposFaltando(schema, { titulo: "x", itens: "a", agenda: [["1"]], opcional: "" })).toEqual([]);
  });

  it("orientação amigável para campos obrigatórios faltando na prévia", () => {
    expect(mensagemCamposObrigatoriosPrevia([])).toBe("");
    expect(mensagemCamposObrigatoriosPrevia(["titulo"])).toBe(
      "Preencha o campo obrigatório para ver a prévia: titulo.",
    );
    expect(mensagemCamposObrigatoriosPrevia(["titulo", "contexto"])).toBe(
      "Preencha os campos obrigatórios para ver a prévia: titulo, contexto.",
    );
  });

  it("detecta quando o formulário foi modificado pelo usuário", () => {
    const schema = schemaCom([
      { name: "titulo", type: "string", required: true },
      { name: "agenda", type: "table", required: false, columns: ["Hora", "Item"] },
    ]);
    const iniciais = valoresIniciais(schema);
    expect(formularioMoldeModificado(null, iniciais)).toBe(false);
    expect(formularioMoldeModificado(schema, iniciais)).toBe(false);
    expect(formularioMoldeModificado(schema, { ...iniciais, titulo: "Ata" })).toBe(true);
    expect(formularioMoldeModificado(schema, { ...iniciais, agenda: [["10:00", "Alinhamento"]] })).toBe(true);
  });

  it("humaniza nomes de campos técnicos para exibição", () => {
    expect(rotuloCampoMolde("o_que_ja_foi_tentado")).toBe("O que já foi tentado");
    expect(rotuloCampoMolde("entregavel_esperado")).toBe("Entregável esperado");
    expect(rotuloCampoMolde("restricoes")).toBe("Restrições");
    expect(rotuloCampoMolde("material_de_apoio")).toBe("Material de apoio");
    expect(rotuloCampoMolde("briefing_ia")).toBe("Briefing IA");
    expect(rotuloCampoMolde("prazoFinal")).toBe("Prazo final");
    expect(rotuloCampoMolde("tema")).toBe("Tema");
  });

  it("separa frontmatter YAML do corpo na prévia", () => {
    const comFm = "---\ntema: Proposta\ntags:\n  - ia\n  - briefing\n---\n\n# Briefing\n\nTexto.";
    expect(separarFrontmatterPrevia(comFm)).toEqual({
      propriedades: [
        { chave: "tema", valor: "Proposta" },
        { chave: "tags", valor: "ia, briefing" },
      ],
      corpo: "# Briefing\n\nTexto.",
    });

    expect(separarFrontmatterPrevia("# Apenas corpo")).toEqual({
      propriedades: [],
      corpo: "# Apenas corpo",
    });
  });
});
