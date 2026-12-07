import { describe, expect, it } from "vitest";
import {
  BookOpen,
  Database,
  GitBranch,
  Headset,
  Kanban,
  Package,
  Shield,
  Zap,
} from "lucide-react";
import {
  casa,
  classeMetodoHttp,
  ehPacoteAtlassian,
  filtrarInstancias,
  filtrarRequests,
  filtrarTools,
  formatarCampoInstancia,
  formatarContagemPacote,
  iconeDoPacote,
  montarCardsPacotes,
  paginarLista,
} from "./CatalogoApi";
import type { InstanciaResumo, PacoteApiResumo, RequestApiResumo, ToolApiResumo } from "../api";

describe("casa", () => {
  it("busca vazia casa com tudo", () => {
    expect(casa("  ", "qualquer")).toBe(true);
  });
  it("ignora acento e maiúsculas em qualquer campo", () => {
    expect(casa("INSTANCIA", "x", "Instância Jira")).toBe(true);
    expect(casa("zzz", "x", null, undefined)).toBe(false);
  });
});

describe("formatarCampoInstancia", () => {
  it("nunca exibe o valor quando o campo é marcado como oculto", () => {
    expect(
      formatarCampoInstancia({
        nome: "api_token",
        valor: "valor-ficticio-nao-deve-aparecer",
        oculto: true,
      }),
    ).toBe("(oculto: use um placeholder de segredo)");
  });

  it("exibe placeholder ou valor não sensível normalmente", () => {
    expect(
      formatarCampoInstancia({
        nome: "auth",
        valor: "{{secret:TOKEN_FICTICIO}}",
        oculto: false,
      }),
    ).toBe("{{secret:TOKEN_FICTICIO}}");
    expect(
      formatarCampoInstancia({
        nome: "vazio",
        valor: "   ",
        oculto: false,
      }),
    ).toBe("—");
  });
});

describe("filtros do catálogo de API", () => {
  const instancias: InstanciaResumo[] = [
    {
      id: "Acme",
      nome: "Jira - Acme",
      caminho: "MCP/Jira - Acme.md",
      tags: ["atlassian/instance"],
      campos: [
        { nome: "url", valor: "https://acme.exemplo.invalid", oculto: false },
        { nome: "token", valor: "segredo-ficticio-oculto", oculto: true },
      ],
    },
    {
      id: "Bitbucket",
      nome: "Bitbucket - Equipe",
      caminho: "MCP/Bitbucket - Equipe.md",
      tags: ["bitbucket/workspace"],
      campos: [{ nome: "workspace", valor: "equipe-ficticia", oculto: false }],
    },
  ];

  it("filtra instâncias por busca e por tag sem buscar em valores ocultos", () => {
    expect(filtrarInstancias(instancias, "acme")).toHaveLength(1);
    expect(filtrarInstancias(instancias, "", "bitbucket/workspace")).toHaveLength(1);
    expect(filtrarInstancias(instancias, "segredo-ficticio-oculto")).toHaveLength(0);
  });

  const tools: ToolApiResumo[] = [
    {
      id: "jira_get_issue",
      titulo: "Get Issue",
      descricao: "GET /rest/api/3/issue/{key}",
      categoria: "Jira Cloud",
      efeito: "leitura",
      grava: false,
      request_id: "req_1",
      metodo: "GET",
      path: "/rest/api/3/issue/{key}",
      service_tag: "atlassian/instance",
      parametros: ["instance", "key"],
      obrigatorios: ["instance", "key"],
    },
    {
      id: "jira_create_issue",
      titulo: "Create Issue",
      descricao: "POST /rest/api/3/issue",
      categoria: "Jira Cloud",
      efeito: "externo",
      grava: true,
      request_id: "req_2",
      metodo: "POST",
      path: "/rest/api/3/issue",
      service_tag: "atlassian/instance",
      parametros: ["instance", "fields"],
      obrigatorios: ["instance", "fields"],
    },
  ];

  it("filtra tools por busca, categoria e efeito", () => {
    expect(filtrarTools(tools, "create")).toHaveLength(1);
    expect(filtrarTools(tools, "", "Jira Cloud", "leitura")).toHaveLength(1);
    expect(filtrarTools(tools, "", "Jira Cloud", "grava")[0]?.id).toBe("jira_create_issue");
    expect(filtrarTools(tools, "", "Outra")).toHaveLength(0);
  });

  const requests: RequestApiResumo[] = [
    {
      id: "req_1",
      titulo: "Get Issue",
      metodo: "GET",
      path: "/rest/api/3/issue/{{param:key}}",
      categoria: "Issues",
      grava: false,
      descricao: "GET {{service.url}}/rest/api/3/issue/{{param:key}}",
      tools_vinculadas: ["jira_get_issue"],
    },
    {
      id: "req_2",
      titulo: "Create Issue",
      metodo: "POST",
      path: "/rest/api/3/issue",
      categoria: "Issues",
      grava: true,
      descricao: "POST {{service.url}}/rest/api/3/issue",
      tools_vinculadas: ["jira_create_issue"],
    },
  ];

  it("filtra requests por método, categoria e tool vinculada", () => {
    expect(filtrarRequests(requests, "", "GET")).toHaveLength(1);
    expect(filtrarRequests(requests, "jira_create_issue")).toHaveLength(1);
    expect(filtrarRequests(requests, "", "POST", "Issues")[0]?.id).toBe("req_2");
  });
});

describe("pacotes de API agrupados e contagens", () => {
  it("classifica pacotes Atlassian vs Outros", () => {
    expect(ehPacoteAtlassian({ id: "jsm-assets", nome: "JSM Assets", service_tag: "atlassian/instance" })).toBe(true);
    expect(ehPacoteAtlassian({ id: "bitbucket", nome: "Bitbucket", service_tag: "bitbucket/workspace" })).toBe(true);
    expect(ehPacoteAtlassian({ id: "scim", nome: "SCIM", service_tag: null })).toBe(true);
    expect(ehPacoteAtlassian({ id: "admin-dlp", nome: "Admin DLP", service_tag: null })).toBe(true);
    expect(ehPacoteAtlassian({ id: "csm", nome: "CSM", service_tag: null })).toBe(true);
    expect(ehPacoteAtlassian({ id: "automation", nome: "Automation For Jira", service_tag: null })).toBe(true);
    expect(ehPacoteAtlassian({ id: "trello", nome: "Trello", service_tag: "trello/account" })).toBe(false);
    expect(ehPacoteAtlassian({ id: "loom", nome: "Loom", service_tag: "loom/account" })).toBe(false);
  });

  it("escolhe ícones semânticos corretos por serviço", () => {
    expect(iconeDoPacote({ id: "bitbucket", nome: "Bitbucket", service_tag: null })).toBe(GitBranch);
    expect(iconeDoPacote({ id: "confluence-v2", nome: "Confluence", service_tag: null })).toBe(BookOpen);
    expect(iconeDoPacote({ id: "jsm-assets", nome: "JSM Assets", service_tag: null })).toBe(Database);
    expect(iconeDoPacote({ id: "automation", nome: "Automation For Jira", service_tag: null })).toBe(Zap);
    expect(iconeDoPacote({ id: "jsm", nome: "Jira Service Management", service_tag: null })).toBe(Headset);
    expect(iconeDoPacote({ id: "admin-orgs", nome: "Admin Orgs", service_tag: null })).toBe(Shield);
    expect(iconeDoPacote({ id: "jira-v3", nome: "Jira Cloud", service_tag: null })).toBe(Kanban);
    expect(iconeDoPacote({ id: "loom", nome: "Loom", service_tag: null })).toBe(Package);
  });

  it("formata contagem evitando '0 tools' enganoso quando existem requests", () => {
    expect(formatarContagemPacote(60, 61, 1)).toBe("60 tools · 1 request");
    expect(formatarContagemPacote(17, 15, 0)).toBe("17 tools");
    expect(formatarContagemPacote(1, 1, 0)).toBe("1 tool");
    expect(formatarContagemPacote(0, 24, 24)).toBe("24 requests");
    expect(formatarContagemPacote(0, 1, 1)).toBe("1 request");
    expect(formatarContagemPacote(0, 0, 0)).toBe("0 tools");
  });

  it("consolida múltiplas versões/subpacotes e contabiliza requests corretamente", () => {
    const pacotes: PacoteApiResumo[] = [
      {
        id: "confluence-v1",
        nome: "Confluence",
        versao: "1.0.0",
        app: "Confluence",
        tag: "api/app/confluence",
        service_tag: "atlassian/instance",
        service_param: "instance",
        pasta: "Confluence",
        arquivo: "MCP/Confluence/confluence-v1.db",
        total_tools: 121,
      },
      {
        id: "confluence-v2",
        nome: "Confluence",
        versao: "1.1.0",
        app: "Confluence",
        tag: "api/app/confluence",
        service_tag: "atlassian/instance",
        service_param: "instance",
        pasta: "Confluence",
        arquivo: "MCP/Confluence/confluence-v2.db",
        total_tools: 252,
      },
      {
        id: "scim",
        nome: "SCIM",
        versao: "1.1.0",
        app: "SCIM",
        tag: "api/app/scim",
        service_tag: "atlassian/instance",
        service_param: "instance",
        pasta: "SCIM",
        arquivo: "MCP/SCIM/mcp.db",
        total_tools: 0,
      },
      {
        id: "trello",
        nome: "Trello",
        versao: "1.0.0",
        app: "Trello",
        tag: "api/app/trello",
        service_tag: "trello/account",
        service_param: "account",
        pasta: "Trello",
        arquivo: "MCP/Trello/mcp.db",
        total_tools: 0,
      },
    ];

    const tools: ToolApiResumo[] = [
      {
        id: "confluence_get_page",
        titulo: "Get page",
        descricao: "",
        categoria: "Confluence",
        efeito: "leitura",
        grava: false,
        request_id: "Confluence v2 - Get page",
        service_tag: "atlassian/instance",
        parametros: [],
      },
    ];

    const requests: RequestApiResumo[] = [
      {
        id: "Confluence v2 - Get page",
        titulo: "Confluence v2 - Get page",
        metodo: "GET",
        path: "/pages/{id}",
        categoria: "Pages",
        grava: false,
        descricao: "",
        tools_vinculadas: ["confluence_get_page"],
      },
      {
        id: "Confluence v1 - Get audit",
        titulo: "Confluence v1 - Get audit",
        metodo: "GET",
        path: "/audit",
        categoria: "Audit",
        grava: false,
        descricao: "",
        tools_vinculadas: [],
      },
      {
        id: "SCIM - Get users",
        titulo: "SCIM - Get users",
        metodo: "GET",
        path: "/Users",
        categoria: "Users",
        grava: false,
        descricao: "",
        tools_vinculadas: [],
      },
      {
        id: "Trello - Get boards",
        titulo: "Trello - Get boards",
        metodo: "GET",
        path: "/1/boards",
        categoria: "Boards",
        grava: false,
        descricao: "",
        tools_vinculadas: [],
      },
    ];

    const cards = montarCardsPacotes(pacotes, tools, requests, ["Confluence"]);
    expect(cards).toHaveLength(3);

    const conf = cards.find((c) => c.nome === "Confluence")!;
    expect(conf.familia).toBe("Atlassian");
    expect(conf.totalTools).toBe(373);
    expect(conf.requestsSemTool).toBe(1);
    expect(conf.podeFiltrarTools).toBe(true);

    const scim = cards.find((c) => c.nome === "SCIM")!;
    expect(scim.familia).toBe("Atlassian");
    expect(scim.totalTools).toBe(0);
    expect(scim.totalRequests).toBe(1);
    expect(scim.podeFiltrarTools).toBe(false);

    const trello = cards.find((c) => c.nome === "Trello")!;
    expect(trello.familia).toBe("Outros");
    expect(trello.totalRequests).toBe(1);
  });
});

describe("paginarLista", () => {
  it("fatia corretamente os itens e calcula intervalo 1-based", () => {
    const dados = Array.from({ length: 60 }, (_, idx) => idx + 1);
    const p1 = paginarLista(dados, 1, 25);
    expect(p1.itens).toHaveLength(25);
    expect(p1.inicio).toBe(1);
    expect(p1.fim).toBe(25);
    expect(p1.pagina).toBe(1);
    expect(p1.totalPaginas).toBe(3);

    const p3 = paginarLista(dados, 3, 25);
    expect(p3.itens).toHaveLength(10);
    expect(p3.inicio).toBe(51);
    expect(p3.fim).toBe(60);

    // Página acima do limite volta para última válida.
    const fora = paginarLista(dados, 99, 25);
    expect(fora.pagina).toBe(3);

    // Lista vazia retorna estado seguro.
    const vazio = paginarLista([], 1, 25);
    expect(vazio).toEqual({
      itens: [],
      pagina: 1,
      totalPaginas: 1,
      totalItens: 0,
      inicio: 0,
      fim: 0,
    });
  });
});

describe("classeMetodoHttp", () => {
  it("mapeia cada método HTTP para sua classe semântica com contraste AA", () => {
    expect(classeMetodoHttp("GET")).toBe("env-metodo-badge env-metodo-get");
    expect(classeMetodoHttp("post")).toBe("env-metodo-badge env-metodo-post");
    expect(classeMetodoHttp("PUT")).toBe("env-metodo-badge env-metodo-put");
    expect(classeMetodoHttp("Patch")).toBe("env-metodo-badge env-metodo-patch");
    expect(classeMetodoHttp("DELETE")).toBe("env-metodo-badge env-metodo-delete");
    expect(classeMetodoHttp("OPTIONS")).toBe("env-metodo-badge env-metodo-outro");
    expect(classeMetodoHttp(null)).toBe("env-metodo-badge env-metodo-outro");
  });
});

