/**
 * @vitest-environment happy-dom
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { EstadoServico } from "../api";

const mocks = vi.hoisted(() => ({
  lerEstado: vi.fn(),
  travarSegredos: vi.fn(),
  estadoModulosNativos: vi.fn(),
  reconstruirIndiceCofre: vi.fn(),
  estadoSegredos: vi.fn(),
  saudeAgentes: vi.fn(),
  resumoUso: vi.fn(),
  aprovacoesPendentes: vi.fn(),
  gitVerificarAmbiente: vi.fn(),
  confirmar: vi.fn(),
}));

vi.mock("../api", () => ({
  lerEstado: mocks.lerEstado,
  travarSegredos: mocks.travarSegredos,
  estadoModulosNativos: mocks.estadoModulosNativos,
  reconstruirIndiceCofre: mocks.reconstruirIndiceCofre,
  estadoSegredos: mocks.estadoSegredos,
  saudeAgentes: mocks.saudeAgentes,
  resumoUso: mocks.resumoUso,
  aprovacoesPendentes: mocks.aprovacoesPendentes,
  mensagemDeErro: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

vi.mock("../git/apiGit", () => ({
  gitVerificarAmbiente: mocks.gitVerificarAmbiente,
}));

vi.mock("../componentes/DialogoConfirmacao", () => ({
  confirmar: mocks.confirmar,
}));

import {
  abreviarCaminhoCentral,
  calcularTaxaSucesso,
  MENSAGEM_TRAVAR,
  Status,
} from "./Status";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const ESTADO_OPERACIONAL: EstadoServico = {
  configurado: true,
  destravado: true,
  segredos_destravados: true,
  codigo_pendente: false,
  porta: 27150,
  pasta_cofre: "C:\\Users\\Trabalho\\Documents\\Cofre",
};

async function esvaziarPromessas() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("funções puras de Status", () => {
  it("abrevia caminhos longos preservando início e fim sem quebrar palavras", () => {
    expect(abreviarCaminhoCentral("C:\\Cofre", 44)).toBe("C:\\Cofre");
    const longo = "C:\\Users\\Trabalho\\Documents\\Projetos\\Organizacao\\MeuCofrePrincipal";
    const abreviado = abreviarCaminhoCentral(longo, 40);
    expect(abreviado).toContain("…");
    expect(abreviado.endsWith("MeuCofrePrincipal")).toBe(true);
  });

  it("calcula taxa de sucesso corretamente em PT-BR", () => {
    expect(calcularTaxaSucesso(0, 0)).toBe("—");
    expect(calcularTaxaSucesso(100, 0)).toBe("100%");
    expect(calcularTaxaSucesso(384, 3)).toBe("99,2%");
  });
});

describe("tela Status do Ecossistema", () => {
  let raiz: Root | null = null;
  let conteiner: HTMLDivElement | null = null;

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.lerEstado.mockResolvedValue(ESTADO_OPERACIONAL);
    mocks.gitVerificarAmbiente.mockResolvedValue({
      disponivel: true,
      instalando: false,
      versao: "git 2.47.1",
      caminho: "C:\\Program Files\\Git\\cmd\\git.exe",
      mensagem: null,
    });
    mocks.estadoModulosNativos.mockResolvedValue([
      {
        modulo: "ai-vault-search",
        nome: "Vault Search",
        aberto: true,
        erro: null,
        detalhe: {
          notas: 4218,
          arquivos: 5120,
          pronto: true,
          ultima_atualizacao: "2026-12-06T19:20:00Z",
          erro: null,
        },
      },
      {
        modulo: "ai-log-manager",
        nome: "Log Manager",
        aberto: true,
        erro: null,
        detalhe: {},
      },
    ]);
    mocks.estadoSegredos.mockResolvedValue({
      aberto: true,
      erro: null,
      segredos: 18,
      valores: 12,
      agrupamentos: 3,
      pacotes: 5,
      tools_api: 3412,
      instancias: 4,
      plugin_tem_cofre: false,
      codigo_pendente: false,
    });
    mocks.saudeAgentes.mockResolvedValue([
      {
        agente: "claude-code",
        nome: "Claude Code",
        config: "C:\\Users\\Trabalho\\.claude.json",
        config_existe: true,
        entradas: [{ nome: "ai-ecosystem", url: "http://127.0.0.1:27150/mcp", aponta_para: "app" }],
        hook: { settings: "", instalado: true, exe: "", exe_existe: true, nucleo_antigo: false },
        cliente: null,
        erro: null,
      },
      {
        agente: "grok-build",
        nome: "Grok Build",
        config: "C:\\Users\\Trabalho\\.grok\\mcp.json",
        config_existe: true,
        entradas: [],
        hook: null,
        cliente: null,
        erro: null,
      },
    ]);
    mocks.resumoUso.mockResolvedValue({
      total: 384,
      erros: 3,
      agentes: ["claude-code"],
      sessoes: ["s1"],
      destinos: ["servico"],
    });
    mocks.aprovacoesPendentes.mockResolvedValue([
      {
        id: "apr-1",
        tool: "http_request",
        agente: "claude-code",
        sessao: "s1",
        projeto: null,
        resumo_args: "POST /api",
        criado_em: "2026-12-06T19:21:00Z",
      },
      {
        id: "apr-2",
        tool: "git_push",
        agente: "antigravity",
        sessao: "s2",
        projeto: null,
        resumo_args: "origin main",
        criado_em: "2026-12-06T19:21:10Z",
      },
    ]);

    conteiner = document.createElement("div");
    document.body.appendChild(conteiner);
    raiz = createRoot(conteiner);
  });

  afterEach(() => {
    act(() => {
      raiz?.unmount();
    });
    conteiner?.remove();
    raiz = null;
    conteiner = null;
  });

  it("exibe os 4 KPIs reais, agentes conectados e aviso de aprovações pendentes", async () => {
    const aoTravar = vi.fn();
    await act(async () => {
      raiz!.render(<Status estado={ESTADO_OPERACIONAL} aoTravar={aoTravar} />);
    });
    await esvaziarPromessas();

    const texto = conteiner!.textContent ?? "";
    expect(texto).toContain("Status do Ecossistema");
    expect(texto).toContain("127.0.0.1:27150");
    expect(texto).toContain("4.218 notas");
    expect(texto).toContain("18 credenciais");
    expect(texto).toContain("384 chamadas");
    expect(texto).toContain("99,2% sucesso · 3 erros");
    expect(texto).toContain("2 pendentes");
    expect(texto).toContain("2 aprovações aguardando decisão");
    expect(texto).toContain("Claude Code");
    expect(texto).toContain("Conectado");
    expect(texto).toContain("Grok Build");
    expect(texto).toContain("Pronto");
  });

  it("filtra entre Todos e Alertas na grade de saúde dos serviços", async () => {
    await act(async () => {
      raiz!.render(<Status estado={ESTADO_OPERACIONAL} aoTravar={vi.fn()} />);
    });
    await esvaziarPromessas();

    const botoes = Array.from(conteiner!.querySelectorAll("button"));
    const btnAlertas = botoes.find((b) => b.textContent?.startsWith("Alertas ("));
    const btnTodos = botoes.find((b) => b.textContent?.startsWith("Todos ("));
    expect(btnAlertas).toBeDefined();
    expect(btnTodos).toBeDefined();
    expect(btnAlertas!.textContent).toBe("Alertas (0)");

    await act(async () => {
      btnAlertas!.click();
    });

    expect(conteiner!.textContent).toContain("Nenhum alerta ativo");
    expect(conteiner!.querySelectorAll(".st-servico-item").length).toBe(0);

    await act(async () => {
      btnTodos!.click();
    });

    expect(conteiner!.querySelectorAll(".st-servico-item").length).toBeGreaterThanOrEqual(4);
  });

  it("exige confirmação explícita antes de travar o cofre e respeita cancelamento", async () => {
    const aoTravar = vi.fn();
    mocks.confirmar.mockResolvedValueOnce(false);

    await act(async () => {
      raiz!.render(<Status estado={ESTADO_OPERACIONAL} aoTravar={aoTravar} />);
    });
    await esvaziarPromessas();

    const btnTravar = Array.from(conteiner!.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Travar cofre"),
    );
    expect(btnTravar).toBeDefined();

    await act(async () => {
      btnTravar!.click();
    });
    await esvaziarPromessas();

    expect(mocks.confirmar).toHaveBeenCalledWith(
      expect.objectContaining({
        titulo: "Travar cofre de segredos?",
        mensagem: MENSAGEM_TRAVAR,
        rotuloConfirmar: "Travar cofre",
        perigosa: true,
      }),
    );
    expect(mocks.travarSegredos).not.toHaveBeenCalled();
    expect(aoTravar).not.toHaveBeenCalled();

    const estadoTravado: EstadoServico = { ...ESTADO_OPERACIONAL, segredos_destravados: false };
    mocks.confirmar.mockResolvedValueOnce(true);
    mocks.travarSegredos.mockResolvedValueOnce(estadoTravado);

    await act(async () => {
      btnTravar!.click();
    });
    await esvaziarPromessas();

    expect(mocks.travarSegredos).toHaveBeenCalledTimes(1);
    expect(aoTravar).toHaveBeenCalledWith(estadoTravado);
  });

  it("reflete estado degradado (MCP offline) e cofre travado com alertas filtráveis", async () => {
    const estadoDegradado: EstadoServico = {
      ...ESTADO_OPERACIONAL,
      porta: null,
      segredos_destravados: false,
    };

    await act(async () => {
      raiz!.render(<Status estado={estadoDegradado} aoTravar={vi.fn()} />);
    });
    await esvaziarPromessas();

    const texto = conteiner!.textContent ?? "";
    expect(texto).toContain("Indisponível");
    expect(texto).toContain("Liberar segredos");
    expect(texto).toContain("Travado");
    expect(texto).toContain("Alertas (2)");

    const btnAlertas = Array.from(conteiner!.querySelectorAll("button")).find((b) =>
      b.textContent?.startsWith("Alertas ("),
    );
    await act(async () => {
      btnAlertas!.click();
    });

    const itensAlerta = Array.from(conteiner!.querySelectorAll(".st-servico-item")).map(
      (el) => el.textContent ?? "",
    );
    expect(itensAlerta.length).toBe(2);
    expect(itensAlerta.some((t) => t.includes("Core MCP"))).toBe(true);
    expect(itensAlerta.some((t) => t.includes("Environment Keys"))).toBe(true);
  });

  it("aciona reindexação do Vault Search pelo botão contextual", async () => {
    mocks.reconstruirIndiceCofre.mockResolvedValueOnce([]);

    await act(async () => {
      raiz!.render(<Status estado={ESTADO_OPERACIONAL} aoTravar={vi.fn()} />);
    });
    await esvaziarPromessas();

    const btnReindexar = Array.from(conteiner!.querySelectorAll("button")).find(
      (b) => b.textContent?.trim() === "Reindexar",
    );
    expect(btnReindexar).toBeDefined();

    await act(async () => {
      btnReindexar!.click();
    });
    await esvaziarPromessas();

    expect(mocks.reconstruirIndiceCofre).toHaveBeenCalledTimes(1);
    expect(conteiner!.textContent).toContain("Índice do cofre reconstruído.");
  });

  it("nunca renderiza NaN quando estadoSegredos vem parcial ou indefinido e exibe 'Aprovações / Uso registrado'", async () => {
    mocks.estadoSegredos.mockResolvedValueOnce({
      aberto: true,
      erro: null,
      segredos: undefined,
      tools_api: undefined,
    });
    mocks.resumoUso.mockResolvedValueOnce({
      total: Number.NaN,
      erros: undefined,
      agentes: [],
      sessoes: [],
      destinos: [],
    });

    await act(async () => {
      raiz!.render(<Status estado={ESTADO_OPERACIONAL} aoTravar={vi.fn()} />);
    });
    await esvaziarPromessas();

    const texto = conteiner!.textContent ?? "";
    expect(texto).not.toContain("NaN");
    expect(texto).toContain("Aprovações / Uso registrado");
    expect(texto).toContain("Credenciais e placeholders {{secret:...}} disponíveis em memória");
  });
});
