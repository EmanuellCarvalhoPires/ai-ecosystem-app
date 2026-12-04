import { describe, expect, it } from "vitest";
import type { TarefaFoco } from "../telas/sticky-notes/apiSticky";
import type { ResumoAgora } from "../telas/sticky-notes/focoLogica";
import {
  CONCLUSAO_PILULA_MS,
  acaoDoAtalho,
  controlesTimer,
  decidirAlternar,
  decidirConclusaoPilula,
  decidirTroca,
  deslocamentoAnel,
  formatarTempoBolinha,
  indicesPularPara,
  passouDoLimiarArraste,
  proximaTarefa,
  textoConclusao,
  textosTimer,
  visaoPilula,
  visaoPilulaConcluida,
  type TeclaPressionada,
} from "./widgetLogica";

const tarefa: TarefaFoco = { titulo: "Revisar o PR do Clonador", duracao_min: 60, horario: null };

function resumo(extra: Partial<ResumoAgora>): ResumoAgora {
  return { situacao: "rodando", tarefa, duracaoSeg: 3600, restanteSeg: 2292, percentual: 36, ...extra };
}

function tecla(key: string, extra: Partial<TeclaPressionada> = {}): TeclaPressionada {
  return { key, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...extra };
}

describe("anel de progresso", () => {
  it("o deslocamento é o que falta do tempo usado", () => {
    expect(deslocamentoAnel(0)).toBe(100);
    expect(deslocamentoAnel(36)).toBe(64);
    expect(deslocamentoAnel(100)).toBe(0);
  });

  it("limita fora de 0 a 100 e trata valor inválido como vazio", () => {
    expect(deslocamentoAnel(-5)).toBe(100);
    expect(deslocamentoAnel(140)).toBe(0);
    expect(deslocamentoAnel(Number.NaN)).toBe(100);
  });
});

describe("pílula da bolinha", () => {
  it("rodando: minutos restantes, nome da tarefa, tempo no centro e anel pelo tempo gasto", () => {
    const v = visaoPilula(resumo({}));
    expect(v.estado).toBe("andamento");
    expect(v.glifo).toBe("check");
    expect(v.tempoCentro).toBe("38m");
    expect(v.subtitulo).toBe("38 min");
    expect(v.titulo).toBe("Revisar o PR do Clonador");
    expect(v.fracao).toBe(0.36);
    expect(v.urgente).toBe(false);
    expect(v.dica).toBe("Foco · 38 min restantes · arraste para mover");
    expect(v.rotulo).toContain("Revisar o PR do Clonador");
    expect(v.rotulo).toContain("38 minutos restantes");
    expect(v.rotulo).toContain("Tab");
  });

  it("formata o tempo no centro da bolinha em horas e minutos compactos", () => {
    expect(formatarTempoBolinha(5400)).toBe("1h 30m");
    expect(formatarTempoBolinha(3600)).toBe("1h");
    expect(formatarTempoBolinha(2700)).toBe("45m");
    expect(formatarTempoBolinha(898)).toBe("14m");
    expect(formatarTempoBolinha(60)).toBe("1m");
    expect(formatarTempoBolinha(45)).toBe("<1m");
    expect(formatarTempoBolinha(7500)).toBe("2h 5m");
  });

  it("com menos de um minuto o título é <1 min e o centro é <1m", () => {
    const v = visaoPilula(resumo({ restanteSeg: 45, percentual: 99 }));
    expect(v.tempoCentro).toBe("<1m");
    expect(v.subtitulo).toBe("<1 min");
    expect(v.rotulo).toContain("menos de 1 minuto restantes");
    expect(v.dica).toContain("menos de 1 min restantes");
    expect(v.urgente).toBe(true);
    expect(visaoPilula(resumo({ restanteSeg: 60, percentual: 98 })).subtitulo).toBe("1 min");
    expect(visaoPilula(resumo({ restanteSeg: 60, percentual: 98 })).tempoCentro).toBe("1m");
  });

  it("só pulsa com o timer rodando e faltando menos de 1 minuto", () => {
    expect(visaoPilula(resumo({ restanteSeg: 60, percentual: 98 })).urgente).toBe(false);
    expect(visaoPilula(resumo({ restanteSeg: 59, percentual: 98 })).urgente).toBe(true);
    expect(visaoPilula(resumo({ situacao: "pausado", restanteSeg: 30, percentual: 99 })).urgente).toBe(false);
    expect(visaoPilula(resumo({ situacao: "esgotado", restanteSeg: -3, percentual: 100 })).urgente).toBe(false);
  });

  it("pausado: mostra tempo restante no centro, título Pausado e o anel parado onde estava", () => {
    const v = visaoPilula(resumo({ situacao: "pausado", restanteSeg: 1907, percentual: 47 }));
    expect(v.estado).toBe("pausado");
    expect(v.glifo).toBe("pause");
    expect(v.tempoCentro).toBe("31m");
    expect(v.subtitulo).toBe("Pausado");
    expect(v.titulo).toBe("Revisar o PR do Clonador");
    expect(v.fracao).toBe(0.47);
    expect(v.rotulo).toContain("31 minutos restantes");
  });

  it("tempo esgotado: título Esgotou, glifo de alerta e o anel cheio", () => {
    const v = visaoPilula(resumo({ situacao: "esgotado", restanteSeg: -4, percentual: 100 }));
    expect(v.estado).toBe("esgotado");
    expect(v.glifo).toBe("alerta");
    expect(v.tempoCentro).toBeNull();
    expect(v.subtitulo).toBe("Esgotou");
    expect(v.titulo).toBe("Revisar o PR do Clonador");
    expect(v.fracao).toBe(1);
    expect(v.dica).toBe("Tempo esgotado · arraste para mover");
  });

  it("sem tarefa: Adicionar, nova tarefa, Plus e nenhum anel", () => {
    const v = visaoPilula({ situacao: "sem-tarefa", tarefa: null, duracaoSeg: 0, restanteSeg: 0, percentual: 0 });
    expect(v.estado).toBe("vazio");
    expect(v.glifo).toBe("mais");
    expect(v.tempoCentro).toBeNull();
    expect(v.titulo).toBe("Adicionar");
    expect(v.subtitulo).toBe("nova tarefa");
    expect(v.fracao).toBeNull();
    expect(v.dica).toBe("Sem tarefa · adicionar a próxima");
  });

  it("tarefa parada mostra a duração no centro e o anel vazio; sem timer, mantém o glifo", () => {
    const parada = visaoPilula(resumo({ situacao: "parado", restanteSeg: 900, duracaoSeg: 900, percentual: 0 }));
    expect(parada.estado).toBe("parado");
    expect(parada.glifo).toBe("play");
    expect(parada.tempoCentro).toBe("15m");
    expect(parada.subtitulo).toBe("15 min");
    expect(parada.fracao).toBe(0);
    const sem = visaoPilula(resumo({ situacao: "sem-timer", duracaoSeg: 0, restanteSeg: 0, percentual: 0 }));
    expect(sem.estado).toBe("sem-timer");
    expect(sem.tempoCentro).toBeNull();
    expect(sem.subtitulo).toBe("Sem timer");
    expect(sem.fracao).toBe(0);
  });

  it("o anel nunca passa de 0 a 1, mesmo com percentual fora da faixa", () => {
    expect(visaoPilula(resumo({ percentual: 140 })).fracao).toBe(1);
    expect(visaoPilula(resumo({ percentual: -5 })).fracao).toBe(0);
    expect(visaoPilula(resumo({ percentual: Number.NaN })).fracao).toBe(0);
  });

  it("o nome comprido vai inteiro para o subtítulo (a interface trunca com reticências)", () => {
    const nome = "Revisar o pull request do Clonador de Projetos e responder aos comentários do time";
    const v = visaoPilula(resumo({ tarefa: { titulo: nome, duracao_min: 60, horario: null } }));
    expect(v.titulo).toBe(nome);
    expect(v.rotulo).toContain(nome);
  });

  it("a conclusão completa o anel, mostra o check e guarda o nome da tarefa", () => {
    const v = visaoPilulaConcluida("Revisar o PR");
    expect(v.estado).toBe("concluindo");
    expect(v.glifo).toBe("check");
    expect(v.subtitulo).toBe("Concluída");
    expect(v.titulo).toBe("Revisar o PR");
    expect(v.fracao).toBe(1);
    expect(v.urgente).toBe(false);
  });

  it("só a tarefa concluída (não a pulada ou removida) dispara o pop da conclusão", () => {
    expect(decidirConclusaoPilula("A", "B", "A")).toBe("A");
    expect(decidirConclusaoPilula("A", null, "A")).toBe("A");
    expect(decidirConclusaoPilula("A", "B", "Z")).toBeNull();
    expect(decidirConclusaoPilula("A", "B", null)).toBeNull();
    expect(decidirConclusaoPilula("A", "A", "A")).toBeNull();
    expect(decidirConclusaoPilula(null, "B", "A")).toBeNull();
  });

  it("a conclusão dura menos de um segundo (o pop de ~280 ms cabe com folga)", () => {
    expect(CONCLUSAO_PILULA_MS).toBeGreaterThan(280);
    expect(CONCLUSAO_PILULA_MS).toBeLessThan(1000);
  });
});

describe("textos do timer no card", () => {
  it("rodando", () => {
    expect(textosTimer(resumo({}))).toEqual({
      tempo: "38:12",
      ariaTempo: "38 minutos e 12 segundos restantes",
      estado: "Rodando",
      detalhe: "de 1h",
    });
  });

  it("pausado e pronta para iniciar", () => {
    expect(textosTimer(resumo({ situacao: "pausado", restanteSeg: 1907 }))?.estado).toBe("Pausado");
    const parada = textosTimer(resumo({ situacao: "parado", duracaoSeg: 900, restanteSeg: 900 }));
    expect(parada?.tempo).toBe("15:00");
    expect(parada?.estado).toBe("Pronta para iniciar");
    expect(parada?.detalhe).toBe("de 15 min");
  });

  it("tempo esgotado mostra o tempo extra com +", () => {
    expect(textosTimer(resumo({ situacao: "esgotado", restanteSeg: -4 }))).toEqual({
      tempo: "+00:04",
      ariaTempo: "Tempo esgotado há 0 minutos e 4 segundos",
      estado: "Tempo esgotado · 1h",
      detalhe: "tempo extra",
    });
  });

  it("sem timer e sem tarefa não têm bloco de timer", () => {
    expect(textosTimer(resumo({ situacao: "sem-timer" }))).toBeNull();
    expect(textosTimer(resumo({ situacao: "sem-tarefa", tarefa: null }))).toBeNull();
  });
});

describe("controles do timer", () => {
  it("cada situação tem um botão principal", () => {
    expect(controlesTimer("rodando")?.principal).toBe("pausar");
    expect(controlesTimer("pausado")?.principal).toBe("iniciar");
    expect(controlesTimer("parado")?.principal).toBe("iniciar");
    expect(controlesTimer("esgotado")?.principal).toBe("concluir");
    expect(controlesTimer("sem-timer")).toBeNull();
    expect(controlesTimer("sem-tarefa")).toBeNull();
  });

  it("reiniciar some no esgotado e fica desabilitado antes de iniciar", () => {
    expect(controlesTimer("rodando")?.reiniciar).toBe("ativo");
    expect(controlesTimer("parado")?.reiniciar).toBe("desabilitado");
    expect(controlesTimer("esgotado")?.reiniciar).toBe("oculto");
  });
});

describe("linha Próxima", () => {
  it("mostra a segunda pendente com a duração", () => {
    expect(proximaTarefa([tarefa, { titulo: "Responder o e-mail", duracao_min: 15, horario: "15:30" }])).toEqual({
      nome: "Responder o e-mail",
      duracao: "15 min",
      horario: "15:30",
    });
    expect(proximaTarefa([tarefa, { titulo: "Organizar anexos", duracao_min: null, horario: null }])?.duracao).toBe(
      "Sem timer",
    );
  });

  it("é nula quando a atual é a última", () => {
    expect(proximaTarefa([tarefa])).toBeNull();
    expect(proximaTarefa([])).toBeNull();
  });
});

describe("atalhos do widget", () => {
  it("fora de campos: Espaço, Ctrl+Enter, Ctrl+R, Ctrl+5, Ctrl+1", () => {
    expect(acaoDoAtalho(tecla(" "), false)).toBe("alternar");
    expect(acaoDoAtalho(tecla("Enter", { ctrlKey: true }), false)).toBe("concluir");
    expect(acaoDoAtalho(tecla("r", { ctrlKey: true }), false)).toBe("reiniciar");
    expect(acaoDoAtalho(tecla("5", { ctrlKey: true }), false)).toBe("mais5");
    expect(acaoDoAtalho(tecla("1", { ctrlKey: true }), false)).toBe("mais15");
  });

  it("Ctrl+L alterna a fila e Ctrl+Shift+F reduz ou expande", () => {
    expect(acaoDoAtalho(tecla("l", { ctrlKey: true }), false)).toBe("fila");
    expect(acaoDoAtalho(tecla("F", { ctrlKey: true, shiftKey: true }), false)).toBe("bolinha");
    expect(acaoDoAtalho(tecla("f", { ctrlKey: true, shiftKey: true }), true)).toBe("bolinha");
  });

  it("dentro de um campo só valem Ctrl+L, Ctrl+Shift+F e Esc", () => {
    expect(acaoDoAtalho(tecla(" "), true)).toBeNull();
    expect(acaoDoAtalho(tecla("Enter", { ctrlKey: true }), true)).toBeNull();
    expect(acaoDoAtalho(tecla("r", { ctrlKey: true }), true)).toBeNull();
    expect(acaoDoAtalho(tecla("l", { ctrlKey: true }), true)).toBe("fila");
    expect(acaoDoAtalho(tecla("Escape"), true)).toBe("esc");
  });

  it("ignora Alt e Meta e teclas comuns", () => {
    expect(acaoDoAtalho(tecla(" ", { altKey: true }), false)).toBeNull();
    expect(acaoDoAtalho(tecla("l", { ctrlKey: true, metaKey: true }), false)).toBeNull();
    expect(acaoDoAtalho(tecla("a"), false)).toBeNull();
    expect(acaoDoAtalho(tecla("z", { ctrlKey: true }), false)).toBeNull();
  });
});

describe("troca de tarefa", () => {
  it("só há troca quando o topo da fila mudou", () => {
    expect(decidirTroca(null, "A", null)).toBeNull();
    expect(decidirTroca("A", "A", null)).toBeNull();
    expect(decidirTroca("A", "B", null)).toEqual({ titulo: "A", concluida: false });
  });

  it("marca como concluída quando a última concluída é a que saiu", () => {
    expect(decidirTroca("A", "B", "A")).toEqual({ titulo: "A", concluida: true });
    expect(decidirTroca("A", null, "A")).toEqual({ titulo: "A", concluida: true });
  });

  it("texto do aviso de conclusão", () => {
    expect(textoConclusao(41)).toBe("Concluída em 41 min");
    expect(textoConclusao(90)).toBe("Concluída em 1h30");
  });
});

describe("Espaço e arraste da bolinha", () => {
  it("o Espaço pausa o que roda e inicia o que está parado ou pausado", () => {
    expect(decidirAlternar("rodando")).toBe("pausar");
    expect(decidirAlternar("pausado")).toBe("iniciar");
    expect(decidirAlternar("parado")).toBe("iniciar");
    expect(decidirAlternar("esgotado")).toBeNull();
    expect(decidirAlternar("sem-timer")).toBeNull();
    expect(decidirAlternar("sem-tarefa")).toBeNull();
  });

  it("só é arraste depois de mover mais de 4 px", () => {
    expect(passouDoLimiarArraste({ x: 10, y: 10 }, { x: 12, y: 12 })).toBe(false);
    expect(passouDoLimiarArraste({ x: 10, y: 10 }, { x: 14, y: 10 })).toBe(false);
    expect(passouDoLimiarArraste({ x: 10, y: 10 }, { x: 16, y: 10 })).toBe(true);
    expect(passouDoLimiarArraste({ x: 0, y: 0 }, { x: 3, y: 4 }, 4)).toBe(true);
  });
});

describe("pular para esta na fila do widget", () => {
  it("move o item das seguintes (i + 1) para o topo da fila (índice 0, tarefa atual)", () => {
    expect(indicesPularPara(0)).toEqual({ de: 1, para: 0 });
    expect(indicesPularPara(1)).toEqual({ de: 2, para: 0 });
    expect(indicesPularPara(3)).toEqual({ de: 4, para: 0 });
  });
});
