import { describe, expect, it } from "vitest";
import { criarParser, extensaoMarkdown } from "./markdown";

interface No {
  nome: string;
  de: number;
  ate: number;
  trecho: string;
}

/** Percorre a árvore e devolve todos os nós com o trecho de texto coberto. */
function nos(texto: string): No[] {
  const resultado: No[] = [];
  criarParser()
    .parse(texto)
    .iterate({
      enter(no) {
        resultado.push({
          nome: no.name,
          de: no.from,
          ate: no.to,
          trecho: texto.slice(no.from, no.to),
        });
      },
    });
  return resultado;
}

/** Nomes dos nós, na ordem de visita. */
function nomes(texto: string): string[] {
  return nos(texto).map((n) => n.nome);
}

/** Trechos dos nós com o nome dado. */
function trechos(texto: string, nome: string): string[] {
  return nos(texto)
    .filter((n) => n.nome === nome)
    .map((n) => n.trecho);
}

describe("gramática Markdown do Obsidian", () => {
  it("reconhece wikilink simples", () => {
    const texto = "veja [[Nota]] agora";
    const lista = nos(texto);
    expect(lista.filter((n) => n.nome === "Wikilink")).toEqual([
      { nome: "Wikilink", de: 5, ate: 13, trecho: "[[Nota]]" },
    ]);
    expect(trechos(texto, "WikilinkMarca")).toEqual(["[[", "]]"]);
    expect(trechos(texto, "WikilinkAlvo")).toEqual(["Nota"]);
    expect(trechos(texto, "WikilinkAlias")).toEqual([]);
  });

  it("reconhece wikilink com seção e apelido", () => {
    const texto = "[[Nota#Seção|apelido]]";
    expect(trechos(texto, "Wikilink")).toEqual([texto]);
    expect(trechos(texto, "WikilinkMarca")).toEqual(["[[", "|", "]]"]);
    expect(trechos(texto, "WikilinkAlvo")).toEqual(["Nota#Seção"]);
    expect(trechos(texto, "WikilinkAlias")).toEqual(["apelido"]);
    // Apelido vazio: sem nó de alias.
    expect(trechos("[[Nota|]]", "WikilinkAlias")).toEqual([]);
    expect(trechos("[[Nota|]]", "Wikilink")).toEqual(["[[Nota|]]"]);
  });

  it("wikilink vazio ou com colchete dentro não vira wikilink", () => {
    expect(nomes("[[]]")).not.toContain("Wikilink");
    expect(nomes("[[a]b]]")).not.toContain("Wikilink");
    expect(nomes("[[a\nb]]")).not.toContain("Wikilink");
    expect(nomes("[[a[b]]")).not.toContain("Wikilink");
  });

  it("reconhece embed com opção de tamanho", () => {
    const texto = "![[img.png|200]]";
    expect(trechos(texto, "Embed")).toEqual([texto]);
    expect(trechos(texto, "EmbedMarca")).toEqual(["![[", "]]"]);
    expect(trechos(texto, "EmbedAlvo")).toEqual(["img.png"]);
    expect(nomes(texto)).not.toContain("Image");
    expect(trechos("![[arquivo]]", "EmbedAlvo")).toEqual(["arquivo"]);
  });

  it("etiqueta válida é reconhecida e numeral puro não", () => {
    expect(trechos("uma #tag aqui", "Etiqueta")).toEqual(["#tag"]);
    expect(trechos("#pasta/sub e #ação_2-b", "Etiqueta")).toEqual(["#pasta/sub", "#ação_2-b"]);
    // "/" final fica de fora.
    expect(trechos("veja #pasta/ agora", "Etiqueta")).toEqual(["#pasta"]);
    // Numeral puro e corpo vazio não valem.
    expect(trechos("item #123 ok", "Etiqueta")).toEqual([]);
    expect(trechos("a # b", "Etiqueta")).toEqual([]);
    expect(trechos("a #", "Etiqueta")).toEqual([]);
    // Etiqueta em linha própria no texto (após quebra de linha dentro do parágrafo).
    expect(trechos("linha\n#tag", "Etiqueta")).toEqual(["#tag"]);
  });

  it("etiqueta no meio da palavra não vale", () => {
    expect(trechos("abc#tag", "Etiqueta")).toEqual([]);
    expect(trechos("https://x.com/a#frag", "Etiqueta")).toEqual([]);
  });

  it("reconhece destaque", () => {
    const texto = "um ==trecho marcado== aqui";
    expect(trechos(texto, "Destaque")).toEqual(["==trecho marcado=="]);
    expect(trechos(texto, "DestaqueMarca")).toEqual(["==", "=="]);
    // Sem fechamento, vazio ou com espaço nas bordas não vale.
    expect(nomes("um ==aberto")).not.toContain("Destaque");
    expect(nomes("====")).not.toContain("Destaque");
    expect(nomes("== a ==")).not.toContain("Destaque");
  });

  it("reconhece comentário", () => {
    const texto = "antes %%oculto%% depois";
    expect(trechos(texto, "Comentario")).toEqual(["%%oculto%%"]);
    expect(trechos(texto, "ComentarioMarca")).toEqual(["%%", "%%"]);
    expect(nomes("antes %%aberto")).not.toContain("Comentario");
    expect(nomes("%%%%")).not.toContain("Comentario");
  });

  it("frontmatter só vale no início do texto", () => {
    const comFrontmatter = "---\ntitulo: A\n---\ncorpo";
    expect(trechos(comFrontmatter, "Frontmatter")).toEqual(["---\ntitulo: A\n---"]);
    expect(nomes(comFrontmatter)).not.toContain("HorizontalRule");

    const crlf = "---\r\ntitulo: A\r\n---\r\ncorpo";
    expect(nos(crlf).filter((n) => n.nome === "Frontmatter")).toHaveLength(1);
    expect(nos(crlf).find((n) => n.nome === "Frontmatter")?.de).toBe(0);

    const noMeio = "texto\n\n---\ntitulo: A\n---\n";
    expect(nomes(noMeio)).not.toContain("Frontmatter");
    const comLinhaAntes = "\n---\ntitulo: A\n---\n";
    expect(nomes(comLinhaAntes)).not.toContain("Frontmatter");
  });

  it("frontmatter sem fechamento não vira nó e o traço segue como régua", () => {
    const texto = "---\ntitulo: A\n\ncorpo";
    expect(nomes(texto)).not.toContain("Frontmatter");
    expect(nomes(texto)).toContain("HorizontalRule");
    expect(nos(texto).find((n) => n.nome === "HorizontalRule")).toMatchObject({
      de: 0,
      ate: 3,
    });
  });

  it("link markdown comum continua link", () => {
    const texto = "um [texto](https://exemplo.com) e ![alt](img.png)";
    expect(trechos(texto, "Link")).toEqual(["[texto](https://exemplo.com)"]);
    expect(trechos(texto, "Image")).toEqual(["![alt](img.png)"]);
    expect(nomes(texto)).not.toContain("Wikilink");
    expect(nomes(texto)).not.toContain("Embed");
  });

  it("wikilink dentro de código inline não vira wikilink", () => {
    const texto = "use `[[Nota]]` aqui";
    expect(nomes(texto)).toContain("InlineCode");
    expect(nomes(texto)).not.toContain("Wikilink");
  });

  it("tarefas, tabelas e tachado do GFM continuam funcionando", () => {
    const texto = "- [ ] fazer\n- [x] feito\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n~~riscado~~";
    const lista = nomes(texto);
    expect(lista).toContain("TaskMarker");
    expect(lista).toContain("Table");
    expect(lista).toContain("Strikethrough");
    // "|---|---|" é a linha delimitadora da tabela, não frontmatter nem régua.
    expect(lista).not.toContain("Frontmatter");
  });

  it("título ATX continua título", () => {
    const texto = "# Título\n\n## Outro #tag\n";
    expect(trechos(texto, "ATXHeading1")).toEqual(["# Título"]);
    expect(nomes(texto)).toContain("ATXHeading2");
    expect(trechos(texto, "Etiqueta")).toEqual(["#tag"]);
  });

  it("sublinhado vira nó de formatação html", () => {
    const texto = "a <u>b **c**</u> d";
    expect(trechos(texto, "HtmlFormatacao")).toEqual(["<u>b **c**</u>"]);
    expect(trechos(texto, "HtmlAbre")).toEqual(["<u>"]);
    expect(trechos(texto, "HtmlFecha")).toEqual(["</u>"]);
    // O miolo continua com a sintaxe inline normal.
    expect(trechos(texto, "StrongEmphasis")).toEqual(["**c**"]);
    expect(nomes(texto)).not.toContain("HTMLTag");
    // No começo da linha também (não é bloco HTML).
    expect(trechos("<sup>2</sup> e <sub>i</sub>", "HtmlFormatacao")).toEqual([
      "<sup>2</sup>",
      "<sub>i</sub>",
    ]);
    // A mesma tag aninhada: só a interna casa.
    expect(trechos("<u>a <u>b</u> c</u>", "HtmlFormatacao")).toEqual(["<u>b</u>"]);
  });

  it("font com cor válida vira nó de formatação html", () => {
    const texto = 'x <font color="#ff0000">vermelho</font> y';
    expect(trechos(texto, "HtmlFormatacao")).toEqual(['<font color="#ff0000">vermelho</font>']);
    expect(trechos(texto, "HtmlAbre")).toEqual(['<font color="#ff0000">']);
    expect(trechos(texto, "HtmlFecha")).toEqual(["</font>"]);
    expect(trechos("<font color='rgb(1,2,3)'>a</FONT >", "HtmlFormatacao")).toEqual([
      "<font color='rgb(1,2,3)'>a</FONT >",
    ]);
  });

  it("font com cor inválida não vira nó", () => {
    expect(nomes('<font color="red">x</font>')).not.toContain("HtmlFormatacao");
    expect(nomes('<font color="red">x</font>')).toContain("HTMLTag");
    expect(nomes('<font color="#f00;background:url(x)">x</font>')).not.toContain("HtmlFormatacao");
    expect(nomes('<font color="#f00" size="2">x</font>')).not.toContain("HtmlFormatacao");
  });

  it("mark com fundo vira nó de formatação html", () => {
    const texto = 'a <mark style="background:rgba(1,2,3,0.2)">x</mark> b';
    expect(trechos(texto, "HtmlFormatacao")).toEqual([
      '<mark style="background:rgba(1,2,3,0.2)">x</mark>',
    ]);
    expect(nomes('<mark style="color:#f00">x</mark>')).not.toContain("HtmlFormatacao");
  });

  it("center em linha própria vira nó", () => {
    const texto = "antes\n<center>linha *it*</center>\ndepois";
    const lista = nos(texto);
    expect(trechos(texto, "HtmlFormatacao")).toEqual(["<center>linha *it*</center>"]);
    expect(trechos(texto, "Emphasis")).toEqual(["*it*"]);
    expect(nomes(texto)).not.toContain("HTMLBlock");
    // A linha seguinte volta a ser parágrafo (o bloco HTML a engoliria).
    expect(lista.filter((n) => n.nome === "Paragraph").map((n) => n.trecho)).toEqual([
      "antes",
      "<center>linha *it*</center>",
      "depois",
    ]);
    // Espaços no fim são aceitos e ficam fora do nó.
    expect(trechos("<center>x</center>  ", "HtmlFormatacao")).toEqual(["<center>x</center>"]);
  });

  it("p com align em linha própria vira nó", () => {
    const texto = '<p align="right">à direita</p>';
    expect(trechos(texto, "HtmlFormatacao")).toEqual([texto]);
    expect(trechos(texto, "HtmlAbre")).toEqual(['<p align="right">']);
    expect(trechos(texto, "HtmlFecha")).toEqual(["</p>"]);
    expect(nomes(texto)).not.toContain("HTMLBlock");
    // Dentro de citação também.
    expect(trechos('> <p align="center">x</p>', "HtmlFormatacao")).toEqual(['<p align="center">x</p>']);
    // align inválido ou sobra depois do fechamento: continua bloco HTML.
    expect(nomes('<p align="middle">x</p>')).toContain("HTMLBlock");
    expect(nomes('<p align="left">x</p> resto')).toContain("HTMLBlock");
    expect(nomes('<p align="left">x</p> resto')).not.toContain("HtmlFormatacao");
  });

  it("tag html fora da lista não vira nó", () => {
    expect(nomes("a <b>x</b> c")).not.toContain("HtmlFormatacao");
    expect(nomes('a <span style="color:#f00">x</span>')).not.toContain("HtmlFormatacao");
    expect(nomes("<div>x</div>")).toContain("HTMLBlock");
    expect(nomes("<div>x</div>")).not.toContain("HtmlFormatacao");
    // center e p no meio da linha são tags de bloco: ficam como o Lezer trata.
    expect(nomes("a <center>x</center>")).not.toContain("HtmlFormatacao");
  });

  it("tag sem fechamento na linha não vira nó", () => {
    expect(nomes("a <u>b\nc</u> d")).not.toContain("HtmlFormatacao");
    expect(nomes("a <u>b c")).not.toContain("HtmlFormatacao");
    expect(nomes("a <u></u> c")).not.toContain("HtmlFormatacao");
    expect(nomes("a <u>b</sup> c")).not.toContain("HtmlFormatacao");
    expect(nomes("<center>\nlinha\n</center>")).not.toContain("HtmlFormatacao");
  });

  it("html dentro de código inline não vira nó", () => {
    const texto = "use `<u>x</u>` aqui";
    expect(nomes(texto)).toContain("InlineCode");
    expect(nomes(texto)).not.toContain("HtmlFormatacao");
    expect(nomes("```\n<center>x</center>\n```")).not.toContain("HtmlFormatacao");
  });

  it("extensaoMarkdown devolve uma extensão utilizável", () => {
    let extensao: unknown;
    expect(() => {
      extensao = extensaoMarkdown();
    }).not.toThrow();
    expect(extensao).toBeDefined();
  });
});
