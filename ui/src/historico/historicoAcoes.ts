// Gerenciador único de histórico de ações do usuário (AIE-51).
//
// Cada contexto (por exemplo, um quadro Kanban aberto) tem sua própria pilha de
// ações desfazíveis, em memória, com no máximo `LIMITE_ACOES` entradas. Uma ação
// guarda como desfazer e como refazer; o chamador registra a ação já executada.
// Só ações do usuário entram aqui: mudanças feitas pela IA via MCP não passam
// por este módulo. Um contexto também pode ter um "delegado", que usa o histórico
// próprio de outra peça (por exemplo, o CodeMirror da nota) quando a pilha está vazia.

/** Quantas ações cada contexto guarda, no máximo. */
export const LIMITE_ACOES = 100;

/** Uma ação do usuário que já foi executada e que pode ser desfeita e refeita. */
export interface AcaoDesfazivel {
  /** Texto curto e discreto, em minúsculas, usado no aviso ("mover card"). */
  rotulo: string;
  desfazer: () => Promise<void> | void;
  refazer: () => Promise<void> | void;
}

export type SentidoHistorico = "desfeito" | "refeito";

/** Resultado de um desfazer ou refazer que aconteceu de verdade. */
export interface ResultadoHistorico {
  contexto: string;
  sentido: SentidoHistorico;
  rotulo: string;
}

/** Histórico próprio de outra peça, usado quando a pilha do contexto não tem o que aplicar. */
export interface DelegadoHistorico {
  rotulo: string;
  /** Devolve `true` quando desfez algo. */
  desfazer: () => boolean;
  /** Devolve `true` quando refez algo. */
  refazer: () => boolean;
}

export type OuvinteHistorico = (resultado: ResultadoHistorico) => void;

/** Erro de uma ação que não pôde ser desfeita ou refeita (a ação sai da pilha). */
export class ErroHistorico extends Error {
  constructor(
    readonly rotulo: string,
    readonly sentido: SentidoHistorico,
    readonly causa: unknown,
  ) {
    super(causa instanceof Error ? causa.message : String(causa));
    this.name = "ErroHistorico";
  }
}

interface PilhaContexto {
  desfazer: AcaoDesfazivel[];
  refazer: AcaoDesfazivel[];
}

export interface GerenciadorHistorico {
  /** Registra uma ação já executada; apaga as ações refeitas pendentes. */
  registrar: (contexto: string, acao: AcaoDesfazivel) => void;
  /** Registra no contexto ativo; sem contexto ativo, ignora. */
  registrarNoAtivo: (acao: AcaoDesfazivel) => void;
  desfazer: (contexto: string) => Promise<ResultadoHistorico | null>;
  refazer: (contexto: string) => Promise<ResultadoHistorico | null>;
  podeDesfazer: (contexto: string) => boolean;
  podeRefazer: (contexto: string) => boolean;
  /** Rótulo da próxima ação a desfazer (ou do delegado), se houver. */
  proximoRotulo: (contexto: string) => string | null;
  limpar: (contexto?: string) => void;
  /** O contexto ativo é o da tela visível; só ele responde ao atalho global. */
  ativarContexto: (contexto: string) => void;
  desativarContexto: (contexto: string) => void;
  contextoAtivo: () => string | null;
  definirDelegado: (contexto: string, delegado: DelegadoHistorico | null) => void;
  /** Avisa depois de cada desfazer ou refazer concluído. */
  inscrever: (ouvinte: OuvinteHistorico) => () => void;
}

/** Cria um gerenciador independente (o app usa a instância `historicoApp`). */
export function criarGerenciadorHistorico(limite: number = LIMITE_ACOES): GerenciadorHistorico {
  const pilhas = new Map<string, PilhaContexto>();
  const delegados = new Map<string, DelegadoHistorico>();
  const ouvintes = new Set<OuvinteHistorico>();
  let ativo: string | null = null;
  // Evita dois desfazer ao mesmo tempo (as ações chamam o disco e demoram).
  let ocupado: Promise<unknown> = Promise.resolve();

  function pilha(contexto: string): PilhaContexto {
    let p = pilhas.get(contexto);
    if (p === undefined) {
      p = { desfazer: [], refazer: [] };
      pilhas.set(contexto, p);
    }
    return p;
  }

  function registrar(contexto: string, acao: AcaoDesfazivel) {
    const p = pilha(contexto);
    p.desfazer.push(acao);
    if (p.desfazer.length > limite) p.desfazer.splice(0, p.desfazer.length - limite);
    p.refazer = [];
  }

  function notificar(resultado: ResultadoHistorico) {
    for (const ouvinte of [...ouvintes]) ouvinte(resultado);
  }

  async function aplicar(contexto: string, sentido: SentidoHistorico): Promise<ResultadoHistorico | null> {
    const p = pilha(contexto);
    const origem = sentido === "desfeito" ? p.desfazer : p.refazer;
    const acao = origem.pop();
    if (acao === undefined) {
      const delegado = delegados.get(contexto);
      if (delegado === undefined) return null;
      const feito = sentido === "desfeito" ? delegado.desfazer() : delegado.refazer();
      if (!feito) return null;
      const resultado = { contexto, sentido, rotulo: delegado.rotulo };
      notificar(resultado);
      return resultado;
    }
    try {
      if (sentido === "desfeito") await acao.desfazer();
      else await acao.refazer();
    } catch (causa) {
      // A ação saiu da pilha: se ela falhasse sempre, travaria o histórico inteiro.
      throw new ErroHistorico(acao.rotulo, sentido, causa);
    }
    const destino = sentido === "desfeito" ? p.refazer : p.desfazer;
    destino.push(acao);
    if (destino.length > limite) destino.splice(0, destino.length - limite);
    const resultado = { contexto, sentido, rotulo: acao.rotulo };
    notificar(resultado);
    return resultado;
  }

  function enfileirar(contexto: string, sentido: SentidoHistorico): Promise<ResultadoHistorico | null> {
    const proximo = ocupado.then(
      () => aplicar(contexto, sentido),
      () => aplicar(contexto, sentido),
    );
    ocupado = proximo.catch(() => undefined);
    return proximo;
  }

  return {
    registrar,
    registrarNoAtivo(acao) {
      if (ativo !== null) registrar(ativo, acao);
    },
    desfazer: (contexto) => enfileirar(contexto, "desfeito"),
    refazer: (contexto) => enfileirar(contexto, "refeito"),
    podeDesfazer: (contexto) => (pilhas.get(contexto)?.desfazer.length ?? 0) > 0 || delegados.has(contexto),
    podeRefazer: (contexto) => (pilhas.get(contexto)?.refazer.length ?? 0) > 0 || delegados.has(contexto),
    proximoRotulo(contexto) {
      const lista = pilhas.get(contexto)?.desfazer;
      if (lista !== undefined && lista.length > 0) return lista[lista.length - 1].rotulo;
      return delegados.get(contexto)?.rotulo ?? null;
    },
    limpar(contexto) {
      if (contexto === undefined) pilhas.clear();
      else pilhas.delete(contexto);
    },
    ativarContexto(contexto) {
      ativo = contexto;
    },
    desativarContexto(contexto) {
      if (ativo === contexto) ativo = null;
    },
    contextoAtivo: () => ativo,
    definirDelegado(contexto, delegado) {
      if (delegado === null) delegados.delete(contexto);
      else delegados.set(contexto, delegado);
    },
    inscrever(ouvinte) {
      ouvintes.add(ouvinte);
      return () => ouvintes.delete(ouvinte);
    },
  };
}

/** Instância única do histórico de ações do app. */
export const historicoApp: GerenciadorHistorico = criarGerenciadorHistorico();
