/**
 * @vitest-environment happy-dom
 */
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// Só o `invoke` do Tauri é simulado: a tela, a api.ts e a lógica rodam de verdade.
const invocar = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: invocar }));

import { TelaAprendizado } from "./TelaAprendizado";

type Chamada = [string, Record<string, unknown> | undefined];

const ENTRADA_A = "Prefere respostas em português do Brasil.";
const ENTRADA_B = "Usa o app AI Ecosystem para buscar no cofre.";

function estadoUsuario(lista: string[]) {
  const caracteres = lista.reduce((s, t) => s + t.length, 0) + Math.max(0, lista.length - 1) * 3;
  return {
    escopo: "user",
    alvo: { escopo: "usuario", relativo: "Knowledge/Memoria/USER.md", sob_demanda: false },
    existe: true,
    caracteres,
    orcamento: 200,
    percentual: Math.floor((caracteres * 100) / 200),
    entradas: lista.length,
    lista: lista.map((texto, i) => ({ indice: i + 1, caracteres: texto.length, texto })),
  };
}

const HISTORICO = [
  {
    id: "mut-1",
    momento: "2026-12-20T10:00:00Z",
    origem: "usuario",
    tipo_alvo: "memoria",
    alvo: "Knowledge/Memoria/USER.md",
    acao: "add",
    resumo: "USER.md: +1 entrada",
    rodada: "rod-1",
    hash_antes: null,
    hash_depois: "h1",
  },
  {
    id: "mut-2",
    momento: "2026-12-20T11:00:00Z",
    origem: "revisor",
    tipo_alvo: "skill",
    alvo: "Knowledge/Skills Aprendidas/deploy/SKILL.md",
    acao: "create",
    resumo: "Skill deploy criada",
    rodada: "rod-2",
    hash_antes: null,
    hash_depois: "h2",
  },
];

let lista = [ENTRADA_A, ENTRADA_B];

function aplicada() {
  const { caracteres, orcamento, percentual, entradas } = estadoUsuario(lista);
  return {
    resultado: "aplicada",
    alvo: "USER.md",
    caracteres,
    orcamento,
    percentual,
    entradas,
    aplicadas: [],
    ignoradas: [],
    segredos_redigidos: false,
    registro: "x",
  };
}

function responder(comando: string, args?: Record<string, unknown>): unknown {
  switch (comando) {
    case "aprendizado_memorias_projetos":
      return [
        {
          relativo: "Projetos/Clonador/MEMORY.md",
          projeto: "Clonador",
          caracteres: 50,
          orcamento: 1000,
          percentual: 5,
          entradas: 1,
        },
      ];
    case "aprendizado_estado_arquivo_memoria":
      return estadoUsuario(lista);
    case "aprendizado_mutar_memoria": {
      const op = (args?.operacoes as { action: string; content?: string; old_text?: string }[])[0];
      if (op.action === "add" && op.content) lista = [...lista, op.content];
      if (op.action === "remove") lista = lista.filter((t) => t !== op.old_text);
      return aplicada();
    }
    case "aprendizado_orcamentos":
      return { usuario: 200, global: 2200, projeto: 1000 };
    case "aprendizado_previa_migracao":
      return {
        pasta_perfil: "Knowledge/Sobre mim",
        fontes: [{ relativo: "Knowledge/Sobre mim/Perfil.md", entradas: 2 }],
        selecionadas: ["Trabalha com Jira e Bitbucket."],
        excedentes: ["Gosta de café."],
        recusadas: 0,
        duplicadas: 1,
        caracteres_atuais: 90,
        caracteres_finais: 120,
        orcamento: 200,
      };
    case "aprendizado_aplicar_migracao":
      return aplicada();
    case "aprendizado_situacao_ssot":
      return {
        claude: { instalado: true, ligado: false, arquivo: "settings.json" },
        codex: { instalado: false, ligado: false, arquivo: "AGENTS.md" },
      };
    case "aprendizado_definir_ssot":
      return {
        claude: "autoMemoryEnabled: false gravado (backup feito)",
        codex: "Codex não instalado",
        situacao: {
          claude: { instalado: true, ligado: true, arquivo: "settings.json" },
          codex: { instalado: false, ligado: false, arquivo: "AGENTS.md" },
        },
      };
    case "aprendizado_historico":
      return HISTORICO;
    case "aprendizado_detalhe_mutacao":
      return { entrada: HISTORICO.find((h) => h.id === args?.id), antes: "texto antigo", depois: "texto novo", binario: false, cortado: false };
    case "aprendizado_desfazer":
      return { entrada: { ...HISTORICO[0], id: "mut-3", acao: "rollback", desfaz: args?.id }, conflitos: [] };
    default:
      return null;
  }
}

async function esvaziar() {
  for (let i = 0; i < 6; i += 1) {
    await act(async () => {
      await Promise.resolve();
    });
  }
}

function botao(texto: string | RegExp): HTMLButtonElement {
  const achado = Array.from(document.body.querySelectorAll("button")).find((b) =>
    typeof texto === "string" ? b.textContent?.trim() === texto : texto.test(b.textContent ?? "") || texto.test(b.getAttribute("aria-label") ?? ""),
  );
  if (!achado) throw new Error(`botão não encontrado: ${String(texto)}`);
  return achado;
}

async function clicar(el: HTMLElement) {
  await act(async () => {
    el.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
  await esvaziar();
}

async function digitar(el: HTMLTextAreaElement | HTMLInputElement, valor: string) {
  const prototipo = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(prototipo, "value")?.set;
  await act(async () => {
    setter?.call(el, valor);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

function chamadas(comando: string): Chamada[] {
  return (invocar.mock.calls as Chamada[]).filter(([c]) => c === comando);
}

describe("TelaAprendizado (AIE-250)", () => {
  let raiz: Root | null = null;
  let conteiner: HTMLDivElement | null = null;

  beforeEach(async () => {
    lista = [ENTRADA_A, ENTRADA_B];
    invocar.mockReset();
    invocar.mockImplementation(async (comando: string, args?: Record<string, unknown>) => responder(comando, args));
    conteiner = document.createElement("div");
    document.body.appendChild(conteiner);
    raiz = createRoot(conteiner);
    await act(async () => {
      raiz!.render(<TelaAprendizado />);
    });
    await esvaziar();
  });

  afterEach(async () => {
    await act(async () => {
      raiz?.unmount();
    });
    conteiner?.remove();
    document.body.innerHTML = "";
    raiz = null;
    conteiner = null;
  });

  it("mostra as quatro abas, o USER.md com as entradas e a lista de memórias de Projeto", () => {
    const abas = Array.from(document.body.querySelectorAll('[role="tab"]')).map((a) => a.textContent?.trim());
    expect(abas).toEqual(["Memória", "Skills & Curador", "Histórico & Rollback", "Worker & Contas"]);
    expect(document.body.textContent).toContain("Knowledge/Memoria/USER.md");
    expect(document.body.textContent).toContain(ENTRADA_A);
    expect(document.body.textContent).toContain("Clonador");
    expect(chamadas("aprendizado_estado_arquivo_memoria")[0][1]).toEqual({ relativo: "Knowledge/Memoria/USER.md" });
  });

  it("atualiza a barra de uso ao vivo com o rascunho e grava a entrada nova", async () => {
    const medidor = () => document.body.querySelector('[aria-label="Uso do orçamento com o rascunho"]') as HTMLElement;
    const inicial = Number(medidor().getAttribute("aria-valuenow"));
    const campo = Array.from(document.body.querySelectorAll("textarea")).at(-1) as HTMLTextAreaElement;
    await digitar(campo, "Fato novo");
    expect(Number(medidor().getAttribute("aria-valuenow"))).toBe(inicial + "Fato novo".length + 3);

    await clicar(botao("Adicionar"));
    expect(chamadas("aprendizado_mutar_memoria")[0][1]).toEqual({
      relativo: "Knowledge/Memoria/USER.md",
      operacoes: [{ action: "add", content: "Fato novo" }],
    });
    expect(document.body.textContent).toContain("Memória curada atualizada");
  });

  it("bloqueia o rascunho que estoura o orçamento", async () => {
    const campo = Array.from(document.body.querySelectorAll("textarea")).at(-1) as HTMLTextAreaElement;
    await digitar(campo, "x".repeat(300));
    expect(document.body.textContent).toContain("acima do orçamento");
    expect(botao("Adicionar").disabled).toBe(true);
  });

  it("pede confirmação antes de remover uma entrada", async () => {
    await clicar(botao(/Remover a entrada 1/));
    expect(document.body.textContent).toContain("Remover esta entrada?");
    expect(chamadas("aprendizado_mutar_memoria")).toHaveLength(0);
    await clicar(botao("Remover"));
    expect(chamadas("aprendizado_mutar_memoria")[0][1]).toEqual({
      relativo: "Knowledge/Memoria/USER.md",
      operacoes: [{ action: "remove", old_text: ENTRADA_A }],
    });
  });

  it("mostra a prévia da migração do Sobre mim e migra só as escolhidas", async () => {
    await clicar(botao("Ver prévia da migração"));
    expect(document.body.textContent).toContain("Trabalha com Jira e Bitbucket.");
    expect(document.body.textContent).toContain("não cabe");
    expect(document.body.textContent).toContain("1 já estão no USER.md");
    await clicar(botao("Migrar selecionadas"));
    expect(chamadas("aprendizado_aplicar_migracao")[0][1]).toEqual({ selecao: ["Trabalha com Jira e Bitbucket."] });
  });

  it("liga a Fonte Única da Verdade com confirmação e mostra o backup feito", async () => {
    expect(document.body.textContent).toContain("o app faz backup de cada arquivo");
    const interruptor = document.body.querySelector('[role="switch"]') as HTMLButtonElement;
    expect(interruptor.getAttribute("aria-checked")).toBe("false");
    await clicar(interruptor);
    expect(document.body.textContent).toContain("Ligar a Fonte Única da Verdade?");
    await clicar(botao("Ligar"));
    expect(chamadas("aprendizado_definir_ssot")[0][1]).toEqual({ ligar: true });
    expect(document.body.textContent).toContain("(backup feito)");
    expect((document.body.querySelector('[role="switch"]') as HTMLElement).getAttribute("aria-checked")).toBe("true");
  });

  it("Histórico & Rollback: filtra, mostra antes e depois e desfaz com confirmação", async () => {
    await clicar(botao("Histórico & Rollback"));
    expect(document.body.textContent).toContain("Jornada dos aprendizados");
    expect(document.body.textContent).toContain("Skill deploy: create");

    const tipo = document.body.querySelector(".apr-filtros select") as HTMLSelectElement;
    await act(async () => {
      tipo.value = "skill";
      tipo.dispatchEvent(new Event("change", { bubbles: true }));
    });
    const resumos = () => Array.from(document.body.querySelectorAll(".apr-mutacao-texto")).map((e) => e.textContent);
    expect(resumos()).toEqual(["Skill deploy criada"]);
    await act(async () => {
      tipo.value = "todos";
      tipo.dispatchEvent(new Event("change", { bubbles: true }));
    });

    await clicar(document.body.querySelector(".apr-mutacao-resumo") as HTMLElement);
    expect(chamadas("aprendizado_detalhe_mutacao")[0][1]).toEqual({ id: "mut-1" });
    expect(document.body.textContent).toContain("texto antigo");
    expect(document.body.textContent).toContain("texto novo");

    await clicar(botao(/Desfazer: USER.md/));
    expect(document.body.textContent).toContain("Desfazer esta mutação?");
    expect(chamadas("aprendizado_desfazer")).toHaveLength(0);
    const confirmar = Array.from(document.body.querySelectorAll("button")).filter((b) => b.textContent?.trim() === "Desfazer").at(-1)!;
    await clicar(confirmar);
    expect(chamadas("aprendizado_desfazer")[0][1]).toEqual({ id: "mut-1" });
    expect(document.body.textContent).toContain("Desfeito: USER.md: +1 entrada");
  });
});
