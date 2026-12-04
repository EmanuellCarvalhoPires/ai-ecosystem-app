import { describe, expect, it } from "vitest";
import {
  analisarAbertura,
  estiloDeCorFonte,
  estiloDeFundo,
  nomeDoFechamento,
  validarAlinhamento,
  validarCor,
} from "./htmlSeguro";

describe("HTML inline seguro", () => {
  it("cor aceita hex e rgb e rejeita o resto", () => {
    expect(validarCor("#F00")).toBe("#f00");
    expect(validarCor("  #ff000080 ")).toBe("#ff000080");
    expect(validarCor("#AbCd")).toBe("#abcd");
    expect(validarCor("#2DC26B")).toBe("#2dc26b");
    expect(validarCor("rgb(255,248,143)")).toBe("rgb(255,248,143)");
    expect(validarCor("rgba(140, 140, 140, 0.12)")).toBe("rgba(140, 140, 140, 0.12)");
    expect(validarCor("RGB(10% 20% 30% / .5)")).toBe("rgb(10% 20% 30% / .5)");
    expect(validarCor("rgb(1 2 3)")).toBe("rgb(1 2 3)");
    // Formatos fora da lista.
    expect(validarCor("red")).toBeNull();
    expect(validarCor("")).toBeNull();
    expect(validarCor("#ff")).toBeNull();
    expect(validarCor("#fffff")).toBeNull();
    expect(validarCor("#ggg")).toBeNull();
    expect(validarCor("ff0000")).toBeNull();
    expect(validarCor("rgb(1,2)")).toBeNull();
    expect(validarCor("rgb(1,2,3,4,5)")).toBeNull();
    expect(validarCor("rgb(-1,2,3)")).toBeNull();
    expect(validarCor("hsl(1,2%,3%)")).toBeNull();
    // Acima de 40 caracteres.
    expect(validarCor(`rgba(1, 2, 3, 0.${"1".repeat(40)})`)).toBeNull();
  });

  it("cor rejeita injeção de estilo", () => {
    expect(validarCor("#f00;background:url(x)")).toBeNull();
    expect(validarCor("url(x)")).toBeNull();
    expect(validarCor("expression(alert(1))")).toBeNull();
    expect(validarCor("var(--accent)")).toBeNull();
    expect(validarCor('#f00"')).toBeNull();
    expect(validarCor("#f00'")).toBeNull();
    expect(validarCor("#f00\\")).toBeNull();
    expect(validarCor("#f00/**/")).toBeNull();
    expect(validarCor("rgb(1,2,3);color:red")).toBeNull();
    expect(validarCor("rgb(1,2,3) !important")).toBeNull();
    expect(validarCor("rgb(1,/**/2,3)")).toBeNull();
  });

  it("alinhamento só aceita os quatro valores", () => {
    expect(validarAlinhamento("left")).toBe("left");
    expect(validarAlinhamento("right")).toBe("right");
    expect(validarAlinhamento(" Center ")).toBe("center");
    expect(validarAlinhamento("justify")).toBe("justify");
    expect(validarAlinhamento("middle")).toBeNull();
    expect(validarAlinhamento("")).toBeNull();
    expect(validarAlinhamento("center;color:red")).toBeNull();
  });

  it("abertura de u, sup, sub e center sem atributos", () => {
    expect(analisarAbertura("<u>")).toEqual({
      tag: "u",
      estilo: null,
      alinhamento: null,
      tamanhoTexto: 3,
    });
    expect(analisarAbertura("<SUP>")?.tag).toBe("sup");
    expect(analisarAbertura("<sub >")?.tag).toBe("sub");
    expect(analisarAbertura("<center>")).toEqual({
      tag: "center",
      estilo: null,
      alinhamento: "center",
      tamanhoTexto: 8,
    });
    expect(analisarAbertura('<u class="x">')).toBeNull();
    expect(analisarAbertura("<u/>")).toBeNull();
    expect(analisarAbertura("<center\n>")).toBeNull();
    expect(analisarAbertura("<b>")).toBeNull();
    expect(analisarAbertura("u>")).toBeNull();
  });

  it("abertura de font aceita só color válido", () => {
    expect(analisarAbertura('<font color="#FF0000">')).toEqual({
      tag: "font",
      estilo: "color:#ff0000",
      alinhamento: null,
      tamanhoTexto: 22,
    });
    expect(analisarAbertura("<font  color = '#2dc26b' >")?.estilo).toBe("color:#2dc26b");
    expect(analisarAbertura('<font color="rgb(1,2,3)">')?.estilo).toBe("color:rgb(1,2,3)");
    expect(analisarAbertura('<font color="red">')).toBeNull();
    expect(analisarAbertura("<font>")).toBeNull();
    expect(analisarAbertura("<font color=#f00>")).toBeNull();
    expect(analisarAbertura("<font color='#f00>")).toBeNull();
    expect(analisarAbertura('<font face="Arial">')).toBeNull();
    expect(analisarAbertura('<font color="#f00;background:url(x)">')).toBeNull();
  });

  it("abertura de mark aceita só background válido", () => {
    expect(analisarAbertura('<mark style="background:rgba(1,2,3,0.2)">')?.estilo).toBe(
      "background-color:rgba(1,2,3,0.2)",
    );
    expect(analisarAbertura("<mark style='background-color: #d3f8b6;'>")?.estilo).toBe(
      "background-color:#d3f8b6",
    );
    expect(analisarAbertura('<mark style="BACKGROUND : #FFB78B8C">')?.estilo).toBe(
      "background-color:#ffb78b8c",
    );
    expect(analisarAbertura("<mark>")).toBeNull();
    expect(analisarAbertura('<mark style="color:#f00">')).toBeNull();
    expect(analisarAbertura('<mark style="background:#f00;color:#000">')).toBeNull();
    expect(analisarAbertura('<mark style="background:#f00;;">')).toBeNull();
    expect(analisarAbertura('<mark style="background:url(x)">')).toBeNull();
    expect(analisarAbertura('<mark style="background:#f00" class="x">')).toBeNull();
  });

  it("abertura de p aceita só align válido", () => {
    expect(analisarAbertura('<p align="center">')).toEqual({
      tag: "p",
      estilo: null,
      alinhamento: "center",
      tamanhoTexto: 18,
    });
    expect(analisarAbertura("<p align='justify'>")?.alinhamento).toBe("justify");
    expect(analisarAbertura('<P ALIGN="Right">')?.alinhamento).toBe("right");
    expect(analisarAbertura("<p>")).toBeNull();
    expect(analisarAbertura('<p align="middle">')).toBeNull();
    expect(analisarAbertura('<p style="color:#f00">')).toBeNull();
  });

  it("abertura com atributo extra é rejeitada", () => {
    expect(analisarAbertura('<font color="#f00" size="3">')).toBeNull();
    expect(analisarAbertura('<font color="#f00" color="#0f0">')).toBeNull();
    expect(analisarAbertura('<p align="left" onclick="x">')).toBeNull();
    expect(analisarAbertura('<font color="#f00"color="#0f0">')).toBeNull();
    expect(analisarAbertura('<font color="#f00" disabled>')).toBeNull();
    // Mais de 120 caracteres.
    expect(analisarAbertura(`<font color="#f00"${" ".repeat(110)}>`)).toBeNull();
  });

  it("fechamento reconhece as tags da lista", () => {
    expect(nomeDoFechamento("</u>")).toBe("u");
    expect(nomeDoFechamento("</SUP>")).toBe("sup");
    expect(nomeDoFechamento("</sub  >")).toBe("sub");
    expect(nomeDoFechamento("</mark>")).toBe("mark");
    expect(nomeDoFechamento("</font>")).toBe("font");
    expect(nomeDoFechamento("</center>")).toBe("center");
    expect(nomeDoFechamento("</p>")).toBe("p");
    expect(nomeDoFechamento("</b>")).toBeNull();
    expect(nomeDoFechamento("<u>")).toBeNull();
    expect(nomeDoFechamento("</ u>")).toBeNull();
    expect(nomeDoFechamento("</u x>")).toBeNull();
  });

  it("estilos gerados usam só color e background-color", () => {
    expect(estiloDeCorFonte("#ABC")).toBe("color:#abc");
    expect(estiloDeFundo("rgb(1, 2, 3)")).toBe("background-color:rgb(1, 2, 3)");
    expect(estiloDeCorFonte("red")).toBeNull();
    expect(estiloDeFundo("#f00;color:red")).toBeNull();
    const estilos = [
      analisarAbertura('<font color="#123456">')?.estilo,
      analisarAbertura('<mark style="background:#123456">')?.estilo,
    ];
    for (const estilo of estilos) {
      expect(estilo).toMatch(/^(color|background-color):[^;:]+$/);
    }
  });
});
