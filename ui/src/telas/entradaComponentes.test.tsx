/**
 * @vitest-environment happy-dom
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocksApi = vi.hoisted(() => ({
  apontarAgente: vi.fn(),
  configurar: vi.fn(),
  destravar: vi.fn(),
  destravarSegredos: vi.fn(),
  escolherPasta: vi.fn(),
  inspecionarPasta: vi.fn(),
  instalarHook: vi.fn(),
  lerEstado: vi.fn(),
  listarAgentes: vi.fn(),
  recuperarSenha: vi.fn(),
  salvarCodigoRecuperacao: vi.fn(),
  lerCodigoPendente: vi.fn(),
  confirmarCodigoPendente: vi.fn(),
}));

vi.mock("../api", () => ({
  apontarAgente: mocksApi.apontarAgente,
  configurar: mocksApi.configurar,
  destravar: mocksApi.destravar,
  destravarSegredos: mocksApi.destravarSegredos,
  escolherPasta: mocksApi.escolherPasta,
  inspecionarPasta: mocksApi.inspecionarPasta,
  instalarHook: mocksApi.instalarHook,
  lerEstado: mocksApi.lerEstado,
  listarAgentes: mocksApi.listarAgentes,
  recuperarSenha: mocksApi.recuperarSenha,
  salvarCodigoRecuperacao: mocksApi.salvarCodigoRecuperacao,
  mensagemDeErro: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

vi.mock("../componentes/codigoPendente", () => ({
  lerCodigoPendente: mocksApi.lerCodigoPendente,
  confirmarCodigoPendente: mocksApi.confirmarCodigoPendente,
}));

import { IndicadorForcaSenha } from "../componentes/IndicadorForcaSenha";
import { ModalDestravarSegredos } from "../componentes/ModalDestravarSegredos";
import { ConfiguracaoInicial } from "./ConfiguracaoInicial";
import { Destravar } from "./Destravar";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function definirValorCampo(input: HTMLInputElement, valor: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  setter?.call(input, valor);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

async function esvaziarPromessas() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("componentes de entrada e recuperação", () => {
  let raiz: Root | null = null;
  let conteiner: HTMLDivElement | null = null;

  beforeEach(() => {
    vi.clearAllMocks();
    mocksApi.listarAgentes.mockResolvedValue([]);
    mocksApi.lerEstado.mockResolvedValue({
      configurado: true,
      destravado: false,
      segredos_destravados: false,
      codigo_pendente: false,
      porta: 28457,
      pasta_cofre: "C:\\Teste\\Cofre",
    });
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

  it("A6 (ModalDestravarSegredos): sai do modo recuperação e informa quando recuperarSenha funciona mas destravarSegredos falha", async () => {
    const aoDestravar = vi.fn();
    const aoFechar = vi.fn();
    mocksApi.recuperarSenha.mockResolvedValueOnce(2);
    mocksApi.destravarSegredos.mockRejectedValueOnce(new Error("Falha ao liberar segredos"));

    await act(async () => {
      raiz!.render(<ModalDestravarSegredos aoDestravar={aoDestravar} aoFechar={aoFechar} />);
    });

    const botaoEsqueci = Array.from(conteiner!.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Esqueci a senha"),
    );
    expect(botaoEsqueci).toBeDefined();

    await act(async () => {
      botaoEsqueci!.click();
    });

    const inputCodigo = conteiner!.querySelector<HTMLInputElement>("#modal-codigo-recuperacao")!;
    const inputNova = conteiner!.querySelector<HTMLInputElement>("#modal-nova-senha")!;
    const inputConfirmacao = conteiner!.querySelector<HTMLInputElement>("#modal-confirmacao-senha")!;
    const form = conteiner!.querySelector("form")!;

    await act(async () => {
      definirValorCampo(inputCodigo, "  AAAA-BBBB-CCCC  ");
      definirValorCampo(inputNova, "NovaSenhaForte1!");
      definirValorCampo(inputConfirmacao, "NovaSenhaForte1!");
    });

    await act(async () => {
      form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });
    await esvaziarPromessas();

    expect(mocksApi.recuperarSenha).toHaveBeenCalledWith("AAAA-BBBB-CCCC", "NovaSenhaForte1!");
    expect(mocksApi.destravarSegredos).toHaveBeenCalledWith("NovaSenhaForte1!");
    expect(aoDestravar).not.toHaveBeenCalled();
    expect(aoFechar).not.toHaveBeenCalled();

    // Deve ter saído da tela de recuperação para a tela de senha, sem prender o usuário.
    expect(conteiner!.querySelector("#modal-senha-segredos")).not.toBeNull();
    expect(conteiner!.querySelector("#modal-codigo-recuperacao")).toBeNull();
    const alerta = conteiner!.querySelector('[role="alert"]');
    expect(alerta?.textContent).toContain("A senha já foi redefinida");
    expect(alerta?.textContent).toContain("Falha ao liberar segredos");
    expect(alerta?.textContent).toContain("2 tokens antigos foram descartados");
  });

  it("A6 (ModalDestravarSegredos): quando recuperarSenha retorna 0 descartados e destravarSegredos falha, transita para senha sem mencionar tokens descartados", async () => {
    const aoDestravar = vi.fn();
    const aoFechar = vi.fn();
    mocksApi.recuperarSenha.mockResolvedValueOnce(0);
    mocksApi.destravarSegredos.mockRejectedValueOnce(new Error("Sessão expirada"));

    await act(async () => {
      raiz!.render(<ModalDestravarSegredos aoDestravar={aoDestravar} aoFechar={aoFechar} />);
    });

    const botaoEsqueci = Array.from(conteiner!.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Esqueci a senha"),
    )!;
    await act(async () => {
      botaoEsqueci.click();
    });

    await act(async () => {
      definirValorCampo(conteiner!.querySelector<HTMLInputElement>("#modal-codigo-recuperacao")!, "AAAA-BBBB");
      definirValorCampo(conteiner!.querySelector<HTMLInputElement>("#modal-nova-senha")!, "NovaSenhaForte1!");
      definirValorCampo(conteiner!.querySelector<HTMLInputElement>("#modal-confirmacao-senha")!, "NovaSenhaForte1!");
    });
    await act(async () => {
      conteiner!.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });
    await esvaziarPromessas();

    expect(conteiner!.querySelector("#modal-senha-segredos")).not.toBeNull();
    const alerta = conteiner!.querySelector('[role="alert"]');
    expect(alerta?.textContent).toContain("A senha já foi redefinida");
    expect(alerta?.textContent).toContain("Sessão expirada");
    expect(alerta?.textContent).not.toContain("descartado");
    expect(aoDestravar).not.toHaveBeenCalled();
    expect(aoFechar).not.toHaveBeenCalled();
  });

  it("A6 (ConfiguracaoInicial): avança para o passo 4 mesmo se lerCodigoPendente rejeitar após configurar", async () => {
    const aoConcluir = vi.fn();
    mocksApi.escolherPasta.mockResolvedValueOnce("C:\\Teste\\Cofre");
    mocksApi.inspecionarPasta.mockResolvedValueOnce({ existe: true, tem_obsidian: true });
    mocksApi.configurar.mockResolvedValueOnce({
      configurado: true,
      destravado: true,
      segredos_destravados: true,
      codigo_pendente: true,
      porta: 28457,
      pasta_cofre: "C:\\Teste\\Cofre",
    });
    mocksApi.lerCodigoPendente.mockRejectedValueOnce(new Error("Falha ao ler código"));

    await act(async () => {
      raiz!.render(<ConfiguracaoInicial aoConcluir={aoConcluir} />);
    });
    await esvaziarPromessas();

    // Passo 1: escolher pasta e avançar
    const botaoPasta = Array.from(conteiner!.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Escolher pasta"),
    )!;
    await act(async () => {
      botaoPasta.click();
    });
    await esvaziarPromessas();

    await act(async () => {
      conteiner!.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    // Passo 2: informar senha e avançar
    const inputSenha = conteiner!.querySelector<HTMLInputElement>("#senha")!;
    const inputConf = conteiner!.querySelector<HTMLInputElement>("#confirmacao")!;
    await act(async () => {
      definirValorCampo(inputSenha, "SenhaSegura123!");
      definirValorCampo(inputConf, "SenhaSegura123!");
    });
    await act(async () => {
      conteiner!.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });

    // Passo 3: confirmar criação do cofre
    expect(conteiner!.querySelector("h1")?.textContent).toBe("Agentes de IA e porta");
    await act(async () => {
      conteiner!.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });
    await esvaziarPromessas();

    expect(mocksApi.configurar).toHaveBeenCalledWith("C:\\Teste\\Cofre", 28457, "SenhaSegura123!");
    expect(mocksApi.lerCodigoPendente).toHaveBeenCalledTimes(1);

    // Deve estar no passo 4 com aviso claro e opção de tentar novamente.
    expect(conteiner!.querySelector("h1")?.textContent).toBe("Guarde o código de recuperação");
    const alerta = conteiner!.querySelector('[role="alert"]');
    expect(alerta?.textContent).toContain("O cofre foi criado");
    expect(alerta?.textContent).toContain("Falha ao ler código");

    const botaoTentarNovamente = Array.from(conteiner!.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Tentar novamente"),
    );
    expect(botaoTentarNovamente).toBeDefined();

    mocksApi.lerCodigoPendente.mockResolvedValueOnce("ABCD-1234-EFGH-5678");
    await act(async () => {
      botaoTentarNovamente!.click();
    });
    await esvaziarPromessas();

    expect(conteiner!.querySelector(".codigo-recuperacao-valor")?.textContent).toBe("ABCD-1234-EFGH-5678");
    expect(conteiner!.querySelector('[role="alert"]')).toBeNull();
  });

  it("A13 (ModalDestravarSegredos): mantém consistência entre disabled do botão e guarda do submit para entradas vazias e só de espaços", async () => {
    const aoDestravar = vi.fn();
    const aoFechar = vi.fn();
    mocksApi.destravarSegredos.mockRejectedValue(new Error("Senha incorreta."));

    await act(async () => {
      raiz!.render(<ModalDestravarSegredos aoDestravar={aoDestravar} aoFechar={aoFechar} />);
    });

    const inputSenha = conteiner!.querySelector<HTMLInputElement>("#modal-senha-segredos")!;
    const form = conteiner!.querySelector("form")!;
    const botaoSubmit = conteiner!.querySelector<HTMLButtonElement>('button[type="submit"]')!;

    // Vazio: botão desabilitado e submit ignorado.
    expect(botaoSubmit.disabled).toBe(true);
    await act(async () => {
      form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });
    expect(mocksApi.destravarSegredos).not.toHaveBeenCalled();

    // Só espaços: botão habilitado e submit chama destravarSegredos (não ignora silenciosamente).
    await act(async () => {
      definirValorCampo(inputSenha, "   ");
    });
    expect(botaoSubmit.disabled).toBe(false);

    await act(async () => {
      form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    });
    await esvaziarPromessas();

    expect(mocksApi.destravarSegredos).toHaveBeenCalledTimes(1);
    expect(mocksApi.destravarSegredos).toHaveBeenCalledWith("   ");
    expect(conteiner!.querySelector('[role="alert"]')?.textContent).toContain("Senha incorreta.");
  });

  it("A14: IndicadorForcaSenha renderiza nível, escala e id de dica, e integra em Destravar", async () => {
    await act(async () => {
      raiz!.render(<IndicadorForcaSenha senha="Abcdefg1" idTexto="dica-teste" />);
    });

    const bloco = conteiner!.querySelector(".forca-senha");
    expect(bloco?.getAttribute("data-nivel")).toBe("boa");
    const barra = conteiner!.querySelector<HTMLElement>(".forca-senha-preenchimento");
    expect(barra?.style.getPropertyValue("--forca-escala")).toBe("0.78");
    const texto = conteiner!.querySelector("#dica-teste");
    expect(texto?.textContent).toBe("Senha boa.");

    await act(async () => {
      raiz!.render(<Destravar aoDestravar={vi.fn()} pastaCofre="C:\\Teste\\Cofre" />);
    });
    await esvaziarPromessas();

    const botaoEsqueci = Array.from(conteiner!.querySelectorAll("button")).find((b) =>
      b.textContent?.includes("Esqueci a senha"),
    )!;
    await act(async () => {
      botaoEsqueci.click();
    });

    const inputNova = conteiner!.querySelector<HTMLInputElement>("#nova-senha")!;
    await act(async () => {
      definirValorCampo(inputNova, "MinhaSenha!2026#Forte");
    });

    expect(conteiner!.querySelector(".forca-senha")?.getAttribute("data-nivel")).toBe("forte");
    expect(conteiner!.querySelector("#dica-nova-senha")?.textContent).toBe("Senha forte.");
  });
});
