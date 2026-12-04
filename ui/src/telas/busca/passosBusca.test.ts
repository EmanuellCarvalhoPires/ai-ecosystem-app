import { describe, expect, it } from "vitest";
import type { PassoAgente } from "./apiBusca";
import {
  aplicarPasso,
  argumentosDoPasso,
  avisoDeCorte,
  consultaDaChamada,
  descricaoDoPasso,
  detalheGrupo,
  encerrarPassos,
  formatarDuracao,
  grupoAberto,
  montarEtapas,
  podeMostrarDeNovo,
  resumirEtapas,
  rotuloPasso,
  textoSemExecucao,
  tipoDaTool,
  tituloGrupo,
} from "./passosBusca";

function passo(extra: Partial<PassoAgente> = {}): PassoAgente {
  return {
    id: "p1",
    tool: "buscar_cofre",
    resumo: "AIE-61",
    argumentos: '{\n  "consulta": "AIE-61"\n}',
    estado: "ok",
    duracao_ms: 420,
    resultado: "1 resultados no cofre",
    resultado_cortado: false,
    resultado_total: 21,
    externo: false,
    ...extra,
  };
}

describe("aplicarPasso (evento busca-passo)", () => {
  it("acrescenta um passo novo no fim, na ordem de chegada", () => {
    const lista = aplicarPasso([passo({ id: "p1" })], passo({ id: "p2", tool: "ler", estado: "executando", duracao_ms: null }));
    expect(lista.map((p) => p.id)).toEqual(["p1", "p2"]);
  });

  it("troca o passo de mesmo id quando ele termina", () => {
    const aberto = passo({ estado: "executando", duracao_ms: null, resultado: null });
    const lista = aplicarPasso([aberto], passo({ estado: "ok", duracao_ms: 900 }));
    expect(lista).toHaveLength(1);
    expect(lista[0]?.estado).toBe("ok");
    expect(lista[0]?.duracao_ms).toBe(900);
  });

  it("ignora um 'executando' atrasado de um passo que já terminou", () => {
    const lista = aplicarPasso([passo({ estado: "ok" })], passo({ estado: "executando", duracao_ms: null, resultado: null }));
    expect(lista[0]?.estado).toBe("ok");
    expect(lista[0]?.resultado).not.toBeNull();
  });

  it("não muda a lista original", () => {
    const original = [passo()];
    aplicarPasso(original, passo({ id: "p2" }));
    expect(original).toHaveLength(1);
  });
});

describe("encerrarPassos", () => {
  it("marca como erro só o que estava executando, com o motivo", () => {
    const lista = encerrarPassos(
      [passo({ id: "p1" }), passo({ id: "p2", estado: "executando", duracao_ms: null, resultado: null })],
      "Busca parada antes de terminar.",
    );
    expect(lista[0]?.estado).toBe("ok");
    expect(lista[1]?.estado).toBe("erro");
    expect(lista[1]?.resultado).toBe("Busca parada antes de terminar.");
  });
});

describe("montarEtapas e agrupamento", () => {
  it("com passos de tool, só eles entram (as etapas em texto repetem o mesmo)", () => {
    const itens = montarEtapas([passo({ id: "p1" }), passo({ id: "p2", tool: "ler" })], ["Buscando no cofre: x", "Lendo [1]"], false);
    expect(itens.map((i) => i.tipo)).toEqual(["passo", "passo"]);
  });

  it("sem passos, as etapas viram linhas simples e só a última gira enquanto roda", () => {
    const itens = montarEtapas([], ["Entendendo o pedido", "Procurando em: cofre", "Procurando em: cofre"], true);
    expect(itens).toHaveLength(2);
    expect(itens.map((i) => (i.tipo === "texto" ? i.estado : null))).toEqual(["ok", "executando"]);
    expect(montarEtapas([], ["Uma etapa"], false)[0]).toMatchObject({ tipo: "texto", estado: "ok" });
  });

  it("resume total, erros, envio para fora e tempo", () => {
    const itens = montarEtapas(
      [
        passo({ id: "p1", duracao_ms: 1000 }),
        passo({ id: "p2", estado: "erro", duracao_ms: 500 }),
        passo({ id: "p3", tool: "buscar_internet", externo: true, duracao_ms: 2500 }),
        passo({ id: "p4", estado: "executando", duracao_ms: null }),
      ],
      [],
      true,
    );
    const r = resumirEtapas(itens);
    expect(r).toEqual({ total: 4, executando: 1, erros: 1, externos: 1, duracaoMs: 4000, detalhado: true });
  });

  it("título: 'Usou N tools' pronto, 'N etapas' sem tools e o andamento", () => {
    const tres = resumirEtapas(montarEtapas([passo({ id: "a" }), passo({ id: "b" }), passo({ id: "c" })], [], false));
    expect(tituloGrupo(tres, false)).toBe("Usou 3 tools");
    expect(tituloGrupo(resumirEtapas(montarEtapas([passo()], [], false)), false)).toBe("Usou 1 tool");
    expect(tituloGrupo(resumirEtapas(montarEtapas([], ["a", "b"], false)), false)).toBe("2 etapas");
    expect(tituloGrupo(tres, true)).toBe("Buscando · 3 etapas");
    expect(tituloGrupo(resumirEtapas([]), true)).toBe("Começando a busca");
  });

  it("detalhe do grupo junta tempo, erros e envio para fora", () => {
    const r = resumirEtapas(
      montarEtapas([passo({ id: "p1", duracao_ms: 4200 }), passo({ id: "p2", estado: "erro", externo: true, duracao_ms: 0 })], [], false),
    );
    expect(detalheGrupo(r)).toBe("4,2 s · 1 com erro · enviou para fora");
    expect(detalheGrupo(resumirEtapas(montarEtapas([], ["x"], false)))).toBe("");
  });

  it("o dropdown fica aberto enquanto a busca roda, salvo escolha da pessoa", () => {
    expect(grupoAberto(null, true)).toBe(true);
    expect(grupoAberto(null, false)).toBe(false);
    expect(grupoAberto(false, true)).toBe(false);
    expect(grupoAberto(true, false)).toBe(true);
  });
});

describe("textos dos passos", () => {
  it("formata a duração", () => {
    expect(formatarDuracao(null)).toBe("");
    expect(formatarDuracao(420)).toBe("420 ms");
    expect(formatarDuracao(4200)).toBe("4,2 s");
    expect(formatarDuracao(12_400)).toBe("12 s");
    expect(formatarDuracao(65_000)).toBe("1 min 5 s");
    expect(formatarDuracao(120_000)).toBe("2 min");
  });

  it("dá nome amigável à tool, no gerúndio e no passado", () => {
    expect(rotuloPasso({ tool: "buscar_atlassian", estado: "executando" })).toBe("Buscando no Atlassian");
    expect(rotuloPasso({ tool: "buscar_atlassian", estado: "ok" })).toBe("Buscou no Atlassian");
    expect(rotuloPasso({ tool: "buscar_sharepoint_teams", estado: "ok" })).toBe("Buscou no SharePoint e Teams");
    expect(rotuloPasso({ tool: "ler", estado: "erro" })).toBe("Leu");
    expect(rotuloPasso({ tool: "propor_acao", estado: "ok" })).toBe("Preparou uma proposta");
    expect(rotuloPasso({ tool: "outra_coisa", estado: "ok" })).toBe("Executou outra_coisa");
    expect(tipoDaTool("buscar_cofre")).toBe("cofre");
    expect(tipoDaTool("nada")).toBe("outra");
  });

  it("descreve o passo inteiro para leitor de tela", () => {
    expect(descricaoDoPasso(passo({ tool: "buscar_atlassian", resumo: "AIE-61", duracao_ms: 1200 }))).toBe(
      "Buscou no Atlassian: AIE-61. Concluído em 1,2 s.",
    );
    expect(descricaoDoPasso(passo({ estado: "executando", duracao_ms: null }))).toBe("Buscando no cofre: AIE-61. Em andamento.");
  });

  it("avisa quando o resultado foi cortado, com o tamanho total", () => {
    const corte = avisoDeCorte(passo({ resultado: "x".repeat(4000), resultado_cortado: true, resultado_total: 12_340 }));
    expect(corte).toBe("Mostrando 4.000 de 12.340 caracteres.");
    expect(avisoDeCorte(passo())).toBeNull();
  });
});

describe("consultaDaChamada (AIE-88)", () => {
  it("usa o JSON da IA e o que o app executou quando vêm no passo", () => {
    const c = consultaDaChamada({
      tool: "search",
      argumentos: '{\n  "recent": true\n}',
      consultaIa: '{"tool": "search", "args": {"recent": true}}',
      consultaApp: '{"tool": "search", "args": {"recent": true, "scope": "vault"}}',
    });
    expect(c.ia).toBe('{"tool": "search", "args": {"recent": true}}');
    expect(c.app).toContain('"scope": "vault"');
  });

  it("refaz o JSON da IA com a tool e os argumentos em conversas antigas", () => {
    const c = consultaDaChamada({ tool: "buscar_cofre", argumentos: '{\n  "consulta": "AIE-61"\n}' });
    expect(JSON.parse(c.ia)).toEqual({ tool: "buscar_cofre", args: { consulta: "AIE-61" } });
    expect(c.app).toBeNull();
  });

  it("texto vazio ou nulo da execução vira nulo", () => {
    const vazio = consultaDaChamada({ tool: "x", argumentos: "{}", consultaIa: "", consultaApp: "  " });
    expect(JSON.parse(vazio.ia)).toEqual({ tool: "x", args: {} });
    expect(vazio.app).toBeNull();
    expect(consultaDaChamada({ tool: "x", argumentos: "{}", consultaApp: null }).app).toBeNull();
  });

  it("explica a ausência de execução", () => {
    expect(textoSemExecucao(true)).toBe("Aguardando a execução...");
    expect(textoSemExecucao(false)).toContain("não executou nada");
  });
});

describe("tools de interface (AIE-72)", () => {
  it("têm tipo, nome e botão próprios", () => {
    expect(tipoDaTool("destacar_na_arvore")).toBe("interface");
    expect(tipoDaTool("abrir_no_windows")).toBe("interface");
    expect(rotuloPasso({ tool: "destacar_na_arvore", estado: "ok" })).toBe("Destacou na árvore");
    expect(rotuloPasso({ tool: "abrir_arquivo", estado: "executando" })).toBe("Abrindo o arquivo");
    expect(rotuloPasso({ tool: "preencher_busca", estado: "ok" })).toBe("Preencheu a busca");
    // Nunca diz que abriu quando pode ter virado proposta.
    expect(rotuloPasso({ tool: "abrir_no_windows", estado: "ok" })).toBe("Abrir no Windows");
  });

  it("o botão Mostrar de novo vale só para passo de interface que deu certo", () => {
    expect(podeMostrarDeNovo(passo({ tool: "destacar_na_arvore" }))).toBe(true);
    expect(podeMostrarDeNovo(passo({ tool: "abrir_kanban", consulta_app: '{"acao": "abrir_kanban"}' }))).toBe(true);
    expect(podeMostrarDeNovo(passo({ tool: "abrir_arquivo", estado: "erro" }))).toBe(false);
    expect(podeMostrarDeNovo(passo({ tool: "abrir_arquivo", estado: "executando" }))).toBe(false);
    expect(podeMostrarDeNovo(passo({ tool: "buscar_cofre" }))).toBe(false);
    // A proposta de abrir um programa não abriu nada.
    expect(
      podeMostrarDeNovo(
        passo({ tool: "abrir_no_windows", consulta_app: '{"tool": "abrir_no_windows", "args": {"proposta": "abrir_programa"}}' }),
      ),
    ).toBe(false);
  });

  it("lê os argumentos do passo para repetir a ação", () => {
    expect(argumentosDoPasso({ argumentos: JSON.stringify({ caminho: "A/b.md" }, null, 2) })).toEqual({ caminho: "A/b.md" });
    expect(argumentosDoPasso({ argumentos: "{ cortado" })).toBeNull();
    expect(argumentosDoPasso({ argumentos: "[1]" })).toBeNull();
    expect(argumentosDoPasso({ argumentos: "" })).toBeNull();
  });
});
