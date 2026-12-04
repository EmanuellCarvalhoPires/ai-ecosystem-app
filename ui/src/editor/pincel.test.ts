import { EditorSelection, EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { aplicarFormato, formatoVazio, lerFormato, type FormatoCopiado } from "./pincel";

function estadoCom(doc: string, de: number, ate: number): EditorState {
  return EditorState.create({ doc, selection: EditorSelection.single(de, ate) });
}

/** Aplica o formato sobre a seleção dada e devolve o resultado. */
function reaplicar(doc: string, de: number, ate: number, formato: FormatoCopiado) {
  let estado = estadoCom(doc, de, ate);
  let transacoes = 0;
  const aplicou = aplicarFormato(formato)({
    state: estado,
    dispatch: (tr) => {
      transacoes++;
      estado = tr.state;
    },
  });
  return { aplicou, doc: estado.doc.toString(), transacoes };
}

describe("pincel: lerFormato", () => {
  it("devolve null sem seleção não vazia", () => {
    expect(lerFormato(estadoCom("texto", 2, 2))).toBeNull();
  });

  it("texto sem formatação devolve o formato todo falso (não null)", () => {
    expect(lerFormato(estadoCom("texto", 0, 5))).toEqual(formatoVazio);
  });

  it("lê negrito, itálico, tachado, destaque e código por fora do trecho", () => {
    expect(lerFormato(estadoCom("**a**", 2, 3))).toMatchObject({ negrito: true, italico: false });
    expect(lerFormato(estadoCom("*a*", 1, 2))).toMatchObject({ italico: true, negrito: false });
    expect(lerFormato(estadoCom("***a***", 3, 4))).toMatchObject({ negrito: true, italico: true });
    expect(lerFormato(estadoCom("~~a~~", 2, 3))).toMatchObject({ tachado: true });
    expect(lerFormato(estadoCom("==a==", 2, 3))).toMatchObject({ destaque: true });
    expect(lerFormato(estadoCom("`a`", 1, 2))).toMatchObject({ codigo: true });
  });

  it("lê a marcação por dentro do trecho selecionado", () => {
    expect(lerFormato(estadoCom("**a**", 0, 5))).toMatchObject({ negrito: true });
    expect(lerFormato(estadoCom("<u>a</u>", 0, 8))).toMatchObject({ sublinhado: true });
  });

  it("lê sublinhado, sobrescrito e subscrito", () => {
    expect(lerFormato(estadoCom("<u>a</u>", 3, 4))).toMatchObject({ sublinhado: true });
    expect(lerFormato(estadoCom("<sup>a</sup>", 5, 6))).toMatchObject({ sobrescrito: true });
    expect(lerFormato(estadoCom("<sub>a</sub>", 5, 6))).toMatchObject({ subscrito: true });
  });

  it("lê a cor concreta da fonte e do fundo", () => {
    const fonte = '<font color="#ff0000">a</font>';
    expect(lerFormato(estadoCom(fonte, 22, 23))).toMatchObject({ corFonte: "#ff0000", corFundo: null });
    const fundo = '<mark style="background:rgb(1,2,3)">a</mark>';
    expect(lerFormato(estadoCom(fundo, 0, fundo.length))).toMatchObject({
      corFundo: "rgb(1,2,3)",
      corFonte: null,
    });
  });

  it("lê alinhamento, título e callout da linha", () => {
    expect(lerFormato(estadoCom("<center>a</center>", 8, 9))).toMatchObject({ alinhamento: "center" });
    expect(lerFormato(estadoCom('<p align="right">a</p>', 16, 17))).toMatchObject({ alinhamento: "right" });
    expect(lerFormato(estadoCom("### Título", 4, 10))).toMatchObject({ titulo: 3 });
    expect(lerFormato(estadoCom("> [!WARNING]- x\n> y", 0, 5))).toMatchObject({ callout: "warning" });
  });

  it("lê a primeira linha de uma faixa de várias linhas", () => {
    const doc = '<font color="#00ff00">a</font>\n<font color="#00ff00">b</font>';
    expect(lerFormato(estadoCom(doc, 0, doc.length))).toMatchObject({ corFonte: "#00ff00" });
  });
});

describe("pincel: aplicarFormato", () => {
  it("seleção vazia devolve false e não altera nada", () => {
    const r = reaplicar("texto", 2, 2, { ...formatoVazio, negrito: true });
    expect(r.aplicou).toBe(false);
    expect(r.doc).toBe("texto");
  });

  it("formato vazio não escreve nada", () => {
    const r = reaplicar("texto", 0, 5, formatoVazio);
    expect(r.aplicou).toBe(true);
    expect(r.doc).toBe("texto");
    expect(r.transacoes).toBe(0);
  });

  it("reaplica um formato misto em uma única transação", () => {
    const formato: FormatoCopiado = {
      ...formatoVazio,
      negrito: true,
      italico: true,
      sublinhado: true,
      corFonte: "#ff0000",
    };
    const r = reaplicar("um texto aqui", 3, 8, formato);
    expect(r.transacoes).toBe(1);
    // A primeira marca aplicada fica por fora (a seleção entra nas marcas seguintes).
    expect(r.doc).toBe('um <font color="#ff0000"><u>***texto***</u></font> aqui');
  });

  it("copia de um trecho e cola em outro", () => {
    const origem = estadoCom('==<u>a</u>== e <font color="#00ff00">b</font>', 2, 10);
    const formato = lerFormato(origem);
    expect(formato).toMatchObject({ destaque: true, sublinhado: true });
    const r = reaplicar("alvo", 0, 4, formato as FormatoCopiado);
    expect(r.doc).toBe("<u>==alvo==</u>");
  });

  it("só liga: não duplica o que já existe no trecho", () => {
    const r = reaplicar("**texto**", 2, 7, { ...formatoVazio, negrito: true, tachado: true });
    expect(r.doc).toBe("**~~texto~~**");
  });

  it("nunca remove o que o trecho já tem", () => {
    const r = reaplicar("**texto**", 2, 7, { ...formatoVazio, italico: true });
    expect(r.doc).toBe("***texto***");
  });

  it("aplica código, destaque e tachado", () => {
    const r = reaplicar("x", 0, 1, { ...formatoVazio, codigo: true, destaque: true, tachado: true });
    expect(r.doc).toBe("`==~~x~~==`");
  });

  it("aplica cor de fundo, sobrescrito e subscrito", () => {
    const r = reaplicar("x", 0, 1, {
      ...formatoVazio,
      corFundo: "#ffff00",
      sobrescrito: true,
      subscrito: true,
    });
    expect(r.doc).toBe('<mark style="background:#ffff00"><sup><sub>x</sub></sup></mark>');
  });

  it("aplica alinhamento na linha", () => {
    const r = reaplicar("texto", 0, 5, { ...formatoVazio, alinhamento: "center" });
    expect(r.doc).toBe("<center>texto</center>");
  });

  it("aplica alinhamento depois das marcações em linha", () => {
    const r = reaplicar("texto", 0, 5, { ...formatoVazio, negrito: true, alinhamento: "right" });
    expect(r.doc).toBe('<p align="right">**texto**</p>');
  });

  it("aplica título nas linhas", () => {
    const r = reaplicar("texto", 0, 5, { ...formatoVazio, titulo: 2 });
    expect(r.doc).toBe("## texto");
  });

  it("título não é aplicado se a linha já tem título", () => {
    const r = reaplicar("# texto", 2, 7, { ...formatoVazio, titulo: 3 });
    expect(r.doc).toBe("# texto");
  });

  it("aplica callout sobre a seleção", () => {
    const r = reaplicar("texto", 0, 5, { ...formatoVazio, callout: "tip" });
    expect(r.doc).toBe("> [!tip]\n> texto");
  });

  it("pula o alinhamento quando o formato tem título (o HTML quebraria o bloco)", () => {
    const r = reaplicar("texto", 0, 5, { ...formatoVazio, titulo: 1, alinhamento: "center" });
    expect(r.doc).toBe("# texto");
  });
});
