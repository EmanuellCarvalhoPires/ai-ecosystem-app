import { CompletionContext, type Completion } from "@codemirror/autocomplete";
import { EditorState, type TransactionSpec } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import type {
  AgrupamentoResumo,
  CampoResumo,
} from "../telas/segredos/apiAgrupamentos";
import {
  contextoDoPlaceholder,
  encontrarEClassificarPlaceholders,
  FILTROS_PLACEHOLDER,
  fontePlaceholders,
  opcaoIconeReferencia,
  sugerirOpcoesPlaceholder,
  textoDeAplicacaoPlaceholder,
  TIPOS_REFERENCIA,
  type ApiPlaceholders,
  type ContextoPlaceholder,
  type DadosPlaceholders,
} from "./placeholdersAgrupamento";
import {
  mensagemSemOpcoes,
  type SegredoParaMenu,
  type ValorParaMenu,
} from "./placeholdersNucleo";
import { aplicarNoCampo, contextoNoCampo } from "./SugestoesReferencia";

const VALOR_SECRETO = "12.345.678/0001-90";

function campo(parcial: Partial<CampoResumo> & { chave: string }): CampoResumo {
  return {
    rotulo: parcial.chave,
    tipo_valor: "texto",
    sensibilidade: "visivel",
    preenchido: true,
    valor_visivel: null,
    descricao: "",
    ...parcial,
  };
}

const EMPRESA: AgrupamentoResumo = {
  id: "g1",
  nome: "Empresa",
  tipo_id: "empresa",
  descricao: "Dados da empresa",
  criado_em: "2026-01-01",
  atualizado_em: "2026-01-01",
  campos: [
    campo({
      chave: "cnpj",
      rotulo: "CNPJ",
      sensibilidade: "dado_pessoal",
      descricao: "Cadastro nacional",
      valor_visivel: VALOR_SECRETO,
    }),
    campo({ chave: "razao_social", rotulo: "Razão social" }),
    campo({ chave: "telefone", rotulo: "Telefone", preenchido: false }),
  ],
};

const PESSOA: AgrupamentoResumo = {
  ...EMPRESA,
  id: "g2",
  nome: "Pessoa",
  tipo_id: "pessoa",
  descricao: "",
  campos: [campo({ chave: "nome" })],
};

const SEGREDOS: SegredoParaMenu[] = [
  {
    nome: "JIRA_CRED",
    tipo: "basic",
    tem_usuario: true,
    descricao: "Jira da Globex",
  },
  { nome: "GH_TOKEN", tipo: "token", tem_usuario: false, descricao: "" },
];

const VALORES: ValorParaMenu[] = [
  { nome: "PAGE_SIZE", tipo: "numero", descricao: "Tamanho da página" },
];

const DADOS: DadosPlaceholders = {
  segredos: SEGREDOS,
  valores: VALORES,
  agrupamentos: [EMPRESA, PESSOA],
};
const VAZIO: DadosPlaceholders = {
  segredos: [],
  valores: [],
  agrupamentos: [],
};

function apiCom(dados: DadosPlaceholders | "travado") {
  let chamadas = 0;
  const responder = async <T>(
    escolher: (d: DadosPlaceholders) => T,
  ): Promise<T> => {
    chamadas += 1;
    if (dados === "travado") throw new Error("cofre travado");
    return escolher(dados);
  };
  const api: ApiPlaceholders = {
    listarSegredos: () => responder((d) => d.segredos),
    listarValores: () => responder((d) => d.valores),
    listarAgrupamentos: () => responder((d) => d.agrupamentos),
  };
  return { api, chamadas: () => chamadas };
}

/** Contexto de autocompletar com o cursor no marcador "§" do texto (removido do documento). */
function contextoEm(texto: string): CompletionContext {
  const pos = texto.indexOf("§");
  const doc = texto.slice(0, pos) + texto.slice(pos + 1);
  return new CompletionContext(EditorState.create({ doc }), pos, false);
}

/** Aplica a opção `indice` do resultado num documento e devolve o texto e o cursor. */
async function aplicarOpcao(
  api: ApiPlaceholders,
  textoComCursor: string,
  indice = 0,
) {
  const resultado = await fontePlaceholders(api)(contextoEm(textoComCursor));
  const opcao = resultado?.options[indice] as Completion;
  const pos = textoComCursor.indexOf("§");
  let estado = EditorState.create({ doc: textoComCursor.replace("§", "") });
  const falsa = {
    state: estado,
    dispatch(spec: TransactionSpec) {
      estado = estado.update(spec).state;
      falsa.state = estado;
    },
  };
  const visao = falsa as unknown as EditorView;
  try {
    (
      opcao.apply as (
        v: EditorView,
        c: Completion,
        de: number,
        ate: number,
      ) => void
    )(visao, opcao, resultado?.from ?? 0, pos);
  } catch {
    // startCompletion (reabrir o menu) precisa do plugin de autocompletar, ausente na visão falsa.
  }
  return { texto: estado.doc.toString(), cursor: estado.selection.main.anchor };
}

describe("contextoDoPlaceholder", () => {
  it("depois de {{ está no nível dos tipos", () => {
    expect(contextoDoPlaceholder("texto {{")).toEqual({
      modo: "tipo",
      consulta: "",
      inicioSubstituicao: 8,
    });
    expect(contextoDoPlaceholder("{{ se")).toEqual({
      modo: "tipo",
      consulta: "se",
      inicioSubstituicao: 3,
    });
  });

  it("depois de secret, basic, bearer ou value está no nível dos nomes", () => {
    expect(contextoDoPlaceholder("{{secret:")).toEqual({
      modo: "nome",
      tipo: "secret",
      consulta: "",
      inicioSubstituicao: 9,
    });
    expect(contextoDoPlaceholder("{{basic:JI")).toEqual({
      modo: "nome",
      tipo: "basic",
      consulta: "JI",
      inicioSubstituicao: 8,
    });
    expect(contextoDoPlaceholder("{{ bearer : G")).toEqual({
      modo: "nome",
      tipo: "bearer",
      consulta: "G",
      inicioSubstituicao: 12,
    });
    expect(contextoDoPlaceholder("{{value:PA")).toEqual({
      modo: "nome",
      tipo: "value",
      consulta: "PA",
      inicioSubstituicao: 8,
    });
  });

  it("group exige os três níveis: grupo, depois campo", () => {
    expect(contextoDoPlaceholder("{{group:")).toEqual({
      modo: "grupo",
      consulta: "",
      inicioSubstituicao: 8,
    });
    expect(contextoDoPlaceholder("{{group:Em")).toEqual({
      modo: "grupo",
      consulta: "Em",
      inicioSubstituicao: 8,
    });
    expect(contextoDoPlaceholder("{{group:Empresa:")).toEqual({
      modo: "campo",
      grupo: "Empresa",
      legado: false,
      consulta: "",
      inicioSubstituicao: 16,
    });
    expect(contextoDoPlaceholder("{{group:Empresa:cn")).toEqual({
      modo: "campo",
      grupo: "Empresa",
      legado: false,
      consulta: "cn",
      inicioSubstituicao: 16,
    });
  });

  it("filtros depois de | nas duas formas de grupo", () => {
    expect(contextoDoPlaceholder("{{group:Empresa:cnpj | ")).toEqual({
      modo: "filtro",
      grupo: "Empresa",
      campo: "cnpj",
      consulta: "",
      inicioSubstituicao: 23,
    });
    expect(contextoDoPlaceholder("{{Empresa.cnpj | maiusculo | li")).toEqual({
      modo: "filtro",
      grupo: "Empresa",
      campo: "cnpj",
      consulta: "li",
      inicioSubstituicao: 29,
    });
  });

  it("a forma antiga {{Grupo.campo}} continua sugerindo campos", () => {
    expect(contextoDoPlaceholder("{{Empresa.cn")).toEqual({
      modo: "campo",
      grupo: "Empresa",
      legado: true,
      consulta: "cn",
      inicioSubstituicao: 10,
    });
  });

  it("ignora referência fechada, tipo desconhecido e níveis a mais", () => {
    expect(contextoDoPlaceholder("{{secret:A}} depois")).toBeNull();
    expect(contextoDoPlaceholder("{{inject:")).toBeNull();
    expect(contextoDoPlaceholder("{{param:x")).toBeNull();
    expect(contextoDoPlaceholder("{{secret:CRED.us")).toBeNull();
    expect(contextoDoPlaceholder("{{group:Empresa:cnpj:")).toBeNull();
    expect(contextoDoPlaceholder("{{ texto livre")).toBeNull();
    expect(contextoDoPlaceholder("sem chaves")).toBeNull();
  });
});

describe("textoDeAplicacaoPlaceholder", () => {
  it("tipo e grupo terminam com dois-pontos e reabrem o menu", () => {
    expect(textoDeAplicacaoPlaceholder("tipo", "group", "")).toEqual({
      inserir: "group:",
      deslocamento: 6,
      reabrir: true,
    });
    expect(textoDeAplicacaoPlaceholder("grupo", "Empresa", "}}")).toEqual({
      inserir: "Empresa:",
      deslocamento: 8,
      reabrir: true,
    });
  });

  it("nome, campo e filtro fecham com }} sem duplicar", () => {
    expect(textoDeAplicacaoPlaceholder("nome", "GH_TOKEN", "")).toEqual({
      inserir: "GH_TOKEN}}",
      deslocamento: 10,
      reabrir: false,
    });
    expect(textoDeAplicacaoPlaceholder("campo", "cnpj", "}} resto")).toEqual({
      inserir: "cnpj",
      deslocamento: 6,
      reabrir: false,
    });
    expect(textoDeAplicacaoPlaceholder("filtro", "lista", "")).toEqual({
      inserir: "lista}}",
      deslocamento: 7,
      reabrir: false,
    });
  });
});

const FILTRO_VAZIO: ContextoPlaceholder = {
  modo: "filtro",
  grupo: "Empresa",
  campo: "cnpj",
  consulta: "",
  inicioSubstituicao: 23,
};

describe("sugerirOpcoesPlaceholder", () => {
  it("o primeiro nível lista os 5 tipos, com rótulo amigável", () => {
    const opcoes = sugerirOpcoesPlaceholder(
      { modo: "tipo", consulta: "", inicioSubstituicao: 2 },
      VAZIO,
    );
    expect(opcoes.map((o) => o.rotulo)).toEqual([
      "secret",
      "basic",
      "bearer",
      "value",
      "group",
    ]);
    expect(opcoes.map((o) => o.titulo)).toEqual(
      TIPOS_REFERENCIA.map((t) => t.rotulo),
    );
    const filtrados = sugerirOpcoesPlaceholder(
      { modo: "tipo", consulta: "gr", inicioSubstituicao: 2 },
      VAZIO,
    );
    expect(filtrados.map((o) => o.rotulo)).toEqual(["group"]);
  });

  it("secret e bearer listam todos os segredos; basic só os com usuário; value só os Values", () => {
    const nomes = (tipo: "secret" | "basic" | "bearer" | "value") =>
      sugerirOpcoesPlaceholder(
        { modo: "nome", tipo, consulta: "", inicioSubstituicao: 0 },
        DADOS,
      ).map((o) => o.rotulo);
    expect(nomes("secret")).toEqual(["JIRA_CRED", "GH_TOKEN"]);
    expect(nomes("bearer")).toEqual(["JIRA_CRED", "GH_TOKEN"]);
    expect(nomes("basic")).toEqual(["JIRA_CRED"]);
    expect(nomes("value")).toEqual(["PAGE_SIZE"]);
  });

  it("quem começa pela consulta vem antes de quem só a contém", () => {
    const opcoes = sugerirOpcoesPlaceholder(
      { modo: "nome", tipo: "secret", consulta: "c", inicioSubstituicao: 0 },
      DADOS,
    );
    expect(opcoes.map((o) => o.rotulo)).toEqual(["JIRA_CRED"]);
    const t = sugerirOpcoesPlaceholder(
      { modo: "nome", tipo: "secret", consulta: "j", inicioSubstituicao: 0 },
      DADOS,
    );
    expect(t.map((o) => o.rotulo)).toEqual(["JIRA_CRED"]);
    const o2 = sugerirOpcoesPlaceholder(
      { modo: "nome", tipo: "secret", consulta: "_", inicioSubstituicao: 0 },
      DADOS,
    );
    expect(o2.map((o) => o.rotulo)).toEqual(["JIRA_CRED", "GH_TOKEN"]);
  });

  it("lista grupos e depois os campos do grupo, sem expor valores", () => {
    const grupos = sugerirOpcoesPlaceholder(
      { modo: "grupo", consulta: "", inicioSubstituicao: 8 },
      DADOS,
    );
    expect(grupos.map((o) => [o.rotulo, o.detalhe])).toEqual([
      ["Empresa", "3 campos"],
      ["Pessoa", "1 campo"],
    ]);
    const campos = sugerirOpcoesPlaceholder(
      {
        modo: "campo",
        grupo: "empresa",
        legado: false,
        consulta: "",
        inicioSubstituicao: 16,
      },
      DADOS,
    );
    expect(campos.map((o) => o.rotulo)).toEqual([
      "cnpj",
      "razao_social",
      "telefone",
    ]);
    expect(campos[0]).toMatchObject({
      detalhe: "CNPJ · dado pessoal",
      info: "Cadastro nacional",
      icone: "id-card",
    });
    expect(campos[2].detalhe).toBe("Telefone · visível · vazio");
    expect(JSON.stringify([grupos, campos])).not.toContain(VALOR_SECRETO);
  });

  it("oferece só os 4 filtros", () => {
    expect(
      sugerirOpcoesPlaceholder(FILTRO_VAZIO, VAZIO).map((o) => o.rotulo),
    ).toEqual(["sem_pontuacao", "maiusculo", "lista", "lista_itens"]);
    expect(FILTROS_PLACEHOLDER).toHaveLength(4);
  });

  it("explica a lista vazia em vez de sumir sem motivo", () => {
    const nome: ContextoPlaceholder = {
      modo: "nome",
      tipo: "basic",
      consulta: "",
      inicioSubstituicao: 0,
    };
    expect(mensagemSemOpcoes(nome, VAZIO)).toBe(
      "Nenhum segredo com usuário cadastrado",
    );
    expect(mensagemSemOpcoes(nome, null)).toBe(
      "Destrave os segredos para ver a lista",
    );
    expect(
      mensagemSemOpcoes(
        { modo: "grupo", consulta: "", inicioSubstituicao: 0 },
        VAZIO,
      ),
    ).toBe("Nenhum grupo cadastrado");
    expect(mensagemSemOpcoes({ ...nome, consulta: "x" }, VAZIO)).toBeNull();
  });
});

describe("encontrarEClassificarPlaceholders", () => {
  it("classifica as referências com nome", () => {
    const texto =
      "{{secret:GH_TOKEN}} {{basic:JIRA_CRED}} {{basic:GH_TOKEN}} {{value:PAGE_SIZE}} {{value:GH_TOKEN}} {{secret:PAGE_SIZE}} {{bearer:NADA}}";
    const r = encontrarEClassificarPlaceholders(texto, DADOS);
    expect(r.map((p) => p.estado)).toEqual([
      "valido",
      "valido",
      "invalido",
      "valido",
      "invalido",
      "valido",
      "invalido",
    ]);
    expect(r[2].motivo).toBe(
      "GH_TOKEN não tem usuário, então {{basic:GH_TOKEN}} não pode ser montado",
    );
    expect(r[4].motivo).toBe("GH_TOKEN é um segredo: use {{secret:GH_TOKEN}}");
    expect(r[6].motivo).toBe('Segredo "NADA" não encontrado');
  });

  it("classifica a forma group e a antiga, com filtros", () => {
    const texto =
      "{{group:Empresa:cnpj}} {{group:Empresa:cnpj | maiusculo}} {{group:Empresa}} {{group:Nada:x}} {{group:Empresa:cnpj | xpto}} {{Empresa.razao_social}} {{group:Empresa:telefone}}";
    const r = encontrarEClassificarPlaceholders(texto, DADOS);
    expect(r.map((p) => p.estado)).toEqual([
      "valido",
      "valido",
      "invalido",
      "invalido",
      "invalido",
      "valido",
      "invalido",
    ]);
    expect(texto.slice(r[0].inicio, r[0].fim)).toBe("{{group:Empresa:cnpj}}");
    expect(r[0].motivo).toBe("CNPJ (dado pessoal)");
    expect(r[2].motivo).toBe(
      "Referência de grupo incompleta: use {{group:Grupo:campo}}",
    );
    expect(r[3].motivo).toBe('Agrupamento "Nada" não encontrado');
    expect(r[4].motivo).toBe('Filtro desconhecido: "xpto"');
    expect(r[6].motivo).toBe('Campo "telefone" está vazio em "Empresa"');
    expect(JSON.stringify(r)).not.toContain(VALOR_SECRETO);
  });

  it("sem dados (cofre travado) tudo fica neutro, sem erro", () => {
    const r = encontrarEClassificarPlaceholders(
      "{{group:Empresa:cnpj}} {{Nada.x}} {{secret:a}}",
      null,
    );
    expect(r.map((p) => p.estado)).toEqual(["neutro", "neutro", "neutro"]);
    expect(r[0].motivo).toBe(
      "Destrave os segredos para validar esta referência",
    );
  });

  it("não trata chaves de molde como referência", () => {
    expect(
      encontrarEClassificarPlaceholders("{{#if x}} {{nome}} {{ data }}", DADOS),
    ).toEqual([]);
  });
});

describe("fontePlaceholders", () => {
  it("sugere os tipos depois de {{ sem consultar o cofre", async () => {
    const { api, chamadas } = apiCom("travado");
    const resultado = await fontePlaceholders(api)(contextoEm("veja {{§"));
    expect(resultado?.from).toBe(7);
    expect(resultado?.filter).toBe(false);
    expect(resultado?.options.map((o) => o.label)).toEqual([
      "secret",
      "basic",
      "bearer",
      "value",
      "group",
    ]);
    expect(resultado?.options[0]).toMatchObject({
      displayLabel: "Segredo",
      type: "aie-ref-key-round",
    });
    expect(chamadas()).toBe(0);
  });

  it("escolher o tipo insere tipo: e escolher o nome fecha a referência", async () => {
    const { api } = apiCom(DADOS);
    expect(await aplicarOpcao(api, "{{§", 3)).toEqual({
      texto: "{{value:",
      cursor: 8,
    });
    expect(await aplicarOpcao(api, "{{value:§")).toEqual({
      texto: "{{value:PAGE_SIZE}}",
      cursor: 19,
    });
    expect(await aplicarOpcao(api, "{{basic:§}}")).toEqual({
      texto: "{{basic:JIRA_CRED}}",
      cursor: 19,
    });
  });

  it("group percorre os três níveis", async () => {
    const { api } = apiCom(DADOS);
    expect(await aplicarOpcao(api, "{{group:§")).toEqual({
      texto: "{{group:Empresa:",
      cursor: 16,
    });
    expect(await aplicarOpcao(api, "{{group:Empresa:§", 1)).toEqual({
      texto: "{{group:Empresa:razao_social}}",
      cursor: 30,
    });
  });

  it("cofre travado: os níveis que dependem dele ficam em silêncio", async () => {
    const { api } = apiCom("travado");
    await expect(
      fontePlaceholders(api)(contextoEm("{{secret:§")),
    ).resolves.toBeNull();
    await expect(
      fontePlaceholders(api)(contextoEm("{{group:§")),
    ).resolves.toBeNull();
  });

  it("reaproveita a leitura dentro da validade", async () => {
    const { api, chamadas } = apiCom(DADOS);
    const fonte = fontePlaceholders(api, 60_000);
    await fonte(contextoEm("{{secret:§"));
    await fonte(contextoEm("{{group:§"));
    expect(chamadas()).toBe(3);
  });

  it("o ícone só aparece nas opções de referência", () => {
    expect(opcaoIconeReferencia.render({ label: "x" })).toBeNull();
    expect(
      opcaoIconeReferencia.render({ label: "x", type: "text" }),
    ).toBeNull();
  });
});

describe("campos simples (card e propriedades)", () => {
  it("só a linha do cursor conta", () => {
    const texto = "linha 1 {{\nlinha 2 {{group:Emp";
    const achado = contextoNoCampo(texto, texto.length);
    expect(achado).toEqual({
      ctx: { modo: "grupo", consulta: "Emp", inicioSubstituicao: 16 },
      inicioLinha: 11,
    });
    expect(contextoNoCampo("{{secret:A}}\nnada", 17)).toBeNull();
  });

  it("aplica a opção no texto e devolve o cursor e a reabertura", () => {
    const texto = "Auth: {{bas\nfim";
    const achado = contextoNoCampo(texto, 11);
    if (!achado) throw new Error("esperava contexto");
    expect(aplicarNoCampo(texto, 11, achado, "basic")).toEqual({
      texto: "Auth: {{basic:\nfim",
      cursor: 14,
      reabrir: true,
    });
    const t2 = "Auth: {{basic:JI}} fim";
    const achado2 = contextoNoCampo(t2, 16);
    if (!achado2) throw new Error("esperava contexto");
    expect(aplicarNoCampo(t2, 16, achado2, "JIRA_CRED")).toEqual({
      texto: "Auth: {{basic:JIRA_CRED}} fim",
      cursor: 25,
      reabrir: false,
    });
  });
});
