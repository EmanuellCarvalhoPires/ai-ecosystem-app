// Lógica pura dos passos do agente (AIE-61): juntar os eventos que chegam ao vivo, agrupar para o
// dropdown "Usou N tools" e escrever os textos. Sem React nem backend, para os testes.
import { ehToolDeInterface } from "../../interfaceIa/apiInterface";
import type { EstadoPasso, PassoAgente } from "./apiBusca";

/**
 * Guarda um passo que chegou por evento: troca o que tem o mesmo id ou entra no fim. Um evento
 * atrasado de "executando" nunca desfaz um passo que já terminou.
 */
export function aplicarPasso(lista: readonly PassoAgente[], novo: PassoAgente): PassoAgente[] {
  const i = lista.findIndex((p) => p.id === novo.id);
  if (i < 0) return [...lista, novo];
  const atual = lista[i] as PassoAgente;
  if (atual.estado !== "executando" && novo.estado === "executando") return [...lista];
  return lista.map((p, j) => (j === i ? novo : p));
}

/** Passos ainda "executando" quando a busca acaba (parada ou erro) viram erro com o motivo. */
export function encerrarPassos(lista: readonly PassoAgente[], motivo: string): PassoAgente[] {
  return lista.map((p) =>
    p.estado === "executando" ? { ...p, estado: "erro" as const, resultado: motivo, resultado_total: motivo.length } : p,
  );
}

/** Uma linha do dropdown: um passo com detalhe (tool) ou só um texto de etapa (sem detalhe). */
export type ItemEtapa =
  | { tipo: "passo"; id: string; passo: PassoAgente }
  | { tipo: "texto"; id: string; texto: string; estado: EstadoPasso };

/**
 * Monta as linhas do dropdown. Com passos de tool, só eles aparecem (os textos de etapa repetem o
 * mesmo). Sem passos (fluxo guiado e CLIs, que não têm tools), as etapas em texto viram linhas
 * simples, e a última gira enquanto a busca anda.
 */
export function montarEtapas(passos: readonly PassoAgente[], etapas: readonly string[], emAndamento: boolean): ItemEtapa[] {
  if (passos.length > 0) return passos.map((passo) => ({ tipo: "passo" as const, id: passo.id, passo }));
  const unicas = etapas.filter((e, i) => i === 0 || e !== etapas[i - 1]);
  return unicas.map((texto, i) => ({
    tipo: "texto" as const,
    id: `etapa-${i}`,
    texto,
    estado: emAndamento && i === unicas.length - 1 ? ("executando" as const) : ("ok" as const),
  }));
}

export interface ResumoEtapas {
  total: number;
  executando: number;
  erros: number;
  /** Quantos passos mandaram algo para fora do computador. */
  externos: number;
  duracaoMs: number;
  /** Há passos de tool, com argumentos e resultado para abrir. */
  detalhado: boolean;
}

export function resumirEtapas(itens: readonly ItemEtapa[]): ResumoEtapas {
  const r: ResumoEtapas = { total: itens.length, executando: 0, erros: 0, externos: 0, duracaoMs: 0, detalhado: false };
  for (const item of itens) {
    if (item.tipo === "texto") {
      if (item.estado === "executando") r.executando += 1;
      continue;
    }
    r.detalhado = true;
    if (item.passo.estado === "executando") r.executando += 1;
    if (item.passo.estado === "erro") r.erros += 1;
    if (item.passo.externo) r.externos += 1;
    r.duracaoMs += item.passo.duracao_ms ?? 0;
  }
  return r;
}

function plural(n: number, singular: string, pluralTexto: string): string {
  return `${n} ${n === 1 ? singular : pluralTexto}`;
}

/** Título do dropdown: "Usou 3 tools" (pronto), "2 etapas" (sem tools) ou o andamento. */
export function tituloGrupo(r: ResumoEtapas, emAndamento: boolean): string {
  if (emAndamento) return r.total === 0 ? "Começando a busca" : `Buscando · ${plural(r.total, "etapa", "etapas")}`;
  if (r.detalhado) return `Usou ${plural(r.total, "tool", "tools")}`;
  return plural(r.total, "etapa", "etapas");
}

/** Complemento do título: tempo, erros e envio para fora, em poucas palavras. */
export function detalheGrupo(r: ResumoEtapas): string {
  const partes: string[] = [];
  if (r.duracaoMs > 0) partes.push(formatarDuracao(r.duracaoMs));
  if (r.erros > 0) partes.push(r.erros === 1 ? "1 com erro" : `${r.erros} com erro`);
  if (r.externos > 0) partes.push("enviou para fora");
  return partes.join(" · ");
}

/** O dropdown fica aberto enquanto a busca roda, a menos que a pessoa tenha escolhido. */
export function grupoAberto(escolhaDaPessoa: boolean | null, emAndamento: boolean): boolean {
  return escolhaDaPessoa ?? emAndamento;
}

/** "420 ms", "4,2 s", "12 s", "1 min 5 s". */
export function formatarDuracao(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms) || ms < 0) return "";
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 10_000) return `${(ms / 1000).toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} s`;
  if (ms < 60_000) return `${Math.round(ms / 1000)} s`;
  const min = Math.floor(ms / 60_000);
  const seg = Math.round((ms % 60_000) / 1000);
  return seg === 0 ? `${min} min` : `${min} min ${seg} s`;
}

export type TipoTool = "cofre" | "indexadas" | "computador" | "atlassian" | "internet" | "ler" | "acao" | "interface" | "outra";

export function tipoDaTool(tool: string): TipoTool {
  switch (tool) {
    case "buscar_cofre":
    case "search":
      return "cofre";
    case "find":
      return "indexadas";
    case "get_section":
      return "ler";
    case "buscar_indexadas":
      return "indexadas";
    case "buscar_computador":
      return "computador";
    case "buscar_atlassian":
    case "buscar_sharepoint_teams":
      return "atlassian";
    case "buscar_internet":
      return "internet";
    case "ler":
      return "ler";
    case "propor_acao":
      return "acao";
    default:
      // AIE-72: as tools que mostram algo na tela do app.
      return ehToolDeInterface(tool) ? "interface" : "outra";
  }
}

const NOMES_TOOL: Record<TipoTool, readonly [string, string]> = {
  cofre: ["Buscando no cofre", "Buscou no cofre"],
  indexadas: ["Buscando nas pastas indexadas", "Buscou nas pastas indexadas"],
  computador: ["Buscando no computador", "Buscou no computador"],
  atlassian: ["Buscando no Atlassian", "Buscou no Atlassian"],
  internet: ["Buscando na internet", "Buscou na internet"],
  ler: ["Lendo", "Leu"],
  acao: ["Preparando uma proposta", "Preparou uma proposta"],
  interface: ["Mostrando na tela", "Mostrou na tela"],
  outra: ["Executando", "Executou"],
};

/** Nome de cada tool de interface (AIE-72), no gerúndio enquanto roda e no passado depois. */
const NOMES_INTERFACE: Record<string, readonly [string, string]> = {
  destacar_na_arvore: ["Destacando na árvore", "Destacou na árvore"],
  abrir_arquivo: ["Abrindo o arquivo", "Abriu o arquivo"],
  abrir_pasta: ["Abrindo a pasta", "Abriu a pasta"],
  abrir_kanban: ["Abrindo o Kanban", "Abriu o Kanban"],
  abrir_tela: ["Abrindo a tela", "Abriu a tela"],
  preencher_busca: ["Preenchendo a busca", "Preencheu a busca"],
  // Executável ou script vira proposta e não abre sozinho: o nome não diz que abriu.
  abrir_no_windows: ["Abrindo no Windows", "Abrir no Windows"],
};

/** Nome amigável do passo, no gerúndio enquanto roda e no passado depois ("Buscou no Atlassian"). */
export function rotuloPasso(passo: Pick<PassoAgente, "tool" | "estado">): string {
  // As tools do app aparecem pelo próprio nome (get_section lê, como `ler`).
  if (passo.tool === "search" || passo.tool === "find" || passo.tool === "tools_run") {
    return `${passo.estado === "executando" ? "Executando" : "Executou"} ${passo.tool}`;
  }
  if (passo.tool === "buscar_sharepoint_teams") {
    return `${passo.estado === "executando" ? "Buscando" : "Buscou"} no SharePoint e Teams`;
  }
  const especifico = NOMES_INTERFACE[passo.tool];
  if (especifico !== undefined) return passo.estado === "executando" ? especifico[0] : especifico[1];
  const tipo = tipoDaTool(passo.tool);
  const [andando, feito] = NOMES_TOOL[tipo];
  if (tipo === "outra") return `${passo.estado === "executando" ? andando : feito} ${passo.tool}`;
  return passo.estado === "executando" ? andando : feito;
}

/** Frase completa do passo para leitores de tela: "Buscou no Atlassian: AIE-61. Concluído em 1,2 s". */
export function descricaoDoPasso(passo: PassoAgente): string {
  const base = passo.resumo === "" ? rotuloPasso(passo) : `${rotuloPasso(passo)}: ${passo.resumo}`;
  const situacao = passo.estado === "executando" ? "Em andamento" : passo.estado === "erro" ? "Com erro" : "Concluído";
  const tempo = formatarDuracao(passo.duracao_ms);
  return `${base}. ${situacao}${tempo === "" ? "" : ` em ${tempo}`}.`;
}

/** O bloco "Consulta" de uma chamada de tool (AIE-88): o que a IA emitiu e o que o app executou. */
export interface ConsultaDaChamada {
  /** JSON bruto que a IA emitiu. */
  ia: string;
  /** O que o app executou depois de preencher os padrões; nulo se nada foi executado. */
  app: string | null;
}

/**
 * Monta a consulta de uma chamada. Conversas e logs antigos não têm o JSON da IA: ele é refeito
 * com o nome da tool e os argumentos (que valem o que a IA mandou). Texto vazio vira nulo.
 */
export function consultaDaChamada(dados: {
  tool: string;
  argumentos: string;
  consultaIa?: string | null;
  consultaApp?: string | null;
}): ConsultaDaChamada {
  const ia =
    dados.consultaIa !== undefined && dados.consultaIa !== null && dados.consultaIa.trim() !== ""
      ? dados.consultaIa
      : `{\n  "tool": ${JSON.stringify(dados.tool)},\n  "args": ${dados.argumentos.split("\n").join("\n  ")}\n}`;
  const app = dados.consultaApp !== undefined && dados.consultaApp !== null && dados.consultaApp.trim() !== "" ? dados.consultaApp : null;
  return { ia, app };
}

/** Texto do bloco "O que o app executou" quando ainda não há ou não houve execução. */
export function textoSemExecucao(executando: boolean): string {
  return executando ? "Aguardando a execução..." : "(o app não executou nada nesta chamada)";
}

function milhar(n: number): string {
  return n.toLocaleString("pt-BR");
}

/** Aviso de corte do resultado ("Mostrando 4.000 de 12.340 caracteres."), ou nulo se está inteiro. */
export function avisoDeCorte(passo: Pick<PassoAgente, "resultado" | "resultado_cortado" | "resultado_total">): string | null {
  if (!passo.resultado_cortado) return null;
  const mostrados = passo.resultado?.length ?? 0;
  return `Mostrando ${milhar(mostrados)} de ${milhar(passo.resultado_total)} caracteres.`;
}

/**
 * O passo pode ganhar o botão "Mostrar de novo" (AIE-72)? Só as tools de interface que deram certo
 * e abriram de verdade: a proposta de abrir um programa não abriu nada e só roda com aprovação.
 */
export function podeMostrarDeNovo(passo: Pick<PassoAgente, "tool" | "estado" | "consulta_app">): boolean {
  if (!ehToolDeInterface(passo.tool) || passo.estado !== "ok") return false;
  return !(passo.consulta_app ?? "").includes('"proposta"');
}

/** Argumentos do passo como objeto, para repetir a ação; texto inválido ou cortado vira nulo. */
export function argumentosDoPasso(passo: Pick<PassoAgente, "argumentos">): Record<string, unknown> | null {
  try {
    const valor: unknown = JSON.parse(passo.argumentos);
    return typeof valor === "object" && valor !== null && !Array.isArray(valor) ? (valor as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}
