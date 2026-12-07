// Máquina de estados e sessão reativa de salvamento automático para documentos
// baseados em arquivo (notas, arquivos de texto e canvas). Independente de
// React/CodeMirror: recebe um adaptador de armazenamento e notifica assinantes.
import { mensagemDeErro } from "../transporte/ipc";
import { extrairFrontmatter } from "./frontmatter";

/** Atraso padrão do salvamento automático depois da última edição. */
export const ATRASO_SALVAR_MS = 1500;
/** Intervalo padrão da conferência da versão em disco. */
export const INTERVALO_DISCO_MS = 2000;
/** Rodadas máximas de salvamento seguidas (o usuário digitou durante o envio). */
export const MAXIMO_RODADAS = 3;

/** Situação do salvamento de uma nota. */
export type Situacao =
  | "limpo"
  | "sujo"
  | "salvando"
  | "conflito"
  | "erro"
  | "somente-leitura"
  | "apagada";

/** Estado do salvamento de uma nota. */
export interface EstadoSalvamento {
  situacao: Situacao;
  /** Versão do disco sobre a qual o texto salvo foi gravado ou lido. */
  versaoBase: string;
  /** Último texto que sabemos estar no disco. */
  textoSalvo: string;
  /** Versão que o disco tem quando difere da base (conflito). */
  versaoDisco: string | null;
  /** Mensagem do último erro de salvamento. */
  mensagem: string | null;
}

/** Resultado de uma tentativa de salvar, já traduzido do backend. */
export type ResultadoDoSalvamento =
  | { tipo: "gravado"; versao: string; textoEnviado: string }
  | { tipo: "conflito"; versaoDisco: string | null }
  | { tipo: "erro"; mensagem: string };

/** O que o componente deve fazer depois de ver a versão do disco. */
export type AcaoDisco = "nada" | "recarregar" | "conflito" | "apagada";

/** Conteúdo e metadados mínimos lidos do disco para uma sessão de documento. */
export interface DocumentoLido {
  texto: string;
  versao: string;
  somenteLeitura: boolean;
}

/** Porta de armazenamento para a sessão de documento. */
export interface AdaptadorArmazenamentoDocumento {
  ler(caminho: string): Promise<DocumentoLido>;
  salvar(caminho: string, texto: string, versaoBase: string): Promise<ResultadoDoSalvamento>;
  versaoDisco(caminho: string): Promise<string | null>;
  criarCopia(caminhoCopia: string, texto: string): Promise<void>;
  localizarMovida?(
    caminho: string,
    versaoBase: string,
    textoAtual: string,
  ): Promise<string | null>;
}

/** Temporizadores injetáveis (padrão: `globalThis`, compatível com fake timers). */
export interface TemporizadoresSessao {
  agendarTimeout: (fn: () => void, ms: number) => unknown;
  cancelarTimeout: (id: unknown) => void;
  agendarIntervalo: (fn: () => void, ms: number) => unknown;
  cancelarIntervalo: (id: unknown) => void;
}

/** Opções para criar uma sessão reativa de persistência de documento. */
export interface OpcoesSessaoDocumento {
  caminho: string;
  inicial?: DocumentoLido;
  adaptador: AdaptadorArmazenamentoDocumento;
  obterTextoAtual: () => string;
  aoAplicarTextoDoDisco: (texto: string, somenteLeitura: boolean) => void;
  aoLocalizarMovida?: (novoCaminho: string, caminhoAntigo: string) => void;
  aoGravar?: (textoEnviado: string, novaVersao: string) => void;
  aoAvisar?: (mensagem: string) => void;
  podeSalvarAgora?: () => boolean;
  podeRecarregarAutomaticamente?: () => boolean;
  estaVisivel?: () => boolean;
  atrasoSalvarMs?: number;
  intervaloDiscoMs?: number;
  maximoRodadas?: number;
  agora?: () => Date;
  temporizadores?: TemporizadoresSessao;
}

/** Sessão reativa de salvamento, compatível com `Armazem<EstadoSalvamento>`. */
export interface SessaoDocumento {
  ler: () => EstadoSalvamento;
  definir: (alterar: (atual: EstadoSalvamento) => EstadoSalvamento) => void;
  assinar: (aviso: () => void) => () => void;
  notificarEdicao: () => void;
  salvarAgora: (fechando?: boolean) => Promise<boolean>;
  conferirDisco: () => Promise<void>;
  recarregarDoDisco: (soSemEdicao?: boolean) => Promise<boolean>;
  manterMinhaVersao: () => Promise<boolean>;
  salvarComoCopia: () => Promise<string | null>;
  atualizarCaminho: (novoCaminho: string) => void;
  iniciar: () => void;
  encerrar: (textoFinal?: string) => Promise<void>;
}

function doisDigitos(n: number): string {
  return String(n).padStart(2, "0");
}

/** Caminho da cópia de conflito: "<nome> (cópia AAAA-MM-DD HHmm)<.ext>" na mesma pasta. */
export function caminhoDaCopia(caminho: string, agora: Date = new Date()): string {
  const corte = Math.max(caminho.lastIndexOf("/"), caminho.lastIndexOf("\\"));
  const pasta = caminho.slice(0, corte + 1);
  const nomeCompleto = caminho.slice(corte + 1);
  const ponto = nomeCompleto.lastIndexOf(".");
  const nome = ponto > 0 ? nomeCompleto.slice(0, ponto) : nomeCompleto;
  const extensao = ponto > 0 ? nomeCompleto.slice(ponto) : "";
  const data = `${agora.getFullYear()}-${doisDigitos(agora.getMonth() + 1)}-${doisDigitos(agora.getDate())}`;
  const hora = `${doisDigitos(agora.getHours())}${doisDigitos(agora.getMinutes())}`;
  return `${pasta}${nome} (cópia ${data} ${hora})${extensao}`;
}

/** Estado logo depois de ler a nota do disco. */
export function estadoInicial(
  versao: string,
  texto: string,
  somenteLeitura: boolean,
): EstadoSalvamento {
  return {
    situacao: somenteLeitura ? "somente-leitura" : "limpo",
    versaoBase: versao,
    textoSalvo: texto,
    versaoDisco: null,
    mensagem: null,
  };
}

/** Reavalia o estado depois de o texto do editor mudar. */
export function aposEdicao(
  e: EstadoSalvamento,
  textoAtual: string,
): EstadoSalvamento {
  // Estas situações só mudam por salvamento, recarga ou escolha do usuário.
  if (e.situacao !== "limpo" && e.situacao !== "sujo" && e.situacao !== "erro") {
    return e;
  }
  if (textoAtual === e.textoSalvo) {
    if (e.situacao === "limpo") return e;
    return { ...e, situacao: "limpo", mensagem: null };
  }
  if (e.situacao === "limpo") return { ...e, situacao: "sujo" };
  return e;
}

/** Há algo a salvar: o texto difere do salvo e a situação permite gravar. */
export function podeSalvar(e: EstadoSalvamento, textoAtual: string): boolean {
  return (
    (e.situacao === "sujo" || e.situacao === "erro") &&
    textoAtual !== e.textoSalvo
  );
}

/** Marca o início de um envio ao disco. */
export function iniciarSalvamento(e: EstadoSalvamento): EstadoSalvamento {
  return { ...e, situacao: "salvando", mensagem: null };
}

/** Aplica o resultado de um envio; textoAtual é o texto do editor agora. */
export function aposSalvar(
  e: EstadoSalvamento,
  r: ResultadoDoSalvamento,
  textoAtual: string,
): EstadoSalvamento {
  switch (r.tipo) {
    case "gravado":
      return {
        situacao: textoAtual === r.textoEnviado ? "limpo" : "sujo",
        versaoBase: r.versao,
        textoSalvo: r.textoEnviado,
        versaoDisco: null,
        mensagem: null,
      };
    case "conflito":
      if (r.versaoDisco === null) {
        return { ...e, situacao: "apagada", versaoDisco: null, mensagem: null };
      }
      return {
        ...e,
        situacao: "conflito",
        versaoDisco: r.versaoDisco,
        mensagem: null,
      };
    case "erro":
      return { ...e, situacao: "erro", mensagem: r.mensagem };
  }
}

/** Decide o que fazer com a versão que o disco tem agora (null = arquivo sumiu). */
export function aoVerVersaoDoDisco(
  e: EstadoSalvamento,
  versaoDisco: string | null,
  textoAtual: string,
): { estado: EstadoSalvamento; acao: AcaoDisco } {
  // A versão lida durante um envio pode ser a anterior ou a nova: ignore.
  if (e.situacao === "salvando") return { estado: e, acao: "nada" };

  if (e.situacao === "somente-leitura") {
    if (versaoDisco === e.versaoBase) return { estado: e, acao: "nada" };
    if (versaoDisco !== null) return { estado: e, acao: "recarregar" };
    return { estado: { ...e, situacao: "apagada" }, acao: "apagada" };
  }

  if (versaoDisco === null) {
    return {
      estado:
        e.situacao === "apagada" ? e : { ...e, situacao: "apagada", versaoDisco: null },
      acao: "apagada",
    };
  }

  if (versaoDisco === e.versaoBase) {
    if (e.situacao === "apagada" || e.situacao === "conflito") {
      return {
        estado: {
          ...e,
          situacao: textoAtual === e.textoSalvo ? "limpo" : "sujo",
          versaoDisco: null,
          mensagem: null,
        },
        acao: "nada",
      };
    }
    return { estado: e, acao: "nada" };
  }

  // O disco mudou fora do app.
  if (textoAtual === e.textoSalvo) return { estado: e, acao: "recarregar" };
  if (e.situacao === "conflito" && e.versaoDisco === versaoDisco) {
    return { estado: e, acao: "conflito" };
  }
  return {
    estado: { ...e, situacao: "conflito", versaoDisco, mensagem: null },
    acao: "conflito",
  };
}

/** Estado depois de recarregar a nota do disco. */
export function aposRecarregar(nota: {
  versao: string;
  texto: string;
  somenteLeitura: boolean;
}): EstadoSalvamento {
  return estadoInicial(nota.versao, nota.texto, nota.somenteLeitura);
}

/** Resolve o conflito mantendo o texto do editor: a próxima gravação vence o disco. */
export function resolverMantendoMinha(e: EstadoSalvamento): EstadoSalvamento {
  return {
    ...e,
    versaoBase: e.versaoDisco ?? e.versaoBase,
    versaoDisco: null,
    situacao: "sujo",
    mensagem: null,
  };
}

/** Tira o estado de "apagada" quando a nota é localizada em outro caminho do cofre. */
export function aoLocalizarMovida(
  e: EstadoSalvamento,
  textoAtual: string,
): EstadoSalvamento {
  if (e.situacao !== "apagada") return e;
  return {
    ...e,
    situacao: textoAtual === e.textoSalvo ? "limpo" : "sujo",
    versaoDisco: null,
    mensagem: null,
  };
}

/** Texto curto da situação, para o rodapé. */
export function rotuloDeSituacao(e: EstadoSalvamento): string {
  switch (e.situacao) {
    case "limpo":
      return "Salvo";
    case "sujo":
      return "Alterações não salvas";
    case "salvando":
      return "Salvando...";
    case "conflito":
      return "Conflito: a nota mudou no disco";
    case "erro":
      return "Erro ao salvar";
    case "somente-leitura":
      return "Somente leitura";
    case "apagada":
      return "Nota apagada ou movida";
  }
}

/** Conta as palavras do corpo da nota (sem o frontmatter). */
export function contarPalavras(texto: string): number {
  const fm = extrairFrontmatter(texto);
  const corpo = fm ? texto.slice(fm.fim) : texto;
  let total = 0;
  for (const parte of corpo.split(/\s+/)) {
    if (/[\p{L}\p{N}]/u.test(parte)) total++;
  }
  return total;
}

const temporizadoresPadrao: TemporizadoresSessao = {
  agendarTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
  cancelarTimeout: (id) => globalThis.clearTimeout(id as ReturnType<typeof setTimeout>),
  agendarIntervalo: (fn, ms) => globalThis.setInterval(fn, ms),
  cancelarIntervalo: (id) => globalThis.clearInterval(id as ReturnType<typeof setInterval>),
};

function situacaoSegura(situacao: Situacao, fechando: boolean): boolean {
  return situacao === "limpo" || situacao === "somente-leitura" || (fechando && situacao === "apagada");
}

/**
 * Cria uma sessão reativa de persistência de documento: debounce de salvamento
 * automático, serialização com rodadas extras para edições em voo, flush no
 * encerramento, polling do disco com guarda de reentrância e resolução de conflito.
 */
export function criarSessaoDocumento(opcoes: OpcoesSessaoDocumento): SessaoDocumento {
  const {
    adaptador,
    obterTextoAtual,
    aoAplicarTextoDoDisco,
    aoLocalizarMovida: aoLocalizarMovidaCb,
    aoGravar,
    aoAvisar,
    podeSalvarAgora,
    podeRecarregarAutomaticamente,
    estaVisivel = () => (typeof document === "undefined" ? true : document.visibilityState === "visible"),
    atrasoSalvarMs = ATRASO_SALVAR_MS,
    intervaloDiscoMs = INTERVALO_DISCO_MS,
    maximoRodadas = MAXIMO_RODADAS,
    agora = () => new Date(),
    temporizadores = temporizadoresPadrao,
  } = opcoes;

  let caminhoAtual = opcoes.caminho;
  let estado: EstadoSalvamento = opcoes.inicial
    ? estadoInicial(opcoes.inicial.versao, opcoes.inicial.texto, opcoes.inicial.somenteLeitura)
    : estadoInicial("", "", false);
  const ouvintes = new Set<() => void>();

  let timerSalvar: unknown = null;
  let intervaloDisco: unknown = null;
  let promessaSalvar: Promise<boolean> | null = null;
  let promessaEncerramento: Promise<void> | null = null;
  let textoFinalNoEncerramento: string | null = null;
  let conferindo = false;
  let iniciada = false;
  let encerrada = false;

  function ler(): EstadoSalvamento {
    return estado;
  }

  function definir(alterar: (atual: EstadoSalvamento) => EstadoSalvamento): void {
    const novo = alterar(estado);
    if (novo === estado) return;
    estado = novo;
    for (const aviso of [...ouvintes]) aviso();
  }

  function assinar(aviso: () => void): () => void {
    ouvintes.add(aviso);
    return () => {
      ouvintes.delete(aviso);
    };
  }

  function limparTimerSalvar(): void {
    if (timerSalvar !== null) {
      temporizadores.cancelarTimeout(timerSalvar);
      timerSalvar = null;
    }
  }

  function limparIntervaloDisco(): void {
    if (intervaloDisco !== null) {
      temporizadores.cancelarIntervalo(intervaloDisco);
      intervaloDisco = null;
    }
  }

  function agendarSalvamento(): void {
    if (encerrada) return;
    limparTimerSalvar();
    timerSalvar = temporizadores.agendarTimeout(() => {
      timerSalvar = null;
      void salvarAgora(false);
    }, atrasoSalvarMs);
  }

  function notificarEdicao(): void {
    if (encerrada) return;
    const texto = obterTextoAtual();
    definir((atual) => aposEdicao(atual, texto));
    if (podeSalvar(estado, texto)) {
      agendarSalvamento();
    } else {
      limparTimerSalvar();
    }
  }

  async function executarSalvar(caminho: string, texto: string, versaoBase: string): Promise<ResultadoDoSalvamento> {
    try {
      return await adaptador.salvar(caminho, texto, versaoBase);
    } catch (erro) {
      return { tipo: "erro", mensagem: mensagemDeErro(erro) };
    }
  }

  async function rodarSalvamento(): Promise<boolean> {
    for (let rodada = 0; rodada < maximoRodadas; rodada++) {
      if (encerrada) break;
      if (podeSalvarAgora && !podeSalvarAgora()) break;
      const texto = obterTextoAtual();
      const base = estado;
      if (!podeSalvar(base, texto)) break;

      definir(() => iniciarSalvamento(base));
      const r = await executarSalvar(caminhoAtual, texto, base.versaoBase);

      if (r.tipo === "gravado") {
        aoGravar?.(r.textoEnviado, r.versao);
      }

      if (encerrada) {
        const textoFinal = textoFinalNoEncerramento ?? texto;
        definir((atual) => aposSalvar(atual, r, textoFinal));
        if (
          r.tipo === "gravado" &&
          (!podeSalvarAgora || podeSalvarAgora()) &&
          podeSalvar(estado, textoFinal)
        ) {
          const rFinal = await executarSalvar(caminhoAtual, textoFinal, estado.versaoBase);
          if (rFinal.tipo === "gravado") aoGravar?.(rFinal.textoEnviado, rFinal.versao);
          definir((atual) => aposSalvar(atual, rFinal, textoFinal));
        }
        return estado.situacao === "limpo";
      }

      definir((atual) => aposSalvar(atual, r, obterTextoAtual()));
      if (estado.situacao !== "sujo") break;
    }

    if (!encerrada && estado.situacao === "sujo") {
      agendarSalvamento();
    }
    return estado.situacao === "limpo";
  }

  async function salvarAgora(fechando = false): Promise<boolean> {
    limparTimerSalvar();
    if (encerrada) return false;
    if (podeSalvarAgora && !podeSalvarAgora()) return false;

    while (estado.situacao === "salvando" && promessaSalvar) {
      await promessaSalvar;
      if (encerrada) return false;
    }

    if (podeSalvarAgora && !podeSalvarAgora()) return false;
    if (!podeSalvar(estado, obterTextoAtual())) {
      return situacaoSegura(estado.situacao, fechando);
    }

    const promessa = rodarSalvamento();
    promessaSalvar = promessa;
    try {
      const ok = await promessa;
      if (ok) return true;
      return fechando && estado.situacao === "apagada";
    } finally {
      if (promessaSalvar === promessa) promessaSalvar = null;
    }
  }

  async function recarregarDoDisco(soSemEdicao = false): Promise<boolean> {
    if (encerrada) return false;
    if (soSemEdicao && podeRecarregarAutomaticamente && !podeRecarregarAutomaticamente()) {
      return false;
    }
    const caminhoConsultado = caminhoAtual;
    let lido: DocumentoLido;
    try {
      lido = await adaptador.ler(caminhoConsultado);
    } catch (erro) {
      aoAvisar?.(mensagemDeErro(erro));
      return false;
    }
    if (encerrada || caminhoAtual !== caminhoConsultado) return false;
    if (estado.situacao === "salvando") return false;
    if (soSemEdicao && podeRecarregarAutomaticamente && !podeRecarregarAutomaticamente()) {
      return false;
    }
    if (soSemEdicao && estado.situacao !== "somente-leitura" && obterTextoAtual() !== estado.textoSalvo) {
      return false;
    }
    limparTimerSalvar();
    definir(() => aposRecarregar(lido));
    aoAplicarTextoDoDisco(lido.texto, lido.somenteLeitura);
    notificarEdicao();
    return true;
  }

  async function conferirDisco(): Promise<void> {
    if (encerrada || conferindo) return;
    if (!estaVisivel()) return;
    if (estado.situacao === "salvando") return;
    conferindo = true;
    try {
      const caminhoConsultado = caminhoAtual;
      let versao: string | null;
      try {
        versao = await adaptador.versaoDisco(caminhoConsultado);
      } catch {
        return;
      }
      if (encerrada || ler().situacao === "salvando" || caminhoAtual !== caminhoConsultado) return;

      if (versao === null && adaptador.localizarMovida) {
        try {
          const novoCaminho = await adaptador.localizarMovida(
            caminhoConsultado,
            estado.versaoBase,
            obterTextoAtual(),
          );
          if (encerrada || ler().situacao === "salvando" || caminhoAtual !== caminhoConsultado) return;
          if (novoCaminho && novoCaminho !== caminhoConsultado) {
            caminhoAtual = novoCaminho;
            definir((atual) => aoLocalizarMovida(atual, obterTextoAtual()));
            aoLocalizarMovidaCb?.(novoCaminho, caminhoConsultado);
            return;
          }
        } catch {
          // Sem resposta da busca: segue para o estado padrão.
        }
      }

      const r = aoVerVersaoDoDisco(estado, versao, obterTextoAtual());
      definir(() => r.estado);
      if (r.acao === "recarregar") {
        await recarregarDoDisco(true);
      }
    } finally {
      conferindo = false;
    }
  }

  async function manterMinhaVersao(): Promise<boolean> {
    if (encerrada) return false;
    definir((atual) => resolverMantendoMinha(atual));
    return salvarAgora(false);
  }

  async function salvarComoCopia(): Promise<string | null> {
    if (encerrada) return null;
    const destino = caminhoDaCopia(caminhoAtual, agora());
    try {
      await adaptador.criarCopia(destino, obterTextoAtual());
    } catch (erro) {
      aoAvisar?.(mensagemDeErro(erro));
      return null;
    }
    await recarregarDoDisco(false);
    return destino;
  }

  function atualizarCaminho(novoCaminho: string): void {
    if (encerrada || novoCaminho === caminhoAtual) return;
    caminhoAtual = novoCaminho;
    definir((atual) => aoLocalizarMovida(atual, obterTextoAtual()));
  }

  function iniciar(): void {
    if (encerrada || iniciada) return;
    iniciada = true;
    intervaloDisco = temporizadores.agendarIntervalo(() => {
      void conferirDisco();
    }, intervaloDiscoMs);
  }

  async function encerrar(textoFinal?: string): Promise<void> {
    if (encerrada) return promessaEncerramento ?? Promise.resolve();
    encerrada = true;
    limparTimerSalvar();
    limparIntervaloDisco();

    const texto = textoFinal !== undefined ? textoFinal : obterTextoAtual();
    textoFinalNoEncerramento = texto;

    promessaEncerramento = (async () => {
      if (promessaSalvar) {
        await promessaSalvar;
        return;
      }
      if (podeSalvarAgora && !podeSalvarAgora()) return;
      if (!podeSalvar(estado, texto)) return;
      const r = await executarSalvar(caminhoAtual, texto, estado.versaoBase);
      if (r.tipo === "gravado") aoGravar?.(r.textoEnviado, r.versao);
      definir((atual) => aposSalvar(atual, r, texto));
    })();

    return promessaEncerramento;
  }

  return {
    ler,
    definir,
    assinar,
    notificarEdicao,
    salvarAgora,
    conferirDisco,
    recarregarDoDisco,
    manterMinhaVersao,
    salvarComoCopia,
    atualizarCaminho,
    iniciar,
    encerrar,
  };
}
