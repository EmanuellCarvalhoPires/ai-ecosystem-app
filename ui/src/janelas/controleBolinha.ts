// Temporização do card da bolinha: o mouse sobre a bolinha abre o card depois de 280 ms; ao sair,
// ele fecha 400 ms depois (voltar antes cancela). Foco por Tab e clique abrem na hora; Esc fecha;
// "Fixar card aberto" impede o fechamento. Sem DOM nem React, para testar com relógio falso.

/** Espera antes de abrir o card ao passar o mouse: a pílula primeiro se expande para a esquerda (200 ms). */
export const ATRASO_ABRIR_MS = 280;
/** Espera antes de fechar o card depois de o mouse sair. */
export const ATRASO_FECHAR_MS = 400;

export interface OpcoesControleBolinha {
  /** Chamado só quando o card muda de aberto para fechado ou o contrário. */
  aoMudar: (aberto: boolean) => void;
  atrasoAbrirMs?: number;
  atrasoFecharMs?: number;
}

export interface ControleBolinha {
  /** O mouse entrou na bolinha ou no card. */
  entrar: () => void;
  /** O mouse (ou o foco) saiu da bolinha e do card. */
  sair: () => void;
  /** Tab ou clique: abre já. */
  abrirAgora: () => void;
  /** Esc ou "Voltar": fecha já e solta o card fixado. */
  fecharAgora: () => void;
  /** Liga ou desliga o "Fixar card aberto". Fixar abre o card se estiver fechado. */
  fixar: (fixado: boolean) => void;
  estaAberto: () => boolean;
  estaFixado: () => boolean;
  /** Cancela os temporizadores pendentes (ao desmontar). */
  destruir: () => void;
}

export function criarControleBolinha(opcoes: OpcoesControleBolinha): ControleBolinha {
  const atrasoAbrir = opcoes.atrasoAbrirMs ?? ATRASO_ABRIR_MS;
  const atrasoFechar = opcoes.atrasoFecharMs ?? ATRASO_FECHAR_MS;
  let aberto = false;
  let fixado = false;
  let temporizadorAbrir: ReturnType<typeof setTimeout> | null = null;
  let temporizadorFechar: ReturnType<typeof setTimeout> | null = null;

  function cancelarAbrir() {
    if (temporizadorAbrir !== null) clearTimeout(temporizadorAbrir);
    temporizadorAbrir = null;
  }
  function cancelarFechar() {
    if (temporizadorFechar !== null) clearTimeout(temporizadorFechar);
    temporizadorFechar = null;
  }
  function definirAberto(novo: boolean) {
    if (aberto === novo) return;
    aberto = novo;
    opcoes.aoMudar(novo);
  }

  return {
    entrar() {
      cancelarFechar();
      if (aberto || temporizadorAbrir !== null) return;
      temporizadorAbrir = setTimeout(() => {
        temporizadorAbrir = null;
        definirAberto(true);
      }, atrasoAbrir);
    },
    sair() {
      cancelarAbrir();
      if (!aberto || fixado || temporizadorFechar !== null) return;
      temporizadorFechar = setTimeout(() => {
        temporizadorFechar = null;
        if (!fixado) definirAberto(false);
      }, atrasoFechar);
    },
    abrirAgora() {
      cancelarAbrir();
      cancelarFechar();
      definirAberto(true);
    },
    fecharAgora() {
      cancelarAbrir();
      cancelarFechar();
      fixado = false;
      definirAberto(false);
    },
    fixar(valor) {
      fixado = valor;
      if (valor) {
        cancelarAbrir();
        cancelarFechar();
        definirAberto(true);
      }
    },
    estaAberto: () => aberto,
    estaFixado: () => fixado,
    destruir() {
      cancelarAbrir();
      cancelarFechar();
    },
  };
}
