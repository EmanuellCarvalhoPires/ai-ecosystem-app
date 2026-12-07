// Lógica pura da busca com IA (AIE-61): textos da interface, formatação e decisões que não
// dependem do React nem do backend, para os testes.
import type {
  EstadoBusca,
  EstadoMotor,
  Escopo,
  Hardware,
  MensagemHistorico,
  Motor,
  OrigemFonte,
  ProgressoInstalacao,
  TipoAcao,
} from "./apiBusca";

/** Quantas mensagens anteriores vão junto com a pergunta (modelos pequenos têm pouco contexto). */
export const LIMITE_HISTORICO = 6;
/** Limite máximo (MB) para leitura de texto no índice do computador (alinhado ao backend). */
export const TAMANHO_MAX_INDICE_MB = 200;

export function tamanhoIndiceValido(valor: number): boolean {
  return Number.isInteger(valor) && valor >= 1 && valor <= TAMANHO_MAX_INDICE_MB;
}

const MIL = 1000;
const GIB = 1024 * 1024 * 1024;

function numeroBr(valor: number, casas: number): string {
  return valor.toLocaleString("pt-BR", { minimumFractionDigits: casas, maximumFractionDigits: casas });
}

/** Tamanho de download em unidades decimais, como o site do modelo mostra ("2,74 GB", "512 MB"). */
export function formatarBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < MIL) return `${Math.round(bytes)} B`;
  if (bytes < MIL ** 2) return `${Math.round(bytes / MIL)} KB`;
  if (bytes < MIL ** 3) return `${Math.round(bytes / MIL ** 2)} MB`;
  return `${numeroBr(bytes / MIL ** 3, 2)} GB`;
}

/** Memória (RAM ou placa de vídeo) em GB inteiros, como o Windows mostra ("64 GB"). */
export function formatarMemoria(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 GB";
  const gb = bytes / GIB;
  return gb < 1 ? `${numeroBr(gb, 1)} GB` : `${Math.round(gb)} GB`;
}

/** Percentual inteiro de 0 a 100 (total desconhecido dá 0). */
export function percentual(feito: number, total: number): number {
  if (!Number.isFinite(total) || total <= 0) return 0;
  return Math.max(0, Math.min(100, Math.floor((feito / total) * 100)));
}

/** Uma frase com a memória e a placa de vídeo principal (a de mais memória). */
export function resumoHardware(hw: Hardware): string {
  const ram = `${formatarMemoria(hw.ram_total_bytes)} de RAM`;
  const placa = [...hw.gpus].sort((a, b) => b.vram_bytes - a.vram_bytes)[0];
  if (placa === undefined || placa.vram_bytes <= 0) {
    return `Seu computador: ${ram}, sem placa de vídeo dedicada.`;
  }
  return `Seu computador: ${ram}, placa ${placa.nome} com ${formatarMemoria(placa.vram_bytes)}.`;
}

export interface InfoEscopo {
  id: Escopo;
  rotulo: string;
  /** Rótulo do botão do compositor, que tem pouco espaço. */
  rotuloCurto: string;
  explicacao: string;
}

export const ESCOPOS: readonly InfoEscopo[] = [
  {
    id: "app",
    rotulo: "Pastas do app",
    rotuloCurto: "Pastas do app",
    explicacao: "Só o cofre: notas, cards do Kanban, logs e anexos.",
  },
  {
    id: "indexadas",
    rotulo: "Pastas indexadas",
    rotuloCurto: "Pastas indexadas",
    explicacao: "O cofre e as pastas do computador que você indexou nas Configurações.",
  },
  {
    id: "computador",
    rotulo: "Computador todo",
    rotuloCurto: "Computador todo",
    explicacao: "Tudo acima e os discos deste computador, pelo índice próprio do app.",
  },
  {
    id: "tudo",
    rotulo: "Computador + Atlassian + internet",
    rotuloCurto: "Tudo e internet",
    explicacao: "Tudo acima, a sua conta Atlassian (Jira, Confluence e o SharePoint, OneDrive e Teams ligados a ela) e a internet.",
  },
];

export function infoEscopo(escopo: Escopo): InfoEscopo {
  return ESCOPOS.find((e) => e.id === escopo) ?? (ESCOPOS[0] as InfoEscopo);
}

export interface InfoMotor {
  id: Motor;
  rotulo: string;
  explicacao: string;
}

export const MOTORES: readonly InfoMotor[] = [
  {
    id: "local",
    rotulo: "IA local",
    explicacao: "Roda neste computador. Nada da conversa sai daqui, salvo a internet e a Atlassian quando você escolhe.",
  },
  {
    id: "claude",
    rotulo: "Claude Code",
    explicacao: "Usa a sua conta do Claude pela CLI. As fontes encontradas vão junto com a pergunta.",
  },
  {
    id: "antigravity",
    rotulo: "Antigravity",
    explicacao: "Usa o login do Antigravity (Gemini) pela CLI. As fontes encontradas vão junto com a pergunta.",
  },
];

export function infoMotor(motor: Motor): InfoMotor {
  return MOTORES.find((m) => m.id === motor) ?? (MOTORES[0] as InfoMotor);
}

const ROTULOS_ORIGEM: Record<OrigemFonte, string> = {
  cofre: "Cofre",
  indexadas: "Pasta indexada",
  computador: "Computador",
  atlassian: "Atlassian",
  internet: "Internet",
};

export function rotuloOrigem(origem: OrigemFonte): string {
  return ROTULOS_ORIGEM[origem] ?? origem;
}

const ROTULOS_ACAO: Record<TipoAcao, string> = {
  criar_arquivo: "Criar arquivo",
  editar_arquivo: "Editar arquivo",
  apagar: "Mandar para a lixeira",
  executar_comando: "Executar comando",
  abrir_programa: "Abrir programa",
};

export function rotuloTipoAcao(tipo: TipoAcao): string {
  return ROTULOS_ACAO[tipo] ?? tipo;
}

/** Se o motor pode responder agora e, se não, o motivo em uma frase. */
export interface DisponibilidadeMotor {
  disponivel: boolean;
  motivo: string | null;
  /** Aviso que não impede o uso (ex.: chave escolhida com os segredos travados). */
  aviso: string | null;
}

/** Modelo ativo e instalado, ou nulo. */
export function modeloPronto(estado: EstadoBusca) {
  return estado.catalogo.find((m) => m.ativo && m.instalado) ?? null;
}

export function disponibilidadeMotor(motor: Motor, estado: EstadoBusca): DisponibilidadeMotor {
  switch (motor) {
    case "local":
      if (modeloPronto(estado) === null) {
        return { disponivel: false, motivo: "Instale um modelo para usar a IA local.", aviso: null };
      }
      return { disponivel: true, motivo: null, aviso: null };
    case "claude":
      if (!estado.claude.instalado) {
        return { disponivel: false, motivo: "O Claude Code não está instalado neste computador.", aviso: null };
      }
      if (estado.config.chave_claude_ativa !== null && !estado.segredos_destravados) {
        return {
          disponivel: true,
          motivo: null,
          aviso: "Destrave os segredos para usar a chave escolhida do Claude Code.",
        };
      }
      return { disponivel: true, motivo: null, aviso: null };
    case "antigravity":
      if (!estado.antigravity.instalado) {
        return { disponivel: false, motivo: "O Antigravity (agy) não está instalado neste computador.", aviso: null };
      }
      return { disponivel: true, motivo: null, aviso: null };
  }
}

/** Avisos do escopo escolhido que a pessoa precisa ver antes de perguntar. */
export function avisosDoEscopo(escopo: Escopo, estado: EstadoBusca): { indiceDesligado: boolean; internetDesligada: boolean } {
  const amplo = escopo === "computador" || escopo === "tudo";
  return {
    indiceDesligado: amplo && !estado.config.indice_computador.ativo,
    internetDesligada: escopo === "tudo" && !estado.config.internet.ligada,
  };
}

/** Situação do motor local em poucas palavras. */
export function textoMotor(motor: EstadoMotor): string {
  if (motor.erro) return "Com erro";
  if (motor.carregando) return "Carregando o modelo";
  if (motor.rodando) return "Pronta";
  if (!motor.binario_instalado) return "Não instalada";
  return "Parada";
}

const TEXTOS_ETAPA: Record<ProgressoInstalacao["etapa"], string> = {
  motor: "Baixando o motor da IA (llama.cpp)",
  modelo: "Baixando o modelo",
  verificando: "Conferindo se o arquivo chegou inteiro",
  iniciando: "Ligando a IA",
  concluido: "IA local instalada",
  erro: "A instalação parou",
  cancelado: "Instalação cancelada",
};

export function textoEtapaInstalacao(p: ProgressoInstalacao): string {
  return TEXTOS_ETAPA[p.etapa] ?? p.etapa;
}

export function instalacaoEmAndamento(p: ProgressoInstalacao | null): boolean {
  return p !== null && (p.etapa === "motor" || p.etapa === "modelo" || p.etapa === "verificando" || p.etapa === "iniciando");
}

/** Últimas mensagens da conversa que vão junto com a pergunta. */
export function cortarHistorico(mensagens: readonly MensagemHistorico[], limite = LIMITE_HISTORICO): MensagemHistorico[] {
  return limite <= 0 ? [] : mensagens.slice(-limite);
}

/** Pedaço de uma resposta: texto comum ou uma citação [n] de fonte. */
export type ParteResposta = { tipo: "texto"; texto: string } | { tipo: "citacao"; n: number };

const REGEX_CITACAO = /\[(\d{1,3}(?:\s*,\s*\d{1,3})*)\](?!\()/g;

/**
 * Divide o texto nas citações `[n]` (ou `[1, 2]`) das fontes válidas. Citação com número que não
 * existe continua como texto, igual ao que a IA escreveu.
 */
export function dividirCitacoes(texto: string, validos: ReadonlySet<number>): ParteResposta[] {
  const partes: ParteResposta[] = [];
  let ultimo = 0;
  const empurrarTexto = (t: string) => {
    if (t === "") return;
    const anterior = partes[partes.length - 1];
    if (anterior?.tipo === "texto") anterior.texto += t;
    else partes.push({ tipo: "texto", texto: t });
  };
  for (const achado of texto.matchAll(REGEX_CITACAO)) {
    const inicio = achado.index ?? 0;
    const numeros = (achado[1] ?? "").split(",").map((n) => Number.parseInt(n.trim(), 10));
    empurrarTexto(texto.slice(ultimo, inicio));
    if (numeros.length > 0 && numeros.every((n) => validos.has(n))) {
      for (const n of numeros) partes.push({ tipo: "citacao", n });
    } else {
      empurrarTexto(achado[0]);
    }
    ultimo = inicio + achado[0].length;
  }
  empurrarTexto(texto.slice(ultimo));
  return partes;
}

/** Prefixo do link interno que o Markdown usa para as citações. */
export const PREFIXO_LINK_FONTE = "#fonte-";

/**
 * Troca as citações `[n]` válidas por links `[n](#fonte-n)` para o Markdown, sem mexer em blocos
 * de código (cercados por ``` ou por crases).
 */
export function marcarCitacoes(texto: string, validos: ReadonlySet<number>): string {
  const pedacos = texto.split(/(```[\s\S]*?(?:```|$)|`[^`\n]*`)/g);
  return pedacos
    .map((pedaco, i) => {
      if (i % 2 === 1) return pedaco;
      return dividirCitacoes(pedaco, validos)
        .map((p) => (p.tipo === "texto" ? p.texto : `[${p.n}](${PREFIXO_LINK_FONTE}${p.n})`))
        .join("");
    })
    .join("");
}

/** Número da fonte de um link `#fonte-n`, ou nulo. */
export function numeroDoLinkFonte(href: string | undefined): number | null {
  if (!href?.startsWith(PREFIXO_LINK_FONTE)) return null;
  const n = Number.parseInt(href.slice(PREFIXO_LINK_FONTE.length), 10);
  return Number.isInteger(n) && n > 0 ? n : null;
}

/** Quatro exemplos do que perguntar, conforme o escopo. */
export function sugestoesDoEscopo(escopo: Escopo): string[] {
  switch (escopo) {
    case "app":
      return [
        "O que ficou decidido sobre o instalador do app?",
        "Quais tickets do Kanban falam de busca?",
        "Resuma a nota de contexto do projeto AI Ecosystem.",
        "Que reuniões aconteceram esta semana?",
      ];
    case "indexadas":
      return [
        "Em que arquivo está a configuração do servidor MCP?",
        "Onde o código grava o config.json?",
        "Quais pastas indexadas têm README?",
        "Que arquivos mudaram por último no repositório do app?",
      ];
    case "computador":
      return [
        "Onde está a planilha de horas de outubro?",
        "Ache o PDF do contrato mais recente.",
        "Quais documentos citam a palavra orçamento?",
        "Que arquivos de configuração do Docker existem?",
      ];
    case "tudo":
      return [
        "O que existe sobre o projeto no Jira e no Confluence?",
        "Compare o que o cofre e a internet dizem sobre llama.cpp.",
        "Quem atualizou por último a página de onboarding?",
        "Quais tickets abertos falam de busca?",
      ];
  }
}

/** Id novo para uma conversa (filtra as etapas que chegam por evento). */
export function novoIdConversa(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") return crypto.randomUUID();
  return `conversa-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

/** Apelido válido para uma chave do Claude Code: 1 a 40 caracteres, sem só espaços. */
export function validarApelidoChave(apelido: string, existentes: readonly string[]): string | null {
  const limpo = apelido.trim();
  if (limpo === "") return "Dê um apelido para reconhecer a chave (ex.: Conta pessoal).";
  if (limpo.length > 40) return "Use até 40 caracteres no apelido.";
  if (existentes.some((e) => e.trim().toLowerCase() === limpo.toLowerCase())) return "Já existe uma chave com esse apelido.";
  return null;
}

/** Token colado: não pode estar vazio nem ter espaços no meio. */
export function validarToken(token: string): string | null {
  const limpo = token.trim();
  if (limpo === "") return "Cole o token gerado pelo claude setup-token.";
  if (/\s/.test(limpo)) return "O token não tem espaços. Copie de novo, só a linha do token.";
  if (limpo.length < 20) return "Esse token parece incompleto. Copie a linha inteira.";
  return null;
}

export type TomEstado = "pronto" | "aviso" | "erro" | "neutro";

/** Estado do motor escolhido para o cabeçalho do chat: ponto (tom) e texto curto. */
export function estadoDoMotor(motor: Motor, estado: EstadoBusca, ligando: boolean): { texto: string; tom: TomEstado } {
  const nome = infoMotor(motor).rotulo;
  if (motor === "local") {
    if (modeloPronto(estado) === null) return { texto: `${nome} · Sem modelo instalado`, tom: "aviso" };
    if (ligando) return { texto: `${nome} · Ligando`, tom: "aviso" };
    const m = estado.motor;
    const tom: TomEstado = m.erro ? "erro" : m.carregando ? "aviso" : m.rodando ? "pronto" : "neutro";
    return { texto: `${nome} · ${textoMotor(m)}`, tom };
  }
  const disp = disponibilidadeMotor(motor, estado);
  if (!disp.disponivel) return { texto: `${nome} · Não instalado`, tom: "erro" };
  if (disp.aviso !== null) return { texto: `${nome} · Pronto, com aviso`, tom: "aviso" };
  return { texto: `${nome} · Pronto`, tom: "pronto" };
}

/**
 * Encurta um caminho ou endereço com reticências no meio, guardando o começo (a unidade ou o
 * site) e o fim (o nome do arquivo): "C:\Users\Ana\…\main\README.md".
 */
export function encurtarCaminho(texto: string, max = 56): string {
  if (max < 8 || texto.length <= max) return texto;
  const fim = Math.ceil((max - 1) * 0.62);
  const comeco = max - 1 - fim;
  return `${texto.slice(0, comeco)}…${texto.slice(texto.length - fim)}`;
}

/** O que fazer depois de um erro da busca, em uma frase (o erro em si já vem escrito). */
export function dicaDeErro(mensagem: string): string {
  const m = mensagem.toLowerCase();
  if (m.includes("não está instalado") || m.includes("nao esta instalado")) {
    return "Instale essa IA nas Configurações ou escolha outro motor no compositor.";
  }
  if (m.includes("segredos") || m.includes("travad")) return "Destrave os segredos e tente de novo.";
  if (m.includes("modelo") || m.includes("llama") || m.includes("motor")) {
    return "Veja se a IA local está ligada no alto da janela e tente de novo.";
  }
  if (m.includes("4.000") || m.includes("resuma")) return "Resuma o pedido e envie de novo.";
  return "Tente de novo. Se o erro continuar, troque o motor ou o escopo.";
}

/** Distância (px) do fim da lista em que a conversa ainda acompanha as mensagens novas. */
export const FOLGA_FIM_DA_CONVERSA = 72;

/** A rolagem está no fim (ou perto o bastante) para acompanhar o que chega. */
export function pertoDoFim(scrollHeight: number, scrollTop: number, clientHeight: number, folga = FOLGA_FIM_DA_CONVERSA): boolean {
  return scrollHeight - scrollTop - clientHeight <= folga;
}
