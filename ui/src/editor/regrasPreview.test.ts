import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { criarParser } from "./markdown";
import { calcularMarcas, textoInternoDoBloco } from "./regrasPreview";
import type { Faixa, MarcaPreview, OpcoesPreview } from "./regrasPreview";

/** Calcula as marcas do texto com o cursor (posição ou lista de seleções). */
function marcas(
  texto: string,
  cursor: number | Faixa[],
  opcoes: OpcoesPreview = { modo: "preview" },
): MarcaPreview[] {
  const selecoes = typeof cursor === "number" ? [{ from: cursor, to: cursor }] : cursor;
  return calcularMarcas(
    Text.of(texto.split("\n")),
    criarParser().parse(texto),
    selecoes,
    null,
    opcoes,
  );
}

/** Trechos de texto ocultados. */
function ocultos(texto: string, lista: MarcaPreview[]): string[] {
  return lista.flatMap((m) => (m.tipo === "ocultar" ? [texto.slice(m.de, m.ate)] : []));
}

/** Trechos cobertos por uma classe (a classe precisa estar na string de classes). */
function comClasse(texto: string, lista: MarcaPreview[], nome: string): string[] {
  return lista.flatMap((m) =>
    m.tipo === "classe" && m.classe.split(" ").includes(nome) ? [texto.slice(m.de, m.ate)] : [],
  );
}

/** Classes de linha aplicadas à linha que começa na posição dada. */
function classesDaLinha(lista: MarcaPreview[], posicao: number): string[] {
  return lista.flatMap((m) =>
    m.tipo === "linha" && m.posicao === posicao ? m.classe.split(" ") : [],
  );
}

/** Marcas de um tipo. */
function doTipo<T extends MarcaPreview["tipo"]>(
  lista: MarcaPreview[],
  tipo: T,
): Extract<MarcaPreview, { tipo: T }>[] {
  return lista.filter((m): m is Extract<MarcaPreview, { tipo: T }> => m.tipo === tipo);
}

describe("regras do live preview", () => {
  it("oculta os marcadores de negrito fora do cursor", () => {
    const texto = "um **forte** fim";
    const lista = marcas(texto, 0);
    expect(ocultos(texto, lista)).toEqual(["**", "**"]);
    expect(comClasse(texto, lista, "cm-aie-negrito")).toEqual(["forte"]);
  });

  it("mostra os marcadores quando o cursor toca o trecho", () => {
    const texto = "um **forte** fim";
    // Na borda do elemento também conta como toque.
    expect(ocultos(texto, marcas(texto, 3))).toEqual([]);
    expect(ocultos(texto, marcas(texto, 12))).toEqual([]);
    const lista = marcas(texto, 7);
    expect(ocultos(texto, lista)).toEqual([]);
    expect(comClasse(texto, lista, "cm-aie-negrito")).toEqual(["forte"]);
    // Itálico e tachado seguem a mesma regra.
    const outro = "a *b* ~~c~~ `d`";
    const fora = marcas(outro, 0);
    expect(ocultos(outro, fora)).toEqual(["*", "*", "~~", "~~", "`", "`"]);
    expect(comClasse(outro, fora, "cm-aie-italico")).toEqual(["b"]);
    expect(comClasse(outro, fora, "cm-aie-tachado")).toEqual(["c"]);
    expect(comClasse(outro, fora, "cm-aie-codigo-inline")).toEqual(["d"]);
  });

  it("título ganha classe de linha e oculta o # com espaço", () => {
    const texto = "corpo\n## Título\n### Outro ##";
    const lista = marcas(texto, 0);
    expect(classesDaLinha(lista, 6)).toEqual(["cm-aie-h2"]);
    expect(classesDaLinha(lista, 16)).toEqual(["cm-aie-h3"]);
    expect(ocultos(texto, lista)).toEqual(["## ", "### ", " ##"]);
    // Setext: classe nas linhas de texto e no sublinhado, sem ocultar.
    const setext = "Grande\n===\n\nMédio\n---";
    const listaSetext = marcas(setext, 0);
    expect(classesDaLinha(listaSetext, 0)).toEqual(["cm-aie-h1"]);
    expect(classesDaLinha(listaSetext, 7)).toEqual(["cm-aie-setext-sublinhado"]);
    expect(classesDaLinha(listaSetext, 12)).toEqual(["cm-aie-h2"]);
    expect(classesDaLinha(listaSetext, 18)).toEqual(["cm-aie-setext-sublinhado"]);
    expect(ocultos(setext, listaSetext)).toEqual([]);
  });

  it("título com o cursor na linha mostra o #", () => {
    const texto = "corpo\n## Título";
    const lista = marcas(texto, texto.length);
    expect(classesDaLinha(lista, 6)).toEqual(["cm-aie-h2"]);
    expect(ocultos(texto, lista)).toEqual([]);
  });

  it("link markdown oculta colchetes e url", () => {
    const texto = 'veja [site](http://x.com "t") e http://y.com';
    const lista = marcas(texto, 0);
    expect(ocultos(texto, lista)).toEqual(["[", '](http://x.com "t")']);
    expect(comClasse(texto, lista, "cm-aie-link")).toEqual(["site"]);
    // AIE-41: o link externo leva o destino em data-href e a URL solta vira mini card.
    const link = lista.find((m) => m.tipo === "classe" && m.classe === "cm-aie-link");
    expect(link && link.tipo === "classe" ? link.atributos : null).toEqual({
      "data-href": "http://x.com",
    });
    expect(comClasse(texto, lista, "cm-aie-url")).toEqual([]);
    expect(doTipo(lista, "chipLink").map((m) => [texto.slice(m.de, m.ate), m.url])).toEqual([
      ["http://y.com", "http://y.com"],
    ]);
    // Cursor na URL solta: volta o texto bruto, com data-href para o Ctrl + clique.
    const naUrl = marcas(texto, texto.length);
    expect(doTipo(naUrl, "chipLink")).toEqual([]);
    expect(comClasse(texto, naUrl, "cm-aie-url")).toEqual(["http://y.com"]);
    const tocado = marcas(texto, 8);
    expect(ocultos(texto, tocado)).toEqual([]);
    expect(comClasse(texto, tocado, "cm-aie-link-bruto")).toEqual(['[site](http://x.com "t")']);
    // Imagem: mesma regra com classes próprias.
    const imagem = "x ![alt](i.png)";
    expect(ocultos(imagem, marcas(imagem, 0))).toEqual(["![", "](i.png)"]);
    expect(comClasse(imagem, marcas(imagem, 0), "cm-aie-imagem-alt")).toEqual(["alt"]);
    expect(comClasse(imagem, marcas(imagem, 5), "cm-aie-imagem")).toEqual(["![alt](i.png)"]);
  });

  it("wikilink sem apelido oculta os colchetes e marca o alvo", () => {
    const texto = "veja [[Nota#Seção]] agora";
    const lista = marcas(texto, 0);
    expect(ocultos(texto, lista)).toEqual(["[[", "]]"]);
    const classes = doTipo(lista, "classe");
    expect(classes).toEqual([
      {
        tipo: "classe",
        de: 7,
        ate: 17,
        classe: "cm-aie-wikilink",
        atributos: { "data-alvo": "Nota#Seção" },
      },
    ]);
    const tocado = marcas(texto, 10);
    expect(ocultos(texto, tocado)).toEqual([]);
    expect(comClasse(texto, tocado, "cm-aie-wikilink-bruto")).toEqual(["[[Nota#Seção]]"]);
  });

  it("wikilink com apelido mostra só o apelido", () => {
    const texto = "veja [[Nota|apelido]] agora";
    const lista = marcas(texto, 0);
    expect(ocultos(texto, lista)).toEqual(["[[Nota|", "]]"]);
    expect(comClasse(texto, lista, "cm-aie-wikilink")).toEqual(["apelido"]);
    const classe = doTipo(lista, "classe")[0];
    expect(classe.atributos).toEqual({ "data-alvo": "Nota" });
  });

  it("wikilink não resolvido recebe a classe pendente", () => {
    const texto = "[[Existe]] [[Falta#Seção]] [[#Local]] [[Talvez]]";
    const consultados: string[] = [];
    const resolvido = (alvo: string): boolean | undefined => {
      consultados.push(alvo);
      if (alvo === "Existe") return true;
      if (alvo === "Falta") return false;
      return undefined;
    };
    const lista = marcas(texto, texto.length + 1, { modo: "preview", resolvido });
    expect(comClasse(texto, lista, "cm-aie-wikilink-pendente")).toEqual(["Falta#Seção"]);
    expect(comClasse(texto, lista, "cm-aie-wikilink")).toEqual([
      "Existe",
      "Falta#Seção",
      "#Local",
      "Talvez",
    ]);
    // Alvo vazio ("[[#Local]]") não é consultado: conta como resolvido.
    expect(consultados).toEqual(["Existe", "Falta", "Talvez"]);
  });

  it("embed vira etiqueta", () => {
    const texto = "antes ![[figura.png|200]]";
    const lista = marcas(texto, 0);
    expect(ocultos(texto, lista)).toEqual(["![[", "|200]]"]);
    expect(doTipo(lista, "classe")).toEqual([
      {
        tipo: "classe",
        de: 9,
        ate: 19,
        classe: "cm-aie-embed",
        atributos: { "data-alvo": "figura.png" },
      },
    ]);
    expect(doTipo(lista, "embedMidia")).toEqual([
      {
        tipo: "embedMidia",
        posicao: texto.length,
        alvo: "figura.png",
        legenda: null,
        larguraPx: 200,
        ehImagemMarkdown: false,
      },
    ]);
    const tocado = marcas(texto, 12);
    expect(ocultos(texto, tocado)).toEqual([]);
    expect(comClasse(texto, tocado, "cm-aie-embed-bruto")).toEqual(["![[figura.png|200]]"]);
  });

  it("apenas embeds ![[...]] emitem embedMidia; wikilinks [[...]] ficam inline", () => {
    const texto = [
      "Links [[Nota]] [[doc.pdf]] [[foto.png]]",
      "Embeds ![[Nota]] ![[doc.pdf]] ![[audio.mp3]] ![[video.mp4]] ![[dados.xlsx]] ![[foto.png|Legenda|300]]",
    ].join("\n");
    const lista = marcas(texto, 0);
    const embeds = doTipo(lista, "embedMidia");
    expect(embeds.map((e) => ({ alvo: e.alvo, legenda: e.legenda, larguraPx: e.larguraPx }))).toEqual([
      { alvo: "Nota", legenda: null, larguraPx: null },
      { alvo: "doc.pdf", legenda: null, larguraPx: null },
      { alvo: "audio.mp3", legenda: null, larguraPx: null },
      { alvo: "video.mp4", legenda: null, larguraPx: null },
      { alvo: "dados.xlsx", legenda: null, larguraPx: null },
      { alvo: "foto.png", legenda: "Legenda", larguraPx: 300 },
    ]);
  });

  it("tarefa vira widget e a marcada ganha classe", () => {
    const texto = "- [ ] aberta\n- [x] feita\n\nfim";
    const lista = marcas(texto, texto.length);
    expect(doTipo(lista, "tarefa")).toEqual([
      { tipo: "tarefa", de: 2, ate: 5, marcada: false, rotulo: "aberta" },
      { tipo: "tarefa", de: 15, ate: 18, marcada: true, rotulo: "feita" },
    ]);
    // Em item de tarefa o "- " some em vez de virar bolinha.
    expect(ocultos(texto, lista)).toEqual(["- ", "- "]);
    expect(doTipo(lista, "marcador")).toEqual([]);
    expect(comClasse(texto, lista, "cm-aie-tarefa-feita")).toEqual([" feita"]);
    // Cursor dentro do marcador: volta a ser texto.
    const dentro = marcas(texto, 3);
    expect(doTipo(dentro, "tarefa")).toEqual([{ tipo: "tarefa", de: 15, ate: 18, marcada: true, rotulo: "feita" }]);
    // Seleção que cobre exatamente o marcador também.
    const exato = marcas(texto, [{ from: 15, to: 18 }]);
    expect(doTipo(exato, "tarefa")).toEqual([{ tipo: "tarefa", de: 2, ate: 5, marcada: false, rotulo: "aberta" }]);
    // Cursor na borda do marcador: widget continua, "- " aparece.
    const borda = marcas(texto, 5);
    expect(doTipo(borda, "tarefa")).toHaveLength(2);
    expect(ocultos(texto, borda)).toEqual(["- "]);
  });

  it("marcador de lista vira bolinha e volta com o cursor", () => {
    const texto = "- um\n  - dois\n\n1. três\n\nfim";
    const lista = marcas(texto, texto.length);
    expect(doTipo(lista, "marcador")).toEqual([
      { tipo: "marcador", de: 0, ate: 1 },
      { tipo: "marcador", de: 7, ate: 8 },
    ]);
    expect(comClasse(texto, lista, "cm-aie-marca-lista")).toEqual(["1."]);
    expect(doTipo(lista, "linha").filter((m) => m.classe === "cm-aie-lista")).toEqual([
      { tipo: "linha", posicao: 0, classe: "cm-aie-lista", atributos: { style: "--aie-nivel: 1" } },
      { tipo: "linha", posicao: 5, classe: "cm-aie-lista", atributos: { style: "--aie-nivel: 2" } },
      { tipo: "linha", posicao: 15, classe: "cm-aie-lista", atributos: { style: "--aie-nivel: 1" } },
    ]);
    const tocado = marcas(texto, 2);
    expect(doTipo(tocado, "marcador")).toEqual([{ tipo: "marcador", de: 7, ate: 8 }]);
  });

  it("citação oculta o > e callout ganha classes", () => {
    const texto = "> uma\n> duas\n\nfim";
    const lista = marcas(texto, texto.length);
    expect(classesDaLinha(lista, 0)).toEqual(["cm-aie-citacao"]);
    expect(classesDaLinha(lista, 6)).toEqual(["cm-aie-citacao"]);
    expect(ocultos(texto, lista)).toEqual(["> ", "> "]);
    expect(ocultos(texto, marcas(texto, 8))).toEqual(["> "]);

    const callout = "> [!Warning]- Cuidado\n> corpo\n\nfim";
    const listaCallout = marcas(callout, callout.length);
    expect(classesDaLinha(listaCallout, 0)).toEqual([
      "cm-aie-citacao",
      "cm-aie-callout",
      "cm-aie-callout-warning",
      "cm-aie-callout-titulo",
    ]);
    expect(classesDaLinha(listaCallout, 22)).toEqual([
      "cm-aie-citacao",
      "cm-aie-callout",
      "cm-aie-callout-warning",
      "cm-aie-callout-corpo-fechado",
    ]);
    expect(doTipo(listaCallout, "calloutCabecalho")).toEqual([
      {
        tipo: "calloutCabecalho",
        de: 2,
        ate: 14,
        tipoCallout: "warning",
        tituloPadrao: null,
        colapso: "fechado",
        posicaoSinal: 12,
      },
    ]);
    // O "[!Warning]" não é tratado como link.
    expect(ocultos(callout, listaCallout)).toEqual(["> ", "> "]);
    expect(comClasse(callout, listaCallout, "cm-aie-link")).toEqual([]);
  });

  it("bloco de código ganha classes de linha e nada dentro é decorado", () => {
    const texto = "```js\nconst a = `x` + **b** [[Nota]] #tag\nfim\n```\ndepois";
    // Com o cursor fora do bloco: cercas colapsadas, cantos nas linhas de código.
    const lista = marcas(texto, texto.length);
    expect(classesDaLinha(lista, 0)).toEqual([
      "cm-aie-codigo",
      "cm-aie-codigo-inicio",
      "cm-aie-codigo-cerca-linha",
    ]);
    expect(classesDaLinha(lista, 6)).toEqual(["cm-aie-codigo", "cm-aie-codigo-topo"]);
    const linhaFim = texto.indexOf("fim\n");
    expect(classesDaLinha(lista, linhaFim)).toEqual(["cm-aie-codigo", "cm-aie-codigo-base"]);
    expect(classesDaLinha(lista, linhaFim + 4)).toEqual([
      "cm-aie-codigo",
      "cm-aie-codigo-fim",
      "cm-aie-codigo-cerca-linha",
    ]);
    expect(classesDaLinha(lista, texto.indexOf("depois"))).toEqual([]);
    expect(comClasse(texto, lista, "cm-aie-codigo-cerca")).toEqual(["```", "js", "```"]);
    // Nada além das cercas, das classes de linha e do botão de copiar.
    expect(lista.filter((m) => !["linha", "classe", "copiar"].includes(m.tipo))).toEqual([]);
    expect(doTipo(lista, "classe").map((m) => m.classe)).toEqual([
      "cm-aie-codigo-cerca",
      "cm-aie-codigo-cerca",
      "cm-aie-codigo-cerca",
    ]);
    expect(doTipo(lista, "copiar")).toHaveLength(1);
  });

  it("cercas do bloco de código são colapsadas fora do cursor", () => {
    const texto = "antes\n```js\na\nb\n```\ndepois";
    const abertura = texto.indexOf("```js");
    const fechamento = texto.lastIndexOf("```");
    const lista = marcas(texto, 0);
    expect(classesDaLinha(lista, abertura)).toContain("cm-aie-codigo-cerca-linha");
    expect(classesDaLinha(lista, fechamento)).toContain("cm-aie-codigo-cerca-linha");
    // Os cantos passam para a primeira e a última linha de código.
    const a = texto.indexOf("a\n");
    const b = texto.indexOf("b\n");
    expect(classesDaLinha(lista, a)).toEqual(["cm-aie-codigo", "cm-aie-codigo-topo"]);
    expect(classesDaLinha(lista, b)).toEqual(["cm-aie-codigo", "cm-aie-codigo-base"]);
    // O texto das cercas não é apagado nem substituído.
    expect(doTipo(lista, "ocultar")).toEqual([]);
    // Bloco de uma linha de código acumula topo e base.
    const uma = "```\nx\n```\nz";
    expect(classesDaLinha(marcas(uma, uma.length), 4)).toEqual([
      "cm-aie-codigo",
      "cm-aie-codigo-topo",
      "cm-aie-codigo-base",
    ]);
    // A posição do botão é a primeira linha de código (a abertura está colapsada).
    expect(doTipo(lista, "copiar")[0].posicao).toBe(a);
  });

  it("cercas do bloco de código voltam quando o cursor toca o bloco", () => {
    const texto = "antes\n```js\na\nb\n```\ndepois";
    const abertura = texto.indexOf("```js");
    const fechamento = texto.lastIndexOf("```");
    const a = texto.indexOf("a\n");
    const posicoes = [
      abertura, // início da abertura
      a, // dentro do código
      fechamento + 3, // fim do fechamento
    ];
    for (const pos of posicoes) {
      const lista = marcas(texto, pos);
      expect(classesDaLinha(lista, abertura)).toEqual([
        "cm-aie-codigo",
        "cm-aie-codigo-inicio",
      ]);
      expect(classesDaLinha(lista, fechamento)).toEqual(["cm-aie-codigo", "cm-aie-codigo-fim"]);
      expect(classesDaLinha(lista, a)).toEqual(["cm-aie-codigo"]);
      expect(doTipo(lista, "copiar")[0].posicao).toBe(abertura);
    }
    // Uma seleção que só passa pelo bloco também conta.
    const selecao = marcas(texto, [{ from: 0, to: a }]);
    expect(classesDaLinha(selecao, abertura)).not.toContain("cm-aie-codigo-cerca-linha");
    // Cursor na linha logo depois do fechamento não toca o bloco.
    const fora = marcas(texto, texto.indexOf("depois"));
    expect(classesDaLinha(fora, abertura)).toContain("cm-aie-codigo-cerca-linha");
  });

  it("bloco de código emite a marca de copiar com o conteúdo interno", () => {
    const texto = "```js\nconst a = 1;\nfim\n```\ndepois";
    const de = texto.indexOf("const");
    const ate = texto.indexOf("\n```\n");
    for (const cursor of [texto.length, 8]) {
      const copiar = doTipo(marcas(texto, cursor), "copiar");
      expect(copiar).toHaveLength(1);
      expect(copiar[0].de).toBe(de);
      expect(copiar[0].ate).toBe(ate);
      expect(texto.slice(copiar[0].de, copiar[0].ate)).toBe("const a = 1;\nfim");
      expect(copiar[0].linguagem).toBe("js");
    }
    // Uma marca só por bloco, mesmo com dois blocos.
    const dois = "```\na\n```\n\n```py\nb\n```";
    expect(doTipo(marcas(dois, dois.length), "copiar").map((m) => m.linguagem)).toEqual([
      null,
      "py",
    ]);
  });

  it("bloco de código sem linguagem e vazio", () => {
    const semLinguagem = "```\nx\n```\nz";
    const comum = doTipo(marcas(semLinguagem, semLinguagem.length), "copiar");
    expect(comum).toEqual([{ tipo: "copiar", posicao: 4, de: 4, ate: 5, linguagem: null }]);
    // Bloco vazio: de === ate e as cercas ficam visíveis (colapsar o faria sumir).
    const vazio = "a\n\n```\n```\nb";
    const lista = marcas(vazio, 0);
    const copiar = doTipo(lista, "copiar");
    expect(copiar).toHaveLength(1);
    expect(copiar[0].de).toBe(copiar[0].ate);
    expect(copiar[0].linguagem).toBeNull();
    expect(vazio.slice(copiar[0].de, copiar[0].ate)).toBe("");
    expect(lista.some((m) => m.tipo === "linha" && m.classe === "cm-aie-codigo-cerca-linha")).toBe(
      false,
    );
    expect(classesDaLinha(lista, 3)).toEqual(["cm-aie-codigo", "cm-aie-codigo-inicio"]);
    expect(classesDaLinha(lista, 7)).toEqual(["cm-aie-codigo", "cm-aie-codigo-fim"]);
  });

  it("bloco de código sem fechamento não colapsa o fechamento", () => {
    const texto = "antes\n\n```js\nlinha 1\nlinha 2";
    const abertura = texto.indexOf("```js");
    const l1 = texto.indexOf("linha 1");
    const l2 = texto.indexOf("linha 2");
    const lista = marcas(texto, 0);
    // A abertura colapsa (há código); não existe linha de fechamento.
    expect(classesDaLinha(lista, abertura)).toContain("cm-aie-codigo-cerca-linha");
    expect(classesDaLinha(lista, l1)).toEqual(["cm-aie-codigo", "cm-aie-codigo-topo"]);
    expect(classesDaLinha(lista, l2)).toEqual(["cm-aie-codigo", "cm-aie-codigo-base"]);
    expect(
      lista.filter((m) => m.tipo === "linha" && m.classe === "cm-aie-codigo-cerca-linha"),
    ).toHaveLength(1);
    const copiar = doTipo(lista, "copiar");
    expect(copiar).toHaveLength(1);
    expect(texto.slice(copiar[0].de, copiar[0].ate)).toBe("linha 1\nlinha 2");
    // Com o cursor no bloco a abertura aparece e a última linha de código fecha o bloco.
    const tocado = marcas(texto, l2);
    expect(classesDaLinha(tocado, abertura)).toEqual(["cm-aie-codigo", "cm-aie-codigo-inicio"]);
    expect(classesDaLinha(tocado, l2)).toEqual(["cm-aie-codigo", "cm-aie-codigo-fim"]);
    // Só a abertura: nada colapsa.
    const soAbertura = "```js";
    const solta = marcas(soAbertura, 0);
    expect(classesDaLinha(solta, 0)).toEqual([
      "cm-aie-codigo",
      "cm-aie-codigo-inicio",
      "cm-aie-codigo-fim",
    ]);
    expect(doTipo(solta, "copiar")).toHaveLength(1);
  });

  it("modo fonte não emite marca de copiar", () => {
    const texto = "```js\na\n```\nfim";
    const lista = marcas(texto, texto.length, { modo: "fonte" });
    expect(doTipo(lista, "copiar")).toEqual([]);
    // As cercas continuam visíveis e os cantos ficam nelas.
    expect(classesDaLinha(lista, 0)).toEqual(["cm-aie-codigo", "cm-aie-codigo-inicio"]);
    expect(classesDaLinha(lista, 6)).toEqual(["cm-aie-codigo"]);
    expect(classesDaLinha(lista, 8)).toEqual(["cm-aie-codigo", "cm-aie-codigo-fim"]);
    expect(lista.some((m) => m.tipo === "linha" && m.classe.includes("cerca-linha"))).toBe(false);
  });

  it("texto interno do bloco exclui as cercas", () => {
    const texto = "x\n\n```js\numa\n\ndois\n```\n\ny";
    const doc = Text.of(texto.split("\n"));
    const no = criarParser().parse(texto).topNode.getChild("FencedCode");
    expect(no).not.toBeNull();
    if (!no) return;
    expect(textoInternoDoBloco(doc, no)).toBe("uma\n\ndois");
    const vazio = "```\n```";
    const noVazio = criarParser().parse(vazio).topNode.getChild("FencedCode");
    if (!noVazio) throw new Error("FencedCode esperado");
    expect(textoInternoDoBloco(Text.of(vazio.split("\n")), noVazio)).toBe("");
  });

  it("régua vira widget e com o cursor fica bruta", () => {
    const texto = "antes\n\n***\n\ndepois";
    const fora = marcas(texto, 0);
    expect(doTipo(fora, "regua")).toEqual([{ tipo: "regua", de: 7, ate: 10 }]);
    expect(classesDaLinha(fora, 7)).toEqual(["cm-aie-linha-regua"]);
    const tocado = marcas(texto, 8);
    expect(doTipo(tocado, "regua")).toEqual([]);
    expect(classesDaLinha(tocado, 7)).toEqual(["cm-aie-linha-regua"]);
    expect(comClasse(texto, tocado, "cm-aie-regua-bruta")).toEqual(["***"]);
  });

  it("frontmatter vira marca de bloco no modo preview", () => {
    const texto = "---\ntitulo: A\n---\n# Corpo";
    const lista = marcas(texto, texto.length);
    expect(doTipo(lista, "frontmatter")).toEqual([{ tipo: "frontmatter", de: 0, ate: 17 }]);
    // Nada mais dentro do bloco.
    expect(lista.filter((m) => m.tipo !== "frontmatter" && posicao(m) < 17)).toEqual([]);
    // No modo fonte, só as classes de linha.
    const fonte = marcas(texto, texto.length, { modo: "fonte" });
    expect(doTipo(fonte, "frontmatter")).toEqual([]);
    expect(classesDaLinha(fonte, 0)).toEqual(["cm-aie-frontmatter-fonte"]);
    expect(classesDaLinha(fonte, 4)).toEqual(["cm-aie-frontmatter-fonte"]);
    expect(classesDaLinha(fonte, 14)).toEqual(["cm-aie-frontmatter-fonte"]);
  });

  it("tabela bruta ganha classe nas barras das linhas", () => {
    const texto = "| a | **b** |\n| --- | :-: |\n| 1 | 2 |\n\nfim";
    const separador = texto.indexOf("| ---");
    const corpo = texto.indexOf("| 1");
    // Cursor dentro da tabela: as regras puras continuam emitindo só classes.
    const lista = marcas(texto, corpo + 2);
    expect(classesDaLinha(lista, 0)).toEqual(["cm-aie-tabela"]);
    expect(classesDaLinha(lista, separador)).toEqual(["cm-aie-tabela", "cm-aie-tabela-delimitador"]);
    expect(classesDaLinha(lista, corpo)).toEqual(["cm-aie-tabela"]);
    // Três barras no cabeçalho e três na linha; a linha separadora não entra.
    const barras = doTipo(lista, "classe").filter((m) => m.classe === "cm-aie-tabela-barra");
    expect(barras.map((m) => texto.slice(m.de, m.ate))).toEqual(["|", "|", "|", "|", "|", "|"]);
    expect(barras.every((m) => m.de < separador || m.de >= corpo)).toBe(true);
    // O inline das células segue as regras de sempre.
    expect(comClasse(texto, lista, "cm-aie-negrito")).toEqual(["b"]);
    // Nenhuma marca de bloco: o widget da tabela não nasce aqui.
    expect(lista.filter((m) => !["linha", "classe", "ocultar"].includes(m.tipo))).toEqual([]);
  });

  it("tabela dentro de citação continua como texto", () => {
    const texto = "> | a | b |\n> | - | - |\n> | 1 | 2 |\n\nfim";
    const lista = marcas(texto, texto.length);
    const inicios = [0, texto.indexOf("> | -"), texto.indexOf("> | 1")];
    for (const inicio of inicios) {
      expect(classesDaLinha(lista, inicio)).toContain("cm-aie-citacao");
      expect(classesDaLinha(lista, inicio)).toContain("cm-aie-tabela");
    }
    expect(comClasse(texto, lista, "cm-aie-tabela-barra")).toHaveLength(6);
    // Só os ">" somem; as barras e as células ficam no texto.
    expect(ocultos(texto, lista)).toEqual(["> ", "> ", "> "]);
    expect(lista.every((m) => ["linha", "classe", "ocultar"].includes(m.tipo))).toBe(true);
  });

  it("modo fonte não gera ocultações", () => {
    const texto = [
      "---",
      "a: 1",
      "---",
      "# Título **forte** [[Nota|apelido]] ![[img.png]] [l](u)",
      "- [ ] tarefa",
      "- item",
      "> [!note] callout",
      "---",
      "```",
      "codigo",
      "```",
    ].join("\n");
    const lista = marcas(texto, texto.length, { modo: "fonte" });
    const proibidos = ["ocultar", "tarefa", "marcador", "regua", "frontmatter"];
    expect(lista.filter((m) => proibidos.includes(m.tipo))).toEqual([]);
    expect(lista.every((m) => m.tipo === "classe" || m.tipo === "linha")).toBe(true);
    expect(lista.some((m) => m.tipo === "linha" && m.classe === "cm-aie-codigo")).toBe(true);
  });

  it("etiqueta e destaque ganham classe", () => {
    const texto = "texto #projeto/ai e ==importante== fim";
    const lista = marcas(texto, 0);
    expect(comClasse(texto, lista, "cm-aie-etiqueta")).toEqual(["#projeto/ai"]);
    expect(comClasse(texto, lista, "cm-aie-destaque")).toEqual(["importante"]);
    expect(ocultos(texto, lista)).toEqual(["==", "=="]);
    expect(ocultos(texto, marcas(texto, 22))).toEqual([]);
  });

  it("comentário fica visível e esmaecido", () => {
    const texto = "a %%nota interna%% b";
    const lista = marcas(texto, 0);
    expect(ocultos(texto, lista)).toEqual([]);
    expect(comClasse(texto, lista, "cm-aie-comentario")).toEqual(["%%nota interna%%"]);
  });

  it("faixa visível limita o trabalho", () => {
    const paragrafos = Array.from({ length: 50 }, (_, i) => `linha **${i}** e [[N${i}]]`);
    const texto = paragrafos.join("\n\n");
    const doc = Text.of(texto.split("\n"));
    const arvore = criarParser().parse(texto);
    const tudo = calcularMarcas(doc, arvore, [], null, { modo: "preview" });
    const inicio = texto.indexOf("linha **10**");
    const fim = inicio + paragrafos[10].length;
    const parcial = calcularMarcas(doc, arvore, [], { from: inicio, to: fim }, { modo: "preview" });
    expect(parcial.length).toBeGreaterThan(0);
    expect(parcial.length).toBeLessThan(tudo.length / 10);
    expect(parcial.every((m) => posicao(m) >= inicio - 2 && posicao(m) <= fim + 2)).toBe(true);
    expect(comClasse(texto, parcial, "cm-aie-negrito")).toEqual(["10"]);
    // Linhas de blocos grandes também ficam limitadas à faixa.
    const codigo = ["```", ...Array.from({ length: 200 }, (_, i) => `l${i}`), "```"].join("\n");
    const docCodigo = Text.of(codigo.split("\n"));
    const linha100 = docCodigo.line(100);
    const linhas = calcularMarcas(
      docCodigo,
      criarParser().parse(codigo),
      [],
      { from: linha100.from, to: linha100.to },
      { modo: "preview" },
    ).filter((m) => m.tipo === "linha");
    expect(linhas).toEqual([{ tipo: "linha", posicao: linha100.from, classe: "cm-aie-codigo" }]);
  });

  it("nenhuma ocultação atravessa quebra de linha", () => {
    const texto = [
      "# Título com **negrito**",
      "> citação com [link",
      "> quebrado](http://x.com)",
      "> - [ ] tarefa na citação",
      "",
      "texto **que",
      "quebra** e [link que",
      "quebra](u) e [[Nota|apelido]]",
      "",
      "- item",
      "  - [x] sub",
      "",
      "Setext",
      "===",
    ].join("\n");
    const lista = marcas(texto, texto.length + 5);
    const ocultas = doTipo(lista, "ocultar");
    expect(ocultas.length).toBeGreaterThan(5);
    for (const m of ocultas) {
      expect(m.ate).toBeGreaterThan(m.de);
      expect(texto.slice(m.de, m.ate)).not.toContain("\n");
    }
  });

  it("seleção múltipla é considerada", () => {
    const texto = "**a** e **b** e **c**";
    const lista = marcas(texto, [
      { from: 2, to: 2 },
      { from: 18, to: 19 },
    ]);
    // Só o negrito do meio continua com os marcadores ocultos.
    expect(ocultos(texto, lista)).toEqual(["**", "**"]);
    expect(doTipo(lista, "ocultar")).toEqual([
      { tipo: "ocultar", de: 8, ate: 10 },
      { tipo: "ocultar", de: 11, ate: 13 },
    ]);
  });

  it("sublinhado oculta as tags fora do cursor e aplica a classe", () => {
    const texto = "a <u>b **c**</u> d";
    const lista = marcas(texto, 0);
    expect(ocultos(texto, lista)).toEqual(["<u>", "**", "**", "</u>"]);
    expect(comClasse(texto, lista, "cm-aie-sublinhado")).toEqual(["b **c**"]);
    expect(comClasse(texto, lista, "cm-aie-negrito")).toEqual(["c"]);
    expect(comClasse(texto, lista, "cm-aie-html-marca")).toEqual([]);
    // Sem estilo inline para o sublinhado.
    const sublinhado = doTipo(lista, "classe").find((m) => m.classe === "cm-aie-sublinhado");
    expect(sublinhado?.atributos).toBeUndefined();
  });

  it("cor da fonte aplica o estilo validado ao miolo", () => {
    const texto = 'x <font color="#FF0000">vermelho</font> y';
    const lista = marcas(texto, 0);
    expect(ocultos(texto, lista)).toEqual(['<font color="#FF0000">', "</font>"]);
    expect(doTipo(lista, "classe")).toEqual([
      { tipo: "classe", de: 24, ate: 32, classe: "cm-aie-fonte-cor", atributos: { style: "color:#ff0000" } },
    ]);
  });

  it("cor de fundo aplica o estilo validado ao miolo", () => {
    const texto = 'a <mark style="background:rgba(1, 2, 3, 0.2);">x</mark>';
    const lista = marcas(texto, 0);
    expect(ocultos(texto, lista)).toEqual(['<mark style="background:rgba(1, 2, 3, 0.2);">', "</mark>"]);
    const classes = doTipo(lista, "classe");
    expect(classes).toHaveLength(1);
    expect(classes[0]).toMatchObject({
      classe: "cm-aie-marca-cor",
      atributos: { style: "background-color:rgba(1, 2, 3, 0.2)" },
    });
    expect(texto.slice(classes[0].de, classes[0].ate)).toBe("x");
  });

  it("sobrescrito e subscrito ganham classe", () => {
    const texto = "x<sup>2</sup> e H<sub>2</sub>O";
    const lista = marcas(texto, 0);
    expect(comClasse(texto, lista, "cm-aie-sup")).toEqual(["2"]);
    expect(comClasse(texto, lista, "cm-aie-sub")).toEqual(["2"]);
    expect(ocultos(texto, lista)).toEqual(["<sup>", "</sup>", "<sub>", "</sub>"]);
  });

  it("center vira alinhamento de linha com tags ocultas", () => {
    const texto = "antes\n<center>meio *it*</center>\ndepois";
    const lista = marcas(texto, 0);
    expect(classesDaLinha(lista, 6)).toEqual(["cm-aie-alinhar-centro"]);
    expect(classesDaLinha(lista, 0)).toEqual([]);
    expect(ocultos(texto, lista)).toEqual(["<center>", "*", "*", "</center>"]);
    expect(comClasse(texto, lista, "cm-aie-italico")).toEqual(["it"]);
    // Nenhuma classe de miolo para alinhamento.
    expect(comClasse(texto, lista, "cm-aie-sublinhado")).toEqual([]);
  });

  it("p align vira alinhamento de linha", () => {
    const texto = '<p align="left">a</p>\n<p align="right">b</p>\n<p align="justify">c</p>';
    const lista = marcas(texto, texto.length);
    expect(classesDaLinha(lista, 0)).toEqual(["cm-aie-alinhar-esquerda"]);
    expect(classesDaLinha(lista, 22)).toEqual(["cm-aie-alinhar-direita"]);
    expect(classesDaLinha(lista, 45)).toEqual(["cm-aie-alinhar-justificar"]);
    // O cursor está na última linha: só as tags dela aparecem (esmaecidas).
    expect(ocultos(texto, lista)).toEqual(['<p align="left">', "</p>", '<p align="right">', "</p>"]);
    expect(comClasse(texto, lista, "cm-aie-html-marca")).toEqual(['<p align="justify">', "</p>"]);
  });

  it("com o cursor as tags aparecem esmaecidas e o miolo mantém o efeito", () => {
    const texto = 'x <font color="#2dc26b">verde</font> e <u>sub</u>';
    const lista = marcas(texto, 26);
    expect(ocultos(texto, lista)).toEqual(["<u>", "</u>"]);
    expect(comClasse(texto, lista, "cm-aie-html-marca")).toEqual(['<font color="#2dc26b">', "</font>"]);
    expect(doTipo(lista, "classe").find((m) => m.classe === "cm-aie-fonte-cor")).toMatchObject({
      atributos: { style: "color:#2dc26b" },
    });
    expect(comClasse(texto, lista, "cm-aie-fonte-cor")).toEqual(["verde"]);
    expect(comClasse(texto, lista, "cm-aie-sublinhado")).toEqual(["sub"]);
  });

  it("modo fonte não oculta tags html", () => {
    const texto = 'a <font color="#f00">x</font>\n<center>c</center>';
    const lista = marcas(texto, 0, { modo: "fonte" });
    expect(ocultos(texto, lista)).toEqual([]);
    expect(comClasse(texto, lista, "cm-aie-html-marca")).toEqual([
      '<font color="#f00">',
      "</font>",
      "<center>",
      "</center>",
    ]);
    expect(comClasse(texto, lista, "cm-aie-fonte-cor")).toEqual([]);
    expect(doTipo(lista, "linha")).toEqual([]);
    expect(lista.some((m) => (m.tipo === "classe" || m.tipo === "linha") && m.atributos)).toBe(false);
  });

  it("html com cor inválida fica como texto", () => {
    for (const texto of [
      '<font color="red">x</font>',
      '<font color="#f00;background:url(x)">x</font>',
      '<mark style="background:#f00;color:#000">x</mark>',
      '<p align="middle">x</p>',
    ]) {
      expect(marcas(texto, 0)).toEqual([]);
    }
  });
});

/** Posição de referência de uma marca. */
function posicao(m: MarcaPreview): number {
  return m.tipo === "linha" || m.tipo === "embedMidia" ? m.posicao : m.de;
}
