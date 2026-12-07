import { describe, expect, it } from "vitest";
import {
  MODELO_JSON_CREDENCIAL_API,
  camposIniciaisDoTipo,
  contarAgrupamentosPorTipo,
  filtrarAgrupamentos,
  montarPayloadCriacao,
  montarPayloadEdicao,
  motivoBloqueioExclusaoTipo,
  rotuloSensibilidade,
  validarFormularioAgrupamento,
  validarJsonCredencial,
  validarNomeIdentificador,
  type RascunhoAgrupamento,
} from "./agrupamentos";
import type { AgrupamentoResumo, DefinicaoTipo } from "./apiAgrupamentos";

const TIPO_EMPRESA: DefinicaoTipo = {
  id: "empresa",
  nome: "Empresa",
  descricao: "Dados cadastrais de uma empresa.",
  predefinido: true,
  campos: [
    {
      chave: "razao_social",
      rotulo: "Razão social",
      tipo_valor: "texto",
      sensibilidade_padrao: "visivel",
      obrigatorio: true,
      descricao: "Razão social da empresa.",
    },
    {
      chave: "cnpj",
      rotulo: "CNPJ",
      tipo_valor: "texto",
      sensibilidade_padrao: "dado_pessoal",
      obrigatorio: false,
      descricao: "CNPJ da empresa.",
    },
  ],
};

const TIPO_CREDENCIAL: DefinicaoTipo = {
  id: "credencial_api",
  nome: "Credencial de API",
  descricao: "Credencial custom auth ENV-1.",
  predefinido: true,
  campos: [
    {
      chave: "url_base",
      rotulo: "URL base",
      tipo_valor: "url",
      sensibilidade_padrao: "visivel",
      obrigatorio: false,
      descricao: "URL base.",
    },
    {
      chave: "auth_json",
      rotulo: "Autenticação (JSON ENV-1)",
      tipo_valor: "json",
      sensibilidade_padrao: "token",
      obrigatorio: true,
      descricao: "JSON ENV-1.",
    },
  ],
};

describe("validarNomeIdentificador", () => {
  it("aceita identificadores válidos no padrão do cofre", () => {
    expect(validarNomeIdentificador("A")).toBeNull();
    expect(validarNomeIdentificador("_interno")).toBeNull();
    expect(validarNomeIdentificador("Empresa_Acme_01")).toBeNull();
    expect(validarNomeIdentificador("a".repeat(64))).toBeNull();
  });

  it("recusa identificadores vazios, com hífen, espaço, dígito inicial ou > 64 chars", () => {
    expect(validarNomeIdentificador("")).not.toBeNull();
    expect(validarNomeIdentificador("1abc")).not.toBeNull();
    expect(validarNomeIdentificador("meu-grupo")).not.toBeNull();
    expect(validarNomeIdentificador("com espaco")).not.toBeNull();
    expect(validarNomeIdentificador("com.ponto")).not.toBeNull();
    expect(validarNomeIdentificador("a".repeat(65))).not.toBeNull();
  });
});

describe("validarJsonCredencial e MODELO_JSON_CREDENCIAL_API", () => {
  it("valida o modelo padrão com headers, query e body", () => {
    const analisado = JSON.parse(MODELO_JSON_CREDENCIAL_API) as Record<string, unknown>;
    expect(analisado).toHaveProperty("headers");
    expect(analisado).toHaveProperty("query");
    expect(analisado).toHaveProperty("body");
    expect(validarJsonCredencial(MODELO_JSON_CREDENCIAL_API)).toBeNull();
  });

  it("recusa texto vazio, JSON malformado, não-objeto e headers/query inválidos", () => {
    expect(validarJsonCredencial("   ")).not.toBeNull();
    expect(validarJsonCredencial("{invalido")).not.toBeNull();
    expect(validarJsonCredencial('["item"]')).not.toBeNull();
    expect(validarJsonCredencial("123")).not.toBeNull();
    expect(validarJsonCredencial('{"headers": "nao-objeto"}')).not.toBeNull();
    expect(validarJsonCredencial('{"query": []}')).not.toBeNull();
  });

  it("aceita objetos JSON parciais com apenas headers ou chaves livres", () => {
    expect(validarJsonCredencial('{"headers": {"X-Api-Key": "chave-teste"}}')).toBeNull();
    expect(validarJsonCredencial('{"custom": true}')).toBeNull();
  });
});

describe("camposIniciaisDoTipo", () => {
  it("mapeia os campos da definição do tipo com valores vazios e metadata", () => {
    const campos = camposIniciaisDoTipo(TIPO_EMPRESA);
    expect(campos).toEqual([
      {
        chave: "razao_social",
        rotulo: "Razão social",
        tipo_valor: "texto",
        sensibilidade: "visivel",
        valor: "",
        descricao: "Razão social da empresa.",
        obrigatorio: true,
        preenchidoNoCofre: false,
        editado: false,
      },
      {
        chave: "cnpj",
        rotulo: "CNPJ",
        tipo_valor: "texto",
        sensibilidade: "dado_pessoal",
        valor: "",
        descricao: "CNPJ da empresa.",
        obrigatorio: false,
        preenchidoNoCofre: false,
        editado: false,
      },
    ]);
  });
});

describe("filtrarAgrupamentos", () => {
  const lista: AgrupamentoResumo[] = [
    {
      id: "1",
      nome: "Acme_Corp",
      tipo_id: "empresa",
      descricao: "Cliente de São Paulo",
      campos: [
        {
          chave: "razao_social",
          rotulo: "Razão social",
          tipo_valor: "texto",
          sensibilidade: "visivel",
          preenchido: true,
          valor_visivel: "Acme Tecnologia Ltda",
          descricao: "",
        },
        {
          chave: "cnpj",
          rotulo: "CNPJ",
          tipo_valor: "texto",
          sensibilidade: "dado_pessoal",
          preenchido: true,
          valor_visivel: null,
          descricao: "",
        },
      ],
      criado_em: "2026-11-19T10:00:00.000Z",
      atualizado_em: "2026-11-19T10:00:00.000Z",
    },
    {
      id: "2",
      nome: "Jira_Cloud_Cred",
      tipo_id: "credencial_api",
      descricao: "Integração Jira",
      campos: [
        {
          chave: "auth_json",
          rotulo: "Autenticação",
          tipo_valor: "json",
          sensibilidade: "token",
          preenchido: true,
          valor_visivel: null,
          descricao: "",
        },
      ],
      criado_em: "2026-11-19T10:00:00.000Z",
      atualizado_em: "2026-11-19T10:00:00.000Z",
    },
  ];

  it("filtra por busca sem acento/maiúsculas, por tipoId e por sensibilidade", () => {
    expect(filtrarAgrupamentos(lista, "")).toHaveLength(2);
    expect(filtrarAgrupamentos(lista, "sao paulo")).toHaveLength(1);
    expect(filtrarAgrupamentos(lista, "TECNOLOGIA")[0]?.id).toBe("1");
    expect(filtrarAgrupamentos(lista, "", "credencial_api")[0]?.id).toBe("2");
    expect(filtrarAgrupamentos(lista, "", "", "dado_pessoal")[0]?.id).toBe("1");
    expect(filtrarAgrupamentos(lista, "", "empresa", "token")).toHaveLength(0);
  });
});

describe("validarFormularioAgrupamento", () => {
  it("valida caminho feliz na criação", () => {
    const rascunho: RascunhoAgrupamento = {
      nome: "Jira_Acme",
      tipo_id: TIPO_CREDENCIAL.id,
      descricao: "Credencial de API do Jira",
      campos: [
        {
          chave: "url_base",
          rotulo: "URL base",
          tipo_valor: "url",
          sensibilidade: "visivel",
          valor: "https://acme.exemplo.invalid",
          descricao: "",
        },
        {
          chave: "auth_json",
          rotulo: "Autenticação (JSON ENV-1)",
          tipo_valor: "json",
          sensibilidade: "token",
          valor: MODELO_JSON_CREDENCIAL_API,
          descricao: "",
          obrigatorio: true,
        },
      ],
    };

    expect(validarFormularioAgrupamento(rascunho, false)).toBeNull();
  });

  it("rejeita nome inválido, tipo vazio, campo duplicado, obrigatório vazio e JSON inválido", () => {
    expect(
      validarFormularioAgrupamento(
        { nome: "nome-invalido", tipo_id: "livre", descricao: "", campos: [] },
        false,
      ),
    ).not.toBeNull();

    expect(
      validarFormularioAgrupamento(
        { nome: "Valido", tipo_id: "   ", descricao: "", campos: [] },
        false,
      ),
    ).not.toBeNull();

    expect(
      validarFormularioAgrupamento(
        {
          nome: "Valido",
          tipo_id: "livre",
          descricao: "",
          campos: [
            {
              chave: "Email",
              rotulo: "Email",
              tipo_valor: "email",
              sensibilidade: "dado_pessoal",
              valor: "a@b.com",
              descricao: "",
            },
            {
              chave: "email",
              rotulo: "Outro",
              tipo_valor: "email",
              sensibilidade: "dado_pessoal",
              valor: "c@d.com",
              descricao: "",
            },
          ],
        },
        false,
      ),
    ).not.toBeNull();

    expect(
      validarFormularioAgrupamento(
        {
          nome: "Valido",
          tipo_id: "empresa",
          descricao: "",
          campos: camposIniciaisDoTipo(TIPO_EMPRESA),
        },
        false,
      ),
    ).not.toBeNull();

    expect(
      validarFormularioAgrupamento(
        {
          nome: "Valido",
          tipo_id: "credencial_api",
          descricao: "",
          campos: [
            {
              chave: "auth_json",
              rotulo: "Autenticação",
              tipo_valor: "json",
              sensibilidade: "token",
              valor: "{json quebrado",
              descricao: "",
              obrigatorio: true,
            },
          ],
        },
        false,
      ),
    ).not.toBeNull();
  });

  it("aceita campo obrigatório sensível preservado na edição sem exigir redigitação", () => {
    const rascunhoEdicao: RascunhoAgrupamento = {
      nome: "Jira_Acme",
      tipo_id: "credencial_api",
      descricao: "",
      campos: [
        {
          chave: "auth_json",
          rotulo: "Autenticação (JSON ENV-1)",
          tipo_valor: "json",
          sensibilidade: "token",
          valor: "",
          descricao: "",
          obrigatorio: true,
          preenchidoNoCofre: true,
          editado: false,
        },
      ],
    };

    expect(validarFormularioAgrupamento(rascunhoEdicao, true)).toBeNull();
  });
});

describe("montarPayloadCriacao e montarPayloadEdicao", () => {
  it("monta payload de criação preservando valor sem aparar segredos", () => {
    const payload = montarPayloadCriacao({
      nome: "  Empresa_Teste  ",
      tipo_id: "empresa",
      descricao: "  Descrição  ",
      campos: [
        {
          chave: "razao_social",
          rotulo: "Razão social",
          tipo_valor: "texto",
          sensibilidade: "visivel",
          valor: "Empresa Teste SA",
          descricao: "  Nome oficial  ",
        },
      ],
    });

    expect(payload).toEqual({
      nome: "Empresa_Teste",
      tipo_id: "empresa",
      descricao: "Descrição",
      campos: [
        {
          chave: "razao_social",
          rotulo: "Razão social",
          tipo_valor: "texto",
          sensibilidade: "visivel",
          valor: "Empresa Teste SA",
          descricao: "Nome oficial",
        },
      ],
    });
  });

  it("envia valor null para token/dado_pessoal preenchido e não editado, e envia novo valor quando editado", () => {
    const payload = montarPayloadEdicao({
      nome: "Grupo_Edicao",
      tipo_id: "livre",
      descricao: "Atualizado",
      campos: [
        {
          chave: "segredo_preservado",
          rotulo: "Segredo preservado",
          tipo_valor: "senha",
          sensibilidade: "token",
          valor: "",
          descricao: "",
          preenchidoNoCofre: true,
          editado: false,
        },
        {
          chave: "cpf_preservado_implicito",
          rotulo: "CPF",
          tipo_valor: "texto",
          sensibilidade: "dado_pessoal",
          valor: "",
          descricao: "",
          preenchidoNoCofre: true,
        },
        {
          chave: "token_alterado",
          rotulo: "Token alterado",
          tipo_valor: "senha",
          sensibilidade: "token",
          valor: "novo-valor-teste",
          descricao: "",
          preenchidoNoCofre: true,
          editado: true,
        },
        {
          chave: "campo_visivel",
          rotulo: "Campo visível",
          tipo_valor: "texto",
          sensibilidade: "visivel",
          valor: "texto atualizado",
          descricao: "",
          preenchidoNoCofre: true,
          editado: true,
        },
      ],
    });

    expect(payload).toEqual({
      nome: "Grupo_Edicao",
      tipo_id: "livre",
      descricao: "Atualizado",
      campos: [
        {
          chave: "segredo_preservado",
          rotulo: "Segredo preservado",
          tipo_valor: "senha",
          sensibilidade: "token",
          valor: null,
          descricao: "",
        },
        {
          chave: "cpf_preservado_implicito",
          rotulo: "CPF",
          tipo_valor: "texto",
          sensibilidade: "dado_pessoal",
          valor: null,
          descricao: "",
        },
        {
          chave: "token_alterado",
          rotulo: "Token alterado",
          tipo_valor: "senha",
          sensibilidade: "token",
          valor: "novo-valor-teste",
          descricao: "",
        },
        {
          chave: "campo_visivel",
          rotulo: "Campo visível",
          tipo_valor: "texto",
          sensibilidade: "visivel",
          valor: "texto atualizado",
          descricao: "",
        },
      ],
    });
  });
});

describe("rotuloSensibilidade", () => {
  it("retorna rótulos em português para todos os níveis", () => {
    expect(rotuloSensibilidade("token")).toBe("Token / Segredo");
    expect(rotuloSensibilidade("dado_pessoal")).toBe("Dado pessoal");
    expect(rotuloSensibilidade("visivel")).toBe("Visível");
  });
});

describe("contarAgrupamentosPorTipo e motivoBloqueioExclusaoTipo", () => {
  const tipoPersonalizado: DefinicaoTipo = {
    id: "provedor_erp",
    nome: "Provedor ERP",
    descricao: "Credenciais de ERP",
    predefinido: false,
    campos: [],
  };

  it("conta agrupamentos por tipo_id de forma case-insensitive", () => {
    const lista: AgrupamentoResumo[] = [
      {
        id: "1",
        nome: "ERP_A",
        tipo_id: "provedor_erp",
        descricao: "",
        campos: [],
        criado_em: "2026-11-19T10:00:00.000Z",
        atualizado_em: "2026-11-19T10:00:00.000Z",
      },
      {
        id: "2",
        nome: "ERP_B",
        tipo_id: "Provedor_ERP",
        descricao: "",
        campos: [],
        criado_em: "2026-11-19T10:00:00.000Z",
        atualizado_em: "2026-11-19T10:00:00.000Z",
      },
      {
        id: "3",
        nome: "Empresa_A",
        tipo_id: "empresa",
        descricao: "",
        campos: [],
        criado_em: "2026-11-19T10:00:00.000Z",
        atualizado_em: "2026-11-19T10:00:00.000Z",
      },
    ];

    const contagem = contarAgrupamentosPorTipo(lista);
    expect(contagem.get("provedor_erp")).toBe(2);
    expect(contagem.get("empresa")).toBe(1);
    expect(contagem.get("livre")).toBeUndefined();
  });

  it("retorna motivo para tipo predefinido e tipo em uso, e null para tipo sem uso", () => {
    expect(motivoBloqueioExclusaoTipo(TIPO_EMPRESA, 0)).toContain("predefinidos");
    expect(motivoBloqueioExclusaoTipo(tipoPersonalizado, 0)).toBeNull();
    expect(motivoBloqueioExclusaoTipo(tipoPersonalizado, 1)).toContain("1 agrupamento");
    expect(motivoBloqueioExclusaoTipo(tipoPersonalizado, 3)).toContain("3 agrupamentos");
  });
});
