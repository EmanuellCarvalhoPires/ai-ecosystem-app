// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChamadaRegistrada, ResumoUso } from "../api";

const mocksApi = vi.hoisted(() => ({
  listarChamadas: vi.fn(),
  resumoUso: vi.fn(),
  limparChamadasInspector: vi.fn(),
  mensagemDeErro: vi.fn((e: unknown) => (e instanceof Error ? e.message : String(e))),
}));

vi.mock("@tauri-apps/api/event", () => ({
  emit: vi.fn().mockResolvedValue(undefined),
  listen: vi.fn().mockResolvedValue(() => undefined),
}));

vi.mock("../api", () => ({
  EVENTO_NAVEGAR: "navegar",
  listarChamadas: mocksApi.listarChamadas,
  resumoUso: mocksApi.resumoUso,
  limparChamadasInspector: mocksApi.limparChamadasInspector,
  mensagemDeErro: mocksApi.mensagemDeErro,
}));

vi.mock("../componentes/DialogoConfirmacao", () => ({
  confirmar: vi.fn().mockResolvedValue(false),
}));

import {
  classificarStatusChamada,
  combinarNovasChamadas,
  contarPorStatus,
  ehErroCredencial,
  filtrarChamadasInspector,
  formatarArgsInspector,
  inferirModuloTool,
  Inspector,
  mascararArgumentosInspector,
  mascararTextoLivre,
  proporcaoDuracao,
  resumoRespostaErro,
  tamanhoComTokens,
} from "./Inspector";

function criarChamada(parcial: Partial<ChamadaRegistrada> & { id: number }): ChamadaRegistrada {
  return {
    momento: "2026-12-06T14:32:18.000Z",
    agente: "Claude Code",
    sessao: "a8f3c219-1234",
    tool: "search_notes",
    destino: "servico",
    duracao_ms: 42,
    erro: null,
    bytes_resposta: 340,
    tokens_estimados: 85,
    args: null,
    ...parcial,
  };
}

describe("Inspector: tamanho e tokens da chamada", () => {
  it("mostra o tamanho com a estimativa de tokens", () => {
    expect(tamanhoComTokens({ bytes_resposta: 340, tokens_estimados: 85 })).toBe("340 B (~85 tokens)");
    expect(tamanhoComTokens({ bytes_resposta: 40960, tokens_estimados: 10240 })).toBe("40,0 KB (~10.240 tokens)");
  });

  it("o texto copiado leva a estimativa e o erro", () => {
    expect(resumoRespostaErro({ bytes_resposta: 4, tokens_estimados: 1, erro: null })).toBe(
      "4 B (~1 token) — Sem erro",
    );
    expect(resumoRespostaErro({ bytes_resposta: 8, tokens_estimados: 2, erro: "falhou" })).toBe(
      "8 B (~2 tokens) — Erro: falhou",
    );
  });

  it("mascara Bearer e Basic em mensagens de erro via mascararTextoLivre e resumoRespostaErro", () => {
    const erroComSegredos =
      "HTTP 401 com Authorization: Bearer token-secreto e Basic dXNlcjpwYXNz";
    const mascarado = mascararTextoLivre(erroComSegredos);
    expect(mascarado.mascarado).toBe(true);
    expect(mascarado.texto).not.toContain("token-secreto");
    expect(mascarado.texto).not.toContain("dXNlcjpwYXNz");
    expect(mascarado.texto).toContain("Bearer ••••••");
    expect(mascarado.texto).toContain("Basic ••••••");

    const resumo = resumoRespostaErro({
      bytes_resposta: 120,
      tokens_estimados: 30,
      erro: erroComSegredos,
    });
    expect(resumo).not.toContain("token-secreto");
    expect(resumo).not.toContain("dXNlcjpwYXNz");
    expect(resumo).toContain("Bearer ••••••");
    expect(resumo).toContain("Basic ••••••");
  });
});

describe("Inspector: classificação, filtros e contadores", () => {
  const agoraMs = Date.parse("2026-12-06T15:00:00.000Z");
  const lista = [
    criarChamada({ id: 1, momento: "2026-12-06T14:40:00.000Z", destino: "servico", erro: null }),
    criarChamada({
      id: 2,
      momento: "2026-12-06T10:00:00.000Z",
      destino: "servico",
      erro: "HTTP 401 Unauthorized",
    }),
    criarChamada({
      id: 3,
      momento: "2026-12-04T10:00:00.000Z",
      destino: "politica",
      erro: "Bloqueado por política",
    }),
  ];

  it("classifica OK, Erro e Bloqueado corretamente", () => {
    expect(classificarStatusChamada(lista[0])).toBe("ok");
    expect(classificarStatusChamada(lista[1])).toBe("erro");
    expect(classificarStatusChamada(lista[2])).toBe("bloqueado");
  });

  it("conta chamadas por status", () => {
    expect(contarPorStatus(lista)).toEqual({ todos: 3, ok: 1, erro: 1, bloqueado: 1 });
  });

  it("filtra por status e período sem perder registros válidos", () => {
    expect(filtrarChamadasInspector(lista, { status: "erro", periodo: "todos", agoraMs }).map((c) => c.id)).toEqual([
      2,
    ]);
    expect(filtrarChamadasInspector(lista, { status: "todos", periodo: "1h", agoraMs }).map((c) => c.id)).toEqual([1]);
    expect(filtrarChamadasInspector(lista, { status: "todos", periodo: "24h", agoraMs }).map((c) => c.id)).toEqual([
      1, 2,
    ]);
    expect(filtrarChamadasInspector(lista, { status: "bloqueado", periodo: "7d", agoraMs }).map((c) => c.id)).toEqual([
      3,
    ]);
  });

  it("infere módulo da tool e identifica erro de credencial e proporção da duração", () => {
    expect(inferirModuloTool("search_notes")).toBe("Vault Search");
    expect(inferirModuloTool("http_request")).toBe("Environment Keys");
    expect(inferirModuloTool("git_push")).toBe("AI Git Tools");
    expect(inferirModuloTool("kanban_update_ticket")).toBe("Kanban");
    expect(ehErroCredencial("HTTP 401 Unauthorized · jira.telecall.com")).toBe(true);
    expect(ehErroCredencial("Timeout de leitura")).toBe(false);
    expect(proporcaoDuracao(500, 1000)).toBe(0.5);
    expect(proporcaoDuracao(1, 1000)).toBe(0.08);
  });
});

describe("Inspector: polling não destrutivo (sem pular scroll ou página)", () => {
  it("retém novas chamadas em pendentes quando o topo está congelado", () => {
    const atuais = [criarChamada({ id: 20 }), criarChamada({ id: 19 })];
    const recebidas = [criarChamada({ id: 22 }), criarChamada({ id: 21 }), criarChamada({ id: 20 })];

    const resultado = combinarNovasChamadas(atuais, recebidas, true);
    expect(resultado.chamadas.map((c) => c.id)).toEqual([20, 19]);
    expect(resultado.pendentes.map((c) => c.id)).toEqual([22, 21]);
  });

  it("mescla no topo sem duplicar quando o usuário está no topo da página 1", () => {
    const atuais = [criarChamada({ id: 20 }), criarChamada({ id: 19 })];
    const recebidas = [criarChamada({ id: 21 }), criarChamada({ id: 20 })];

    const resultado = combinarNovasChamadas(atuais, recebidas, false);
    expect(resultado.chamadas.map((c) => c.id)).toEqual([21, 20, 19]);
    expect(resultado.pendentes).toEqual([]);
  });

  it("é puro e não duplica contagem de pendentes quando chamado duas vezes (StrictMode)", () => {
    const atuais = [criarChamada({ id: 20 }), criarChamada({ id: 19 })];
    const recebidas = [criarChamada({ id: 22 }), criarChamada({ id: 21 }), criarChamada({ id: 20 })];
    const pendentesAnteriores = [criarChamada({ id: 21 })];

    const primeiro = combinarNovasChamadas(atuais, recebidas, true, pendentesAnteriores);
    const segundo = combinarNovasChamadas(atuais, recebidas, true, pendentesAnteriores);

    expect(primeiro.pendentes.map((c) => c.id)).toEqual([22, 21]);
    expect(segundo.pendentes.map((c) => c.id)).toEqual([22, 21]);
    expect(segundo).toEqual(primeiro);
    expect(atuais.map((c) => c.id)).toEqual([20, 19]);
    expect(pendentesAnteriores.map((c) => c.id)).toEqual([21]);
  });
});

describe("Inspector: máscara defensiva de argumentos (nunca expõe tokens)", () => {
  it("mascara valores de chaves sensíveis e marca placeholders como mascarados", () => {
    const bruto = JSON.stringify({
      method: "GET",
      url: "https://exemplo.local/api",
      auth: "{{basic:CONTA_TESTE}}",
      api_key: "valor-secreto-qualquer",
      header: "Bearer segredo1234567890",
    });

    const resultado = mascararArgumentosInspector(bruto);
    expect(resultado).not.toBeNull();
    expect(resultado?.texto).not.toContain("valor-secreto-qualquer");
    expect(resultado?.texto).not.toContain("segredo1234567890");

    const entradaAuth = resultado?.entradas?.find((e) => e.chave === "auth");
    expect(entradaAuth?.mascarado).toBe(true);
    expect(entradaAuth?.valor).toBe('"{{basic:CONTA_TESTE}}"');

    const entradaKey = resultado?.entradas?.find((e) => e.chave === "api_key");
    expect(entradaKey?.mascarado).toBe(true);
    expect(entradaKey?.valor).toBe('"••••••"');

    const entradaMethod = resultado?.entradas?.find((e) => e.chave === "method");
    expect(entradaMethod?.mascarado).toBe(false);
  });

  it("mascara tokens em texto truncado não-JSON via formatarArgsInspector", () => {
    const texto = formatarArgsInspector('{"authorization": "Bearer abcdef1234567890"');
    expect(texto).not.toBeNull();
    expect(texto).not.toContain("abcdef1234567890");
    expect(texto).toContain("Bearer ••••••");
  });
});

describe("Inspector: estados de UI (vazio, erro e pill de novas chamadas)", () => {
  let container: HTMLDivElement | null = null;
  let raiz: Root | null = null;

  beforeEach(() => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    vi.clearAllMocks();
    container = document.createElement("div");
    document.body.appendChild(container);
    raiz = createRoot(container);
  });

  afterEach(async () => {
    if (raiz) {
      await act(async () => {
        raiz?.unmount();
      });
    }
    container?.remove();
    container = null;
    raiz = null;
  });

  it("exibe estado vazio inicial quando não há chamadas registradas", async () => {
    const usoVazio: ResumoUso = { total: 0, erros: 0, agentes: [], sessoes: [], destinos: [] };
    mocksApi.listarChamadas.mockResolvedValueOnce([]);
    mocksApi.resumoUso.mockResolvedValueOnce(usoVazio);

    await act(async () => {
      raiz!.render(createElement(Inspector));
    });

    expect(container?.textContent).toContain("Nenhuma chamada registrada ainda");
  });

  it("exibe estado de erro com botão Tentar de novo quando a busca falha", async () => {
    mocksApi.listarChamadas.mockRejectedValueOnce(new Error("Falha de leitura do banco"));
    mocksApi.resumoUso.mockResolvedValueOnce({
      total: 0,
      erros: 0,
      agentes: [],
      sessoes: [],
      destinos: [],
    });

    await act(async () => {
      raiz!.render(createElement(Inspector));
    });

    expect(container?.textContent).toContain("Não foi possível carregar o Inspector");
    expect(container?.textContent).toContain("Falha de leitura do banco");
    expect(container?.textContent).toContain("Tentar de novo");
  });

  it("exibe estado filtrado sem resultados com botão Limpar filtros", async () => {
    const chamadas = [criarChamada({ id: 1, destino: "servico", erro: null })];
    mocksApi.listarChamadas.mockResolvedValue(chamadas);
    mocksApi.resumoUso.mockResolvedValue({
      total: 1,
      erros: 0,
      agentes: ["Claude Code"],
      sessoes: ["a8f3c219"],
      destinos: ["servico"],
    });

    await act(async () => {
      raiz!.render(createElement(Inspector));
    });

    const botaoErro = Array.from(container!.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Erro (0)"),
    );
    expect(botaoErro).toBeDefined();

    await act(async () => {
      botaoErro!.click();
    });

    expect(container?.textContent).toContain("Nenhuma chamada corresponde aos filtros");
    expect(container?.textContent).toContain("Limpar filtros");
  });
});
