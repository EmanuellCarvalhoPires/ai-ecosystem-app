import { describe, expect, it } from "vitest";
import type { CorNota, NotaAdesiva } from "./apiSticky";
import {
  TITULO_VAZIO,
  alternarCorNoFiltro,
  alternarTarefaNaLinha,
  aplicarMudancaNota,
  caminhoNaPasta,
  mudancaAfetaPasta,
  caminhoRelativoAoCofre,
  contar,
  contarPorCor,
  corpoSemTitulo,
  dataCompletaLocal,
  dataHoraLocal,
  ehCorNota,
  filtrarNotas,
  horaLocal,
  juntarTitulo,
  lerFiltroGuardado,
  notasArquivadas,
  notasAtivas,
  palavrasDaBusca,
  prepararPrevia,
  previaEhLonga,
  resumoTarefas,
  separarTitulo,
  textoEditada,
  tituloDoCorpo,
} from "./notasLogica";

function nota(id: string, corpo: string, extra: Partial<NotaAdesiva> = {}): NotaAdesiva {
  return {
    id,
    titulo: tituloDoCorpo(corpo),
    caminho: `Sticky Notes/${id}.md`,
    cor: 0,
    arquivada: false,
    criada_em: "2026-11-24T16:20:00-03:00",
    atualizada_em: "2026-11-26T10:42:00-03:00",
    corpo,
    ...extra,
  };
}

describe("título do corpo", () => {
  it("usa a primeira linha não vazia, sem os #", () => {
    expect(tituloDoCorpo("\n\nChecklist da release\n\n- [ ] a")).toBe("Checklist da release");
    expect(tituloDoCorpo("## Pontos da reunião\ntexto")).toBe("Pontos da reunião");
  });

  it("corpo vazio ou só de espaços vira Nota sem título", () => {
    expect(tituloDoCorpo("")).toBe(TITULO_VAZIO);
    expect(tituloDoCorpo("  \n \n")).toBe(TITULO_VAZIO);
  });

  it("separa e junta de volta sem mudar o texto", () => {
    const corpo = "Checklist da release\n\n- [x] Conferir o pipeline\n- [ ] Atualizar o changelog\n";
    const partes = separarTitulo(corpo);
    expect(partes.titulo).toBe("Checklist da release");
    expect(partes.resto).toBe("- [x] Conferir o pipeline\n- [ ] Atualizar o changelog\n");
    expect(juntarTitulo(partes)).toBe(corpo);
  });

  it("preserva o prefixo de título ao juntar", () => {
    const partes = separarTitulo("# Ideias\n\numa ideia");
    expect(partes).toEqual({ prefixo: "# ", titulo: "Ideias", resto: "uma ideia" });
    expect(juntarTitulo({ ...partes, titulo: "Ideias novas" })).toBe("# Ideias novas\n\numa ideia");
  });

  it("só título: o resto fica vazio e o texto termina em quebra de linha", () => {
    expect(separarTitulo("Só o título")).toEqual({ prefixo: "", titulo: "Só o título", resto: "" });
    expect(juntarTitulo({ prefixo: "", titulo: "Só o título", resto: "" })).toBe("Só o título\n");
  });

  it("sem título, o resto vira o texto; sem nada, o corpo é vazio", () => {
    expect(juntarTitulo({ prefixo: "", titulo: "", resto: "texto solto" })).toBe("texto solto");
    expect(juntarTitulo({ prefixo: "", titulo: "  ", resto: "" })).toBe("");
  });

  it("título com quebra de linha colada vira uma linha só", () => {
    expect(juntarTitulo({ prefixo: "", titulo: "a\nb", resto: "x" })).toBe("a b\n\nx");
  });

  it("corpoSemTitulo tira só a linha do título e as linhas em branco depois dela", () => {
    expect(corpoSemTitulo("Título\n\n\nTexto\nmais")).toBe("Texto\nmais");
    expect(corpoSemTitulo("Título")).toBe("");
  });

  it("lida com fim de linha do Windows", () => {
    expect(separarTitulo("Título\r\n\r\nTexto")).toEqual({ prefixo: "", titulo: "Título", resto: "Texto" });
  });
});

describe("busca e filtro", () => {
  const notas = [
    nota("a", "Pontos da reunião com a Initech\n\nFechar o SLA do SOC", { cor: 5 }),
    nota("b", "Comandos do Forge\n\nforge deploy -e development", { cor: 0 }),
    nota("c", "Senha do Wi-Fi do escritório\n\nVariável WIFI_ESCRITORIO", { cor: 3 }),
    nota("d", "Ligar para o contador", { cor: 1, arquivada: true }),
  ];

  it("palavras da busca ignoram acento, caixa e espaços repetidos", () => {
    expect(palavrasDaBusca("  Reunião   INITECH ")).toEqual(["reuniao", "initech"]);
    expect(palavrasDaBusca("   ")).toEqual([]);
  });

  it("busca no título e no texto, exigindo todas as palavras", () => {
    expect(filtrarNotas(notas, { busca: "reuniao", cores: [] }).map((n) => n.id)).toEqual(["a"]);
    expect(filtrarNotas(notas, { busca: "deploy forge", cores: [] }).map((n) => n.id)).toEqual(["b"]);
    expect(filtrarNotas(notas, { busca: "forge initech", cores: [] })).toEqual([]);
    expect(filtrarNotas(notas, { busca: "", cores: [] })).toHaveLength(4);
  });

  it("filtra por uma ou mais cores e combina com a busca", () => {
    expect(filtrarNotas(notas, { busca: "", cores: [5] }).map((n) => n.id)).toEqual(["a"]);
    expect(filtrarNotas(notas, { busca: "", cores: [0, 3] }).map((n) => n.id)).toEqual(["b", "c"]);
    expect(filtrarNotas(notas, { busca: "wifi", cores: [5] })).toEqual([]);
  });

  it("separa ativas e arquivadas", () => {
    expect(notasAtivas(notas).map((n) => n.id).sort()).toEqual(["a", "b", "c"]);
    expect(notasArquivadas(notas).map((n) => n.id)).toEqual(["d"]);
  });

  it("ordena pela edição mais recente, desempatando pelo título", () => {
    const lista = [
      nota("x", "Beta", { atualizada_em: "2026-11-20T10:00:00-03:00" }),
      nota("y", "Alfa", { atualizada_em: "2026-11-26T10:00:00-03:00" }),
      nota("z", "Alfa 2", { atualizada_em: "2026-11-20T10:00:00-03:00" }),
    ];
    expect(notasAtivas(lista).map((n) => n.id)).toEqual(["y", "z", "x"]);
  });

  it("conta por cor", () => {
    const contagem = contarPorCor(notasAtivas(notas));
    expect(contagem).toEqual({ 0: 1, 1: 0, 2: 0, 3: 1, 4: 0, 5: 1, 6: 0 });
  });

  it("alterna cores no filtro mantendo a ordem", () => {
    expect(alternarCorNoFiltro([], 3)).toEqual([3]);
    expect(alternarCorNoFiltro([3], 1)).toEqual([1, 3]);
    expect(alternarCorNoFiltro([1, 3], 1)).toEqual([3]);
  });

  it("lê o filtro guardado e ignora lixo", () => {
    expect(lerFiltroGuardado("[3,1,9,\"x\"]")).toEqual([1, 3]);
    expect(lerFiltroGuardado("não é json")).toEqual([]);
    expect(lerFiltroGuardado("{}")).toEqual([]);
    expect(lerFiltroGuardado(null)).toEqual([]);
  });

  it("valida a cor", () => {
    expect(ehCorNota(0)).toBe(true);
    expect(ehCorNota(6)).toBe(true);
    expect(ehCorNota(7)).toBe(false);
    expect(ehCorNota(1.5)).toBe(false);
    expect(ehCorNota("3" as unknown as CorNota)).toBe(false);
  });
});

describe("tarefas", () => {
  it("conta tarefas feitas e pendentes, ignorando blocos de código", () => {
    const texto = ["- [x] um", "- [ ] dois", "  * [X] três", "1. [ ] quatro", "```", "- [ ] não conta", "```", "- texto"].join("\n");
    expect(resumoTarefas(texto)).toEqual({ total: 4, feitas: 2 });
    expect(resumoTarefas("sem tarefas")).toEqual({ total: 0, feitas: 0 });
  });

  it("alterna a caixa de uma linha", () => {
    const texto = "- [ ] um\n- [x] dois\ntexto";
    expect(alternarTarefaNaLinha(texto, 0)).toBe("- [x] um\n- [x] dois\ntexto");
    expect(alternarTarefaNaLinha(texto, 1)).toBe("- [ ] um\n- [ ] dois\ntexto".replace("- [ ] um", "- [ ] um"));
    expect(alternarTarefaNaLinha(texto, 2)).toBe(texto);
    expect(alternarTarefaNaLinha(texto, 9)).toBe(texto);
  });
});

describe("datas", () => {
  it("formata hora e data locais a partir do instante", () => {
    const iso = new Date(2026, 10, 26, 10, 42).toISOString();
    expect(horaLocal(iso)).toBe("10:42");
    expect(dataHoraLocal(iso)).toBe("26 nov 2026, 10:42");
    expect(dataCompletaLocal(iso)).toBe("26/11/2026 às 10:42");
    expect(horaLocal("lixo")).toBe("");
    expect(dataHoraLocal("lixo")).toBe("");
  });

  it("editada há pouco, horas, ontem, dias e semanas", () => {
    const agora = new Date(2026, 10, 26, 12, 0).getTime();
    const em = (d: number, h: number, mi: number) => new Date(2026, 10, d, h, mi).toISOString();
    expect(textoEditada(new Date(2026, 10, 26, 11, 59, 30).toISOString(), agora)).toBe("editada agora");
    expect(textoEditada(em(26, 11, 59), agora)).toBe("editada há 1 min");
    expect(textoEditada(em(26, 11, 55), agora)).toBe("editada há 5 min");
    expect(textoEditada(em(26, 10, 0), agora)).toBe("editada há 2 h");
    expect(textoEditada(em(25, 17, 42), agora)).toBe("editada ontem");
    expect(textoEditada(em(24, 14, 10), agora)).toBe("editada há 2 dias");
    expect(textoEditada(em(5, 16, 20), agora)).toBe("editada há 3 semanas");
    expect(textoEditada(new Date(2026, 8, 1, 9, 0).toISOString(), agora)).toBe("editada em 01/09/2026");
    expect(textoEditada("lixo", agora)).toBe("");
  });
});

describe("prévia", () => {
  it("transforma wikilinks em links com esquema próprio", () => {
    expect(prepararPrevia("Veja [[Planilha de SLAs]] e [[Outra nota|este texto]].")).toBe(
      "Veja [Planilha de SLAs](wikilink:Planilha%20de%20SLAs) e [este texto](wikilink:Outra%20nota).",
    );
    expect(prepararPrevia("sem links")).toBe("sem links");
  });

  it("detecta prévia longa", () => {
    expect(previaEhLonga("a\nb")).toBe(false);
    expect(previaEhLonga(["1", "2", "3", "4", "5", "6", "7"].join("\n"))).toBe(true);
    expect(previaEhLonga("x".repeat(400))).toBe(true);
  });
});

describe("caminho relativo ao cofre", () => {
  it("devolve o caminho dentro do cofre, com barras normais", () => {
    expect(caminhoRelativoAoCofre("C:\\Users\\Eu\\Cofre\\Sticky Notes", "C:\\Users\\Eu\\Cofre")).toBe("Sticky Notes");
    expect(caminhoRelativoAoCofre("C:/Users/Eu/Cofre/A/B/", "C:/Users/Eu/Cofre/")).toBe("A/B");
  });

  it("ignora a caixa das letras no Windows", () => {
    expect(caminhoRelativoAoCofre("c:\\users\\eu\\cofre\\Notas", "C:\\Users\\Eu\\Cofre")).toBe("Notas");
  });

  it("recusa pasta fora do cofre, o próprio cofre e nomes parecidos", () => {
    expect(caminhoRelativoAoCofre("C:\\Outra", "C:\\Users\\Eu\\Cofre")).toBeNull();
    expect(caminhoRelativoAoCofre("C:\\Users\\Eu\\Cofre", "C:\\Users\\Eu\\Cofre")).toBeNull();
    expect(caminhoRelativoAoCofre("C:\\Users\\Eu\\Cofre2\\X", "C:\\Users\\Eu\\Cofre")).toBeNull();
  });
});

describe("plural", () => {
  it("usa singular só com 1", () => {
    expect(contar(1, "nota", "notas")).toBe("1 nota");
    expect(contar(0, "nota", "notas")).toBe("0 notas");
    expect(contar(4, "pendente", "pendentes")).toBe("4 pendentes");
  });
});

describe("mudanças ao vivo", () => {
  it("aplica nota nova, atualizada e excluída", () => {
    const a = nota("a", "A");
    const b = nota("b", "B");
    expect(aplicarMudancaNota([a], { nota: b }).map((n) => n.id)).toEqual(["a", "b"]);
    const a2 = nota("a", "A novo");
    expect(aplicarMudancaNota([a, b], { nota: a2 })[0].titulo).toBe("A novo");
    expect(aplicarMudancaNota([a, b], { excluida: "a" }).map((n) => n.id)).toEqual(["b"]);
  });

  it("reconhece caminhos dentro da pasta das notas", () => {
    expect(caminhoNaPasta("Sticky Notes/Nota.md", "Sticky Notes")).toBe(true);
    expect(caminhoNaPasta("sticky notes/Nota.md", "Sticky Notes/")).toBe(true);
    expect(caminhoNaPasta("Sticky Notes", "Sticky Notes")).toBe(true);
    expect(caminhoNaPasta("Sticky Notes 2/Nota.md", "Sticky Notes")).toBe(false);
    expect(caminhoNaPasta("Outra/Nota.md", "Sticky Notes")).toBe(false);
    expect(caminhoNaPasta("Nota.md", "")).toBe(false);
  });

  it("a mudança do cofre afeta a pasta quando toca nela ou é desconhecida", () => {
    expect(mudancaAfetaPasta({ caminhos: ["Outra/a.md"], tudo: false }, "Sticky Notes")).toBe(false);
    expect(mudancaAfetaPasta({ caminhos: ["Sticky Notes/a.md"], tudo: false }, "Sticky Notes")).toBe(true);
    expect(mudancaAfetaPasta({ caminhos: [], tudo: true }, "Sticky Notes")).toBe(true);
  });
});
