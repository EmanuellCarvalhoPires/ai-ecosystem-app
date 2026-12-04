import { EditorSelection, EditorState, type Transaction } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import {
  adicionarPrefixoSufixo,
  aplicarFerramenta,
  catalogoTextTools,
  converterLargura,
  dividirLinhas,
  extrairEntre,
  inserirLinhasEmBranco,
  listaParaTabela,
  mesclarLinhas,
  numerarLinhas,
  reduzirEspacosExtras,
  removerEspacosNoFimDasLinhas,
  removerLinhasDuplicadas,
  removerLinhasEmBranco,
  removerTodosOsEspacos,
  tabelaParaLista,
  textoPuro,
} from "./textTools";

describe("textoPuro", () => {
  it("remove cabeçalho, citação e marcadores de lista e tarefa", () => {
    expect(textoPuro("# Título\n> cita\n- item\n1. um\n- [x] feito")).toBe(
      "Título\ncita\nitem\num\nfeito",
    );
  });
  it("remove ênfases, tachado, destaque e crases", () => {
    expect(textoPuro("**a** *b* _c_ ~~d~~ ==e== `f`")).toBe("a b c d e f");
  });
  it("converte links e wikilinks e remove imagens e embeds", () => {
    expect(textoPuro("[t](http://x) [[a|b]] [[c]] ![[img.png]] ![alt](u.png)x")).toBe(
      "t b c  x",
    );
  });
  it("remove tags HTML da lista fechada e mantém as demais", () => {
    expect(textoPuro('<u>a</u><font color="#fff">b</font><span>c</span>')).toBe("ab<span>c</span>");
  });
  it("é idempotente", () => {
    const uma = textoPuro("# **a** [[x|y]]");
    expect(textoPuro(uma)).toBe(uma);
  });
  it("aceita \\r\\n", () => {
    expect(textoPuro("# a\r\n# b")).toBe("a\nb");
  });
});

describe("converterLargura", () => {
  it("converte para largura inteira", () => {
    expect(converterLargura("Ab 1!", "inteira")).toBe("Ａｂ　１！");
  });
  it("converte para meia largura e volta", () => {
    expect(converterLargura("Ａｂ　１", "meia")).toBe("Ab 1");
    expect(converterLargura(converterLargura("Ab 1~", "inteira"), "meia")).toBe("Ab 1~");
  });
  it("não mexe em quebras de linha nem em acentos", () => {
    expect(converterLargura("é\na", "inteira")).toBe("é\nａ");
  });
});

describe("operações de linhas", () => {
  it("inserirLinhasEmBranco separa linhas consecutivas", () => {
    expect(inserirLinhasEmBranco("a\nb\n\nc")).toBe("a\n\nb\n\nc");
  });
  it("inserirLinhasEmBranco é idempotente", () => {
    const uma = inserirLinhasEmBranco("a\nb\nc");
    expect(inserirLinhasEmBranco(uma)).toBe(uma);
  });
  it("removerLinhasEmBranco remove vazias e só com espaços", () => {
    expect(removerLinhasEmBranco("a\n\n  \nb\r\n\r\nc")).toBe("a\nb\nc");
  });
  it("dividirLinhas quebra no separador", () => {
    expect(dividirLinhas("a,b\nc", ",")).toBe("a\nb\nc");
  });
  it("dividirLinhas com separador vazio não muda o texto", () => {
    expect(dividirLinhas("a,b", "")).toBe("a,b");
  });
  it("mesclarLinhas junta só as não vazias", () => {
    expect(mesclarLinhas("a\n\nb\nc", ", ")).toBe("a, b, c");
  });
  it("removerLinhasDuplicadas mantém a primeira ocorrência na ordem", () => {
    expect(removerLinhasDuplicadas("b\na\nb\nc\na")).toBe("b\na\nc");
  });
  it("removerLinhasDuplicadas preserva linhas vazias", () => {
    expect(removerLinhasDuplicadas("a\n\nb\n\na")).toBe("a\n\nb\n");
  });
});

describe("processamento", () => {
  it("adicionarPrefixoSufixo ignora linhas vazias", () => {
    expect(adicionarPrefixoSufixo("a\n\nb", "(", ")")).toBe("(a)\n\n(b)");
  });
  it("numerarLinhas numera só as não vazias com início e passo", () => {
    expect(numerarLinhas("a\n\nb\nc", { inicio: 10, passo: 5, formato: "{n}. " })).toBe(
      "10. a\n\n15. b\n20. c",
    );
  });
  it("removerEspacosNoFimDasLinhas tira espaços e tabs do fim", () => {
    expect(removerEspacosNoFimDasLinhas("a  \nb\t\n c ")).toBe("a\nb\n c");
  });
  it("reduzirEspacosExtras preserva o recuo", () => {
    expect(reduzirEspacosExtras("    a   b\t\tc\n  d    e")).toBe("    a b c\n  d e");
  });
  it("removerTodosOsEspacos tira espaços, tabs e quebras", () => {
    expect(removerTodosOsEspacos("a b\tc\r\nd\n")).toBe("abcd");
  });
});

describe("ferramentas avançadas", () => {
  it("listaParaTabela usa vírgula e preenche colunas faltando", () => {
    expect(listaParaTabela("- nome, idade\nAna, 30\nBia")).toBe(
      "| nome | idade |\n| --- | --- |\n| Ana | 30 |\n| Bia |  |",
    );
  });
  it("listaParaTabela usa TAB como separador", () => {
    expect(listaParaTabela("a\tb\nc, d\te")).toBe("| a | b |\n| --- | --- |\n| c, d | e |");
  });
  it("listaParaTabela com texto vazio devolve vazio", () => {
    expect(listaParaTabela("\n")).toBe("");
  });
  it("tabelaParaLista ignora a separadora e converte cabeçalho", () => {
    expect(tabelaParaLista("| a | b |\n| --- | :-: |\n| 1 | 2 |")).toBe("- a, b\n- 1, 2");
  });
  it("ida e volta lista -> tabela -> lista", () => {
    expect(tabelaParaLista(listaParaTabela("a, b\n1, 2"))).toBe("- a, b\n- 1, 2");
  });
  it("extrairEntre devolve trechos únicos", () => {
    expect(extrairEntre("[a] x [b] [a]", "[", "]")).toBe("a\nb");
  });
  it("extrairEntre com marcador vazio devolve o texto", () => {
    expect(extrairEntre("abc", "", "]")).toBe("abc");
  });
  it("extrairEntre sem fecho ignora o resto", () => {
    expect(extrairEntre("[a] [b", "[", "]")).toBe("a");
  });
});

describe("aplicarFerramenta", () => {
  function rodar(doc: string, de: number, ate: number) {
    const state = EditorState.create({ doc, selection: EditorSelection.single(de, ate) });
    let final = state;
    let despachou = false;
    const retorno = aplicarFerramenta((t) => t.toUpperCase())({
      state,
      dispatch: (tr: Transaction) => {
        despachou = true;
        final = tr.state;
      },
    });
    return { retorno, despachou, texto: final.doc.toString() };
  }
  it("substitui a faixa selecionada", () => {
    expect(rodar("abc def", 0, 3).texto).toBe("ABC def");
  });
  it("faixa vazia devolve false sem despachar", () => {
    const r = rodar("abc", 1, 1);
    expect(r.retorno).toBe(false);
    expect(r.despachou).toBe(false);
  });
  it("resultado igual devolve true sem despachar", () => {
    const r = rodar("ABC", 0, 3);
    expect(r.retorno).toBe(true);
    expect(r.despachou).toBe(false);
  });
});

describe("catalogoTextTools", () => {
  it("tem ids únicos e rótulos preenchidos", () => {
    const ids = catalogoTextTools.map((f) => f.id);
    expect(new Set(ids).size).toBe(ids.length);
    expect(catalogoTextTools.every((f) => f.rotulo !== "")).toBe(true);
  });
  it("executa ferramentas com parâmetros pelos valores", () => {
    const f = catalogoTextTools.find((x) => x.id === "numerarLinhas");
    expect(f?.executar("a\nb", { inicio: "3", passo: "2", formato: "{n}) " })).toBe("3) a\n5) b");
  });
  it("usa valores de reserva quando o número é inválido", () => {
    const f = catalogoTextTools.find((x) => x.id === "numerarLinhas");
    expect(f?.executar("a", { inicio: "x", passo: "", formato: "{n}. " })).toBe("1. a");
  });
});
