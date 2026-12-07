import { describe, expect, it } from "vitest";
import {
  PRAZO_APROVACAO_SEGUNDOS,
  classificarRisco,
  descreverEfeitoHumano,
  descreverPedido,
  extrairContextoArgumentos,
  formatarArgumentos,
  formatarContagem,
  fracaoRestante,
  frasePrazo,
  limiteDeAnuncio,
  nomeLegivelDaTool,
  podeAprovarSempreNoHost,
  segundosRestantes,
} from "./pedidoAprovacao";

const CRIADO = "2026-11-18T12:00:00.000Z";
const T0 = new Date(CRIADO).getTime();

describe("segundosRestantes", () => {
  it("começa com o prazo inteiro", () => {
    expect(segundosRestantes(CRIADO, T0)).toBe(PRAZO_APROVACAO_SEGUNDOS);
  });
  it("conta regressivamente, arredondando para cima", () => {
    expect(segundosRestantes(CRIADO, T0 + 10_000)).toBe(110);
    expect(segundosRestantes(CRIADO, T0 + 10_500)).toBe(110);
  });
  it("zera no fim do prazo e nunca fica negativo", () => {
    expect(segundosRestantes(CRIADO, T0 + 120_000)).toBe(0);
    expect(segundosRestantes(CRIADO, T0 + 500_000)).toBe(0);
  });
  it("relógios levemente adiantados não passam do prazo cheio", () => {
    expect(segundosRestantes(CRIADO, T0 - 5_000)).toBe(PRAZO_APROVACAO_SEGUNDOS);
  });
  it("data inválida conta como prazo cheio", () => {
    expect(segundosRestantes("ontem", T0)).toBe(PRAZO_APROVACAO_SEGUNDOS);
  });
  it("aceita outro prazo", () => {
    expect(segundosRestantes(CRIADO, T0 + 5_000, 30)).toBe(25);
  });
});

describe("formatarContagem", () => {
  it("formata minutos e segundos", () => {
    expect(formatarContagem(110)).toBe("1:50");
    expect(formatarContagem(120)).toBe("2:00");
    expect(formatarContagem(5)).toBe("0:05");
    expect(formatarContagem(0)).toBe("0:00");
  });
  it("trata negativo e fração", () => {
    expect(formatarContagem(-3)).toBe("0:00");
    expect(formatarContagem(59.9)).toBe("0:59");
  });
});

describe("fracaoRestante", () => {
  it("vai de 1 a 0", () => {
    expect(fracaoRestante(120)).toBe(1);
    expect(fracaoRestante(60)).toBe(0.5);
    expect(fracaoRestante(0)).toBe(0);
    expect(fracaoRestante(300)).toBe(1);
  });
});

describe("avisos de prazo", () => {
  it("só anuncia nos limites de 60, 30, 10 e 0", () => {
    expect(limiteDeAnuncio(120)).toBeNull();
    expect(limiteDeAnuncio(61)).toBeNull();
    expect(limiteDeAnuncio(60)).toBe(60);
    expect(limiteDeAnuncio(45)).toBe(60);
    expect(limiteDeAnuncio(30)).toBe(30);
    expect(limiteDeAnuncio(11)).toBe(30);
    expect(limiteDeAnuncio(10)).toBe(10);
    expect(limiteDeAnuncio(0)).toBe(0);
  });
  it("frases", () => {
    expect(frasePrazo(30)).toContain("30 segundos");
    expect(frasePrazo(0)).toContain("acabou");
  });
});

describe("classificarRisco", () => {
  it("usa a lista de tools conhecidas", () => {
    expect(classificarRisco("http_request")).toBe("externo");
    expect(classificarRisco("obsidian_delete_note")).toBe("destrutivo");
    expect(classificarRisco("view_file")).toBe("leitura");
  });
  it("classifica pelas palavras do nome", () => {
    expect(classificarRisco("kanban_delete_card")).toBe("destrutivo");
    expect(classificarRisco("git_push")).toBe("externo");
    expect(classificarRisco("kanban_move_card")).toBe("gravacao");
    expect(classificarRisco("search_vault")).toBe("leitura");
  });
  it("destrutivo vence os outros", () => {
    expect(classificarRisco("delete_and_send")).toBe("destrutivo");
  });
  it("sem pista conhecida é indefinido", () => {
    expect(classificarRisco("xyzzy")).toBe("indefinido");
  });
});

describe("descreverPedido", () => {
  it("devolve ação e efeito de tool conhecida", () => {
    const d = descreverPedido("obsidian_delete_note");
    expect(d.acao).toBe("apagar uma nota");
    expect(d.risco).toBe("destrutivo");
    expect(d.rotuloRisco).toBe("Pode apagar");
    expect(d.efeito).toContain("apagar");
  });
  it("inventa uma descrição segura para tool desconhecida", () => {
    const d = descreverPedido("meu_plugin_estranho");
    expect(d.risco).toBe("indefinido");
    expect(d.acao).toContain("Meu plugin estranho");
    expect(d.efeito).toContain("Confira");
  });
  it("legível sem sublinhado", () => {
    expect(nomeLegivelDaTool("obsidian_write_note")).toBe("Obsidian write note");
  });
});

describe("formatarArgumentos", () => {
  it("indenta JSON válido", () => {
    expect(formatarArgumentos('{"a":1}')).toBe('{\n  "a": 1\n}');
  });
  it("mantém texto que não é JSON (resumo cortado)", () => {
    expect(formatarArgumentos('{"a":"muito lon…')).toBe('{"a":"muito lon…');
  });
  it("vazio vira aviso", () => {
    expect(formatarArgumentos("")).toBe("(sem argumentos)");
    expect(formatarArgumentos("{}")).toBe("(sem argumentos)");
  });
  it("sanitiza chaves sensíveis e preserva placeholders do cofre", () => {
    const saida = formatarArgumentos(
      JSON.stringify({
        url: "https://api.bitbucket.org/2.0/prs",
        authorization: "Bearer valor-secreto-real",
        token: "{{secret:BITBUCKET_TOKEN}}",
        nested: { api_key: "chave-oculta" },
      }),
    );
    expect(saida).not.toContain("valor-secreto-real");
    expect(saida).not.toContain("chave-oculta");
    expect(saida).toContain("[protegido]");
    expect(saida).toContain("{{secret:BITBUCKET_TOKEN}}");
  });
  it("mascara credenciais em texto livre e JSON truncado/inválido", () => {
    const truncado =
      '{"url":"https://api.example.com?token=tok_vaza_1&api_key=chave_vaza","header":"Bearer segredo123","openai":"sk-teste1234567890","gh":"ghp_1234567890abcdef","jira":"ATATT3xFfGF0abcd1234","basic":"Basic dXNlcjpzZW5oYQ==","password":"minha-senha","secret":"segredo-extra","safe":"{{secret:MEU_SEGREDO}}","fim":"cortado…';
    const saida = formatarArgumentos(truncado);
    expect(saida).not.toContain("segredo123");
    expect(saida).not.toContain("sk-teste1234567890");
    expect(saida).not.toContain("ghp_1234567890abcdef");
    expect(saida).not.toContain("ATATT3xFfGF0abcd1234");
    expect(saida).not.toContain("dXNlcjpzZW5oYQ==");
    expect(saida).not.toContain("tok_vaza_1");
    expect(saida).not.toContain("chave_vaza");
    expect(saida).not.toContain("minha-senha");
    expect(saida).not.toContain("segredo-extra");
    expect(saida).toContain("[REDIGIDO]");
    expect(saida).toContain("{{secret:MEU_SEGREDO}}");
  });
});

describe("extrairContextoArgumentos", () => {
  it("extrai host, destino e método de JSON válido", () => {
    const ctx = extrairContextoArgumentos(
      JSON.stringify({
        url: "https://api.bitbucket.org/2.0/repositories/csp/app/pullrequests?token=abc",
        method: "post",
        branch: "feature/DEVAT-45",
      }),
    );
    expect(ctx.host).toBe("api.bitbucket.org");
    expect(ctx.metodo).toBe("POST");
    expect(ctx.destino).toBe("feature/DEVAT-45");
  });
  it("devolve nulos quando argumentos não são JSON válido", () => {
    expect(extrairContextoArgumentos("texto solto")).toEqual({
      host: null,
      destino: null,
      metodo: null,
    });
  });
});

describe("descreverEfeitoHumano e portas de mão única", () => {
  it("contextualiza ação destrutiva com o caminho da nota", () => {
    const efeito = descreverEfeitoHumano(
      "obsidian_delete_note",
      JSON.stringify({ path: "Projetos/Clonador/rascunho-antigo.md" }),
    );
    expect(efeito).toContain("Projetos/Clonador/rascunho-antigo.md");
    expect(efeito).toContain("irreversível");
  });
  it("contextualiza chamada externa com método e host", () => {
    const efeito = descreverEfeitoHumano(
      "http_request",
      JSON.stringify({ method: "POST", url: "https://api.bitbucket.org/2.0/prs" }),
    );
    expect(efeito).toContain("POST");
    expect(efeito).toContain("api.bitbucket.org");
  });
  it("marca ação destrutiva como irreversível e proíbe aprovar sempre", () => {
    const desc = descreverPedido("obsidian_delete_note");
    expect(desc.irreversivel).toBe(true);
    expect(desc.ehPortaMaoUnica).toBe(true);
    expect(desc.rotuloCartao).toBe("Ação destrutiva");
    expect(podeAprovarSempreNoHost("destrutivo", "api.bitbucket.org")).toBe(false);
    expect(podeAprovarSempreNoHost("externo", "api.bitbucket.org")).toBe(true);
    expect(podeAprovarSempreNoHost("externo", null)).toBe(false);
  });
});
