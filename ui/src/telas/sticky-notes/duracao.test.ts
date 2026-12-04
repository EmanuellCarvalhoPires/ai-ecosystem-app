import { describe, expect, it } from "vitest";
import {
  DURACAO_MAXIMA_MIN,
  aplicarTextoNotificacao,
  descreverRelogio,
  formatarMinutos,
  formatarRelogio,
  interpretarDuracao,
  percentualUsado,
  rotuloDuracao,
  textoDeDuracao,
  totalGastoMin,
} from "./duracao";

function minutos(texto: string): number | null {
  const r = interpretarDuracao(texto);
  return r.ok ? r.minutos : null;
}

describe("interpretarDuracao", () => {
  it("número puro vale como minutos", () => {
    expect(minutos("45")).toBe(45);
    expect(minutos("  7 ")).toBe(7);
  });

  it("minutos com unidade", () => {
    expect(minutos("50 min")).toBe(50);
    expect(minutos("50min")).toBe(50);
    expect(minutos("90m")).toBe(90);
    expect(minutos("20 minutos")).toBe(20);
  });

  it("horas e horas com minutos", () => {
    expect(minutos("1h")).toBe(60);
    expect(minutos("2 horas")).toBe(120);
    expect(minutos("1h30")).toBe(90);
    expect(minutos("1h 30 min")).toBe(90);
    expect(minutos("2H05")).toBe(125);
    expect(minutos("1hr30")).toBe(90);
  });

  it("horas decimais e relógio", () => {
    expect(minutos("1,5h")).toBe(90);
    expect(minutos("0.5 h")).toBe(30);
    expect(minutos("1:30")).toBe(90);
    expect(minutos("0:45")).toBe(45);
  });

  it("recusa vazio, zero, texto solto e minutos fora de 0 a 59 depois das horas", () => {
    expect(interpretarDuracao("")).toEqual({ ok: false, motivo: "Digite uma duração." });
    expect(interpretarDuracao("0").ok).toBe(false);
    expect(interpretarDuracao("0 min").ok).toBe(false);
    expect(interpretarDuracao("abc").ok).toBe(false);
    expect(interpretarDuracao("1h75").ok).toBe(false);
    expect(interpretarDuracao("1:75").ok).toBe(false);
    expect(interpretarDuracao("-5").ok).toBe(false);
  });

  it("respeita o limite de 24 horas", () => {
    expect(minutos(String(DURACAO_MAXIMA_MIN))).toBe(DURACAO_MAXIMA_MIN);
    expect(interpretarDuracao(String(DURACAO_MAXIMA_MIN + 1)).ok).toBe(false);
    expect(interpretarDuracao("25h").ok).toBe(false);
  });
});

describe("formatação de minutos", () => {
  it("abaixo de uma hora, em minutos", () => {
    expect(formatarMinutos(15)).toBe("15 min");
    expect(formatarMinutos(45)).toBe("45 min");
  });

  it("horas cheias e com resto", () => {
    expect(formatarMinutos(60)).toBe("1h");
    expect(formatarMinutos(90)).toBe("1h30");
    expect(formatarMinutos(125)).toBe("2h05");
  });

  it("rótulo e texto do campo", () => {
    expect(rotuloDuracao(null)).toBe("Sem timer");
    expect(rotuloDuracao(30)).toBe("30 min");
    expect(textoDeDuracao(null)).toBe("");
    expect(textoDeDuracao(60)).toBe("1h");
  });

  it("o que a formatação escreve volta igual pela leitura", () => {
    for (const m of [1, 15, 45, 60, 90, 125, 600]) {
      expect(minutos(formatarMinutos(m))).toBe(m);
    }
  });
});

describe("relógio do timer", () => {
  it("mm:ss com tempo sobrando", () => {
    expect(formatarRelogio(38 * 60 + 12)).toBe("38:12");
    expect(formatarRelogio(5)).toBe("00:05");
    expect(formatarRelogio(0)).toBe("00:00");
  });

  it("uma hora aparece como 60:00", () => {
    expect(formatarRelogio(3600)).toBe("60:00");
  });

  it("tempo esgotado ganha o sinal de mais", () => {
    expect(formatarRelogio(-65)).toBe("+01:05");
    expect(formatarRelogio(-1)).toBe("+00:01");
  });

  it("arredonda segundos quebrados", () => {
    expect(formatarRelogio(59.6)).toBe("01:00");
  });

  it("descrição falada, no singular e no plural", () => {
    expect(descreverRelogio(38 * 60 + 12)).toBe("38 minutos e 12 segundos restantes");
    expect(descreverRelogio(61)).toBe("1 minuto e 1 segundo restantes");
    expect(descreverRelogio(-30)).toBe("Tempo esgotado há 0 minutos e 30 segundos");
  });

  it("percentual usado fica entre 0 e 100", () => {
    expect(percentualUsado(3600, 3600 - 1308)).toBe(36);
    expect(percentualUsado(3600, -10)).toBe(100);
    expect(percentualUsado(3600, 4000)).toBe(0);
    expect(percentualUsado(0, 10)).toBe(0);
  });
});

describe("resumos", () => {
  it("soma o tempo gasto das concluídas", () => {
    expect(totalGastoMin([{ gasto_min: 22 }, { gasto_min: 14 }])).toBe(36);
    expect(totalGastoMin([])).toBe(0);
  });

  it("troca as variáveis do texto da notificação", () => {
    expect(aplicarTextoNotificacao("Tempo esgotado: {tarefa} ({duracao})", "Revisar o PR", 60)).toBe(
      "Tempo esgotado: Revisar o PR (1h)",
    );
    expect(aplicarTextoNotificacao("{tarefa} / {tarefa}", "A", null)).toBe("A / A");
    expect(aplicarTextoNotificacao("Fim ({duracao})", "A", null)).toBe("Fim (Sem timer)");
  });
});
