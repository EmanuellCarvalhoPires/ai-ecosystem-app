/** Tipo visual de um aviso na fila compartilhada. */
export type TipoAviso = "info" | "sucesso" | "aviso" | "erro" | "progresso";

/** Duração padrão em milissegundos antes de o aviso desaparecer sozinho. */
export const DURACAO_PADRAO_AVISO_MS = 4000;

/** Opções ao criar ou atualizar um aviso. */
export interface OpcoesAviso {
  /** Duração em ms antes de remover automaticamente; 0 = fixo. Padrão: 4000 (ou 0 para progresso). */
  duracaoMs?: number;
  /** Tipo visual do aviso (padrão: "info"). */
  tipo?: TipoAviso;
  /** Identificador para atualizar um aviso existente (por exemplo, progresso). */
  id?: string;
  /** Percentual de progresso (0 a 100), quando aplicável. */
  progresso?: number;
}

/** Aviso exibido na fila do container de avisos. */
export interface Aviso {
  id: string;
  texto: string;
  tipo: TipoAviso;
  duracaoMs: number;
  progresso?: number;
}

export type OuvinteAvisos = () => void;

export interface ArmazemAvisos {
  avisar: (texto: string, opcoes?: OpcoesAviso) => string;
  remover: (id: string) => void;
  lerAvisos: () => readonly Aviso[];
  inscrever: (fn: OuvinteAvisos) => () => void;
  limpar: () => void;
}

function normalizarDuracao(valor: number | undefined, tipo: TipoAviso): number {
  if (valor === undefined) return tipo === "progresso" ? 0 : DURACAO_PADRAO_AVISO_MS;
  if (!Number.isFinite(valor) || valor <= 0) return 0;
  return Math.round(valor);
}

function normalizarProgresso(valor: number | undefined): number | undefined {
  if (valor === undefined || !Number.isFinite(valor)) return undefined;
  return Math.min(100, Math.max(0, Math.round(valor)));
}

/** Cria um armazém independente de avisos com fila, temporizador e assinatura. */
export function criarArmazemAvisos(): ArmazemAvisos {
  let sequencia = 0;
  let fila: Aviso[] = [];
  const temporizadores = new Map<string, ReturnType<typeof setTimeout>>();
  const ouvintes = new Set<OuvinteAvisos>();

  function notificar() {
    for (const fn of [...ouvintes]) fn();
  }

  function cancelarTemporizador(id: string) {
    const atual = temporizadores.get(id);
    if (atual !== undefined) {
      clearTimeout(atual);
      temporizadores.delete(id);
    }
  }

  function agendarRemocao(id: string, duracaoMs: number) {
    cancelarTemporizador(id);
    if (duracaoMs <= 0) return;
    const handle = setTimeout(() => {
      temporizadores.delete(id);
      remover(id);
    }, duracaoMs);
    temporizadores.set(id, handle);
  }

  function avisar(texto: string, opcoes: OpcoesAviso = {}): string {
    const id = opcoes.id ?? `aviso-${++sequencia}`;
    const indice = fila.findIndex((item) => item.id === id);

    if (indice >= 0) {
      const anterior = fila[indice];
      const tipo = opcoes.tipo ?? anterior.tipo;
      const duracaoMs =
        opcoes.duracaoMs !== undefined
          ? normalizarDuracao(opcoes.duracaoMs, tipo)
          : opcoes.tipo !== undefined && opcoes.tipo !== anterior.tipo
            ? normalizarDuracao(undefined, tipo)
            : anterior.duracaoMs;
      const progresso = opcoes.progresso !== undefined ? normalizarProgresso(opcoes.progresso) : anterior.progresso;
      const atualizado: Aviso = {
        id,
        texto,
        tipo,
        duracaoMs,
        ...(progresso !== undefined ? { progresso } : {}),
      };
      fila = fila.map((item, i) => (i === indice ? atualizado : item));
      agendarRemocao(id, duracaoMs);
      notificar();
      return id;
    }

    const tipo: TipoAviso = opcoes.tipo ?? "info";
    const duracaoMs = normalizarDuracao(opcoes.duracaoMs, tipo);
    const progresso = normalizarProgresso(opcoes.progresso);
    const novo: Aviso = {
      id,
      texto,
      tipo,
      duracaoMs,
      ...(progresso !== undefined ? { progresso } : {}),
    };
    fila = [...fila, novo];
    agendarRemocao(id, duracaoMs);
    notificar();
    return id;
  }

  function remover(id: string): void {
    cancelarTemporizador(id);
    const proximo = fila.filter((item) => item.id !== id);
    if (proximo.length === fila.length) return;
    fila = proximo;
    notificar();
  }

  function lerAvisos(): readonly Aviso[] {
    return fila;
  }

  function inscrever(fn: OuvinteAvisos): () => void {
    ouvintes.add(fn);
    return () => {
      ouvintes.delete(fn);
    };
  }

  function limpar(): void {
    for (const id of [...temporizadores.keys()]) {
      cancelarTemporizador(id);
    }
    if (fila.length === 0) return;
    fila = [];
    notificar();
  }

  return { avisar, remover, lerAvisos, inscrever, limpar };
}

const padrao = criarArmazemAvisos();

/** Enfileira ou atualiza um aviso (por id) e devolve o id. */
export function avisar(texto: string, opcoes?: OpcoesAviso): string {
  return padrao.avisar(texto, opcoes);
}

/** Remove um aviso pelo id. */
export function remover(id: string): void {
  padrao.remover(id);
}

/** Lista atual de avisos visíveis, na ordem de chegada. */
export function lerAvisos(): readonly Aviso[] {
  return padrao.lerAvisos();
}

/** Inscreve um ouvinte para mudanças na fila de avisos; devolve função para cancelar. */
export function inscrever(fn: OuvinteAvisos): () => void {
  return padrao.inscrever(fn);
}

/** Remove todos os avisos e cancela temporizadores pendentes. */
export function limparAvisos(): void {
  padrao.limpar();
}
