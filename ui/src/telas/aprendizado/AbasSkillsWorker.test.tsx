/**
 * @vitest-environment happy-dom
 */
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// Só o `invoke` do Tauri é simulado: as abas, a api.ts e a lógica rodam de verdade.
const invocar = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: invocar }));

import { TelaAprendizado } from "./TelaAprendizado";

type Chamada = [string, Record<string, unknown> | undefined];

function tel(parcial: Record<string, unknown> = {}) {
  return {
    use_count: 3,
    view_count: 1,
    patch_count: 0,
    last_activity_at: "2026-12-20T10:00:00Z",
    created_by: "revisor",
    created_at: "2026-12-01T10:00:00Z",
    state: "ativa",
    pinned: false,
    locked: false,
    provenance: "agent",
    ...parcial,
  };
}

function skill(nome: string, parcial: Record<string, unknown> = {}, telemetria: Record<string, unknown> = {}) {
  return {
    name: nome,
    folder: nome,
    scope: "global",
    provenance: "agent",
    curated: true,
    archived: false,
    manual: false,
    description: `Descrição de ${nome}`,
    path: `C:/Cofre/Knowledge/Skills Aprendidas/${nome}`,
    files: 1,
    telemetry: tel(telemetria),
    mirrors: [],
    warnings: [],
    ...parcial,
  };
}

const SKILLS = [
  skill("deploy"),
  skill("git-velho", {}, { state: "obsoleta" }),
  skill("do-learn", { provenance: "learn", curated: false }, { provenance: "learn" }),
  skill("antiga", { archived: true, folder: "antiga" }, { state: "arquivada", absorbed_into: "deploy" }),
  skill("minha-manual", { manual: true, provenance: "manual", curated: false, origin_agent: "claude" }, { provenance: null, use_count: 0 }),
];

const PLANO = {
  id: "plano-1",
  criado_em: "2026-12-21T10:00:00Z",
  scope: "global",
  conta: "principal",
  tentativas: [{ conta: "principal", resultado: "ok" }],
  candidatas: 2,
  grupos: [
    {
      guarda_chuva: "git-geral",
      descricao: "Fluxos de git do dia a dia",
      conteudo: "# Git",
      existente: false,
      absorvidas: [
        { name: "deploy", absorbed_into: "git-geral", hash: "h1" },
        { name: "git-velho", absorbed_into: "git-geral", hash: "h2" },
      ],
      copias: [{ absorvida: "deploy", origem: "SKILL.md", destino: "references/deploy.md" }],
      motivo: "mesmo assunto",
      avisos: [],
    },
  ],
  recusadas: [{ item: "arquivar solta", motivo: "arquivar exige `absorbed_into`" }],
  resumo: "um grupo",
};

const CONFIG_REVISOR = {
  ligado: false,
  janela_ociosidade_seg: 600,
  teto_espera_seg: 3600,
  limiar_turnos: 10,
  limiar_ferramentas: 20,
  minimo_turnos_fim_sessao: 3,
  intervalo_seg: 60,
  timeout_cli_seg: 300,
  contas: [
    { id: "claude-ativa", cli: "claude", rotulo: "Claude principal", ativa: true },
    { id: "claude-2", cli: "claude", rotulo: "Claude reserva", apelido: "CLAUDE_CODE_TOKEN_RESERVA", ativa: true },
    { id: "antigravity-ativa", cli: "antigravity", rotulo: "Antigravity", ativa: true },
  ],
};

let pausadoAte: string | undefined;

function responder(comando: string, args?: Record<string, unknown>): unknown {
  switch (comando) {
    case "aprendizado_estado_skills":
      return SKILLS;
    case "aprendizado_estado_curador":
      return {
        config: {
          automatico: true,
          dias_obsoleta: 14,
          dias_arquivar: 30,
          carencia_dias: 14,
          intervalo_dias: 7,
          adiamento_inicial_dias: 7,
          ociosidade_min: 30,
        },
        ultima_fase1_em: "2026-12-14T10:00:00Z",
        proxima_fase1_em: "2026-12-21T10:00:00Z",
        rodando_fase2: false,
        segundo_plano: true,
      };
    case "aprendizado_marcar_skill":
      return tel({ pinned: args?.fixada === true, locked: args?.travada === true });
    case "aprendizado_adotar_skill":
      return { ok: true, action: "adopt", skill: args?.nome, scope: "global", mutations: ["m1"] };
    case "aprendizado_arquivar_skill":
      return { ok: true, action: "archive", skill: args?.nome, scope: "global", mutations: ["m2"] };
    case "aprendizado_restaurar_skill":
      return { ok: true, action: "restore", skill: "antiga", scope: "global", mutations: ["m3"] };
    case "aprendizado_curador_fase1":
      return {
        rodada: "r1",
        momento: "2026-12-21T10:00:00Z",
        aplicado: args?.aplicar === true,
        automatico: false,
        analisadas: 3,
        transicoes: [{ skill: "git-velho", scope: "global", de: "obsoleta", para: "arquivada", dias_sem_atividade: 31 }],
        puladas: [],
      };
    case "aprendizado_curador_previa":
      return PLANO;
    case "aprendizado_curador_aplicar":
      return { plano: args?.plano, rodada: "r2", aplicados: ["git-geral"], mutacoes: ["a", "b"], recusadas: [] };
    case "aprendizado_config_revisor":
      return CONFIG_REVISOR;
    case "aprendizado_definir_config_revisor":
      return args?.config;
    case "aprendizado_estado_revisor":
      return {
        ligado: false,
        rodando: false,
        segundo_plano: true,
        pausado_ate: pausadoAte,
        fila: [
          {
            agente: "claude",
            sessao: "sessao-123",
            cwd: null,
            transcript_path: null,
            primeiro_em: "2026-12-21T09:00:00Z",
            ultimo_em: "2026-12-21T09:30:00Z",
            turnos: 12,
            ferramentas: 4,
            fim_sessao: true,
            manual: false,
          },
        ],
        pendentes: [],
        contas: CONFIG_REVISOR.contas,
      };
    case "aprendizado_contas_disponiveis":
      return {
        claude_instalado: true,
        antigravity_instalado: true,
        antigravity_perfis: false,
        cofre_travado: false,
        tokens_claude: ["CLAUDE_CODE_TOKEN_RESERVA", "CLAUDE_CODE_TOKEN_TRABALHO"],
      };
    case "aprendizado_testar_conta": {
      const conta = args?.conta as { id: string };
      return conta.id === "claude-2"
        ? { conta: conta.id, ok: false, resultado: "cota", detalhe: "limite atingido", duracao_ms: 1200 }
        : { conta: conta.id, ok: true, resultado: "ok", duracao_ms: 800 };
    }
    // A aba Memória abre primeiro: respostas mínimas.
    case "aprendizado_memorias_projetos":
      return [];
    case "aprendizado_estado_arquivo_memoria":
      return {
        escopo: "user",
        alvo: { escopo: "usuario", relativo: "Knowledge/Memoria/USER.md", sob_demanda: false },
        existe: true,
        caracteres: 0,
        orcamento: 200,
        percentual: 0,
        entradas: 0,
        lista: [],
      };
    case "aprendizado_orcamentos":
      return { usuario: 200, global: 2200, projeto: 1000 };
    case "aprendizado_situacao_ssot":
      return {
        claude: { instalado: false, ligado: false, arquivo: "settings.json" },
        codex: { instalado: false, ligado: false, arquivo: "AGENTS.md" },
      };
    case "aprendizado_revisar_agora":
      return { itens: 1, descartados: 0, esperando: 0, rodadas: [{ aplicadas: ["x", "y"] }] };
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
    typeof texto === "string"
      ? b.textContent?.trim() === texto || b.getAttribute("aria-label") === texto
      : texto.test(b.textContent ?? "") || texto.test(b.getAttribute("aria-label") ?? ""),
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

async function escolher(el: HTMLSelectElement, valor: string) {
  await act(async () => {
    el.value = valor;
    el.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

function chamadas(comando: string): Chamada[] {
  return (invocar.mock.calls as Chamada[]).filter(([c]) => c === comando);
}

function linhasSkills(): string[] {
  return Array.from(document.body.querySelectorAll("tr[data-skill]")).map((tr) => tr.getAttribute("data-skill") ?? "");
}

function seletor(rotulo: string): HTMLSelectElement {
  const label = Array.from(document.body.querySelectorAll("label")).find((l) => l.querySelector(".rotulo")?.textContent === rotulo);
  return label?.querySelector("select") as HTMLSelectElement;
}

describe("TelaAprendizado (AIE-252): Skills & Curador e Worker & Contas", () => {
  let raiz: Root | null = null;
  let conteiner: HTMLDivElement | null = null;

  beforeEach(async () => {
    pausadoAte = undefined;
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

  describe("Skills & Curador", () => {
    beforeEach(async () => {
      await clicar(botao("Skills & Curador"));
    });

    it("lista globais, arquivadas e manuais com proveniência e estado, e filtra", async () => {
      expect(chamadas("aprendizado_estado_skills")[0][1]).toEqual({ repo: null, arquivadas: true, manuais: true });
      expect(linhasSkills()).toEqual(["deploy", "do-learn", "git-velho", "minha-manual", "antiga"]);
      const texto = document.body.textContent ?? "";
      expect(texto).toContain("Obsoleta");
      expect(texto).toContain("Arquivada");
      expect(texto).toContain("/learn");
      expect(texto).toContain("Manual");
      expect(texto).toContain("em deploy");

      await escolher(seletor("Proveniência"), "learn");
      expect(linhasSkills()).toEqual(["do-learn"]);
      await escolher(seletor("Proveniência"), "todas");
      await escolher(seletor("Estado"), "arquivada");
      expect(linhasSkills()).toEqual(["antiga"]);
      await escolher(seletor("Estado"), "todos");
      await escolher(seletor("Escopo"), "repo");
      expect(document.body.textContent).toContain("Nenhuma skill com esse filtro.");
    });

    it("fixa, trava, adota, restaura e arquiva (com confirmação)", async () => {
      await clicar(botao("Fixar deploy"));
      expect(chamadas("aprendizado_marcar_skill")[0][1]).toEqual({ nome: "deploy", repo: null, fixada: true, travada: null });
      await clicar(botao("Travar deploy"));
      expect(chamadas("aprendizado_marcar_skill")[1][1]).toEqual({ nome: "deploy", repo: null, fixada: null, travada: true });
      await clicar(botao("Adotar minha-manual"));
      expect(chamadas("aprendizado_adotar_skill")[0][1]).toEqual({ nome: "minha-manual", repo: null });
      await clicar(botao("Adotar do-learn"));
      expect(chamadas("aprendizado_adotar_skill")[1][1]).toEqual({ nome: "do-learn", repo: null });
      await clicar(botao("Restaurar antiga"));
      expect(chamadas("aprendizado_restaurar_skill")[0][1]).toEqual({ pasta: "antiga", repo: null });

      await clicar(botao("Arquivar deploy"));
      expect(document.body.textContent).toContain("Arquivar esta skill?");
      expect(chamadas("aprendizado_arquivar_skill")).toHaveLength(0);
      await clicar(botao("Arquivar"));
      expect(chamadas("aprendizado_arquivar_skill")[0][1]).toEqual({ nome: "deploy", repo: null });
      expect(document.body.textContent).toContain("arquivada em .archive/");
    });

    it("carrega as skills de um Repositório", async () => {
      const campo = document.body.querySelector('input[placeholder="Caminho absoluto do Repositório"]') as HTMLInputElement;
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
      await act(async () => {
        setter?.call(campo, "C:/repos/app");
        campo.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await clicar(botao("Carregar"));
      expect(chamadas("aprendizado_estado_skills").at(-1)![1]).toEqual({ repo: "C:/repos/app", arquivadas: true, manuais: true });
    });

    it("Consolidar mostra a prévia (dry-run) e só aplica depois da confirmação", async () => {
      await clicar(botao("Consolidar"));
      expect(chamadas("aprendizado_curador_previa")[0][1]).toEqual({ repo: null });
      const texto = document.body.textContent ?? "";
      expect(texto).toContain("git-geral");
      expect(texto).toContain("Absorve: deploy, git-velho");
      expect(texto).toContain("1 item(ns) recusado(s)");
      expect(chamadas("aprendizado_curador_aplicar")).toHaveLength(0);

      await clicar(botao("Aplicar a consolidação"));
      expect(document.body.textContent).toContain("Aplicar a consolidação?");
      await clicar(botao("Aplicar"));
      expect(chamadas("aprendizado_curador_aplicar")[0][1]).toEqual({ plano: "plano-1" });
      expect(document.body.textContent).toContain("Consolidação aplicada: git-geral");
    });

    it("prévia e poda da Fase 1 do Curador", async () => {
      await clicar(botao("Prévia da poda"));
      expect(chamadas("aprendizado_curador_fase1")[0][1]).toEqual({ aplicar: false, repo: null });
      expect(document.body.textContent).toContain("Prévia (nada mudou)");
      expect(document.body.textContent).toContain("Obsoleta para Arquivada");
      await clicar(botao("Podar agora"));
      await clicar(botao("Podar"));
      expect(chamadas("aprendizado_curador_fase1")[1][1]).toEqual({ aplicar: true, repo: null });
      expect(document.body.textContent).toContain("Poda aplicada: 1 skill(s)");
    });
  });

  describe("Worker & Contas", () => {
    beforeEach(async () => {
      await clicar(botao("Worker & Contas"));
    });

    function ordem(): string[] {
      return Array.from(document.body.querySelectorAll("li[data-conta]")).map((li) => li.getAttribute("data-conta") ?? "");
    }

    it("mostra a fila só com apelidos e reordena ao salvar", async () => {
      expect(ordem()).toEqual(["claude-ativa", "claude-2", "antigravity-ativa"]);
      const opcoes = Array.from(document.body.querySelectorAll("li[data-conta] option")).map((o) => o.textContent);
      expect(opcoes).toContain("CLAUDE_CODE_TOKEN_TRABALHO");
      expect(botao("Subir Claude principal").disabled).toBe(true);

      await clicar(botao("Descer Claude principal"));
      expect(ordem()).toEqual(["claude-2", "claude-ativa", "antigravity-ativa"]);
      await clicar(botao("Conta do Claude Code"));
      expect(ordem()).toHaveLength(4);
      expect(botao("Conta do Antigravity").disabled).toBe(true);
      const ativa = document.body.querySelector('li[data-conta="antigravity-ativa"] input[type="checkbox"]') as HTMLInputElement;
      await clicar(ativa);

      await clicar(botao("Salvar"));
      const gravada = chamadas("aprendizado_definir_config_revisor")[0][1]!.config as { contas: { id: string; ativa: boolean }[] };
      expect(gravada.contas.map((c) => c.id)).toEqual(["claude-2", "claude-ativa", "antigravity-ativa", "claude-3"]);
      expect(gravada.contas.find((c) => c.id === "antigravity-ativa")!.ativa).toBe(false);
    });

    it("testa uma conta e mostra o resultado sem token", async () => {
      await clicar(botao("Testar Claude principal"));
      expect(chamadas("aprendizado_testar_conta")[0][1]).toEqual({ conta: CONFIG_REVISOR.contas[0] });
      expect(document.body.textContent).toContain("Conta respondeu em 0.8 s");
      await clicar(botao("Testar Claude reserva"));
      expect(document.body.textContent).toContain("Limite de uso da conta em 1.2 s: limite atingido");
    });

    it("ajusta limiares e janela de ociosidade", async () => {
      const campos = Array.from(document.body.querySelectorAll('.apr-limiares input[type="number"]')) as HTMLInputElement[];
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
      await act(async () => {
        setter?.call(campos[2], "15");
        campos[2].dispatchEvent(new Event("input", { bubbles: true }));
      });
      await clicar(document.body.querySelector('[role="switch"]') as HTMLElement);
      await clicar(botao("Salvar"));
      const gravada = chamadas("aprendizado_definir_config_revisor")[0][1]!.config as { janela_ociosidade_seg: number; ligado: boolean };
      expect(gravada.janela_ociosidade_seg).toBe(900);
      expect(gravada.ligado).toBe(true);
    });

    it("mostra o spool e dispara a revisão manual", async () => {
      expect(document.body.textContent).toContain("sessao-123");
      expect(document.body.textContent).toContain("12 turno(s) · 4 ferramenta(s) · sessão encerrada");
      await clicar(botao("Revisar agora"));
      expect(chamadas("aprendizado_revisar_agora")).toHaveLength(1);
      expect(document.body.textContent).toContain("Revisão feita: 1 rodada(s), 2 mudança(s) aplicada(s).");
    });
  });
});

describe("Worker & Contas: pausa", () => {
  it("avisa quando a fila está pausada", async () => {
    pausadoAte = new Date(Date.now() + 10 * 60 * 1000).toISOString();
    invocar.mockReset();
    invocar.mockImplementation(async (comando: string, args?: Record<string, unknown>) => responder(comando, args));
    const conteiner = document.createElement("div");
    document.body.appendChild(conteiner);
    const raiz = createRoot(conteiner);
    await act(async () => {
      raiz.render(<TelaAprendizado />);
    });
    await esvaziar();
    await clicar(botao("Worker & Contas"));
    expect(document.body.textContent).toContain("Pausado até");
    await act(async () => {
      raiz.unmount();
    });
    conteiner.remove();
  });
});
