import { describe, expect, it } from "vitest";

import { FORMATO_DATA_PADRAO, IDIOMAS_DATA, formatarData, idiomaPorCodigo } from "./formatoData";

const PT = IDIOMAS_DATA[0];
const EN = IDIOMAS_DATA[1];

// Terça-feira, 3 de fevereiro de 2026, 21:07:03 (horário local).
const terca = new Date(2026, 1, 3, 21, 7, 3);

describe("formatarData", () => {
  it("formatarData_todos_os_tokens_em_pt_br", () => {
    expect(formatarData(terca, "YYYY|YY|MMMM|MMM|MM|M|DD|D|dddd|ddd", PT)).toBe(
      "2026|26|fevereiro|fev|02|2|03|3|terça-feira|ter",
    );
    expect(formatarData(terca, "HH|H|hh|h|mm|m|ss|s|A|a", PT)).toBe("21|21|09|9|07|7|03|3|PM|pm");
  });

  it("formatarData_nomes_em_ingles", () => {
    expect(formatarData(terca, "dddd, MMMM D, YYYY h:mm A", EN)).toBe("Tuesday, February 3, 2026 9:07 PM");
    expect(formatarData(terca, "ddd MMM", EN)).toBe("Tue Feb");
  });

  it("formatarData_hh_e_h_na_meia_noite_e_no_meio_dia", () => {
    expect(formatarData(new Date(2026, 2, 1, 0, 30, 0), "hh h HH H A a", PT)).toBe("12 12 00 0 AM am");
    expect(formatarData(new Date(2026, 2, 1, 12, 30, 0), "hh h HH H A a", PT)).toBe("12 12 12 12 PM pm");
  });

  it("formatarData_escape_entre_colchetes", () => {
    expect(formatarData(terca, "dddd, D [de] MMMM [de] YYYY", PT)).toBe("terça-feira, 3 de fevereiro de 2026");
    expect(formatarData(terca, "[YYYY] YYYY", PT)).toBe("YYYY 2026");
    expect(formatarData(terca, "[xyz", PT)).toBe("[xyz");
    expect(formatarData(terca, "[]", PT)).toBe("");
  });

  it("formatarData_le_da_esquerda_pelo_maior_token_sem_reprocessar", () => {
    expect(formatarData(terca, "YYYYY", PT)).toBe("2026Y");
    expect(formatarData(terca, "MMMMM", PT)).toBe("fevereiro2");
    expect(formatarData(terca, "mmm", PT)).toBe("077");
    expect(formatarData(new Date(2026, 2, 7, 10, 0, 0), "dddd MMMM", PT)).toBe("sábado março");
    expect(formatarData(terca, "texto fixo", PT)).toBe("texto fixo");
  });

  it("formatarData_formato_padrao_e_formatos_reais_dos_moldes", () => {
    expect(formatarData(terca, FORMATO_DATA_PADRAO, PT)).toBe("2026-02-03");
    expect(formatarData(terca, "DD/MM/YYYY - HH:mm", PT)).toBe("03/02/2026 - 21:07");
    expect(formatarData(terca, "DD-MM-YYYY", EN)).toBe("03-02-2026");
  });

  it("idiomaPorCodigo_so_aceita_codigos_exatos", () => {
    expect(idiomaPorCodigo("pt-BR")).toBe(PT);
    expect(idiomaPorCodigo("en")).toBe(EN);
    expect(idiomaPorCodigo("pt-br")).toBeUndefined();
    expect(idiomaPorCodigo("")).toBeUndefined();
  });
});
