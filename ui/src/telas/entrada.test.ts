import { describe, expect, it } from "vitest";
import {
  AVISO_TOKENS_PLUGIN_ANTES,
  aplicarErroRecuperacao,
  avisoTokensDescartadosDepois,
  conectarAgentesSelecionados,
  deveExibirAssistente,
  dicaSenha,
  mensagemRecuperacao,
  nomeDaPasta,
  passoInicialDoAssistente,
  podeConfirmarCodigoGuardado,
  selecaoInicialAgentes,
  tipoDoAgente,
  validarFormularioRecuperacao,
  validarSenhasComCampo,
} from "./entrada";

describe("nomeDaPasta", () => {
  it("pega o último trecho do caminho do Windows", () => {
    expect(nomeDaPasta("C:\\Users\\Ana\\Documents\\Cofre")).toBe("Cofre");
  });
  it("aceita barra normal e barra no fim", () => {
    expect(nomeDaPasta("/home/ana/cofre/")).toBe("cofre");
  });
  it("devolve o texto quando não há separador", () => {
    expect(nomeDaPasta("Cofre")).toBe("Cofre");
    expect(nomeDaPasta("")).toBe("");
  });
});

describe("dicaSenha", () => {
  it("diz quantos caracteres faltam", () => {
    expect(dicaSenha("")).toBe("Faltam 8 caracteres.");
    expect(dicaSenha("abcdefg")).toBe("Falta 1 caractere.");
  });
  it("some com o mínimo atingido", () => {
    expect(dicaSenha("abcdefgh")).toBeNull();
  });
  it("conta caracteres e não unidades UTF-16", () => {
    expect(dicaSenha("ação😀ção")).toBeNull();
  });
});

describe("validarSenhasComCampo", () => {
  it("aponta foco para senha quando está curta e para confirmação quando diverge", () => {
    expect(validarSenhasComCampo("abc", "abc")).toEqual({
      erro: "A senha precisa ter pelo menos 8 caracteres.",
      campo: "senha",
    });
    expect(validarSenhasComCampo("abcdefgh", "abcdefgi")).toEqual({
      erro: "As senhas não são iguais.",
      campo: "confirmacao",
    });
    expect(validarSenhasComCampo("abcdefgh", "abcdefgh")).toBeNull();
  });
});

describe("fluxo do assistente e pendência do código", () => {
  it("mantém o assistente aberto enquanto não configurado ou com código pendente", () => {
    expect(deveExibirAssistente({ configurado: false, codigo_pendente: false })).toBe(true);
    expect(deveExibirAssistente({ configurado: true, codigo_pendente: true })).toBe(true);
    expect(deveExibirAssistente({ configurado: true, codigo_pendente: false })).toBe(false);
  });

  it("reabre diretamente no passo 4 quando já configurou mas não confirmou o código", () => {
    expect(passoInicialDoAssistente({ configurado: false, codigo_pendente: false })).toBe(1);
    expect(passoInicialDoAssistente({ configurado: true, codigo_pendente: true })).toBe(4);
    expect(passoInicialDoAssistente({ configurado: true, codigo_pendente: false })).toBe(1);
  });

  it("só libera conclusão após código presente e confirmação explícita marcada", () => {
    expect(podeConfirmarCodigoGuardado(null, true)).toBe(false);
    expect(podeConfirmarCodigoGuardado("", true)).toBe(false);
    expect(podeConfirmarCodigoGuardado("ABCD-1234", false)).toBe(false);
    expect(podeConfirmarCodigoGuardado("ABCD-1234", true, true)).toBe(false);
    expect(podeConfirmarCodigoGuardado("ABCD-1234", true, false)).toBe(true);
  });
});

describe("mensagemRecuperacao e preservação de campos", () => {
  it("troca o erro do código por uma instrução em linguagem comum", () => {
    const texto = mensagemRecuperacao("Não consegui abrir o módulo: O código de recuperação não confere.");
    expect(texto).toContain("O código não confere.");
    expect(texto).not.toContain("módulo");
  });

  it("tira o prefixo técnico dos outros erros", () => {
    expect(mensagemRecuperacao("Não consegui abrir o módulo: Disco cheio.")).toBe("Disco cheio.");
  });

  it("mantém erros sem o prefixo", () => {
    expect(mensagemRecuperacao("Falhou.")).toBe("Falhou.");
  });

  it("valida código, senha e confirmação indicando o campo com erro", () => {
    expect(validarFormularioRecuperacao("   ", "abcdefgh", "abcdefgh")).toEqual({
      erro: "Informe o código de recuperação.",
      campo: "codigo",
    });
    expect(validarFormularioRecuperacao("ABCD-1234", "curta", "curta")).toEqual({
      erro: "A senha precisa ter pelo menos 8 caracteres.",
      campo: "novaSenha",
    });
    expect(validarFormularioRecuperacao("ABCD-1234", "abcdefgh", "diferente")).toEqual({
      erro: "As senhas não são iguais.",
      campo: "confirmacao",
    });
    expect(validarFormularioRecuperacao("ABCD-1234", "abcdefgh", "abcdefgh")).toBeNull();
  });

  it("preserva o código digitado e limpa apenas os campos de senha quando código não confere", () => {
    const codigoDigitado = "1111-2222-3333-4444-5555-6666-7777-8888";
    const proximo = aplicarErroRecuperacao(
      { codigo: codigoDigitado },
      "Não consegui abrir o módulo: O código de recuperação não confere.",
    );
    expect(proximo.codigo).toBe(codigoDigitado);
    expect(proximo.novaSenha).toBe("");
    expect(proximo.confirmacao).toBe("");
    expect(proximo.erro).toContain("O código não confere.");
    expect(proximo.campoFoco).toBe("codigo");
  });

  it("expõe aviso claro antes e depois da ação sobre tokens antigos sem citar Obsidian", () => {
    expect(AVISO_TOKENS_PLUGIN_ANTES).toContain("tokens antigos");
    expect(AVISO_TOKENS_PLUGIN_ANTES.toLowerCase()).not.toContain("obsidian");
    expect(avisoTokensDescartadosDepois(1)).toContain("1 token antigo foi descartado");
    expect(avisoTokensDescartadosDepois(2)).toContain("2 tokens antigos foram descartados");
  });
});

describe("conexão de agentes em 1 clique no assistente (LANC-5)", () => {
  const agentes = [
    { nome: "Claude Code", encontrado: true, caminho: "C:\\Users\\Pessoa\\.claude" },
    { nome: "Antigravity", encontrado: true, caminho: "C:\\Users\\Pessoa\\.gemini\\antigravity" },
    { nome: "Grok Build", encontrado: false, caminho: "C:\\Users\\Pessoa\\.cursor" },
  ];

  it("marca por padrão apenas os agentes encontrados", () => {
    expect(tipoDoAgente("Claude Code")).toBe("claude-code");
    expect(tipoDoAgente("Antigravity")).toBe("antigravity");
    expect(tipoDoAgente("Grok Build")).toBe("grok-build");
    expect(tipoDoAgente("Outro")).toBeNull();
    expect(selecaoInicialAgentes(agentes)).toEqual({
      "claude-code": true,
      antigravity: true,
      "grok-build": false,
    });
  });

  it("conecta MCP e hook dos agentes marcados e isola falhas individuais", async () => {
    const chamadas: string[] = [];
    const res = await conectarAgentesSelecionados(
      agentes,
      { "claude-code": true, antigravity: true, "grok-build": true },
      {
        conectarMcp: async (tipo) => {
          chamadas.push(`mcp:${tipo}`);
          if (tipo === "antigravity") throw new Error("arquivo travado");
        },
        instalarHook: async (tipo) => {
          chamadas.push(`hook:${tipo}`);
        },
        formatarErro: (e) => (e instanceof Error ? e.message : String(e)),
      },
    );
    expect(chamadas).toEqual(["mcp:claude-code", "hook:claude-code", "mcp:antigravity"]);
    expect(res.conectados).toEqual(["Claude Code"]);
    expect(res.falhas).toEqual([{ nome: "Antigravity", erro: "arquivo travado" }]);
  });
});
