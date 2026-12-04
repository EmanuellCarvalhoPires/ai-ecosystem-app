import { describe, expect, it } from "vitest";
import type { AgrupamentoResumo, CampoResumo } from "../telas/segredos/apiAgrupamentos";
import {
  agrupamentoDaPropriedade,
  aplicarPrevia,
  contarReferenciasDoGrupo,
  descreverVariaveis,
  encontrarReferenciasDeGrupo,
  estadoDoChip,
  forcaDaSenha,
  fraseSubstituicao,
  frasePrevia,
  grupoPadrao,
  nomeDoArquivoExportado,
  podeExportar,
  referenciaDoCampo,
  resumirSubstituicao,
  rotuloDoChip,
  sugerirChave,
  tiposPadrao,
  tituloDoCaminho,
  validarVariavel,
  valorExibido,
  variaveisPorTipo,
  rascunhoVazio,
  type EstadoExportacao,
} from "./variaveisNota";

function campo(parcial: Partial<CampoResumo> & Pick<CampoResumo, "chave" | "sensibilidade">): CampoResumo {
  return {
    rotulo: parcial.chave,
    tipo_valor: "texto",
    preenchido: true,
    valor_visivel: null,
    descricao: "",
    ...parcial,
  };
}

function grupo(nome: string, campos: CampoResumo[]): AgrupamentoResumo {
  return { id: nome, nome, tipo_id: "empresa", descricao: "", campos, criado_em: "", atualizado_em: "" };
}

const GRUPOS: AgrupamentoResumo[] = [
  grupo("Cliente_A", [
    campo({ chave: "razao_social", sensibilidade: "visivel", valor_visivel: "Empresa Ltda." }),
    campo({ chave: "cnpj", sensibilidade: "dado_pessoal" }),
    campo({ chave: "api_token", sensibilidade: "token" }),
    campo({ chave: "vazio", sensibilidade: "visivel", preenchido: false }),
  ]),
  grupo("Cliente_B", [campo({ chave: "cnpj", sensibilidade: "dado_pessoal" })]),
];

describe("encontrarReferenciasDeGrupo", () => {
  it("acha as duas formas em ordem, com filtros", () => {
    const texto = "a {{Cliente_A.cnpj | sem_pontuacao}} b {{group:Cliente_B:cnpj}} c {{secret:X}} {{Nada}}";
    const r = encontrarReferenciasDeGrupo(texto);
    expect(r.map((x) => [x.grupo, x.campo])).toEqual([
      ["Cliente_A", "cnpj"],
      ["Cliente_B", "cnpj"],
    ]);
    expect(r[0].filtros).toEqual(["sem_pontuacao"]);
    expect(texto.slice(r[0].inicio, r[0].fim)).toBe(r[0].bruto);
  });

  it("ignora placeholders com dois pontos na forma antiga", () => {
    expect(encontrarReferenciasDeGrupo("{{secret:Token.x}}")).toEqual([]);
  });
});

describe("referência e chip", () => {
  it("monta a referência copiada e o rótulo do chip", () => {
    expect(referenciaDoCampo("Cliente_A", "cnpj")).toBe("{{Cliente_A.cnpj}}");
    expect(rotuloDoChip({ grupo: "Cliente_A", campo: "razao_social", filtros: [] })).toBe("Cliente_A · razao_social");
    expect(rotuloDoChip({ grupo: "A", campo: "c", filtros: ["maiusculo"] })).toBe("A · c | maiusculo");
  });

  it("classifica o estado do chip", () => {
    const ref = (g: string, c: string) => ({ grupo: g, campo: c, filtros: [] });
    expect(estadoDoChip(ref("Cliente_A", "cnpj"), GRUPOS).estado).toBe("normal");
    expect(estadoDoChip(ref("Cliente_A", "vazio"), GRUPOS)).toEqual({
      estado: "sem-valor",
      dica: "Sem valor. Cadastre no card Agrupamento",
    });
    expect(estadoDoChip(ref("Nada", "x"), GRUPOS).estado).toBe("sem-valor");
    expect(estadoDoChip(ref("Cliente_A", "nada"), GRUPOS).estado).toBe("sem-valor");
    expect(estadoDoChip(ref("Cliente_A", "cnpj"), null).estado).toBe("neutro");
  });
});

describe("grupo padrão", () => {
  it("usa a propriedade agrupamento, em texto, lista ou link", () => {
    expect(agrupamentoDaPropriedade("---\nagrupamento: Cliente_B\n---\ncorpo")).toBe("Cliente_B");
    expect(agrupamentoDaPropriedade('---\nagrupamento: "[[Cliente_B]]"\n---\n')).toBe("Cliente_B");
    expect(agrupamentoDaPropriedade("---\nagrupamento:\n  - Cliente_B\n---\n")).toBe("Cliente_B");
    expect(agrupamentoDaPropriedade("sem propriedades")).toBeNull();
  });

  it("segue a ordem propriedade, referência no texto, escolha anterior, primeiro", () => {
    expect(grupoPadrao("---\nagrupamento: cliente_b\n---\n{{Cliente_A.cnpj}}", GRUPOS, null)).toBe("Cliente_B");
    expect(grupoPadrao("{{Cliente_B.cnpj}}", GRUPOS, "Cliente_A")).toBe("Cliente_B");
    expect(grupoPadrao("sem nada", GRUPOS, "Cliente_B")).toBe("Cliente_B");
    expect(grupoPadrao("sem nada", GRUPOS, "Inexistente")).toBe("Cliente_A");
    expect(grupoPadrao("x", [], null)).toBeNull();
  });

  it("conta as referências distintas do grupo", () => {
    const t = "{{Cliente_A.cnpj}} {{Cliente_A.cnpj}} {{Cliente_A.razao_social}} {{Cliente_B.cnpj}}";
    expect(contarReferenciasDoGrupo(t, "Cliente_A")).toBe(2);
  });
});

describe("valorExibido", () => {
  it("mostra só o valor visível e mascara o resto", () => {
    expect(valorExibido(GRUPOS[0].campos[0])).toMatchObject({ texto: "Empresa Ltda.", mascarado: false });
    expect(valorExibido(GRUPOS[0].campos[1])).toMatchObject({ mascarado: true });
    expect(valorExibido(GRUPOS[0].campos[2]).texto).not.toContain("tok");
    expect(valorExibido(GRUPOS[0].campos[3])).toMatchObject({ vazio: true });
  });
});

describe("substituição por tipo de dado", () => {
  const texto =
    "{{Cliente_A.razao_social}} {{Cliente_A.cnpj}} {{Cliente_A.cnpj}} {{Cliente_A.api_token}} {{Cliente_A.vazio}}";

  it("tipos padrão são todos menos token", () => {
    expect(tiposPadrao()).toEqual(["visivel", "dado_pessoal"]);
  });

  it("resume trocadas, mantidas e sem valor", () => {
    expect(resumirSubstituicao(texto, GRUPOS, tiposPadrao())).toEqual({
      trocadas: 2,
      mantidas: 1,
      semValor: ["{{Cliente_A.vazio}}"],
    });
    const todos = resumirSubstituicao(texto, GRUPOS, ["visivel", "dado_pessoal", "token"]);
    expect(todos.mantidas).toBe(0);
    expect(todos.trocadas).toBe(3);
  });

  it("referência inexistente conta como sem valor", () => {
    expect(resumirSubstituicao("{{Nada.x}}", GRUPOS, tiposPadrao()).semValor).toEqual(["{{Nada.x}}"]);
  });

  it("agrupa as variáveis por tipo", () => {
    expect(variaveisPorTipo(texto, GRUPOS)).toEqual({
      visivel: ["razao_social", "vazio"],
      dado_pessoal: ["cnpj"],
      token: ["api_token"],
    });
  });

  it("monta as frases", () => {
    expect(descreverVariaveis(["a", "b"])).toBe("2 variáveis: a, b");
    expect(descreverVariaveis(["a"], ". Fica de fora")).toBe("1 variável: a. Fica de fora");
    expect(descreverVariaveis([])).toBe("Nenhuma variável nesta nota");
    expect(fraseSubstituicao({ trocadas: 3, mantidas: 1, semValor: [] })).toBe(
      "3 de 4 referências serão trocadas e 1 fica como referência.",
    );
    expect(fraseSubstituicao({ trocadas: 0, mantidas: 0, semValor: [] })).toBe("A nota não tem variáveis de agrupamento.");
    expect(frasePrevia(3, 1)).toBe("3 referências trocadas na tela, 1 mantida");
    expect(frasePrevia(1, 0)).toBe("1 referência trocada na tela");
  });
});

describe("aplicarPrevia", () => {
  it("troca só as referências com valor, sem tocar no resto", () => {
    const valores = new Map([["{{Cliente_A.cnpj}}", "12.345"]]);
    expect(aplicarPrevia("CNPJ {{Cliente_A.cnpj}} e {{Cliente_A.api_token}}", valores)).toBe(
      "CNPJ 12.345 e {{Cliente_A.api_token}}",
    );
  });
});

describe("nova variável", () => {
  const g = GRUPOS[0];

  it("sugere a chave a partir do rótulo", () => {
    expect(sugerirChave("E-mail do financeiro")).toBe("e_mail_do_financeiro");
    expect(sugerirChave("Razão Social")).toBe("razao_social");
    expect(sugerirChave("123 abc")).toBe("_123_abc");
    expect(sugerirChave("")).toBe("");
  });

  it("valida chave, rótulo e valor", () => {
    expect(validarVariavel(rascunhoVazio(), g)).toEqual({
      chave: "Informe a chave.",
      rotulo: "Informe o rótulo.",
      valor: "Informe o valor.",
    });
    const ok = { ...rascunhoVazio(), chave: "email_fin", rotulo: "E-mail", valor: "a@b.com", tipo: "email" as const };
    expect(validarVariavel(ok, g)).toEqual({});
    expect(validarVariavel({ ...ok, chave: "CNPJ" }, g).chave).toContain("já tem");
    expect(validarVariavel({ ...ok, chave: "1abc" }, g).chave).toContain("letras");
    expect(validarVariavel({ ...ok, valor: "sem-arroba" }, g).valor).toContain("e-mail");
    expect(validarVariavel({ ...ok, tipo: "json", valor: "{" }, g).valor).toContain("JSON");
  });
});

describe("exportação", () => {
  const base: EstadoExportacao = {
    formato: "docx",
    protegerComSenha: true,
    modoSenha: "aleatoria",
    senha: "Tq7#mV9-xLp2Rw4z",
    senhaCopiada: false,
    pastaDestino: "C:\\Saida",
    referenciasSemValor: 0,
    tiposEscolhidos: 2,
  };

  it("só libera depois de copiar a senha aleatória", () => {
    expect(podeExportar(base)).toEqual({ pode: false, motivo: "Copie a senha para liberar a exportação." });
    expect(podeExportar({ ...base, senhaCopiada: true })).toEqual({
      pode: true,
      motivo: "Senha copiada. Você já pode exportar.",
    });
  });

  it("exige tamanho mínimo na senha digitada", () => {
    const digitada = { ...base, modoSenha: "digitada" as const };
    expect(podeExportar({ ...digitada, senha: "curta" }).pode).toBe(false);
    expect(podeExportar({ ...digitada, senha: "uma-senha-longa-1" }).pode).toBe(true);
  });

  it("sem senha não exige senha; sem pasta ou com referência sem valor bloqueia", () => {
    expect(podeExportar({ ...base, protegerComSenha: false, senha: "" }).pode).toBe(true);
    expect(podeExportar({ ...base, pastaDestino: null }).motivo).toContain("pasta");
    expect(podeExportar({ ...base, referenciasSemValor: 1 }).pode).toBe(false);
  });

  it("mede a força da senha", () => {
    expect(forcaDaSenha("")).toBe("vazia");
    expect(forcaDaSenha("curta")).toBe("curta");
    expect(forcaDaSenha("somenteminusculas")).toBe("fraca");
    expect(forcaDaSenha("Tq7#mV9-xLp2Rw4z")).toBe("forte");
  });

  it("nomeia o arquivo e o título", () => {
    expect(nomeDoArquivoExportado("Proposta", "Cliente_A")).toBe("Proposta - Cliente_A");
    expect(nomeDoArquivoExportado(" ", null)).toBe("Nota");
    expect(tituloDoCaminho("Projetos/X/Proposta de suporte.md")).toBe("Proposta de suporte");
  });
});
