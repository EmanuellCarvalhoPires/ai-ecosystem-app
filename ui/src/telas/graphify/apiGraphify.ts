// Cliente IPC e utilitários puros para a integração com o Graphify (.graphify).
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type SituacaoArtefato = "novo" | "atualizado" | "inalterado";
export type FiltroArtefatosGraphify = "todos" | SituacaoArtefato;

export interface ArtefatoGraphify {
  caminho_relativo: string;
  nome: string;
  extensao: string;
  tamanho: number;
  mtime_ms: number;
  eh_pasta: boolean;
  situacao: SituacaoArtefato;
}

export interface ResumoGraphifyArvore {
  caminho: string;
  projeto_caminho: string;
  desatualizado: boolean;
  desconectado: boolean;
  nos: number;
  arestas: number;
  comunidades: number;
  ultima_execucao: string | null;
}

export interface GodNodeDto {
  nome: string;
  detalhe: string;
}

export interface ConexaoSurpreendenteDto {
  titulo: string;
  confianca: string;
  detalhe: string;
}

export interface ArtigoWikiDto {
  caminho_relativo: string;
  titulo: string;
}

export interface EstadoGraphifyDto {
  caminho: string;
  nome_arquivo: string;
  projeto_caminho: string;
  graphify_out_caminho: string;
  ultima_execucao: string | null;
  graphify_versao: string | null;
  nos: number;
  arestas: number;
  comunidades: number;
  tokens_entrada: number;
  tokens_saida: number;
  desatualizado: boolean;
  desconectado: boolean;
  vazio: boolean;
  tem_graph_html: boolean;
  tem_wiki: boolean;
  relatorio_markdown: string;
  god_nodes: GodNodeDto[];
  conexoes_surpreendentes: ConexaoSurpreendenteDto[];
  perguntas_sugeridas: string[];
  wiki_artigos: ArtigoWikiDto[];
  arquivos: ArtefatoGraphify[];
  nota_projeto: string | null;
  erro_mensagem: string | null;
}

export interface ConteudoArtefatoGraphify {
  caminho_relativo: string;
  nome: string;
  extensao: string;
  tamanho: number;
  conteudo: string;
  truncado: boolean;
}

export function graphifyStatusArvore(): Promise<ResumoGraphifyArvore[]> {
  return invoke<ResumoGraphifyArvore[]>("graphify_status_arvore");
}

export function graphifyLer(caminho: string): Promise<EstadoGraphifyDto> {
  return invoke<EstadoGraphifyDto>("graphify_ler", { caminho });
}

export function graphifyAtualizar(caminho: string, comWiki = false): Promise<EstadoGraphifyDto> {
  return invoke<EstadoGraphifyDto>("graphify_atualizar", { caminho, comWiki });
}

export function graphifyLerArtefato(
  caminho: string,
  artefatoRel: string,
): Promise<ConteudoArtefatoGraphify> {
  return invoke<ConteudoArtefatoGraphify>("graphify_ler_artefato", { caminho, artefatoRel });
}

export function graphifyLerWikiArtigo(caminho: string, artigoRel: string): Promise<string> {
  return invoke<string>("graphify_ler_wiki_artigo", { caminho, artigoRel });
}

export function graphifyAbrirArtefatoSistema(caminho: string, artefatoRel: string): Promise<void> {
  return invoke<void>("graphify_abrir_artefato_sistema", { caminho, artefatoRel });
}

export function graphifyAbrirPastaSaida(caminho: string): Promise<void> {
  return invoke<void>("graphify_abrir_pasta_saida", { caminho });
}

export function graphifyReapontar(caminho: string, novoRepo: string): Promise<EstadoGraphifyDto> {
  return invoke<EstadoGraphifyDto>("graphify_reapontar", { caminho, novoRepo });
}

export const EVENTO_GRAPHIFY_MUDOU = "graphify-mudou";

export function aoMudarGraphify(ouvir: (caminhos: string[]) => void): Promise<UnlistenFn> {
  return listen<string[]>(EVENTO_GRAPHIFY_MUDOU, (evento) => ouvir(evento.payload));
}

/** Filtra artefatos do Graphify pela situação selecionada. */
export function filtrarArtefatosGraphify(
  arquivos: readonly ArtefatoGraphify[],
  filtro: FiltroArtefatosGraphify,
): ArtefatoGraphify[] {
  if (filtro === "todos") return [...arquivos];
  return arquivos.filter((item) => item.situacao === filtro);
}

/** Conta quantos artefatos estão em cada situação. */
export function contagensArtefatosGraphify(arquivos: readonly ArtefatoGraphify[]): {
  todos: number;
  novo: number;
  atualizado: number;
  inalterado: number;
} {
  let novo = 0;
  let atualizado = 0;
  let inalterado = 0;
  for (const item of arquivos) {
    if (item.situacao === "novo") novo += 1;
    else if (item.situacao === "atualizado") atualizado += 1;
    else inalterado += 1;
  }
  return { todos: arquivos.length, novo, atualizado, inalterado };
}

/** Formata data ISO ou timestamp em ms para leitura curta em pt-BR. */
export function formatarDataExecucao(bruto: string | null): string {
  if (!bruto) return "Sem execução registrada";
  const ms = /^\d+$/.test(bruto) ? Number(bruto) : Date.parse(bruto);
  if (!Number.isFinite(ms) || ms <= 0) return bruto;
  return new Intl.DateTimeFormat("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(ms));
}

/** Formata inteiros no padrão brasileiro (ex.: `19.286`). */
export function formatarNumero(valor: number): string {
  return new Intl.NumberFormat("pt-BR").format(valor);
}

/** Extrai resumo de cobertura e estrutura do `GRAPH_REPORT.md` para os cards. */
export function extrairResumoExtracaoRelatorio(markdown: string): {
  arquivos: number | null;
  extraidoPct: string | null;
  ciclos: number;
  hiperarestas: number;
} {
  let arquivos: number | null = null;
  let extraidoPct: string | null = null;
  let ciclos = 0;
  let hiperarestas = 0;
  let secao = "";

  const mArquivos = /Large corpus:\s*(\d[\d.,]*)\s*files/i.exec(markdown);
  if (mArquivos) {
    const n = Number(mArquivos[1].replace(/[.,]/g, ""));
    if (Number.isFinite(n)) arquivos = n;
  }
  const mExtr = /Extraction:\s*(\d+%\s*EXTRACTED)/i.exec(markdown);
  if (mExtr) {
    extraidoPct = mExtr[1];
  }

  for (const linhaBruta of markdown.split(/\r?\n/)) {
    const linha = linhaBruta.trim();
    if (linha.startsWith("## ")) {
      const t = linha.slice(3).trim().toLowerCase();
      if (t.startsWith("import cycles")) secao = "ciclos";
      else if (t.startsWith("hyperedges")) secao = "hiperarestas";
      else secao = "";
      continue;
    }
    if (linha.startsWith("- ")) {
      if (secao === "ciclos") ciclos += 1;
      else if (secao === "hiperarestas") hiperarestas += 1;
    }
  }

  return { arquivos, extraidoPct, ciclos, hiperarestas };
}

/** Resume perguntas enormes que enumeram dezenas de comunidades para manter o card legível. */
export function resumirPerguntaGraphify(
  pergunta: string,
  limite = 240,
): { resumo: string; expandivel: boolean } {
  const limpa = pergunta.trim();
  if (limpa.length <= limite) {
    return { resumo: limpa, expandivel: false };
  }
  const idx = limpa.lastIndexOf(",", limite);
  const corte = idx > 80 ? idx : limite;
  const sufixo = limpa.endsWith("?") ? "…?" : "…";
  return {
    resumo: `${limpa.slice(0, corte).trimEnd()}${sufixo}`,
    expandivel: true,
  };
}

/** Injeta o tema ativo no HTML standalone do `graph.html` para harmonizar com o app. */
export function prepararHtmlGrafoParaTema(
  html: string,
  escuro: boolean,
  cores?: { bg?: string; panel?: string; border?: string; text?: string; textMuted?: string },
): string {
  const modo = escuro ? "dark" : "light";
  let out = html.replace(
    /var t = pref === 'light'[\s\S]*?: 'dark';/,
    `var t = '${modo}';`,
  );
  if (cores && (cores.bg || cores.panel || cores.text)) {
    const vars = [
      cores.bg ? `--bg: ${cores.bg};` : "",
      cores.panel ? `--panel: ${cores.panel};` : "",
      cores.border ? `--border: ${cores.border}; --input-border: ${cores.border};` : "",
      cores.text ? `--text: ${cores.text}; --text-3: ${cores.text}; --node-label: ${cores.text};` : "",
      cores.textMuted ? `--text-2: ${cores.textMuted}; --count: ${cores.textMuted};` : "",
    ]
      .filter(Boolean)
      .join(" ");
    const estilo = `<style id="graphify-app-tema">:root, [data-theme="${modo}"] { ${vars} } #theme-wrap { display: none !important; }</style>`;
    if (out.includes("</head>")) {
      out = out.replace("</head>", `${estilo}\n</head>`);
    } else {
      out = `${estilo}\n${out}`;
    }
  }
  return out;
}

/** O que o desenho resumido do `graph.html` mostra. */
export interface VisaoResumidaGraphify {
  /** Pontos desenhados (um por comunidade). `null` se o arquivo não traz o rodapé esperado. */
  pontos: number | null;
}

/**
 * Acima do limite de nós, o Graphify desenha um ponto por comunidade e marca cada linha como
 * `AGGREGATED`. Devolve `null` no desenho completo. Um rótulo de nó com o mesmo texto não conta:
 * dentro do JSON as aspas dele saem escapadas.
 */
export function lerVisaoResumida(html: string): VisaoResumidaGraphify | null {
  if (!html.includes('"confidence": "AGGREGATED"')) return null;
  const rodape = /<div id="stats">(\d+) nodes &middot;/.exec(html);
  return { pontos: rodape ? Number(rodape[1]) : null };
}

/** Explicação do desenho resumido, mostrada acima do grafo. */
export function textoVisaoResumida(visao: VisaoResumidaGraphify, totalNos: number): string {
  const contagem =
    visao.pontos === null
      ? ""
      : ` São ${formatarNumero(visao.pontos)} pontos para os ${formatarNumero(totalNos)} nós do grafo.`;
  return `Este grafo é grande demais para ser desenhado nó a nó, então cada ponto é uma comunidade (um grupo de nós relacionados).${contagem} As ligações dentro de uma mesma comunidade não aparecem.`;
}

/** Texto acessível de tooltip para o item `.graphify` na árvore. */
export function tooltipResumoGraphify(resumo: ResumoGraphifyArvore): string {
  const situacao = resumo.desconectado
    ? "Repositório desconectado"
    : resumo.desatualizado
      ? "Atualização pendente"
      : "Atualizado";
  return `${resumo.caminho} — ${situacao} (${resumo.nos} nós, ${resumo.arestas} arestas, ${resumo.comunidades} comunidades)`;
}
