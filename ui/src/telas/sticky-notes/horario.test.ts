import { describe, expect, it } from "vitest";
import {
  descreverHorario,
  horarioDoCampo,
  horarioValido,
  interpretarHorario,
  rotuloHorario,
  textoDeHorario,
} from "./horario";

function ok(texto: string): string | null {
  const r = interpretarHorario(texto);
  return r.ok ? r.horario : null;
}

describe("interpretarHorario", () => {
  it("aceita HH:MM e normaliza", () => {
    expect(ok("15:30")).toBe("15:30");
    expect(ok("9:05")).toBe("09:05");
    expect(ok("00:00")).toBe("00:00");
    expect(ok("23:59")).toBe("23:59");
  });

  it("aceita a forma com h", () => {
    expect(ok("15h30")).toBe("15:30");
    expect(ok("15h")).toBe("15:00");
    expect(ok("9h")).toBe("09:00");
    expect(ok("9h05")).toBe("09:05");
    expect(ok("15H30")).toBe("15:30");
  });

  it("ignora espaços e sufixos", () => {
    expect(ok("  15 : 30 ")).toBe("15:30");
    expect(ok("15h 30")).toBe("15:30");
    expect(ok("15:30h")).toBe("15:30");
    expect(ok("15h30min")).toBe("15:30");
  });

  it("recusa horas e minutos fora do intervalo", () => {
    const hora = interpretarHorario("24:00");
    expect(hora.ok).toBe(false);
    if (!hora.ok) expect(hora.motivo).toContain("0 a 23");
    const minuto = interpretarHorario("10:60");
    expect(minuto.ok).toBe(false);
    if (!minuto.ok) expect(minuto.motivo).toContain("00 a 59");
    expect(interpretarHorario("25h").ok).toBe(false);
  });

  it("recusa texto que não é horário", () => {
    for (const texto of ["15", "abc", "15:3", "15:300", "1h2", "-1:30", "15:30:10", "meio-dia"]) {
      expect(interpretarHorario(texto).ok, texto).toBe(false);
    }
  });

  it("vazio pede um horário", () => {
    const r = interpretarHorario("   ");
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.motivo).toBe("Digite um horário.");
  });
});

describe("horarioDoCampo", () => {
  it("vazio é sem horário", () => {
    expect(horarioDoCampo("")).toEqual({ ok: true, horario: null });
    expect(horarioDoCampo("  ")).toEqual({ ok: true, horario: null });
  });

  it("válido normaliza e inválido vira erro de campo", () => {
    expect(horarioDoCampo("15h30")).toEqual({ ok: true, horario: "15:30" });
    const r = horarioDoCampo("quinze");
    expect(r.ok).toBe(false);
  });
});

describe("horarioValido e rótulos", () => {
  it("só vale HH:MM de 24 h", () => {
    expect(horarioValido("15:30")).toBe("15:30");
    expect(horarioValido(" 07:05 ")).toBe("07:05");
    expect(horarioValido("7:05")).toBeNull();
    expect(horarioValido("25:00")).toBeNull();
    expect(horarioValido(null)).toBeNull();
    expect(horarioValido(undefined)).toBeNull();
  });

  it("monta os textos da edição e da lista", () => {
    expect(textoDeHorario("09:00")).toBe("09:00");
    expect(textoDeHorario(null)).toBe("");
    expect(rotuloHorario("09:00")).toBe("09:00");
    expect(rotuloHorario(null)).toBe("Sem horário");
    expect(descreverHorario("15:30")).toBe("às 15:30");
  });
});
