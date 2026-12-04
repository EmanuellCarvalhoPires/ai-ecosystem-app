// Estado compartilhado da Fila de Foco e do timer: `useFoco()` carrega `foco_ler`, escuta
// `foco-mudou`, faz o tique de 1 s enquanto o timer roda e expõe as ações.
// Reaproveitável pelo widget de Foco das janelas flutuantes.
import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { mensagemDeErro } from "../../api";
import {
  aoHorarioChegar,
  aoMudarFoco,
  ehConflito,
  focoAdicionar,
  focoConcluir,
  focoEditar,
  focoLer,
  focoMover,
  focoPular,
  focoRemover,
  focoTimer,
  type AcaoTimer,
  type EstadoFoco,
} from "./apiSticky";
import { criarArmazem, encerrarEscuta } from "./armazem";
import { resumoAgora, type DestaqueHorario, type ResumoAgora } from "./focoLogica";

/** Quanto tempo a tarefa cujo horário chegou fica destacada. */
export const DESTAQUE_HORARIO_MS = 8000;

export interface EstadoArmazemFoco {
  foco: EstadoFoco | null;
  /** Diferença entre o relógio do backend e o local, em ms (somada ao `Date.now()`). */
  desvioMs: number;
  carregando: boolean;
  /** Erro de leitura da fila (vira o aviso "Tentar de novo" na tela). */
  erro: string | null;
  /** Erro da última ação (adicionar, mover...); limpo na próxima ação que dá certo. */
  erroAcao: string | null;
  /** Tarefa cujo horário acabou de chegar (some sozinha); só um destaque visual, sem tirar o foco. */
  destaque: DestaqueHorario | null;
}

const INICIAL: EstadoArmazemFoco = {
  foco: null,
  desvioMs: 0,
  carregando: false,
  erro: null,
  erroAcao: null,
  destaque: null,
};

function comEstado(e: EstadoArmazemFoco, foco: EstadoFoco): EstadoArmazemFoco {
  return { ...e, foco, desvioMs: foco.agora_ms - Date.now(), carregando: false, erro: null };
}

async function carregar(): Promise<void> {
  armazem.definir((e) => ({ ...e, carregando: true }));
  try {
    const foco = await focoLer();
    if (!foco || !foco.fila || !Array.isArray(foco.fila.pendentes)) {
      throw new Error("O módulo Sticky Notes retornou um estado de Foco inválido. Atualize-o no Catálogo de módulos.");
    }
    armazem.definir((e) => comEstado(e, foco));
  } catch (e) {
    armazem.definir((atual) => ({ ...atual, carregando: false, erro: mensagemDeErro(e) }));
  }
}

const armazem = criarArmazem<EstadoArmazemFoco>(INICIAL, (definir) => {
  void carregar();
  const pararFoco = encerrarEscuta(aoMudarFoco((foco) => definir((e) => comEstado({ ...e, erroAcao: null }, foco))));
  let apagar: ReturnType<typeof setTimeout> | undefined;
  const pararHorario = encerrarEscuta(
    aoHorarioChegar(({ titulo, indice }) => {
      const destaque: DestaqueHorario = { titulo, indice, marca: Date.now() };
      definir((e) => ({ ...e, destaque }));
      clearTimeout(apagar);
      apagar = setTimeout(
        () => definir((e) => (e.destaque?.marca === destaque.marca ? { ...e, destaque: null } : e)),
        DESTAQUE_HORARIO_MS,
      );
    }),
  );
  return () => {
    pararFoco();
    pararHorario();
    clearTimeout(apagar);
  };
});

/** Mensagem para o usuário quando uma ação falha (conflito de arquivo tem texto próprio). */
export function mensagemDaAcao(erro: unknown): string {
  if (ehConflito(erro)) {
    return "O arquivo Fila de Foco.md mudou fora do app. Atualizei a lista; confira e tente de novo.";
  }
  return mensagemDeErro(erro);
}

async function executar(acao: () => Promise<EstadoFoco>): Promise<boolean> {
  try {
    const foco = await acao();
    armazem.definir((e) => comEstado({ ...e, erroAcao: null }, foco));
    return true;
  } catch (e) {
    armazem.definir((atual) => ({ ...atual, erroAcao: mensagemDaAcao(e) }));
    if (ehConflito(e)) void carregar();
    return false;
  }
}

/** Ações da fila e do timer; cada uma devolve `true` se deu certo (o erro fica em `erroAcao`). */
export const acoesFoco = {
  adicionar: (titulo: string, duracaoMin: number | null, horario: string | null = null) =>
    executar(() => focoAdicionar(titulo, duracaoMin, horario)),
  editar: (indice: number, tituloEsperado: string, titulo: string, duracaoMin: number | null, horario: string | null = null) =>
    executar(() => focoEditar(indice, tituloEsperado, titulo, duracaoMin, horario)),
  remover: (indice: number, tituloEsperado: string) => executar(() => focoRemover(indice, tituloEsperado)),
  mover: (de: number, para: number, tituloEsperado: string) => executar(() => focoMover(de, para, tituloEsperado)),
  pular: (tituloEsperado: string) => executar(() => focoPular(tituloEsperado)),
  concluir: (tituloEsperado: string) => executar(() => focoConcluir(tituloEsperado)),
  timer: (acao: AcaoTimer, minutos?: number) => executar(() => focoTimer(acao, minutos)),
  recarregar: carregar,
  limparErroAcao: () => armazem.definir((e) => (e.erroAcao === null ? e : { ...e, erroAcao: null })),
};

export interface UsoFoco extends EstadoArmazemFoco {
  /** Hora do backend agora (atualiza a cada segundo com o timer rodando). */
  agoraMs: number;
  /** Tarefa atual, timer e percentual calculados para `agoraMs`. */
  agora: ResumoAgora;
  acoes: typeof acoesFoco;
}

/** Fila de Foco ao vivo: estado, relógio de 1 s e ações. */
export function useFoco(): UsoFoco {
  const estado = useSyncExternalStore(armazem.assinar, armazem.ler);
  const [relogio, setRelogio] = useState(() => Date.now());
  const rodando = estado.foco?.timer?.iniciado_em_ms != null;

  useEffect(() => {
    if (!rodando) return;
    const intervalo = window.setInterval(() => setRelogio(Date.now()), 1000);
    return () => window.clearInterval(intervalo);
  }, [rodando]);

  // Sem timer rodando o relógio não anda: usa a hora de agora ao calcular, para o restante não ficar velho.
  const agoraMs = (rodando ? relogio : Date.now()) + estado.desvioMs;
  const agora = useMemo(() => resumoAgora(estado.foco, agoraMs), [estado.foco, agoraMs]);
  const acoes = useMemo(() => acoesFoco, []);
  return { ...estado, agoraMs, agora, acoes };
}
