import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EVENTO_APROVACAO } from "../api";
import { EVENTO_APROVACOES_MUDARAM } from "../componentes/pedidoAprovacao";
import { EVENTO_PROPOSTA, EVENTO_PROPOSTAS_MUDARAM } from "../editor/apiNotas";
import { EVENTO_ATUALIZACOES_MUDARAM } from "../telas/configuracoes/atualizacaoOficial";
import { criarAgregadorSino } from "./agregadorSino";

function criarBarramentoEventos() {
  const janela = new Map<string, Set<() => void>>();
  const tauri = new Map<string, Set<(payload: unknown) => void>>();

  return {
    escutarEventoJanela(evento: string, ouvinte: () => void) {
      let grupo = janela.get(evento);
      if (!grupo) {
        grupo = new Set();
        janela.set(evento, grupo);
      }
      grupo.add(ouvinte);
      return () => {
        grupo?.delete(ouvinte);
      };
    },
    escutarEventoTauri<T = unknown>(evento: string, aoReceber: (payload: T) => void) {
      let grupo = tauri.get(evento);
      if (!grupo) {
        grupo = new Set();
        tauri.set(evento, grupo);
      }
      const envoltorio = (payload: unknown) => aoReceber(payload as T);
      grupo.add(envoltorio);
      return () => {
        grupo?.delete(envoltorio);
      };
    },
    emitirJanela(evento: string) {
      for (const fn of [...(janela.get(evento) ?? [])]) fn();
    },
    emitirTauri(evento: string, payload: unknown = {}) {
      for (const fn of [...(tauri.get(evento) ?? [])]) fn(payload);
    },
    totalOuvintes() {
      let n = 0;
      for (const s of janela.values()) n += s.size;
      for (const s of tauri.values()) n += s.size;
      return n;
    },
  };
}

describe("agregadorSino", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("carrega aprovações, propostas e atualizações na primeira assinatura e limpa no último cancelamento", async () => {
    const barramento = criarBarramentoEventos();
    const listarAprovacoes = vi.fn(async () => [{ id: "1" }, { id: "2" }]);
    const listarPropostas = vi.fn(async () => [{ id: "p1" }]);
    let atualizacoes = 1;

    const agregador = criarAgregadorSino({
      listarAprovacoes,
      listarPropostas,
      contarAtualizacoes: () => atualizacoes,
      lerPreferenciasSistema: async () => ({ verificar_atualizacoes_ao_abrir: false }),
      escutarEventoJanela: barramento.escutarEventoJanela,
      escutarEventoTauri: barramento.escutarEventoTauri,
    });

    const avisos = vi.fn();
    const cancelar = agregador.armazem.assinar(avisos);
    await vi.advanceTimersByTimeAsync(0);

    expect(agregador.armazem.ler()).toEqual({
      aprovacoes: 2,
      propostas: 1,
      atualizacoes: 1,
      total: 4,
      alerta: true,
    });
    expect(barramento.totalOuvintes()).toBe(5);

    // Eventos de janela e Tauri disparam atualização imediata sem esperar o polling.
    listarPropostas.mockResolvedValueOnce([]);
    atualizacoes = 0;
    barramento.emitirJanela(EVENTO_PROPOSTAS_MUDARAM);
    barramento.emitirJanela(EVENTO_ATUALIZACOES_MUDARAM);
    await vi.advanceTimersByTimeAsync(0);
    expect(agregador.armazem.ler()).toEqual({
      aprovacoes: 2,
      propostas: 0,
      atualizacoes: 0,
      total: 2,
      alerta: false,
    });

    listarAprovacoes.mockResolvedValueOnce([{ id: "1" }]);
    barramento.emitirTauri(EVENTO_APROVACAO);
    await vi.advanceTimersByTimeAsync(0);
    expect(agregador.armazem.ler().aprovacoes).toBe(1);

    cancelar();
    expect(barramento.totalOuvintes()).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("consulta atualizações após o atraso inicial só quando a preferência está habilitada e reage ao polling", async () => {
    const barramento = criarBarramentoEventos();
    const listarAprovacoes = vi.fn<() => Promise<unknown[]>>(async () => []);
    const listarPropostas = vi.fn<() => Promise<unknown[]>>(async () => []);
    const verificarAtualizacoes = vi.fn(async () => undefined);

    const agregador = criarAgregadorSino({
      listarAprovacoes,
      listarPropostas,
      contarAtualizacoes: () => 0,
      lerPreferenciasSistema: async () => ({ verificar_atualizacoes_ao_abrir: true }),
      verificarAtualizacoes,
      escutarEventoJanela: barramento.escutarEventoJanela,
      escutarEventoTauri: barramento.escutarEventoTauri,
      intervaloMs: 1000,
      atrasoAtualizacaoMs: 200,
    });

    const cancelar = agregador.armazem.assinar(() => undefined);
    await vi.advanceTimersByTimeAsync(199);
    expect(verificarAtualizacoes).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    expect(verificarAtualizacoes).toHaveBeenCalledTimes(1);

    listarAprovacoes.mockResolvedValueOnce([{ id: "a" }]);
    listarPropostas.mockResolvedValueOnce([{ id: "p" }]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(agregador.armazem.ler()).toEqual({
      aprovacoes: 1,
      propostas: 1,
      atualizacoes: 0,
      total: 2,
      alerta: true,
    });

    // Evento de mudança de aprovações ou nova proposta também atualiza.
    listarAprovacoes.mockResolvedValueOnce([]);
    barramento.emitirJanela(EVENTO_APROVACOES_MUDARAM);
    listarPropostas.mockResolvedValueOnce([]);
    barramento.emitirTauri(EVENTO_PROPOSTA);
    await vi.advanceTimersByTimeAsync(0);
    expect(agregador.armazem.ler().total).toBe(0);

    cancelar();
  });

  it("ignora respostas tardias depois que o último assinante cancela", async () => {
    let resolverAprovacoes!: (lista: unknown[]) => void;
    const agregador = criarAgregadorSino({
      listarAprovacoes: () => new Promise((r) => { resolverAprovacoes = r; }),
      listarPropostas: async () => [],
      contarAtualizacoes: () => 0,
      lerPreferenciasSistema: async () => ({ verificar_atualizacoes_ao_abrir: false }),
      escutarEventoJanela: () => () => undefined,
      escutarEventoTauri: () => () => undefined,
    });

    const cancelar = agregador.armazem.assinar(() => undefined);
    cancelar();

    resolverAprovacoes([{ id: "tardia" }]);
    await vi.advanceTimersByTimeAsync(0);
    expect(agregador.armazem.ler().aprovacoes).toBe(0);
  });
});
