// Lógica pura dos logs da IA local (AIE-71): tipos que espelham o JSONL e o resumo gravados pelo
// backend (crates/busca/src/log_ia.rs), agrupamento da conversa em turnos, selos da lista e o
// texto do painel "Resumo da execução" das três origens (IA local, Claude Code e Antigravity).

/** Nome da origem na lista de sessões. */
export const ORIGEM_IA_LOCAL = "ia-local";
/** Valor sentinela de "raciocínio completo" (sem limite), espelhando o backend. */
export const LIMITE_ILIMITADO = 4294967295;

export function ehLimiteIlimitado(tokens: number): boolean {
  return tokens >= LIMITE_ILIMITADO;
}

export type EstadoLogIaLocal = "ao_vivo" | "concluido" | "erro";

export interface ArquivoGerado {
  caminho: string;
  /** "criado", "editado" ou "proposto" (ainda esperando a aprovação). */
  acao: string;
  tamanho: number | null;
  momento: string;
}

/** Resumo de um log da IA local (o `.meta.json` ao lado do JSONL). */
export interface MetaLogIaLocal {
  id: string;
  titulo: string;
  criado_ms: number;
  atualizado_ms: number;
  modelo_id: string;
  modelo_nome: string;
  motor: string;
  escopo: string;
  raciocinio_limite: number;
  raciocinio_usado: number;
  chamadas_modelo: number;
  chamadas_com_raciocinio: number;
  expoe_raciocinio: boolean | null;
  cota_esgotada: boolean;
  duracao_raciocinio_ms: number;
  turnos: number;
  ferramentas: number;
  ferramentas_erro: number;
  arquivos: ArquivoGerado[];
  mascarados: number;
  duracao_ms: number;
  estado: EstadoLogIaLocal;
  erro_gravacao: string | null;
  caminho_nota: string | null;
  caminho_jsonl: string;
  tamanho_jsonl: number;
}

export interface LinhaPergunta {
  tipo: "pergunta";
  momento: string;
  turno: number;
  texto: string;
  modelo: string;
  raciocinio_limite: number;
}

export interface LinhaChamadaModelo {
  tipo: "chamada_modelo";
  momento: string;
  turno: number;
  indice: number;
  raciocinio: string | null;
  tokens_raciocinio: number;
  limite_chamada: number;
  cota_esgotada: boolean;
  justificativa: string | null;
  duracao_ms: number;
  duracao_raciocinio_ms: number;
  cota_total: number;
  cota_usada: number;
}

export interface LinhaFerramenta {
  tipo: "ferramenta";
  momento: string;
  turno: number;
  id: string;
  tool: string;
  resumo: string;
  /** Argumentos da chamada, em JSON. */
  consulta: string;
  /** AIE-88: o JSON bruto que a IA emitiu (ausente em logs antigos). */
  consulta_ia?: string;
  /** AIE-88: o que o app de fato executou depois de preencher os padrões (vazio se nada rodou). */
  consulta_app?: string;
  resposta: string;
  erro: boolean;
  duracao_ms: number;
  externo: boolean;
  mascarados: number;
}

export interface LinhaArquivo {
  tipo: "arquivo";
  momento: string;
  turno: number;
  caminho: string;
  acao: string;
  tamanho: number | null;
}

export interface LinhaResposta {
  tipo: "resposta";
  momento: string;
  turno: number;
  texto: string;
  avisos: string[];
  cancelada: boolean;
}

export interface LinhaErro {
  tipo: "erro";
  momento: string;
  turno: number;
  mensagem: string;
}

export type LinhaLog = LinhaPergunta | LinhaChamadaModelo | LinhaFerramenta | LinhaArquivo | LinhaResposta | LinhaErro;

/** Log lido por inteiro. */
export interface DetalheIaLocal {
  meta: MetaLogIaLocal;
  linhas: LinhaLog[];
}

/** Situação do raciocínio de uma pergunta, para a seção "Raciocínio" da conversa. */
export type EstadoRaciocinioTurno = "desligado" | "sem_exposicao" | "cota_esgotada" | "normal";

export interface RaciocinioDoTurno {
  estado: EstadoRaciocinioTurno;
  limite: number;
  usados: number;
  duracaoMs: number;
  /** Número (1, 2...) da chamada em que a cota acabou, se acabou. */
  chamadaEsgotou: number | null;
}

/** Uma pergunta da conversa com tudo o que aconteceu nela. */
export interface TurnoIaLocal {
  turno: number;
  pergunta: LinhaPergunta | null;
  chamadas: LinhaChamadaModelo[];
  ferramentas: LinhaFerramenta[];
  arquivos: LinhaArquivo[];
  resposta: LinhaResposta | null;
  erro: LinhaErro | null;
  raciocinio: RaciocinioDoTurno;
}

function raciocinioDoTurno(pergunta: LinhaPergunta | null, chamadas: LinhaChamadaModelo[]): RaciocinioDoTurno {
  const limite = pergunta?.raciocinio_limite ?? 0;
  const usados = chamadas.reduce((s, c) => s + c.tokens_raciocinio, 0);
  const duracaoMs = chamadas.reduce((s, c) => s + c.duracao_raciocinio_ms, 0);
  const esgotou = chamadas.find((c) => c.cota_esgotada);
  const temTexto = chamadas.some((c) => c.raciocinio !== null && c.raciocinio.trim() !== "");
  let estado: EstadoRaciocinioTurno = "normal";
  if (limite === 0 && !temTexto) estado = "desligado";
  else if (esgotou !== undefined) estado = "cota_esgotada";
  else if (!temTexto && chamadas.length > 0) estado = "sem_exposicao";
  return { estado, limite, usados, duracaoMs, chamadaEsgotou: esgotou?.indice ?? null };
}

/** Agrupa as linhas do JSONL por pergunta (turno), na ordem em que aconteceram. */
export function montarTurnos(linhas: readonly LinhaLog[]): TurnoIaLocal[] {
  const porTurno = new Map<number, TurnoIaLocal>();
  for (const l of linhas) {
    let t = porTurno.get(l.turno);
    if (t === undefined) {
      t = {
        turno: l.turno,
        pergunta: null,
        chamadas: [],
        ferramentas: [],
        arquivos: [],
        resposta: null,
        erro: null,
        raciocinio: { estado: "desligado", limite: 0, usados: 0, duracaoMs: 0, chamadaEsgotou: null },
      };
      porTurno.set(l.turno, t);
    }
    switch (l.tipo) {
      case "pergunta":
        t.pergunta = l;
        break;
      case "chamada_modelo":
        t.chamadas.push(l);
        break;
      case "ferramenta":
        t.ferramentas.push(l);
        break;
      case "arquivo":
        t.arquivos.push(l);
        break;
      case "resposta":
        t.resposta = l;
        break;
      case "erro":
        t.erro = l;
        break;
    }
  }
  const turnos = [...porTurno.values()].sort((a, b) => a.turno - b.turno);
  for (const t of turnos) t.raciocinio = raciocinioDoTurno(t.pergunta, t.chamadas);
  return turnos;
}

// ---------------------------------------------------------------------------------------------
// Formatação

/** Número com separador de milhar em português ("1.500"). */
export function formatarTokens(n: number): string {
  return Math.round(n)
    .toString()
    .replace(/\B(?=(\d{3})+(?!\d))/g, ".");
}

/** "1.500 tokens por pergunta", "Completo (sem limite)" ou "Desligado". */
export function textoLimite(tokens: number): string {
  if (tokens <= 0) return "Desligado";
  if (ehLimiteIlimitado(tokens)) return "Completo (sem limite)";
  return `${formatarTokens(tokens)} tokens por pergunta`;
}

/** Duração curta: "0,4 s", "38 s", "2 min 5 s", "1 h 2 min". */
export function formatarDuracao(ms: number): string {
  if (ms < 1000) return `${Math.max(0, Math.round(ms))} ms`;
  const s = ms / 1000;
  if (s < 10) {
    const uma = s.toFixed(1);
    return uma.endsWith(".0") ? `${Math.round(s)} s` : `${uma.replace(".", ",")} s`;
  }
  const total = Math.round(s);
  if (total < 60) return `${total} s`;
  const min = Math.floor(total / 60);
  if (min < 60) {
    const resto = total % 60;
    return resto === 0 ? `${min} min` : `${min} min ${resto} s`;
  }
  const h = Math.floor(min / 60);
  const m = min % 60;
  return m === 0 ? `${h} h` : `${h} h ${m} min`;
}

/** Tamanho em B, KB ou MB ("214 KB", "1,8 MB"). */
export function formatarTamanho(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) {
    const kb = bytes / 1024;
    return `${kb >= 100 ? Math.round(kb) : kb.toFixed(1).replace(".", ",")} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1).replace(".", ",")} MB`;
}

function plural(n: number, singular: string, pluralTexto: string): string {
  return `${n} ${n === 1 ? singular : pluralTexto}`;
}

// ---------------------------------------------------------------------------------------------
// Lista

export interface InfoListaIaLocal {
  raciocinio_limite: number;
  expoe_raciocinio: boolean | null;
  estado: EstadoLogIaLocal;
  falha_gravacao: boolean;
}

/** Selo de uma sessão da IA local na lista, ou `null` quando não há nada a destacar. */
export type SeloIaLocal =
  | { tipo: "raciocinio"; texto: string }
  | { tipo: "sem_raciocinio"; texto: string }
  | { tipo: "sem_log"; texto: string };

export function seloDaLista(info: InfoListaIaLocal): SeloIaLocal | null {
  if (info.falha_gravacao) return { tipo: "sem_log", texto: "sem log" };
  if (info.raciocinio_limite > 0 && info.expoe_raciocinio === false) return { tipo: "sem_raciocinio", texto: "sem raciocínio" };
  if (ehLimiteIlimitado(info.raciocinio_limite)) return { tipo: "raciocinio", texto: "completo" };
  if (info.raciocinio_limite > 0) return { tipo: "raciocinio", texto: formatarTokens(info.raciocinio_limite) };
  return null;
}

export function infoDaLista(meta: MetaLogIaLocal): InfoListaIaLocal {
  return {
    raciocinio_limite: meta.raciocinio_limite,
    expoe_raciocinio: meta.expoe_raciocinio,
    estado: meta.estado,
    falha_gravacao: meta.erro_gravacao !== null,
  };
}

// ---------------------------------------------------------------------------------------------
// Resumo da execução (painel direito)

export interface LinhaResumo {
  rotulo: string;
  valor: string;
}

export type TipoGuardado = "nota" | "jsonl" | "banco" | "arquivo";

export interface ItemGuardado {
  tipo: TipoGuardado;
  texto: string;
}

export interface ResumoExecucao {
  origem: "ia-local" | "claude" | "antigravity" | "grok";
  /** Pergunta em andamento (só a IA local). */
  aoVivo: boolean;
  linhas: LinhaResumo[];
  /** Texto explicativo abaixo dos campos, quando há. */
  aviso: string | null;
  guardado: ItemGuardado[];
  /** Só um log da IA local pode ser apagado pelo app. */
  podeApagar: boolean;
  /** O apagar fica desabilitado até a pergunta terminar. */
  apagarBloqueado: boolean;
}

function textoRaciocinioUsado(meta: MetaLogIaLocal): string {
  if (meta.raciocinio_limite === 0 && meta.raciocinio_usado === 0) return "Não se aplica";
  if (meta.expoe_raciocinio === false) return "Não exposto pelo modelo";
  const chamadas = plural(meta.chamadas_com_raciocinio, "chamada", "chamadas");
  if (ehLimiteIlimitado(meta.raciocinio_limite)) {
    if (meta.estado === "ao_vivo") {
      return `${formatarTokens(meta.raciocinio_usado)} tokens (${chamadas} até agora)`;
    }
    if (meta.turnos <= 1) {
      return `${formatarTokens(meta.raciocinio_usado)} tokens (${chamadas})`;
    }
    return `${formatarTokens(meta.raciocinio_usado)} tokens em ${chamadas}, em ${meta.turnos} perguntas`;
  }
  if (meta.estado === "ao_vivo") {
    return `${formatarTokens(meta.raciocinio_usado)} de ${formatarTokens(meta.raciocinio_limite)} tokens (${chamadas} até agora)`;
  }
  if (meta.turnos <= 1) {
    return `${formatarTokens(meta.raciocinio_usado)} de ${formatarTokens(meta.raciocinio_limite)} tokens (${chamadas})`;
  }
  return `${formatarTokens(meta.raciocinio_usado)} tokens em ${chamadas}, em ${meta.turnos} perguntas`;
}

/** Indica se o caminho é absoluto (Windows com letra/UNC ou POSIX começando por `/`). */
export function ehCaminhoAbsoluto(caminho: string): boolean {
  const limpo = caminho.trim();
  return /^[A-Za-z]:[\\/]/.test(limpo) || limpo.startsWith("/") || limpo.startsWith("\\\\");
}

/** Indica se o caminho representa uma nota Markdown relativa ao cofre (aceita por `nota_ler`). */
export function ehNotaDoCofre(caminho: string): boolean {
  const limpo = caminho.trim();
  return !ehCaminhoAbsoluto(limpo) && limpo.toLowerCase().endsWith(".md");
}

/** Rótulo legível da ação de arquivo, distinguindo notas do cofre de arquivos não-`.md`/externos. */
export function rotuloAcaoArquivo(acao: string, caminho: string): string {
  if (acao === "proposto") return "Proposto, esperando aprovação";
  if (ehNotaDoCofre(caminho)) {
    return acao === "editado" ? "Nota editada" : "Nota criada";
  }
  return acao === "editado" ? "Arquivo editado" : "Arquivo criado";
}

function normalizarBarras(caminho: string): string {
  return caminho.trim().replace(/\\/g, "/").replace(/^\.\//, "");
}

/**
 * Deduplica arquivos gerados em um turno mantendo o último estado de cada arquivo.
 * Também concilia logs antigos em que `"proposto"` veio relativo e `"criado"`/`"editado"` veio absoluto.
 */
export function deduplicarArquivosTurno(arquivos: readonly LinhaArquivo[]): LinhaArquivo[] {
  const lista: LinhaArquivo[] = [];
  for (const item of arquivos) {
    const norm = normalizarBarras(item.caminho);
    const chave = norm.toLowerCase();
    const idx = lista.findIndex((existente) => {
      const exNorm = normalizarBarras(existente.caminho);
      const exChave = exNorm.toLowerCase();
      if (exChave === chave) return true;
      // Um relativo ("Notas/a.md") e um absoluto terminando em "/notas/a.md".
      if (!ehCaminhoAbsoluto(exNorm) && ehCaminhoAbsoluto(norm) && chave.endsWith(`/${exChave}`)) {
        return true;
      }
      if (ehCaminhoAbsoluto(exNorm) && !ehCaminhoAbsoluto(norm) && exChave.endsWith(`/${chave}`)) {
        return true;
      }
      return false;
    });
    if (idx >= 0) {
      const anterior = lista[idx]!;
      // Se o anterior era relativo (do cofre) e o novo é absoluto do mesmo arquivo, preserva o caminho relativo
      // para que "Abrir nota" funcione com `nota_ler`.
      const caminhoFinal =
        !ehCaminhoAbsoluto(anterior.caminho) && ehCaminhoAbsoluto(item.caminho)
          ? normalizarBarras(anterior.caminho)
          : ehCaminhoAbsoluto(item.caminho)
            ? item.caminho
            : norm;
      lista[idx] = { ...item, caminho: caminhoFinal };
    } else {
      lista.push({
        ...item,
        caminho: ehCaminhoAbsoluto(item.caminho) ? item.caminho : norm,
      });
    }
  }
  return lista;
}

function textoArquivosIa(meta: MetaLogIaLocal): string {
  const n = meta.arquivos.length;
  if (n === 0) return meta.estado === "ao_vivo" ? "Nenhum ainda" : "Nenhum";
  const notas = meta.arquivos.filter((a) => ehNotaDoCofre(a.caminho)).length;
  if (notas === n) return plural(n, "nota", "notas");
  return plural(n, "arquivo", "arquivos");
}

function textoDuracaoIa(meta: MetaLogIaLocal): string {
  if (meta.estado === "ao_vivo") return `${formatarDuracao(meta.duracao_ms)} e contando`;
  if (meta.duracao_raciocinio_ms >= 1000) {
    return `${formatarDuracao(meta.duracao_ms)}, ${formatarDuracao(meta.duracao_raciocinio_ms)} deles raciocinando`;
  }
  return formatarDuracao(meta.duracao_ms);
}

/** Painel "Resumo da execução" de um log da IA local. */
export function resumoDaIaLocal(meta: MetaLogIaLocal, chamadasComJustificativa: number): ResumoExecucao {
  const aoVivo = meta.estado === "ao_vivo";
  const ferramentas = aoVivo
    ? `${plural(meta.ferramentas, "chamada", "chamadas")} até agora`
    : `${plural(meta.ferramentas, "chamada", "chamadas")}, ${meta.ferramentas_erro} com erro`;
  let aviso: string | null = null;
  if (aoVivo) aviso = "O log é gravado a cada passo. Apagar fica disponível quando a pergunta terminar.";
  else if (meta.raciocinio_limite > 0 && meta.expoe_raciocinio === false) {
    aviso = `Este modelo não expõe raciocínio. O log guarda só as justificativas curtas do agente, ${chamadasComJustificativa} ${meta.turnos <= 1 ? "nesta pergunta" : "nesta conversa"}.`;
  }
  return {
    origem: "ia-local",
    aoVivo,
    linhas: [
      { rotulo: "Origem", valor: "IA local (Busca com IA)" },
      { rotulo: "Modelo", valor: meta.modelo_nome || "Não informado" },
      { rotulo: "Motor", valor: meta.motor || "Não informado" },
      { rotulo: "Raciocínio", valor: textoLimite(meta.raciocinio_limite) },
      { rotulo: "Raciocínio usado", valor: textoRaciocinioUsado(meta) },
      { rotulo: "Ferramentas", valor: ferramentas },
      { rotulo: "Arquivos gerados", valor: textoArquivosIa(meta) },
      { rotulo: "Duração", valor: textoDuracaoIa(meta) },
      { rotulo: "Valores protegidos", valor: `${meta.mascarados} ${meta.mascarados === 1 ? "mascarado" : "mascarados"}` },
    ],
    aviso,
    guardado: [
      { tipo: "nota", texto: aoVivo ? "Nota no cofre (sendo gravada)" : "Nota no cofre (resumo)" },
      {
        tipo: "jsonl",
        texto: aoVivo ? "JSONL do app (sendo gravado)" : `JSONL do app (detalhe, ${formatarTamanho(meta.tamanho_jsonl)})`,
      },
    ],
    podeApagar: true,
    apagarBloqueado: aoVivo,
  };
}

/** O que a leitura de uma sessão do Claude Code ou do Antigravity permite resumir. */
export interface EntradaResumoExterno {
  agente: "claude" | "antigravity" | "grok";
  modelo: string | null;
  pasta: string | null;
  turnos: number | null;
  derivadas: number;
  comandos: number;
  arquivos: number;
  duracaoMs: number | null;
  /** "jsonl" ou "db". */
  formato: string | null;
  tamanhoBytes: number | null;
  temNota: boolean;
}

const NOME_ORIGEM: Record<"claude" | "antigravity" | "grok", string> = {
  claude: "Claude Code",
  antigravity: "Antigravity",
  grok: "Grok Build",
};

/** Painel "Resumo da execução" de uma sessão do Claude Code ou do Antigravity (só leitura). */
export function resumoExterno(e: EntradaResumoExterno): ResumoExecucao {
  const nome = NOME_ORIGEM[e.agente];
  const formato = e.formato === "db" ? "banco .db" : "arquivo JSONL";
  const turnos =
    e.turnos === null
      ? "Não informado"
      : e.derivadas > 0
        ? `${plural(e.turnos, "turno", "turnos")}, ${plural(e.derivadas, "sessão derivada", "sessões derivadas")}`
        : plural(e.turnos, "turno", "turnos");
  const guardado: ItemGuardado[] = [
    {
      tipo: e.formato === "db" ? "banco" : "jsonl",
      texto: `${e.formato === "db" ? "Banco .db" : "JSONL"} do ${nome} (somente leitura${e.tamanhoBytes === null ? "" : `, ${formatarTamanho(e.tamanhoBytes)}`})`,
    },
  ];
  if (e.temNota) guardado.push({ tipo: "nota", texto: "Nota de log no cofre" });
  return {
    origem: e.agente,
    aoVivo: false,
    linhas: [
      { rotulo: "Origem", valor: `${nome} (${formato})` },
      { rotulo: "Modelo", valor: e.modelo ?? "Não informado pelo log" },
      { rotulo: "Pasta do projeto", valor: e.pasta ?? "Não informada" },
      { rotulo: "Turnos", valor: turnos },
      { rotulo: "Ferramentas", valor: plural(e.comandos, "comando", "comandos") },
      { rotulo: "Arquivos", valor: e.arquivos === 0 ? "Nenhum alterado" : `${e.arquivos} ${e.arquivos === 1 ? "alterado" : "alterados"}` },
      { rotulo: "Duração", valor: e.duracaoMs === null ? "Não informada" : formatarDuracao(e.duracaoMs) },
    ],
    aviso: `Raciocínio e valores protegidos não se aplicam a esta origem: o app só lê este log, e o ${nome} decide o que guarda nele.`,
    guardado,
    podeApagar: false,
    apagarBloqueado: false,
  };
}

/** Duração entre o primeiro e o último momento (RFC 3339) de uma lista de eventos, ou `null`. */
export function duracaoDosEventos(momentos: readonly string[]): number | null {
  const tempos = momentos.map((m) => Date.parse(m)).filter((t) => Number.isFinite(t));
  if (tempos.length < 2) return null;
  return Math.max(...tempos) - Math.min(...tempos);
}
