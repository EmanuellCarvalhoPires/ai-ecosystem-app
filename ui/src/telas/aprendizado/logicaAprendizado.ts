// Lógica pura da tela Aprendizado (AIE-250): uso do orçamento com o rascunho em edição, filtros
// do Registro de mutações e a linha do tempo dos aprendizados. AIE-252: filtros e rótulos das
// Skills aprendidas e a fila de contas do Revisor.
import type { ContaCli, EntradaMutacao, ItemFilaRevisor, StatusSkill } from "../../api";

/** Tipos de alvo do Registro que são Skills aprendidas (arquivo, pacote inteiro ou telemetria). */
const TIPOS_SKILL = new Set(["skill", "skill_pacote", "skill_telemetria"]);

/** Verdadeiro se a entrada do Registro é de uma Skill aprendida. */
export function ehAlvoSkill(tipoAlvo: string): boolean {
  return TIPOS_SKILL.has(tipoAlvo);
}

/** Separador das entradas da Memória curada (`\n§\n`), que conta no orçamento. */
export const TAMANHO_SEPARADOR = 3;

/** Faixa da barra de uso: normal, perto do limite (80% ou mais) ou acima do orçamento. */
export type FaixaUso = "normal" | "alerta" | "estouro";

export interface UsoAoVivo {
  caracteres: number;
  orcamento: number;
  percentual: number;
  faixa: FaixaUso;
}

function contar(texto: string): number {
  return Array.from(texto.replace(/\r\n/g, "\n").trim()).length;
}

/** Faixa do percentual de uso. */
export function faixaDoUso(caracteres: number, orcamento: number): FaixaUso {
  if (orcamento <= 0) return "normal";
  if (caracteres > orcamento) return "estouro";
  if (caracteres * 100 >= orcamento * 80) return "alerta";
  return "normal";
}

/**
 * Uso do orçamento em tempo real: parte do uso gravado e soma a diferença do rascunho. `original`
 * é o texto da entrada em edição (ou `null` numa entrada nova); `entradasGravadas` decide se a
 * entrada nova paga um separador.
 */
export function usoAoVivo(
  caracteresGravados: number,
  orcamento: number,
  entradasGravadas: number,
  original: string | null,
  rascunho: string,
): UsoAoVivo {
  let caracteres = caracteresGravados;
  const novo = contar(rascunho);
  if (original === null) {
    if (novo > 0) caracteres += novo + (entradasGravadas > 0 ? TAMANHO_SEPARADOR : 0);
  } else {
    caracteres += novo - contar(original);
  }
  caracteres = Math.max(0, caracteres);
  const percentual = orcamento > 0 ? Math.floor((caracteres * 100) / orcamento) : 0;
  return { caracteres, orcamento, percentual, faixa: faixaDoUso(caracteres, orcamento) };
}

/** Filtro do Registro de mutações. */
export interface FiltroMutacoes {
  tipo: "todos" | "memoria" | "skill";
  origem: string;
  texto: string;
  ocultarDesfazer: boolean;
}

export const FILTRO_INICIAL: FiltroMutacoes = { tipo: "todos", origem: "", texto: "", ocultarDesfazer: false };

/** Ids das entradas que já foram desfeitas (apontadas por uma entrada `rollback`). */
export function idsDesfeitos(lista: readonly EntradaMutacao[]): Set<string> {
  const ids = new Set<string>();
  for (const e of lista) if (e.desfaz) ids.add(e.desfaz);
  return ids;
}

/** Origens distintas, em ordem alfabética, para o seletor do filtro. */
export function origensDistintas(lista: readonly EntradaMutacao[]): string[] {
  return Array.from(new Set(lista.map((e) => e.origem))).sort((a, b) => a.localeCompare(b, "pt-BR"));
}

/** Aplica o filtro (tipo, origem, texto no resumo/alvo e ocultar as entradas de desfazer). */
export function filtrarMutacoes(lista: readonly EntradaMutacao[], filtro: FiltroMutacoes): EntradaMutacao[] {
  const termo = filtro.texto.trim().toLocaleLowerCase("pt-BR");
  return lista.filter((e) => {
    if (filtro.tipo === "skill" && !ehAlvoSkill(e.tipo_alvo)) return false;
    if (filtro.tipo === "memoria" && e.tipo_alvo !== "memoria") return false;
    if (filtro.origem && e.origem !== filtro.origem) return false;
    if (filtro.ocultarDesfazer && e.acao === "rollback") return false;
    if (termo) {
      const alvo = `${e.resumo} ${e.alvo} ${e.acao}`.toLocaleLowerCase("pt-BR");
      if (!alvo.includes(termo)) return false;
    }
    return true;
  });
}

/** Um marco da linha do tempo dos aprendizados. */
export interface MarcoJornada {
  id: string;
  momento: string;
  tipo: "memoria" | "skill" | "outro";
  titulo: string;
  origem: string;
  desfeito: boolean;
}

/** Um dia da linha do tempo, do mais novo para o mais antigo. */
export interface DiaJornada {
  dia: string;
  marcos: MarcoJornada[];
}

/** Dia (AAAA-MM-DD, no fuso local) de um momento RFC 3339. */
export function diaLocal(momento: string): string {
  const data = new Date(momento);
  if (Number.isNaN(data.getTime())) return momento.slice(0, 10);
  const mes = String(data.getMonth() + 1).padStart(2, "0");
  const dia = String(data.getDate()).padStart(2, "0");
  return `${data.getFullYear()}-${mes}-${dia}`;
}

/** Nome curto do alvo: a skill ou o arquivo da memória. */
function tituloDoMarco(e: EntradaMutacao): string {
  if (ehAlvoSkill(e.tipo_alvo)) {
    const partes = e.alvo.split("/").filter(Boolean);
    const indice = partes.findIndex((p) => p === "Skills Aprendidas" || p === "skills");
    const depois = indice >= 0 ? partes[indice + 1] : undefined;
    const nome =
      depois === ".archive" ? partes[indice + 2] : (depois ?? (e.tipo_alvo === "skill" ? partes[partes.length - 2] : partes[partes.length - 1]));
    return `Skill ${nome ?? e.alvo}: ${e.acao}`;
  }
  return e.resumo;
}

/**
 * Linha do tempo dos aprendizados: as mutações de memória e skill (sem as entradas de desfazer),
 * agrupadas por dia, mais novas primeiro, com as já desfeitas marcadas.
 */
export function montarJornada(lista: readonly EntradaMutacao[], limite = 200): DiaJornada[] {
  const desfeitos = idsDesfeitos(lista);
  const marcos = lista
    .filter((e) => e.acao !== "rollback")
    .slice()
    .sort((a, b) => b.momento.localeCompare(a.momento))
    .slice(0, limite)
    .map<MarcoJornada>((e) => ({
      id: e.id,
      momento: e.momento,
      tipo: e.tipo_alvo === "memoria" ? "memoria" : ehAlvoSkill(e.tipo_alvo) ? "skill" : "outro",
      titulo: tituloDoMarco(e),
      origem: e.origem,
      desfeito: desfeitos.has(e.id),
    }));
  const dias: DiaJornada[] = [];
  for (const marco of marcos) {
    const dia = diaLocal(marco.momento);
    const ultimo = dias[dias.length - 1];
    if (ultimo && ultimo.dia === dia) ultimo.marcos.push(marco);
    else dias.push({ dia, marcos: [marco] });
  }
  return dias;
}

/** Rótulo da origem de uma mutação. */
export function rotuloOrigem(origem: string): string {
  switch (origem) {
    case "usuario":
      return "Você";
    case "revisor":
      return "Revisor em segundo plano";
    case "curador":
      return "Curador";
    case "migracao":
      return "Migração do Sobre mim";
    default:
      return origem;
  }
}

/** Data e hora curtas em português. */
export function formatarMomento(momento: string): string {
  const data = new Date(momento);
  if (Number.isNaN(data.getTime())) return momento;
  return data.toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
}

// ---------------------------------------------------------------------------------------------
// AIE-252: aba Skills & Curador
// ---------------------------------------------------------------------------------------------

/** Filtro da tabela de Skills aprendidas. */
export interface FiltroSkills {
  escopo: "todos" | "global" | "repo";
  proveniencia: "todas" | "agent" | "learn" | "manual";
  estado: "todos" | "ativa" | "obsoleta" | "arquivada";
  texto: string;
}

export const FILTRO_SKILLS_INICIAL: FiltroSkills = { escopo: "todos", proveniencia: "todas", estado: "todos", texto: "" };

/** Estado canônico (aceita os valores antigos em inglês). */
export function estadoSkill(s: StatusSkill): "ativa" | "obsoleta" | "arquivada" {
  if (s.archived) return "arquivada";
  switch (s.telemetry.state) {
    case "obsoleta":
    case "stale":
      return "obsoleta";
    case "arquivada":
    case "archived":
      return "arquivada";
    default:
      return "ativa";
  }
}

/** Proveniência (`agent`, `learn` ou `manual`). */
export function provenienciaSkill(s: StatusSkill): "agent" | "learn" | "manual" {
  const p = s.provenance ?? s.telemetry.provenance ?? (s.manual ? "manual" : "agent");
  return p === "learn" || p === "manual" ? p : "agent";
}

export function rotuloProveniencia(p: string): string {
  switch (p) {
    case "agent":
      return "Agente";
    case "learn":
      return "/learn";
    case "manual":
      return "Manual";
    default:
      return p;
  }
}

export function rotuloEstado(e: string): string {
  switch (e) {
    case "obsoleta":
      return "Obsoleta";
    case "arquivada":
      return "Arquivada";
    default:
      return "Ativa";
  }
}

/** Chave estável de uma linha da tabela (a mesma skill pode estar ativa, arquivada e manual). */
export function chaveSkill(s: StatusSkill): string {
  return [s.scope, s.repo ?? "", s.archived ? "arquivo" : s.manual ? `manual:${s.origin_agent ?? ""}` : "ativa", s.folder ?? s.name].join("|");
}

/** Aplica o filtro e ordena: ativas, obsoletas, manuais e arquivadas; por nome em cada grupo. */
export function filtrarSkills(lista: readonly StatusSkill[], filtro: FiltroSkills): StatusSkill[] {
  const termo = filtro.texto.trim().toLocaleLowerCase("pt-BR");
  const ordem = (s: StatusSkill) => (s.manual ? 2 : estadoSkill(s) === "ativa" ? 0 : estadoSkill(s) === "obsoleta" ? 1 : 3);
  return lista
    .filter((s) => {
      if (filtro.escopo !== "todos" && s.scope !== filtro.escopo) return false;
      if (filtro.proveniencia !== "todas" && provenienciaSkill(s) !== filtro.proveniencia) return false;
      if (filtro.estado !== "todos" && (s.manual || estadoSkill(s) !== filtro.estado)) return false;
      if (termo) {
        const texto = `${s.name} ${s.description ?? ""} ${s.repo ?? ""}`.toLocaleLowerCase("pt-BR");
        if (!texto.includes(termo)) return false;
      }
      return true;
    })
    .sort((a, b) => ordem(a) - ordem(b) || a.name.localeCompare(b.name, "pt-BR"));
}

/** Contagem por estado para o resumo da aba. */
export function contarSkills(lista: readonly StatusSkill[]): { ativas: number; obsoletas: number; arquivadas: number; manuais: number } {
  const r = { ativas: 0, obsoletas: 0, arquivadas: 0, manuais: 0 };
  for (const s of lista) {
    if (s.manual) r.manuais += 1;
    else if (estadoSkill(s) === "obsoleta") r.obsoletas += 1;
    else if (estadoSkill(s) === "arquivada") r.arquivadas += 1;
    else r.ativas += 1;
  }
  return r;
}

// ---------------------------------------------------------------------------------------------
// AIE-252: aba Worker & Contas
// ---------------------------------------------------------------------------------------------

/** Move a conta `indice` uma posição (`-1` sobe, `+1` desce); fora dos limites devolve igual. */
export function moverConta(contas: readonly ContaCli[], indice: number, delta: -1 | 1): ContaCli[] {
  const alvo = indice + delta;
  if (indice < 0 || indice >= contas.length || alvo < 0 || alvo >= contas.length) return contas.slice();
  const nova = contas.slice();
  const [item] = nova.splice(indice, 1);
  nova.splice(alvo, 0, item);
  return nova;
}

/** Conta nova com id único na fila. */
export function novaConta(cli: ContaCli["cli"], existentes: readonly ContaCli[]): ContaCli {
  const base = cli === "claude" ? "claude" : "antigravity";
  const ids = new Set(existentes.map((c) => c.id));
  let n = existentes.filter((c) => c.cli === cli).length + 1;
  while (ids.has(`${base}-${n}`)) n += 1;
  return {
    id: `${base}-${n}`,
    cli,
    rotulo: cli === "claude" ? `Claude Code ${n}` : `Antigravity ${n}`,
    apelido: null,
    perfil: null,
    ativa: true,
  };
}

/** Rótulo do resultado de uma tentativa ou teste de conta. */
export function rotuloResultadoConta(resultado: string): string {
  switch (resultado) {
    case "ok":
      return "Conta respondeu";
    case "cota":
      return "Limite de uso da conta";
    case "indisponivel":
      return "CLI ou segredo indisponível";
    case "invalida":
      return "Conta inválida";
    default:
      return "Falhou";
  }
}

/** Resumo do item da fila do spool. */
export function resumoItemFila(item: ItemFilaRevisor): string {
  const partes = [`${item.turnos} turno(s)`, `${item.ferramentas} ferramenta(s)`];
  if (item.fim_sessao) partes.push("sessão encerrada");
  if (item.manual) partes.push("pedido manual");
  return partes.join(" · ");
}
