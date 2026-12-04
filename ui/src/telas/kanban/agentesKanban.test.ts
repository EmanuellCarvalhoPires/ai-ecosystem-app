import { describe, expect, it } from "vitest";
import {
  ESFORCOS_AGENTE,
  ESFORCO_AGENTE_PADRAO,
  MODELOS_AGENTE,
  LIMITE_PROMPT_AGENTE,
  MODELO_AGENTE_PADRAO,
  PROMPTS_PADRAO,
  PROVEDORES_AGENTES,
  VARIAVEIS_PROMPT,
  formatarPromptComConfiguracao,
  montarAvisoDisparoAgente,
  montarPromptBoard,
  montarPromptColuna,
  montarPromptTicket,
  montarUriAgente,
  renderizarPrompt,
  rotuloModeloAgente,
  validarModeloPrompt,
  valoresDeExemplo,
  variaveisDesconhecidas,
} from "./agentesKanban";

describe("agentesKanban", () => {
  it("monta prompts dedicados para ticket, coluna e board com tool MCP", () => {
    const promptTicketComChave = montarPromptTicket({
      chave: "PRJ-12",
      titulo: "Ajustar integração",
      caminhoTicket: "Quadros/Cards/PRJ-12.md",
    });
    expect(promptTicketComChave).toBe(
      "Execute a demanda desse ticket PRJ-12 (Quadros/Cards/PRJ-12.md) seguindo a skill trabalhar-com-kanban: invoque a skill antes de começar e siga o passo a passo dela. Use a tool MCP kanban_get_ticket para buscar as informações completas, o Contexto e Regras e as skills do ticket. Ao iniciar a execução, mova o ticket para \"Em Andamento\" com a tool MCP kanban_update_ticket e, ao concluir, comente \"O que foi implementado:\" com kanban_add_comment e mova-o para \"Concluído\".",
    );

    const promptTicketSemChave = montarPromptTicket({
      titulo: "Revisar backlog",
      caminhoTicket: "Quadros/Cards/Revisar backlog.md",
    });
    expect(promptTicketSemChave).toContain("Revisar backlog (Quadros/Cards/Revisar backlog.md)");
    expect(promptTicketSemChave).toContain("kanban_get_ticket");

    const promptCardLegado = montarPromptTicket({
      titulo: "Tarefa simples sem nota",
      caminhoQuadro: "Quadros/Projeto.md",
      tituloQuadro: "Projeto",
    });
    expect(promptCardLegado).toContain("Tarefa simples sem nota");
    expect(promptCardLegado).toContain("Quadros/Projeto.md");
    expect(promptCardLegado).toContain("kanban_get_board");

    const promptColuna = montarPromptColuna({
      nomeColuna: "Em Progresso",
      tituloQuadro: "Projeto",
      caminhoQuadro: "Quadros/Projeto.md",
    });
    expect(promptColuna).toContain(
      "Execute as demandas dos tickets da coluna Em Progresso do Board Projeto (Quadros/Projeto.md) seguindo a skill trabalhar-com-kanban",
    );
    expect(promptColuna).toContain("kanban_get_column");
    expect(promptColuna).toContain("grill-me");
    expect(promptColuna).toContain("O que foi implementado:");
    expect(promptColuna).toContain("instalador, executável ou build");

    const promptBoard = montarPromptBoard({
      tituloQuadro: "Projeto",
      caminhoQuadro: "Quadros/Projeto.md",
    });
    expect(promptBoard).toContain(
      "Execute todas as demandas dos tickets do board Projeto (Quadros/Projeto.md) seguindo a skill trabalhar-com-kanban",
    );
    expect(promptBoard).toContain("kanban_get_board");
    expect(promptBoard).toContain("grill-me");
    expect(promptBoard).toContain("O que foi implementado:");
    expect(promptBoard).toContain("instalador, executável ou build");
  });

  it("monta URI claude://code/new com encodeURIComponent de q e folder", () => {
    expect(PROVEDORES_AGENTES).toContainEqual({
      id: "claude-code-desktop",
      nome: "Claude Code Desktop",
      disponivel: true,
    });

    const prompt = "Execute a demanda & valide espaços + acentuação?";
    const pasta = "C:\\Users\\Pessoa\\Documents\\Meu Cofre";
    const uri = montarUriAgente("claude-code-desktop", prompt, pasta);

    expect(uri).toBe(
      `claude://code/new?q=${encodeURIComponent(prompt)}&folder=${encodeURIComponent(pasta)}`,
    );
    expect(uri.startsWith("claude://code/new?q=")).toBe(true);
    expect(uri).toContain("&folder=");

    const query = uri.slice("claude://code/new?".length);
    const params = new URLSearchParams(query);
    expect(params.get("q")).toBe(prompt);
    expect(params.get("folder")).toBe(pasta);

    expect(() => montarUriAgente("desconhecido", prompt, pasta)).toThrow();
  });

  it("expõe modelos, esforços padrão e injeta seleção de modelo e esforço no prompt e no aviso", () => {
    expect(MODELOS_AGENTE.map((m) => m.id)).toEqual(["opus", "sonnet", "haiku"]);
    expect(ESFORCOS_AGENTE.map((e) => e.id)).toEqual(["low", "medium", "high", "xhigh", "max"]);
    expect(MODELO_AGENTE_PADRAO).toBe("opus");
    expect(ESFORCO_AGENTE_PADRAO).toBe("high");

    expect(rotuloModeloAgente("opus")).toBe("Opus");
    expect(rotuloModeloAgente("sonnet")).toBe("Sonnet");
    expect(rotuloModeloAgente("haiku")).toBe("Haiku");

    const promptBase = montarPromptTicket({
      chave: "AIE-16",
      titulo: "Preview",
      caminhoTicket: "Quadros/Cards/AIE-16.md",
    });

    const promptConfigurado = formatarPromptComConfiguracao(promptBase, {
      modelo: "sonnet",
      esforco: "xhigh",
    });
    expect(promptConfigurado).toContain("Modelo Sonnet | Esforço xhigh");
    expect(promptConfigurado.endsWith(promptBase)).toBe(true);
    expect(promptConfigurado.startsWith("/")).toBe(false);

    const aviso = montarAvisoDisparoAgente("Claude Code Desktop", {
      modelo: "haiku",
      esforco: "max",
    });
    expect(aviso).toContain("Claude Code Desktop");
    expect(aviso).toContain("Modelo Haiku");
    expect(aviso).toContain("Esforço max");

    const pasta = "C:\\Users\\Pessoa\\Documents\\Cofre";
    const uri = montarUriAgente("claude-code-desktop", promptBase, pasta, {
      modelo: "opus",
      esforco: "high",
    });
    const params = new URLSearchParams(uri.slice("claude://code/new?".length));
    expect(params.get("folder")).toBe(pasta);
    expect(params.get("q")).toContain("Modelo Opus | Esforço high");
    expect(params.get("q")).toContain("AIE-16");
  });

  it("usa o texto personalizado com as variáveis trocadas e cai no padrão se vazio", () => {
    const ticket = { chave: "AIE-38", titulo: "Prompt", caminhoTicket: "Cards/AIE-38.md", caminhoQuadro: "Q/K.md", tituloQuadro: "Kanban" };
    expect(
      montarPromptTicket(ticket, { ticket: "Faça {chave} em {caminho_ticket} (board {board}, {caminho_board}): {titulo}." }),
    ).toBe("Faça AIE-38 em Cards/AIE-38.md (board Kanban, Q/K.md): Prompt.");
    expect(montarPromptTicket(ticket, { ticket: "   " })).toBe(montarPromptTicket(ticket));
    expect(montarPromptTicket(ticket, { ticket: null })).toBe(montarPromptTicket(ticket));

    const coluna = { nomeColuna: "Em Progresso", tituloQuadro: "Projeto", caminhoQuadro: "Q/P.md" };
    expect(montarPromptColuna(coluna, { coluna: "Coluna {coluna} de {board}" })).toBe("Coluna Em Progresso de Projeto");

    const board = { tituloQuadro: "Projeto", caminhoQuadro: "Q/P.md" };
    expect(montarPromptBoard(board, { board: "{board} @ {caminho_board}" })).toBe("Projeto @ Q/P.md");

    // O texto de um alvo não vaza para os outros.
    expect(montarPromptBoard(board, { ticket: "x", coluna: "y" })).toBe(montarPromptBoard(board));
  });

  it("o padrão com variáveis gera o texto esperado para ticket", () => {
    expect(renderizarPrompt(PROMPTS_PADRAO.ticket, { chave: "PRJ-12", caminho_ticket: "Quadros/Cards/PRJ-12.md" })).toBe(
      'Execute a demanda desse ticket PRJ-12 (Quadros/Cards/PRJ-12.md) seguindo a skill trabalhar-com-kanban: invoque a skill antes de começar e siga o passo a passo dela. Use a tool MCP kanban_get_ticket para buscar as informações completas, o Contexto e Regras e as skills do ticket. Ao iniciar a execução, mova o ticket para "Em Andamento" com a tool MCP kanban_update_ticket e, ao concluir, comente "O que foi implementado:" com kanban_add_comment e mova-o para "Concluído".',
    );
  });

  it("prompts padrão instruem movimentação de status via kanban_update_ticket e grill-me antes dos subagentes", () => {
    for (const alvo of ["ticket", "coluna", "board"] as const) {
      const modelo = PROMPTS_PADRAO[alvo];
      expect(modelo.length).toBeLessThanOrEqual(LIMITE_PROMPT_AGENTE);
      expect(validarModeloPrompt(modelo, alvo)).toBeNull();
      expect(modelo).toContain("kanban_update_ticket");
      expect(modelo).toContain('"Em Andamento"');
      expect(modelo).toContain('"Concluído"');
    }

    for (const alvo of ["coluna", "board"] as const) {
      const modelo = PROMPTS_PADRAO[alvo];
      expect(modelo).toContain("grill-me");
      expect(modelo).toContain("kanban_add_comment");
      expect(modelo).toContain("position");
      expect(modelo.indexOf("grill-me")).toBeLessThan(modelo.indexOf("kanban_add_comment"));
      expect(modelo.indexOf("kanban_add_comment")).toBeLessThan(modelo.indexOf("prossiga com o despacho"));
    }
  });

  it("troca em uma só passagem: valor com chaves não vira outra variável", () => {
    expect(renderizarPrompt("{coluna} / {board}", { coluna: "{board}", board: "B" })).toBe("{board} / B");
    expect(renderizarPrompt("{desconhecida}", {})).toBe("{desconhecida}");
  });

  it("valida variáveis desconhecidas, vazio e tamanho", () => {
    expect(variaveisDesconhecidas("{chave} {x} {x} {coluna}", "ticket")).toEqual(["x", "coluna"]);
    expect(validarModeloPrompt(PROMPTS_PADRAO.ticket, "ticket")).toBeNull();
    expect(validarModeloPrompt(PROMPTS_PADRAO.coluna, "coluna")).toBeNull();
    expect(validarModeloPrompt(PROMPTS_PADRAO.board, "board")).toBeNull();
    expect(validarModeloPrompt("  ", "ticket")).toMatch(/vazio/);
    expect(validarModeloPrompt("a".repeat(LIMITE_PROMPT_AGENTE + 1), "board")).toMatch(/passa de/);
    expect(validarModeloPrompt("Veja {chave}", "board")).toMatch(/\{chave\}/);
  });

  it("prévia usa valores de exemplo de cada variável do alvo", () => {
    for (const alvo of ["ticket", "coluna", "board"] as const) {
      const exemplo = valoresDeExemplo(alvo);
      expect(Object.keys(exemplo)).toEqual(VARIAVEIS_PROMPT[alvo].map((v) => v.nome));
      expect(renderizarPrompt(PROMPTS_PADRAO[alvo], exemplo)).not.toMatch(/\{[a-z_]+\}/);
    }
  });
});
