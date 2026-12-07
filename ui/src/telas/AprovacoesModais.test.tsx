/**
 * @vitest-environment happy-dom
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PedidoAprovacao, PedidoSegredo } from "../api";

const mocks = vi.hoisted(() => ({
  aprovacoesPendentes: vi.fn(),
  aprovacoesDecididas: vi.fn(),
  decidirAprovacao: vi.fn(),
  listarDependencias: vi.fn(),
  instalarDependencia: vi.fn(),
  pedidosSegredoPendentes: vi.fn(),
  responderPedidoSegredo: vi.fn(),
  propostasListar: vi.fn(),
}));

vi.mock("../api", () => ({
  EVENTO_APROVACAO: "aprovacao-pendente",
  EVENTO_PROGRESSO_DEPENDENCIA: "progresso-dependencia",
  EVENTO_SEGREDO_PEDIDO: "segredo-pedido",
  aprovacoesPendentes: mocks.aprovacoesPendentes,
  aprovacoesDecididas: mocks.aprovacoesDecididas,
  decidirAprovacao: mocks.decidirAprovacao,
  listarDependencias: mocks.listarDependencias,
  instalarDependencia: mocks.instalarDependencia,
  pedidosSegredoPendentes: mocks.pedidosSegredoPendentes,
  responderPedidoSegredo: mocks.responderPedidoSegredo,
  mensagemDeErro: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

vi.mock("../estado/armazem", () => ({
  useEventoTauri: vi.fn(),
}));

vi.mock("../editor/apiNotas", () => ({
  propostasListar: mocks.propostasListar,
}));

vi.mock("./configuracoes/atualizacaoOficial", () => ({
  EVENTO_ATUALIZACOES_MUDARAM: "atualizacoes-mudaram",
  obterEstadoAtualizacoesOficiais: () => ({ app: null, modulos: [] }),
  baixarEInstalarAtualizacaoApp: vi.fn(),
  atualizarModuloOpcional: vi.fn(),
  formatarMegabytes: (n: number) => `${n} MB`,
}));

import { ModalAprovacao } from "./ModalAprovacao";
import { ModalPedidoSegredo } from "./ModalPedidoSegredo";
import { TelaAprovacoes } from "./TelaAprovacoes";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

async function esvaziarPromessas() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
  });
}

function criarPedidoExterno(): PedidoAprovacao {
  return {
    id: "ped-externo-1",
    agente: "Claude Code",
    tool: "http_request",
    projeto: "clonador",
    sessao: "sessao-abc-123456",
    resumo_args: JSON.stringify({
      method: "POST",
      url: "https://api.bitbucket.org/2.0/repositories/csp/app/pullrequests",
    }),
    criado_em: new Date().toISOString(),
  };
}

function criarPedidoSegredo(): PedidoSegredo {
  return {
    id: "seg-1",
    agente: "Claude Code",
    nome_sugerido: "BITBUCKET_TOKEN",
    tipo_sugerido: "bearer",
    descricao: "Token de acesso ao Bitbucket",
    dominios_sugeridos: ["api.bitbucket.org"],
    criado_em: new Date().toISOString(),
  };
}

describe("Aprovações e Modais Globais (A1 e A7)", () => {
  let raiz: Root | null = null;
  let conteiner: HTMLDivElement | null = null;

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.aprovacoesPendentes.mockResolvedValue([criarPedidoExterno()]);
    mocks.aprovacoesDecididas.mockResolvedValue([]);
    mocks.decidirAprovacao.mockResolvedValue(true);
    mocks.listarDependencias.mockResolvedValue([]);
    mocks.propostasListar.mockResolvedValue([]);
    mocks.pedidosSegredoPendentes.mockResolvedValue([]);
    mocks.responderPedidoSegredo.mockResolvedValue(undefined);

    conteiner = document.createElement("div");
    document.body.appendChild(conteiner);
    raiz = createRoot(conteiner);
  });

  afterEach(async () => {
    if (raiz) {
      await act(async () => {
        raiz?.unmount();
      });
    }
    conteiner?.remove();
    raiz = null;
    conteiner = null;
  });

  it("A1: TelaAprovacoes não renderiza botão 'Aprovar sempre para este host' em chamada externa", async () => {
    await act(async () => {
      raiz!.render(<TelaAprovacoes />);
    });
    await esvaziarPromessas();

    const botoes = Array.from(conteiner!.querySelectorAll("button")).map((b) => b.textContent?.trim() ?? "");
    expect(botoes.some((t) => /aprovar sempre para este host/i.test(t))).toBe(false);
    expect(botoes.some((t) => t === "Recusar")).toBe(true);
    expect(botoes.some((t) => t === "Aprovar")).toBe(true);
  });

  it("A1: ModalAprovacao não renderiza botão 'Aprovar sempre para este host' em chamada externa", async () => {
    await act(async () => {
      raiz!.render(<ModalAprovacao />);
    });
    await esvaziarPromessas();

    const botoes = Array.from(conteiner!.querySelectorAll("button")).map((b) => b.textContent?.trim() ?? "");
    expect(botoes.some((t) => /aprovar sempre para este host/i.test(t))).toBe(false);
    expect(botoes.some((t) => t === "Recusar")).toBe(true);
    expect(botoes.some((t) => t === "Aprovar")).toBe(true);
  });

  it("A7: pressionar Esc em ModalPedidoSegredo durante o envio não dispara cancelamento concorrente", async () => {
    mocks.pedidosSegredoPendentes.mockResolvedValue([criarPedidoSegredo()]);
    let resolverEnvio: (() => void) | null = null;
    mocks.responderPedidoSegredo.mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          resolverEnvio = resolve;
        }),
    );

    await act(async () => {
      raiz!.render(<ModalPedidoSegredo />);
    });
    await esvaziarPromessas();

    const campoValor = conteiner!.querySelector<HTMLInputElement>('input[type="password"]');
    expect(campoValor).not.toBeNull();

    // Preenche o valor do segredo via setter nativo para acionar o onChange do React.
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
    await act(async () => {
      setter?.call(campoValor, "valor-ficticio-para-teste");
      campoValor!.dispatchEvent(new Event("input", { bubbles: true }));
    });

    const formulario = conteiner!.querySelector("form");
    expect(formulario).not.toBeNull();

    await act(async () => {
      formulario!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    // Submit iniciou: responderPedidoSegredo foi chamado 1 vez com o objeto do segredo (não null).
    expect(mocks.responderPedidoSegredo).toHaveBeenCalledTimes(1);
    expect(mocks.responderPedidoSegredo.mock.calls[0]?.[1]).not.toBeNull();

    // Enquanto enviando === true, pressionar Esc não pode chamar responderPedidoSegredo(id, null).
    await act(async () => {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });

    expect(mocks.responderPedidoSegredo).toHaveBeenCalledTimes(1);

    // Conclui o envio para limpar o estado do teste.
    await act(async () => {
      resolverEnvio?.();
      await Promise.resolve();
    });
  });
});
