import { EditorSelection, EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import {
  TIPOS_CALLOUT,
  alinhar,
  alternarMatematicaInline,
  alternarSobrescrito,
  alternarSublinhado,
  alternarSubscrito,
  alternarTagHtml,
  aplicarCorFonte,
  aplicarCorFundo,
  inserirBlocoDeCodigo,
  inserirBlocoMatematico,
  inserirCallout,
  inserirEmbed,
  inserirLinkCompleto,
  limparFormatacao,
  limparFormatacaoTexto,
  montarCallout,
  removerCor,
  rgbParaHex,
  type Comando,
} from "./formatacaoAvancada";

/** Aplica o comando a um documento com a seleção dada e devolve o resultado. */
function aplicar(doc: string, anchor: number, head: number, comando: Comando) {
  let estado = EditorState.create({
    doc,
    selection: EditorSelection.single(anchor, head),
  });
  const aplicou = comando({
    state: estado,
    dispatch: (tr) => {
      estado = tr.state;
    },
  });
  const faixa = estado.selection.main;
  return {
    aplicou,
    doc: estado.doc.toString(),
    de: faixa.from,
    ate: faixa.to,
    selecionado: estado.sliceDoc(faixa.from, faixa.to),
  };
}

/** Seleciona o documento inteiro. */
function aplicarTudo(doc: string, comando: Comando) {
  return aplicar(doc, 0, doc.length, comando);
}

describe("sublinhado, sobrescrito e subscrito", () => {
  it("sublinhado envolve a seleção com <u>", () => {
    const r = aplicar("um texto aqui", 3, 8, alternarSublinhado);
    expect(r.doc).toBe("um <u>texto</u> aqui");
    expect(r.selecionado).toBe("texto");
  });

  it("sobrescrito e subscrito usam <sup> e <sub>", () => {
    expect(aplicar("x2", 1, 2, alternarSobrescrito).doc).toBe("x<sup>2</sup>");
    expect(aplicar("H2O", 1, 2, alternarSubscrito).doc).toBe("H<sub>2</sub>O");
  });

  it("remove o sublinhado quando a seleção está cercada por fora", () => {
    const r = aplicar("um <u>texto</u> aqui", 6, 11, alternarSublinhado);
    expect(r.doc).toBe("um texto aqui");
    expect(r.selecionado).toBe("texto");
  });

  it("remove o sublinhado quando a seleção já começa e termina com as tags", () => {
    const r = aplicar("um <u>texto</u> aqui", 3, 15, alternarSublinhado);
    expect(r.doc).toBe("um texto aqui");
    expect(r.selecionado).toBe("texto");
  });

  it("faixa vazia insere o par de tags com o cursor no meio", () => {
    const r = aplicar("ab", 1, 1, alternarSobrescrito);
    expect(r.doc).toBe("a<sup></sup>b");
    expect(r.de).toBe(6);
    expect(r.ate).toBe(6);
  });

  it("faixa vazia dentro de um par vazio remove o par", () => {
    const r = aplicar("a<sub></sub>b", 6, 6, alternarSubscrito);
    expect(r.doc).toBe("ab");
    expect(r.de).toBe(1);
  });

  it("alterna em várias faixas de uma vez", () => {
    let estado = EditorState.create({
      doc: "um dois tres",
      selection: EditorSelection.create([EditorSelection.range(0, 2), EditorSelection.range(8, 12)]),
      extensions: EditorState.allowMultipleSelections.of(true),
    });
    alternarTagHtml("u")({
      state: estado,
      dispatch: (tr) => {
        estado = tr.state;
      },
    });
    expect(estado.doc.toString()).toBe("<u>um</u> dois <u>tres</u>");
  });
});

describe("matemática", () => {
  it("matemática inline alterna $", () => {
    expect(aplicar("a b c", 2, 3, alternarMatematicaInline).doc).toBe("a $b$ c");
    expect(aplicar("a $b$ c", 3, 4, alternarMatematicaInline).doc).toBe("a b c");
  });

  it("bloco de matemática cerca o texto selecionado em linhas próprias", () => {
    const r = aplicarTudo("x = 1", inserirBlocoMatematico);
    expect(r.doc).toBe("$$\nx = 1\n$$");
  });

  it("bloco de matemática abre linha em branco antes se a linha anterior tem texto", () => {
    const r = aplicar("texto\nx = 1", 6, 11, inserirBlocoMatematico);
    expect(r.doc).toBe("texto\n\n$$\nx = 1\n$$");
  });

  it("bloco de matemática sem seleção insere $$ com o cursor na linha do meio", () => {
    const r = aplicar("", 0, 0, inserirBlocoMatematico);
    expect(r.doc).toBe("$$\n\n$$");
    expect(r.de).toBe(3);
  });

  it("repetir o bloco de matemática sobre o bloco selecionado o remove", () => {
    const primeira = aplicarTudo("x = 1", inserirBlocoMatematico);
    expect(primeira.selecionado).toBe("$$\nx = 1\n$$");
    const segunda = aplicar(primeira.doc, primeira.de, primeira.ate, inserirBlocoMatematico);
    expect(segunda.doc).toBe("x = 1");
    expect(segunda.selecionado).toBe("x = 1");
  });
});

describe("bloco de código", () => {
  it("com seleção cerca o texto com três crases em linhas próprias", () => {
    const r = aplicarTudo("let a = 1;", inserirBlocoDeCodigo());
    expect(r.doc).toBe("```\nlet a = 1;\n```");
  });

  it("escreve a linguagem na abertura", () => {
    const r = aplicarTudo("let a = 1;", inserirBlocoDeCodigo("ts"));
    expect(r.doc).toBe("```ts\nlet a = 1;\n```");
  });

  it("sem seleção insere a cerca com o cursor na linha do meio", () => {
    const r = aplicar("", 0, 0, inserirBlocoDeCodigo());
    expect(r.doc).toBe("```\n\n```");
    expect(r.de).toBe(4);
  });

  it("abre linha em branco antes e depois quando as linhas vizinhas têm texto", () => {
    const r = aplicar("antes\ncodigo\ndepois", 6, 12, inserirBlocoDeCodigo());
    expect(r.doc).toBe("antes\n\n```\ncodigo\n```\n\ndepois");
  });

  it("seleção no meio da linha leva o texto vizinho para linhas separadas", () => {
    const r = aplicar("abc def ghi", 4, 7, inserirBlocoDeCodigo());
    expect(r.doc).toBe("abc \n\n```\ndef\n```\n\n ghi");
  });

  it("não duplica linhas em branco que já existem", () => {
    const r = aplicar("antes\n\ncodigo\n\ndepois", 7, 13, inserirBlocoDeCodigo());
    expect(r.doc).toBe("antes\n\n```\ncodigo\n```\n\ndepois");
  });

  it("se a seleção é exatamente um bloco cercado, remove a cerca", () => {
    const r = aplicarTudo("```js\nlet a;\n```", inserirBlocoDeCodigo());
    expect(r.doc).toBe("let a;");
  });
});

describe("embed e link", () => {
  it("embed sem seleção insere ![[]] com o cursor no meio", () => {
    const r = aplicar("", 0, 0, inserirEmbed);
    expect(r.doc).toBe("![[]]");
    expect(r.de).toBe(3);
  });

  it("embed com seleção envolve o texto", () => {
    const r = aplicar("imagem.png", 0, 10, inserirEmbed);
    expect(r.doc).toBe("![[imagem.png]]");
    expect(r.selecionado).toBe("imagem.png");
  });

  it("link completo sem título não leva aspas", () => {
    const r = aplicar("veja ", 5, 5, inserirLinkCompleto({ texto: "site", url: "https://a.b", titulo: "" }));
    expect(r.doc).toBe("veja [site](https://a.b)");
    expect(r.de).toBe(r.doc.length);
  });

  it("link completo com título escapa aspas duplas e substitui a seleção", () => {
    const r = aplicar("trocar", 0, 6, inserirLinkCompleto({ texto: "t", url: "u (x)", titulo: 'diz "oi"' }));
    expect(r.doc).toBe('[t](u (x) "diz \\"oi\\"")');
  });
});

describe("callout", () => {
  it("monta o callout simples", () => {
    expect(montarCallout({ tipo: "tip", colapso: "nenhum", titulo: "", conteudo: "" })).toBe("> [!tip]");
  });

  it("monta com colapso aberto, título e conteúdo de várias linhas", () => {
    const texto = montarCallout({
      tipo: "warning",
      colapso: "aberto",
      titulo: "Cuidado",
      conteudo: "primeira\n\nterceira",
    });
    expect(texto).toBe("> [!warning]+ Cuidado\n> primeira\n>\n> terceira");
  });

  it("monta com colapso fechado", () => {
    expect(montarCallout({ tipo: "faq", colapso: "fechado", titulo: "Pergunta", conteudo: "x" })).toBe(
      "> [!faq]- Pergunta\n> x",
    );
  });

  it("tipo desconhecido vira note e o tipo é normalizado", () => {
    expect(montarCallout({ tipo: "inventado", colapso: "nenhum", titulo: "", conteudo: "" })).toBe("> [!note]");
    expect(montarCallout({ tipo: "  INFO ", colapso: "nenhum", titulo: "", conteudo: "" })).toBe("> [!info]");
    expect(TIPOS_CALLOUT).toHaveLength(27);
  });

  it("inserirCallout usa a seleção como conteúdo quando o conteúdo vem vazio", () => {
    const r = aplicarTudo("linha um\nlinha dois", inserirCallout({
      tipo: "note",
      colapso: "nenhum",
      titulo: "T",
      conteudo: "",
    }));
    expect(r.doc).toBe("> [!note] T\n> linha um\n> linha dois");
  });

  it("inserirCallout põe linhas em branco em volta quando as vizinhas têm texto", () => {
    const r = aplicar("antes\ncorpo\ndepois", 6, 11, inserirCallout({
      tipo: "info",
      colapso: "nenhum",
      titulo: "",
      conteudo: "",
    }));
    expect(r.doc).toBe("antes\n\n> [!info]\n> corpo\n\ndepois");
  });

  it("inserirCallout com conteúdo informado substitui a seleção", () => {
    const r = aplicar("x", 0, 1, inserirCallout({
      tipo: "bug",
      colapso: "nenhum",
      titulo: "",
      conteudo: "a\nb",
    }));
    expect(r.doc).toBe("> [!bug]\n> a\n> b");
  });
});

describe("cores", () => {
  it("rgbParaHex converte rgb de 3 componentes e devolve null para o resto", () => {
    expect(rgbParaHex("rgb(255, 0, 128)")).toBe("#ff0080");
    expect(rgbParaHex("rgb(255 0 128)")).toBe("#ff0080");
    expect(rgbParaHex("rgb(100%, 0%, 0%)")).toBe("#ff0000");
    expect(rgbParaHex("rgba(1, 2, 3, 0.5)")).toBeNull();
    expect(rgbParaHex("#ff0000")).toBeNull();
    expect(rgbParaHex("red")).toBeNull();
  });

  it("cor da fonte envolve a seleção com <font color>", () => {
    const r = aplicar("um texto aqui", 3, 8, aplicarCorFonte("#ff0000"));
    expect(r.doc).toBe('um <font color="#ff0000">texto</font> aqui');
    expect(r.selecionado).toBe("texto");
  });

  it("cor rgb vira hex na fonte", () => {
    const r = aplicar("abc", 0, 3, aplicarCorFonte("rgb(255, 0, 0)"));
    expect(r.doc).toBe('<font color="#ff0000">abc</font>');
  });

  it("cor rgba continua rgba na fonte", () => {
    const r = aplicar("abc", 0, 3, aplicarCorFonte("rgba(1, 2, 3, 0.5)"));
    expect(r.doc).toBe('<font color="rgba(1, 2, 3, 0.5)">abc</font>');
  });

  it("cor de fundo usa <mark style=background>", () => {
    const r = aplicar("abc", 0, 3, aplicarCorFundo("rgb(255,248,143)"));
    expect(r.doc).toBe('<mark style="background:rgb(255,248,143)">abc</mark>');
  });

  it.each(["red", "#12;", "url(x)", "", "#12"])("cor inválida %j é rejeitada sem alterar nada", (cor) => {
    for (const comando of [aplicarCorFonte(cor), aplicarCorFundo(cor)]) {
      const r = aplicar("abc", 0, 3, comando);
      expect(r.aplicou).toBe(false);
      expect(r.doc).toBe("abc");
    }
  });

  it("sem seleção não faz nada e devolve false", () => {
    const r = aplicar("abc", 1, 1, aplicarCorFonte("#ff0000"));
    expect(r.aplicou).toBe(false);
    expect(r.doc).toBe("abc");
  });

  it("aplica linha por linha e deixa as linhas vazias de fora", () => {
    const r = aplicarTudo("um\n\ndois", aplicarCorFonte("#00ff00"));
    expect(r.doc).toBe('<font color="#00ff00">um</font>\n\n<font color="#00ff00">dois</font>');
  });

  it("a primeira e a última linha respeitam o início e o fim da seleção", () => {
    const r = aplicar("abc\ndef", 1, 6, aplicarCorFundo("#ffff00"));
    expect(r.doc).toBe(
      'a<mark style="background:#ffff00">bc</mark>\n<mark style="background:#ffff00">de</mark>f',
    );
  });

  it("troca a cor sem aninhar quando o trecho está cercado por fora", () => {
    const doc = '<font color="#ff0000">texto</font>';
    const r = aplicar(doc, 22, 27, aplicarCorFonte("#0000ff"));
    expect(r.doc).toBe('<font color="#0000ff">texto</font>');
  });

  it("troca a cor sem aninhar quando o trecho inclui as tags", () => {
    const doc = '<mark style="background:#ffff00">texto</mark>';
    const r = aplicarTudo(doc, aplicarCorFundo("rgb(1,2,3)"));
    expect(r.doc).toBe('<mark style="background:rgb(1,2,3)">texto</mark>');
  });

  it("cor de fonte e de fundo convivem (tags diferentes aninham)", () => {
    const doc = '<font color="#ff0000">texto</font>';
    const r = aplicar(doc, 22, 27, aplicarCorFundo("#ffff00"));
    expect(r.doc).toBe('<font color="#ff0000"><mark style="background:#ffff00">texto</mark></font>');
  });

  it("removerCor tira a tag que cerca por fora e por dentro, sem tocar no miolo", () => {
    const fora = aplicar('<font color="#ff0000">texto</font>', 22, 27, removerCor("fonte"));
    expect(fora.doc).toBe("texto");
    const dentro = aplicarTudo('<mark style="background:#ffff00">texto</mark>', removerCor("fundo"));
    expect(dentro.doc).toBe("texto");
  });

  it("removerCor remove os pares de cada linha e não mexe na outra tag", () => {
    const doc = '<font color="#f00">a</font>\n<font color="#0f0">b</font>';
    const r = aplicarTudo(doc, removerCor("fonte"));
    expect(r.doc).toBe("a\nb");
    const outra = aplicarTudo('<font color="#f00">a</font>', removerCor("fundo"));
    expect(outra.aplicou).toBe(false);
    expect(outra.doc).toBe('<font color="#f00">a</font>');
  });

  it("não trata dois pares vizinhos como um só ao remover por dentro", () => {
    const doc = '<font color="#f00">a</font> e <font color="#0f0">b</font>';
    const r = aplicarTudo(doc, removerCor("fonte"));
    expect(r.aplicou).toBe(false);
    expect(r.doc).toBe(doc);
  });
});

describe("alinhamento", () => {
  it("centralizar usa <center>", () => {
    const r = aplicar("texto", 2, 2, alinhar("center"));
    expect(r.doc).toBe("<center>texto</center>");
  });

  it("esquerda, direita e justificar usam <p align>", () => {
    expect(aplicar("t", 0, 0, alinhar("left")).doc).toBe('<p align="left">t</p>');
    expect(aplicar("t", 0, 0, alinhar("right")).doc).toBe('<p align="right">t</p>');
    expect(aplicar("t", 0, 0, alinhar("justify")).doc).toBe('<p align="justify">t</p>');
  });

  it("age em todas as linhas tocadas e ignora linhas vazias", () => {
    const r = aplicarTudo("um\n\ndois", alinhar("center"));
    expect(r.doc).toBe("<center>um</center>\n\n<center>dois</center>");
  });

  it("um novo alinhamento substitui o antigo", () => {
    const r = aplicar("<center>texto</center>", 10, 10, alinhar("right"));
    expect(r.doc).toBe('<p align="right">texto</p>');
    const volta = aplicar(r.doc, 20, 20, alinhar("center"));
    expect(volta.doc).toBe("<center>texto</center>");
  });

  it("repetir o mesmo alinhamento remove", () => {
    const r = aplicar('<p align="justify">texto</p>', 20, 20, alinhar("justify"));
    expect(r.doc).toBe("texto");
    const c = aplicar("<center>texto</center>", 10, 10, alinhar("center"));
    expect(c.doc).toBe("texto");
  });

  it("a seleção acompanha o texto da linha", () => {
    const r = aplicarTudo("texto", alinhar("center"));
    expect(r.selecionado).toBe("texto");
  });

  it("linhas de lista, título e citação são ignoradas", () => {
    for (const linha of ["- item", "* item", "+ item", "1. item", "# Título", "> citação"]) {
      const r = aplicarTudo(linha, alinhar("center"));
      expect(r.aplicou).toBe(false);
      expect(r.doc).toBe(linha);
    }
  });

  it("alinha só as linhas comuns quando a seleção mistura tipos", () => {
    const r = aplicarTudo("texto\n- item", alinhar("center"));
    expect(r.aplicou).toBe(true);
    expect(r.doc).toBe("<center>texto</center>\n- item");
  });

  it("mantém o recuo da linha fora das tags", () => {
    const r = aplicarTudo("  texto  ", alinhar("center"));
    expect(r.doc).toBe("  <center>texto</center>  ");
  });
});

describe("limpar formatação", () => {
  it("remove título, citação, tarefa, marcadores e numeração", () => {
    expect(limparFormatacaoTexto("## Título")).toBe("Título");
    expect(limparFormatacaoTexto("> citação")).toBe("citação");
    expect(limparFormatacaoTexto("- [ ] feito?")).toBe("feito?");
    expect(limparFormatacaoTexto("- [x] feito")).toBe("feito");
    expect(limparFormatacaoTexto("  * item")).toBe("item");
    expect(limparFormatacaoTexto("3. item")).toBe("item");
    expect(limparFormatacaoTexto("4) item")).toBe("item");
  });

  it("remove as linhas que são só --- ou ***", () => {
    expect(limparFormatacaoTexto("a\n---\nb\n***\nc")).toBe("a\nb\nc");
  });

  it("remove as tags da lista fechada e deixa as outras", () => {
    expect(
      limparFormatacaoTexto('<u>a</u> <sup>2</sup> <sub>i</sub> <center>c</center> <p align="left">p</p>'),
    ).toBe("a 2 i c p");
    expect(limparFormatacaoTexto('<font color="#f00">f</font><mark style="background:#ff0">m</mark>')).toBe("fm");
    expect(limparFormatacaoTexto("<span>x</span> <b>y</b> <pre>z</pre>")).toBe("<span>x</span> <b>y</b> <pre>z</pre>");
  });

  it("troca wikilinks e links pelo texto", () => {
    expect(limparFormatacaoTexto("[[Nota|apelido]] e [[Outra]]")).toBe("apelido e Outra");
    expect(limparFormatacaoTexto("veja [site](https://a.b) agora")).toBe("veja site agora");
  });

  it("preserva embeds e imagens", () => {
    expect(limparFormatacaoTexto("![[foto.png]] ![alt](a.png)")).toBe("![[foto.png]] ![alt](a.png)");
  });

  it("remove crases, sublinhado com _, destaque, negrito, itálico e tachado", () => {
    expect(limparFormatacaoTexto("`codigo`")).toBe("codigo");
    expect(limparFormatacaoTexto("_ital_")).toBe("ital");
    expect(limparFormatacaoTexto("==dest==")).toBe("dest");
    expect(limparFormatacaoTexto("***tudo***")).toBe("tudo");
    expect(limparFormatacaoTexto("**neg**")).toBe("neg");
    expect(limparFormatacaoTexto("*ital*")).toBe("ital");
    expect(limparFormatacaoTexto("~~riscado~~")).toBe("riscado");
    expect(limparFormatacaoTexto("**a *b* c**")).toBe("a b c");
  });

  it("não mexe em matemática, em snake_case nem em multiplicação com asteriscos", () => {
    expect(limparFormatacaoTexto("$x*y$ e snake_case_nome")).toBe("$x*y$ e snake_case_nome");
    expect(limparFormatacaoTexto("2 * 3 * 4")).toBe("2 * 3 * 4");
  });

  it("callout: remove a primeira linha e o > das demais", () => {
    expect(limparFormatacaoTexto("> [!warning]+ Cuidado\n> **texto**\n>\n> fim")).toBe("**texto**\n\nfim");
  });

  it("o comando só age com seleção não vazia", () => {
    const sem = aplicar("**a**", 1, 1, limparFormatacao);
    expect(sem.aplicou).toBe(false);
    expect(sem.doc).toBe("**a**");
    const com = aplicarTudo("**a** e ~~b~~", limparFormatacao);
    expect(com.aplicou).toBe(true);
    expect(com.doc).toBe("a e b");
    expect(com.selecionado).toBe("a e b");
  });

  it("o comando só substitui o trecho selecionado", () => {
    const r = aplicar("**a** **b**", 6, 11, limparFormatacao);
    expect(r.doc).toBe("**a** b");
  });

  it("sem diferença não escreve nada", () => {
    const r = aplicarTudo("texto puro", limparFormatacao);
    expect(r.doc).toBe("texto puro");
  });
});
