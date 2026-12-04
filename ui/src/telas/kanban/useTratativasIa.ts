import { useCallback, useEffect, useRef, useState } from "react";
import { kanbanAtividadeLogs } from "./apiKanban";
import {
  assinaturaEstados,
  avaliarTratativa,
  derivarEstados,
  INTERVALO_LOGS_MS,
  INTERVALO_TICK_MS,
  logsAtivosPorCard,
  logsParaConsultar,
  registrarEventoTratativa,
  tratativaExpirada,
  type EventoTratativa,
  type Tratativa,
} from "./atividadeIa";
import type { EstadoAnimacaoCard } from "./identidadeAgente";

export interface OpcoesTratativasIa {
  /** Animações do Kanban ligadas e aba visível. */
  habilitado: boolean;
  /** Caminhos dos logs vinculados ao ticket do card (vazio se não houver). */
  logsDoCard: (cardId: string) => readonly string[];
}

export interface TratativasIa {
  /** Estado visual de cada card em que a IA atua, entregue ao contexto do Kanban. */
  estados: Map<string, EstadoAnimacaoCard>;
  /** Registra um evento de tool do Kanban sobre um card. */
  registrar: (cardId: string, evento: EventoTratativa) => void;
  /** Encerra todas as tratativas (aba oculta ou animações desligadas). */
  limpar: () => void;
}

/**
 * Mantém as tratativas da IA nos cards: um relógio reavalia o estado a cada segundo e, enquanto
 * houver cards em andamento, uma leitura periódica pergunta ao app se os logs vinculados ainda
 * estão ativos. Nada roda quando não há card em tratativa.
 */
export function useTratativasIa({ habilitado, logsDoCard }: OpcoesTratativasIa): TratativasIa {
  const tratativasRef = useRef(new Map<string, Tratativa>());
  const logsAtivosRef = useRef(new Map<string, boolean>());
  const assinaturaRef = useRef("");
  const consultandoRef = useRef(false);
  const vivoRef = useRef(true);
  const habilitadoRef = useRef(habilitado);
  habilitadoRef.current = habilitado;
  const logsDoCardRef = useRef(logsDoCard);
  logsDoCardRef.current = logsDoCard;

  const [estados, setEstados] = useState<Map<string, EstadoAnimacaoCard>>(() => new Map());
  const [rodando, setRodando] = useState(false);

  const reavaliar = useCallback(() => {
    const agora = Date.now();
    const mapa = tratativasRef.current;
    for (const [id, atual] of mapa) {
      const proxima = avaliarTratativa(atual, logsAtivosRef.current.get(id) ?? false, agora);
      if (tratativaExpirada(proxima, agora)) {
        mapa.delete(id);
        logsAtivosRef.current.delete(id);
      } else if (proxima !== atual) {
        mapa.set(id, proxima);
      }
    }
    const derivado = derivarEstados(mapa, agora);
    const assinatura = assinaturaEstados(derivado);
    if (assinatura !== assinaturaRef.current) {
      assinaturaRef.current = assinatura;
      setEstados(derivado);
    }
    setRodando(mapa.size > 0);
  }, []);

  const consultarLogs = useCallback(() => {
    if (consultandoRef.current || !habilitadoRef.current) return;
    const pedido = logsParaConsultar(tratativasRef.current, (id) => logsDoCardRef.current(id));
    if (pedido.size === 0) return;
    consultandoRef.current = true;
    const todos = Array.from(new Set(Array.from(pedido.values()).flat()));
    kanbanAtividadeLogs(todos)
      .then((resultado) => {
        if (!vivoRef.current) return;
        for (const [id, ativo] of logsAtivosPorCard(pedido, resultado)) {
          logsAtivosRef.current.set(id, ativo);
        }
        reavaliar();
      })
      .catch(() => undefined)
      .finally(() => {
        consultandoRef.current = false;
      });
  }, [reavaliar]);

  const registrar = useCallback(
    (cardId: string, evento: EventoTratativa) => {
      if (!habilitadoRef.current) return;
      const mapa = tratativasRef.current;
      mapa.set(cardId, registrarEventoTratativa(mapa.get(cardId), evento, Date.now()));
      reavaliar();
      consultarLogs();
    },
    [reavaliar, consultarLogs],
  );

  const limpar = useCallback(() => {
    tratativasRef.current.clear();
    logsAtivosRef.current.clear();
    assinaturaRef.current = "";
    setEstados((atual) => (atual.size === 0 ? atual : new Map()));
    setRodando(false);
  }, []);

  useEffect(() => {
    vivoRef.current = true;
    return () => {
      vivoRef.current = false;
    };
  }, []);

  useEffect(() => {
    if (!habilitado) limpar();
  }, [habilitado, limpar]);

  useEffect(() => {
    if (!rodando || !habilitado) return undefined;
    const tick = window.setInterval(reavaliar, INTERVALO_TICK_MS);
    const leitura = window.setInterval(consultarLogs, INTERVALO_LOGS_MS);
    return () => {
      window.clearInterval(tick);
      window.clearInterval(leitura);
    };
  }, [rodando, habilitado, reavaliar, consultarLogs]);

  return { estados, registrar, limpar };
}
