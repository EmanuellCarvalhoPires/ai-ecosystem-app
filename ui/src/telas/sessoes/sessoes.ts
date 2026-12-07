// Lógica pura da tela Logs de Sessão: filtros, árvore de sessões, agrupamento e blocos da conversa.
import type { EventoSessao, ImagemSessao, ResumoSessao } from "./apiSessoes";

/** Uma sessão modificada há menos que isto (em minutos) está em andamento. */
export const MINUTOS_EM_ANDAMENTO = 5;

/** Quantas sessões a lista pede de uma vez, e quantas a mais cada "Carregar mais" pede. */
export const PASSO_LISTA_SESSOES = 300;
/** Teto do que a interface pede ao backend (o backend também limita). */
export const TETO_LISTA_SESSOES = 1500;

const MS_DIA = 24 * 60 * 60_000;

/** Grupos da lista lateral, do mais recente ao mais antigo. */
export interface GruposSessoes {
  emAndamento: ResumoSessao[];
  hoje: ResumoSessao[];
  ontem: ResumoSessao[];
  /** Nos 7 dias que antecedem ontem. */
  estaSemana: ResumoSessao[];
  anteriores: ResumoSessao[];
}

/** Nó principal da árvore de sessões com suas sessões filhas (subagentes, forks e laterais). */
export interface NoSessao {
  sessao: ResumoSessao;
  filhas: ResumoSessao[];
  /** Indica se alguma filha correspondeu diretamente aos filtros atuais. */
  filhaCorrespondeu: boolean;
}

/** Grupos temporais de nós da árvore de sessões. */
export interface GruposArvoreSessoes {
  emAndamento: NoSessao[];
  hoje: NoSessao[];
  ontem: NoSessao[];
  estaSemana: NoSessao[];
  anteriores: NoSessao[];
}

/** Origem escolhida nos botões de filtro. "automaticas" são as sessões ocultas. */
export type OrigemSessao = "todas" | "claude" | "antigravity" | "grok" | "ia-local" | "automaticas";
/** Período escolhido no filtro de data. */
export type PeriodoSessao = "todo" | "hoje" | "7dias";

/** Filtros da lista de sessões. */
export interface FiltroSessoes {
  texto: string;
  origem: OrigemSessao;
  periodo: PeriodoSessao;
}

/** Filtro sem nenhuma restrição. */
export const FILTRO_SESSOES_VAZIO: FiltroSessoes = { texto: "", origem: "todas", periodo: "todo" };

/** Início do dia local de um instante, em milissegundos. */
function inicioDoDia(ms: number): number {
  const d = new Date(ms);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/**
 * Separa as sessões em Em andamento, Hoje, Ontem, Esta semana e Anteriores; cada
 * grupo mantém a ordem recebida. Quem filtra as ocultas é `filtrarSessoes`.
 */
export function agruparSessoes(lista: ResumoSessao[], agoraMs: number): GruposSessoes {
  const grupos: GruposSessoes = { emAndamento: [], hoje: [], ontem: [], estaSemana: [], anteriores: [] };
  const limiteAndamento = agoraMs - MINUTOS_EM_ANDAMENTO * 60_000;
  const inicioHoje = inicioDoDia(agoraMs);
  const inicioOntem = inicioHoje - MS_DIA;
  const inicioSemana = inicioHoje - 7 * MS_DIA;
  for (const sessao of lista) {
    if (sessao.mtime_ms >= limiteAndamento) grupos.emAndamento.push(sessao);
    else if (sessao.mtime_ms >= inicioHoje) grupos.hoje.push(sessao);
    else if (sessao.mtime_ms >= inicioOntem) grupos.ontem.push(sessao);
    else if (sessao.mtime_ms >= inicioSemana) grupos.estaSemana.push(sessao);
    else grupos.anteriores.push(sessao);
  }
  return grupos;
}

/** Rótulo legível do tipo de sessão filha. */
export function rotuloTipoFilha(tipo: string | null | undefined): string {
  switch (tipo) {
    case "subagente":
      return "Subagente";
    case "fork":
      return "Fork";
    case "lateral":
      return "Conversa lateral";
    default:
      return "Derivada";
  }
}

function chaveSessao(agente: string, id: string): string {
  return `${agente}:${id}`;
}

/**
 * Monta a árvore de sessões agrupando subagentes, forks e conversas laterais sob a
 * sessão principal correspondente. Uma sessão filha nunca aparece duplicada ou solta
 * no nível principal quando seu pai existe na lista.
 */
export function montarArvoreSessoes(
  listaCompleta: ResumoSessao[],
  filtradas: ResumoSessao[],
  incluirTodasFilhasDoPai = false,
): NoSessao[] {
  const porChave = new Map<string, ResumoSessao>();
  for (const s of listaCompleta) {
    const ch = chaveSessao(s.agente, s.id);
    if (!porChave.has(ch)) porChave.set(ch, s);
  }

  /** Sobe na cadeia de `pai_id` até encontrar o ancestral raiz presente em `porChave`. */
  function encontrarRaiz(s: ResumoSessao): ResumoSessao {
    let atual = s;
    const visitados = new Set<string>([chaveSessao(atual.agente, atual.id)]);
    while (atual.pai_id) {
      const chPai = chaveSessao(atual.agente, atual.pai_id);
      if (visitados.has(chPai)) break;
      const pai = porChave.get(chPai);
      if (!pai) break;
      visitados.add(chPai);
      atual = pai;
    }
    return atual;
  }

  const nosPorChave = new Map<string, NoSessao>();
  const filhasJaAdicionadas = new Set<string>();

  function garantirNo(raiz: ResumoSessao): NoSessao {
    const ch = chaveSessao(raiz.agente, raiz.id);
    let no = nosPorChave.get(ch);
    if (!no) {
      no = { sessao: raiz, filhas: [], filhaCorrespondeu: false };
      nosPorChave.set(ch, no);
    }
    return no;
  }

  for (const s of filtradas) {
    const ch = chaveSessao(s.agente, s.id);
    const raiz = encontrarRaiz(s);
    const chRaiz = chaveSessao(raiz.agente, raiz.id);
    if (chRaiz === ch) {
      garantirNo(raiz);
    } else {
      const noPai = garantirNo(raiz);
      if (!filhasJaAdicionadas.has(ch)) {
        filhasJaAdicionadas.add(ch);
        noPai.filhas.push(s);
        noPai.filhaCorrespondeu = true;
      }
    }
  }

  if (incluirTodasFilhasDoPai) {
    // Quando não há busca textual, anexa também eventuais filhas da lista completa
    // cujo pai entrou no resultado (ex.: subagente fora do corte de período do pai).
    for (const s of listaCompleta) {
      if (!s.pai_id || s.oculta) continue;
      const ch = chaveSessao(s.agente, s.id);
      if (filhasJaAdicionadas.has(ch)) continue;
      const raiz = encontrarRaiz(s);
      const chRaiz = chaveSessao(raiz.agente, raiz.id);
      if (chRaiz === ch) continue;
      const noPai = nosPorChave.get(chRaiz);
      if (noPai) {
        filhasJaAdicionadas.add(ch);
        noPai.filhas.push(s);
      }
    }
  }

  const nos = Array.from(nosPorChave.values());
  for (const no of nos) {
    no.filhas.sort((a, b) => a.mtime_ms - b.mtime_ms);
  }
  nos.sort((a, b) => b.sessao.mtime_ms - a.sessao.mtime_ms);
  return nos;
}

/** Agrupa os nós da árvore nas 5 faixas temporais mantendo a ordem relativa. */
export function agruparArvoreSessoes(nos: NoSessao[], agoraMs: number): GruposArvoreSessoes {
  const grupos: GruposArvoreSessoes = {
    emAndamento: [],
    hoje: [],
    ontem: [],
    estaSemana: [],
    anteriores: [],
  };
  const limiteAndamento = agoraMs - MINUTOS_EM_ANDAMENTO * 60_000;
  const inicioHoje = inicioDoDia(agoraMs);
  const inicioOntem = inicioHoje - MS_DIA;
  const inicioSemana = inicioHoje - 7 * MS_DIA;

  for (const no of nos) {
    const mtimeMaisRecente = no.filhas.reduce(
      (max, f) => (f.mtime_ms > max ? f.mtime_ms : max),
      no.sessao.mtime_ms,
    );
    if (mtimeMaisRecente >= limiteAndamento) grupos.emAndamento.push(no);
    else if (no.sessao.mtime_ms >= inicioHoje) grupos.hoje.push(no);
    else if (no.sessao.mtime_ms >= inicioOntem) grupos.ontem.push(no);
    else if (no.sessao.mtime_ms >= inicioSemana) grupos.estaSemana.push(no);
    else grupos.anteriores.push(no);
  }
  return grupos;
}

/** Nome do agente para mostrar na interface. */
export function rotuloAgente(agente: string): string {
  switch (agente) {
    case "claude":
      return "Claude Code";
    case "antigravity":
      return "Antigravity";
    case "grok":
      return "Grok Build";
    case "gemini":
      return "Gemini";
    case "ia-local":
      return "IA local";
    default:
      return agente;
  }
}

/**
 * Junta a lista de sessões do Claude Code e do Antigravity com os logs da IA local, do mais novo
 * ao mais antigo. Os logs da IA local entram todos (a janela de 30 dias e o limite da lista são
 * das outras origens).
 */
export function juntarListas(sessoes: ResumoSessao[], logsIaLocal: ResumoSessao[]): ResumoSessao[] {
  if (logsIaLocal.length === 0) return sessoes;
  return [...sessoes, ...logsIaLocal].sort((a, b) => b.mtime_ms - a.mtime_ms);
}

/** Texto em minúsculas e sem acentos, para comparar sem diferenciar maiúsculas nem acentuação. */
export function normalizarBusca(texto: string): string {
  return texto
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
}

/** Nome da última pasta de um caminho (aceita `/` e `\`), ou null sem caminho. */
export function pastaDoProjeto(cwd: string | null): string | null {
  if (cwd === null) return null;
  const partes = cwd.split(/[\\/]+/).filter((p) => p.length > 0);
  return partes.length > 0 ? (partes[partes.length - 1] ?? null) : null;
}

/** Indica se o filtro restringe alguma coisa. */
export function filtroSessoesAtivo(filtro: FiltroSessoes): boolean {
  return filtro.texto.trim() !== "" || filtro.origem !== "todas" || filtro.periodo !== "todo";
}

/** Indica se dois instantes caem no mesmo dia do relógio local. */
function mesmoDiaLocal(a: number, b: number): boolean {
  return inicioDoDia(a) === inicioDoDia(b);
}

/**
 * Aplica origem, período e texto, nessa ordem. O texto procura (todas as palavras, sem
 * acento nem maiúsculas) no título, na pasta do projeto, no caminho e no id. As sessões
 * automáticas (ocultas) só aparecem na origem "automaticas".
 */
export function filtrarSessoes(lista: ResumoSessao[], filtro: FiltroSessoes, agoraMs: number): ResumoSessao[] {
  const palavras = normalizarBusca(filtro.texto)
    .split(/\s+/)
    .filter((p) => p.length > 0);
  const limiteSemana = inicioDoDia(agoraMs) - 6 * MS_DIA;
  return lista.filter((sessao) => {
    if (filtro.origem === "automaticas") {
      if (!sessao.oculta) return false;
    } else {
      if (sessao.oculta) return false;
      if (filtro.origem !== "todas" && sessao.agente !== filtro.origem) return false;
    }
    if (filtro.periodo === "hoje" && !mesmoDiaLocal(sessao.mtime_ms, agoraMs)) return false;
    if (filtro.periodo === "7dias" && sessao.mtime_ms < limiteSemana) return false;
    if (palavras.length === 0) return true;
    const alvo = normalizarBusca(`${sessao.titulo} ${pastaDoProjeto(sessao.cwd) ?? ""} ${sessao.cwd ?? ""} ${sessao.id}`);
    return palavras.every((p) => alvo.includes(p));
  });
}

/** Quantas sessões cada botão de origem mostraria (sem considerar período nem texto). */
export function contarPorOrigem(lista: ResumoSessao[]): Record<OrigemSessao, number> {
  const contagem: Record<OrigemSessao, number> = { todas: 0, claude: 0, antigravity: 0, grok: 0, "ia-local": 0, automaticas: 0 };
  for (const sessao of lista) {
    if (sessao.oculta) {
      contagem.automaticas += 1;
      continue;
    }
    contagem.todas += 1;
    if (sessao.agente === "claude") contagem.claude += 1;
    else if (sessao.agente === "antigravity") contagem.antigravity += 1;
    else if (sessao.agente === "grok") contagem.grok += 1;
    else if (sessao.agente === "ia-local") contagem["ia-local"] += 1;
  }
  return contagem;
}

/** Id abreviado para distinguir sessões sem pasta nem título. */
export function idCurto(id: string): string {
  return id.length > 8 ? `…${id.slice(-8)}` : id;
}

/** Segunda linha de um item da lista: agente, pasta (ou o fim do id) e o momento já formatado. */
export function legendaDaSessao(sessao: ResumoSessao, momento: string): string {
  const onde = sessao.agente === "ia-local" ? "Busca com IA" : (pastaDoProjeto(sessao.cwd) ?? idCurto(sessao.id));
  return `${rotuloAgente(sessao.agente)} · ${onde} · ${momento}`;
}

/** Texto do contador da lista, avisando quando o corte do backend pode estar escondendo sessões. */
export function textoContadorSessoes(mostradas: number, carregadas: number, limite: number): string {
  const base = mostradas === carregadas ? `${carregadas} sessões` : `${mostradas} de ${carregadas} sessões`;
  return carregadas >= limite ? `${base} (limite de ${limite} atingido)` : base;
}

/** Rótulo de quem escreveu um evento da linha do tempo. */
export function rotuloPapel(tipo: string, agente: string): string {
  switch (tipo) {
    case "usuario":
      return "Você";
    case "assistente":
      return agente === "claude" ? "Claude" : rotuloAgente(agente);
    case "comando":
      return "Comando";
    case "arquivo":
      return "Arquivo alterado";
    default:
      return tipo;
  }
}

/** Um bloco da conversa: fala do usuário, resposta do assistente ou atividade (comandos e arquivos). */
export type BlocoConversa =
  | { tipo: "usuario" | "assistente"; momento: string; texto: string; imagens?: ImagemSessao[] }
  | { tipo: "atividade"; momento: string; comandos: string[]; arquivos: string[] };

/** Bloco de atividade (comandos e arquivos alterados). */
export type AtividadeVisual = Extract<BlocoConversa, { tipo: "atividade" }>;

/** Turno visual exibido na conversa: usuário ou assistente com atividades agrupadas. */
export type TurnoVisual =
  | { tipo: "usuario"; momento: string; texto: string; imagens?: ImagemSessao[] }
  | {
      tipo: "assistente";
      momento: string;
      texto: string;
      imagens?: ImagemSessao[];
      atividades: AtividadeVisual[];
    };

/**
 * Agrupa atividades (comandos e arquivos alterados) dentro do cartão do assistente seguinte,
 * mantendo todas as falas e atividades na ordem original sem deixar blocos soltos fora de cartões.
 */
export function agruparTurnosVisuais(blocos: BlocoConversa[]): TurnoVisual[] {
  const turnos: TurnoVisual[] = [];
  let pendentes: AtividadeVisual[] = [];

  for (const bloco of blocos) {
    if (bloco.tipo === "atividade") {
      pendentes.push(bloco);
      continue;
    }
    if (bloco.tipo === "usuario") {
      if (pendentes.length > 0) {
        turnos.push({
          tipo: "assistente",
          momento: pendentes[0].momento,
          texto: "",
          atividades: pendentes,
        });
        pendentes = [];
      }
      turnos.push({
        tipo: "usuario",
        momento: bloco.momento,
        texto: bloco.texto,
        imagens: bloco.imagens,
      });
      continue;
    }
    turnos.push({
      tipo: "assistente",
      momento: bloco.momento,
      texto: bloco.texto,
      imagens: bloco.imagens,
      atividades: pendentes,
    });
    pendentes = [];
  }

  if (pendentes.length > 0) {
    turnos.push({
      tipo: "assistente",
      momento: pendentes[0].momento,
      texto: "",
      atividades: pendentes,
    });
  }

  return turnos;
}

/**
 * Junta os eventos em blocos: comandos e arquivos seguidos viram uma única atividade, que a
 * tela mostra recolhida; falas do usuário e respostas continuam uma a uma.
 */
export function agruparEventos(eventos: EventoSessao[]): BlocoConversa[] {
  const blocos: BlocoConversa[] = [];
  for (const evento of eventos) {
    if (evento.tipo === "comando" || evento.tipo === "arquivo") {
      const ultimo = blocos[blocos.length - 1];
      const atividade =
        ultimo !== undefined && ultimo.tipo === "atividade"
          ? ultimo
          : { tipo: "atividade" as const, momento: evento.momento, comandos: [], arquivos: [] };
      if (atividade !== ultimo) blocos.push(atividade);
      if (evento.tipo === "comando") atividade.comandos.push(evento.texto);
      else atividade.arquivos.push(evento.texto);
    } else if (evento.tipo === "usuario" || evento.tipo === "assistente") {
      const imagens = evento.imagens && evento.imagens.length > 0 ? evento.imagens : undefined;
      blocos.push({ tipo: evento.tipo, momento: evento.momento, texto: evento.texto, imagens });
    }
  }
  return blocos;
}

/** Resumo de uma atividade, como "3 comandos, 2 arquivos alterados". */
export function resumoDaAtividade(comandos: number, arquivos: number): string {
  const partes: string[] = [];
  if (comandos > 0) partes.push(`${comandos} ${comandos === 1 ? "comando" : "comandos"}`);
  if (arquivos > 0) partes.push(`${arquivos} ${arquivos === 1 ? "arquivo alterado" : "arquivos alterados"}`);
  return partes.join(", ");
}

const PADRAO_LINHA_LOG =
  /^(?:[>*_\s-]*)(?:log(?: da conversa)?\s+(?:criado|atualizado|registrado|salvo)\b|sess[aã]o\s+registrada\b)/i;

/**
 * Separa linhas finais de controle de log ("Log da conversa criado em ...") do corpo
 * principal da resposta da IA para exibi-las como nota discreta de rodapé.
 */
export function separarRodapeControle(texto: string): { corpo: string; rodape: string | null } {
  const linhas = texto.replace(/\r\n/g, "\n").split("\n");
  let fim = linhas.length;
  while (fim > 0 && linhas[fim - 1].trim() === "") fim -= 1;
  if (fim === 0) return { corpo: texto, rodape: null };

  const linhaFinal = linhas[fim - 1].trim();
  if (!PADRAO_LINHA_LOG.test(linhaFinal)) {
    return { corpo: texto, rodape: null };
  }

  let inicioCorte = fim - 1;
  while (inicioCorte > 0 && linhas[inicioCorte - 1].trim() === "") {
    inicioCorte -= 1;
  }
  // Remove também um separador `---` imediatamente acima da linha de log.
  if (inicioCorte > 0 && /^[-_*]{3,}$/.test(linhas[inicioCorte - 1].trim())) {
    inicioCorte -= 1;
    while (inicioCorte > 0 && linhas[inicioCorte - 1].trim() === "") {
      inicioCorte -= 1;
    }
  }

  const corpo = linhas.slice(0, inicioCorte).join("\n").trimEnd();
  const rodapeLimpo = linhaFinal.replace(/^[*_>\s-]+/, "").replace(/[*_\s]+$/, "");
  return { corpo, rodape: rodapeLimpo || null };
}

/** Remove o bloco frontmatter YAML do início de uma nota Markdown para leitura limpa. */
export function removerFrontmatterMarkdown(texto: string): string {
  const normalizado = texto.replace(/\r\n/g, "\n");
  if (!normalizado.startsWith("---\n")) return normalizado;
  const fim = normalizado.indexOf("\n---\n", 4);
  if (fim < 0) return normalizado;
  return normalizado.slice(fim + 5).trimStart();
}

/** Prefixo interno para identificar embeds `![[...]]` de imagens do cofre no Markdown. */
export const PREFIXO_IMAGEM_COFRE = "aie-cofre://";

const TIPOS_MIME_IMAGEM: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  bmp: "image/bmp",
  svg: "image/svg+xml",
  avif: "image/avif",
};

/** Tipo MIME pela extensão de uma imagem, ou null se não for imagem suportada. */
export function mimeImagemPorCaminho(caminho: string): string | null {
  const limpo = caminho.split("#")[0].split("?")[0].trim();
  const ponto = limpo.lastIndexOf(".");
  if (ponto < 0) return null;
  return TIPOS_MIME_IMAGEM[limpo.slice(ponto + 1).toLowerCase()] ?? null;
}

/** Monta uma URL `data:` segura apenas quando o MIME começa com `image/`. */
export function dataUrlDaImagemSessao(img: ImagemSessao): string | null {
  const mime = img.mime.trim().toLowerCase();
  if (!mime.startsWith("image/") || !img.dados_base64) return null;
  return `data:${mime};base64,${img.dados_base64}`;
}

/**
 * Converte embeds Obsidian de imagem (`![[caminho.png]]`, `![[caminho.png|alt]]`) em
 * sintaxe Markdown padrão (`![alt](aie-cofre://...)`), preservando blocos e spans de código.
 */
export function prepararMarkdownComImagens(markdown: string): string {
  const linhas = markdown.replace(/\r\n/g, "\n").split("\n");
  let cerca: "`" | "~" | null = null;
  let tamCerca = 0;

  const resultado = linhas.map((linha) => {
    const mCerca = linha.match(/^\s*(`{3,}|~{3,})/);
    if (mCerca) {
      const simbolo = mCerca[1][0] as "`" | "~";
      const tam = mCerca[1].length;
      if (cerca === null) {
        cerca = simbolo;
        tamCerca = tam;
      } else if (cerca === simbolo && tam >= tamCerca) {
        cerca = null;
        tamCerca = 0;
      }
      return linha;
    }
    if (cerca !== null) return linha;

    // Preserva spans de código inline (`...`) e converte apenas fora deles.
    return substituirForaCodigoInline(linha, converterEmbedsImagemNaLinha);
  });

  return resultado.join("\n");
}

function substituirForaCodigoInline(linha: string, transformar: (trecho: string) => string): string {
  let saida = "";
  let i = 0;
  let inicioTexto = 0;

  while (i < linha.length) {
    if (linha[i] !== "`") {
      i += 1;
      continue;
    }
    let tam = 0;
    while (i + tam < linha.length && linha[i + tam] === "`") tam += 1;
    const fechamento = encontrarFechamentoCrase(linha, i + tam, tam);
    if (fechamento < 0) {
      i += tam;
      continue;
    }
    if (i > inicioTexto) {
      saida += transformar(linha.slice(inicioTexto, i));
    }
    saida += linha.slice(i, fechamento + tam);
    i = fechamento + tam;
    inicioTexto = i;
  }

  if (inicioTexto < linha.length) {
    saida += transformar(linha.slice(inicioTexto));
  }
  return saida;
}

function encontrarFechamentoCrase(linha: string, inicio: number, tam: number): number {
  let pos = inicio;
  while (pos < linha.length) {
    if (linha[pos] === "`") {
      let cont = 0;
      while (pos + cont < linha.length && linha[pos + cont] === "`") cont += 1;
      if (cont === tam) return pos;
      pos += cont;
    } else {
      pos += 1;
    }
  }
  return -1;
}

function converterEmbedsImagemNaLinha(trecho: string): string {
  return trecho.replace(/!\[\[([^\]\n]+)\]\]/g, (completo, interno: string) => {
    const idxPipe = interno.indexOf("|");
    const alvoBruto = (idxPipe >= 0 ? interno.slice(0, idxPipe) : interno).trim();
    const extra = idxPipe >= 0 ? interno.slice(idxPipe + 1).trim() : "";
    const alvoSemSecao = alvoBruto.split("#")[0].trim();
    if (!alvoSemSecao || mimeImagemPorCaminho(alvoSemSecao) === null) {
      return completo;
    }
    const nomeFallback = alvoSemSecao.split(/[\\/]/).pop() ?? alvoSemSecao;
    const ehLargura = /^\d+(?:x\d+)?$/i.test(extra);
    const altBruto = extra && !ehLargura ? extra : nomeFallback;
    const altSeguro = altBruto.replace(/[[\]]/g, "");
    const largura = ehLargura ? `#w=${extra.split(/x/i)[0]}` : "";
    return `![${altSeguro}](${PREFIXO_IMAGEM_COFRE}${encodeURIComponent(alvoSemSecao)}${largura})`;
  });
}

/** Mensagem do erro de leitura de uma sessão, com a orientação que couber. */
export function mensagemErroSessao(erro: string): string {
  if (erro.includes("grande demais")) {
    return "Esta sessão é grande demais para abrir aqui (mais de 64 MB). Abra a nota de log, se existir, ou o arquivo no agente.";
  }
  if (erro.includes("não encontrada")) {
    return "A sessão não está mais no disco. Atualize a lista para ver o que existe agora.";
  }
  return erro;
}

/**
 * Texto enviado ao agente pelo menu de botão direito de um log: traz o caminho absoluto do log
 * (e o da nota de log no cofre, se houver) e pede para lê-lo por completo e retomar a demanda.
 */
export function montarPromptLogSessao(titulo: string, caminho: string, caminhoNota?: string | null): string {
  const nome = titulo.trim();
  const referencia = nome === "" ? "abaixo" : `"${nome}"`;
  const nota =
    caminhoNota && caminhoNota.trim() !== ""
      ? ` A nota desse log no cofre está em ${caminhoNota.trim()} e pode ajudar a navegar pela conversa.`
      : "";
  return `Leia por completo o log da sessão ${referencia}, que está em ${caminho}.${nota} Depois de ler tudo, identifique a demanda, o que já foi feito e o que ficou pendente, e continue a demanda de onde ela parou.`;
}
