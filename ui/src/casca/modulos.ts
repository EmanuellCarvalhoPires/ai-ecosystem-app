import type { LucideIcon } from "lucide-react";
import {
  Activity,
  Bell,
  Brain,
  Bug,
  Gauge,
  GitBranch,
  LayoutTemplate,
  Network,
  Palette,
  ScrollText,
  Settings,
  ShieldCheck,
  StickyNote,
} from "lucide-react";

/** Identificadores dos módulos que podem aparecer na casca. */
export type IdModulo = "status" | "grafo" | "git" | "inspector" | "segredos" | "templates" | "sessoes" | "stickynotes" | "aprendizado" | "relatorio" | "aprovacoes" | "configuracoes" | "aparencia";

/** Definição de um módulo: rótulo, ícone, posição na barra e comportamento na casca. */
export interface DefinicaoModulo {
  id: IdModulo;
  rotulo: string;
  icone: LucideIcon;
  naBarra: boolean;
  posicao: "topo" | "base";
  /** Id do pacote opcional que controla a visibilidade deste módulo; ausente = sempre visível. */
  pacoteOpcional?: string;
  /** Substitui o painel esquerdo pelas próprias seções ou lista em vez das visões de notas. */
  temPainelProprio: boolean;
  /** Exibe o painel direito da casca quando este módulo está ativo. */
  temPainelDireito: boolean;
  /** Rótulo customizado para o comando de abertura na paleta (padrão: `Abrir ${rotulo}`). */
  rotuloComando?: string;
}

/** Registro de todos os módulos da casca. */
export const MODULOS: readonly DefinicaoModulo[] = [
  { id: "status", rotulo: "Status", icone: Gauge, naBarra: true, posicao: "topo", temPainelProprio: false, temPainelDireito: false },
  {
    id: "grafo",
    rotulo: "Grafo",
    icone: Network,
    naBarra: true,
    posicao: "topo",
    pacoteOpcional: "grafo-codigo",
    temPainelProprio: false,
    temPainelDireito: false,
    rotuloComando: "Abrir o grafo",
  },
  { id: "git", rotulo: "Git", icone: GitBranch, naBarra: true, posicao: "topo", temPainelProprio: true, temPainelDireito: false },
  { id: "inspector", rotulo: "Inspector", icone: Activity, naBarra: true, posicao: "topo", temPainelProprio: false, temPainelDireito: false },
  { id: "segredos", rotulo: "Environment Keys", icone: ShieldCheck, naBarra: true, posicao: "topo", temPainelProprio: true, temPainelDireito: false },
  {
    id: "templates",
    rotulo: "Templates",
    icone: LayoutTemplate,
    naBarra: true,
    posicao: "topo",
    pacoteOpcional: "moldes",
    temPainelProprio: true,
    temPainelDireito: false,
  },
  { id: "sessoes", rotulo: "Logs de Sessão", icone: ScrollText, naBarra: true, posicao: "topo", temPainelProprio: true, temPainelDireito: true },
  {
    id: "stickynotes",
    rotulo: "Sticky Notes e Foco",
    icone: StickyNote,
    naBarra: true,
    posicao: "topo",
    pacoteOpcional: "sticky-foco-ditado",
    temPainelProprio: true,
    temPainelDireito: false,
  },
  // AIE-250: a Memória curada, o Registro de mutações e o Revisor do módulo Aprendizado.
  { id: "aprendizado", rotulo: "Aprendizado", icone: Brain, naBarra: true, posicao: "topo", temPainelProprio: false, temPainelDireito: false },
  // AIE-64: o botão de reportar bug fica logo acima do sino.
  { id: "relatorio", rotulo: "Reportar bug", icone: Bug, naBarra: true, posicao: "base", temPainelProprio: true, temPainelDireito: false },
  { id: "aprovacoes", rotulo: "Aprovações", icone: Bell, naBarra: true, posicao: "base", temPainelProprio: false, temPainelDireito: false },
  { id: "configuracoes", rotulo: "Configurações", icone: Settings, naBarra: true, posicao: "base", temPainelProprio: true, temPainelDireito: false },
  { id: "aparencia", rotulo: "Aparência", icone: Palette, naBarra: false, posicao: "base", temPainelProprio: true, temPainelDireito: false },
];

export const IDS_MODULOS: readonly IdModulo[] = MODULOS.map((m) => m.id);

/** Indica se o valor é o id de um módulo conhecido. */
export function ehIdModulo(valor: unknown): valor is IdModulo {
  return typeof valor === "string" && (IDS_MODULOS as readonly string[]).includes(valor);
}

/** Módulos que substituem o painel esquerdo pelas suas próprias seções ou lista. */
export const MODULOS_COM_PAINEL_PROPRIO: readonly IdModulo[] = MODULOS.filter((m) => m.temPainelProprio).map((m) => m.id);

/** Indica se o painel esquerdo está ocupado por um módulo próprio em vez das visões de notas. */
export function usaPainelDoModulo(ativo: IdModulo | null): boolean {
  return ativo !== null && ehIdModulo(ativo) && definicaoDoModulo(ativo).temPainelProprio;
}

/** Indica se o módulo ativo usa o painel direito da casca. */
export function usaPainelDireitoDoModulo(ativo: IdModulo | null): boolean {
  return ativo !== null && ehIdModulo(ativo) && definicaoDoModulo(ativo).temPainelDireito;
}

/** Metadados do comando de abertura do módulo na paleta. */
export function comandoDoModulo(modulo: DefinicaoModulo): { id: string; rotulo: string } {
  return {
    id: `abrir-${modulo.id}`,
    rotulo: modulo.rotuloComando ?? `Abrir ${modulo.rotulo}`,
  };
}

/** Devolve a definição do módulo (sempre existe). */
export function definicaoDoModulo(id: IdModulo): DefinicaoModulo {
  return MODULOS.find((m) => m.id === id) as DefinicaoModulo;
}

/** Aba de nota: "nota:" seguido do caminho relativo ao cofre, com "/". */
export type IdNota = `nota:${string}`;

/** Aba de quadro Kanban: "quadro:" seguido do caminho relativo ao cofre, com "/". */
export type IdQuadro = `quadro:${string}`;

/** Aba de arquivo que não é nota: "arquivo:" seguido do caminho relativo ao cofre, com "/". */
export type IdArquivo = `arquivo:${string}`;

/** Qualquer aba da casca: tela de um módulo, nota do editor, quadro Kanban ou outro arquivo do cofre. */
export type IdAba = IdModulo | IdNota | IdQuadro | IdArquivo;

const PREFIXO_NOTA = "nota:";
const PREFIXO_QUADRO = "quadro:";
const PREFIXO_ARQUIVO = "arquivo:";
const TAMANHO_MAXIMO_CAMINHO = 400;

/** Indica se o texto tem algum caractere de controle. */
function temCaractereDeControle(texto: string): boolean {
  for (let i = 0; i < texto.length; i++) {
    const codigo = texto.charCodeAt(i);
    if (codigo < 0x20 || codigo === 0x7f) return true;
  }
  return false;
}

/**
 * Indica se o caminho é um caminho relativo de nota aceitável: 1 a 400
 * caracteres, sem caracteres de controle nem "\", sem "/" inicial nem letra
 * de unidade, sem segmentos vazios ou "..", terminando em ".md".
 */
export function caminhoDeNotaValido(caminho: string): boolean {
  return caminhoDeArquivoValido(caminho) && caminho.toLowerCase().endsWith(".md");
}

/**
 * Indica se o caminho é um caminho relativo de arquivo aceitável: as mesmas
 * regras de caminhoDeNotaValido, sem exigir a extensão ".md".
 */
export function caminhoDeArquivoValido(caminho: string): boolean {
  if (caminho.length < 1 || caminho.length > TAMANHO_MAXIMO_CAMINHO) return false;
  if (temCaractereDeControle(caminho)) return false;
  if (caminho.includes("\\")) return false;
  if (caminho.startsWith("/")) return false;
  if (/^[A-Za-z]:/.test(caminho)) return false;
  return !caminho.split("/").some((segmento) => segmento === "" || segmento === "..");
}

/** Indica se o valor é o id de uma aba de nota com caminho válido. */
export function ehIdNota(valor: unknown): valor is IdNota {
  return (
    typeof valor === "string" &&
    valor.startsWith(PREFIXO_NOTA) &&
    caminhoDeNotaValido(valor.slice(PREFIXO_NOTA.length))
  );
}

/** Id da aba de uma nota. */
export function idDaNota(caminho: string): IdNota {
  return `${PREFIXO_NOTA}${caminho}`;
}

/** Caminho da nota de uma aba de nota. */
export function caminhoDaNota(id: IdNota): string {
  return id.slice(PREFIXO_NOTA.length);
}

/** Indica se o valor é o id de uma aba de quadro Kanban com caminho válido. */
export function ehIdQuadro(valor: unknown): valor is IdQuadro {
  return (
    typeof valor === "string" &&
    valor.startsWith(PREFIXO_QUADRO) &&
    caminhoDeNotaValido(valor.slice(PREFIXO_QUADRO.length))
  );
}

/** Id da aba de um quadro Kanban. */
export function idDoQuadro(caminho: string): IdQuadro {
  return `${PREFIXO_QUADRO}${caminho}`;
}

/** Caminho do arquivo de uma aba de quadro Kanban. */
export function caminhoDoQuadro(id: IdQuadro): string {
  return id.slice(PREFIXO_QUADRO.length);
}

/**
 * Indica se o valor é o id de uma aba de arquivo: caminho válido que não
 * termina em ".md" (as notas usam a aba de nota).
 */
export function ehIdArquivo(valor: unknown): valor is IdArquivo {
  if (typeof valor !== "string" || !valor.startsWith(PREFIXO_ARQUIVO)) return false;
  const caminho = valor.slice(PREFIXO_ARQUIVO.length);
  return caminhoDeArquivoValido(caminho) && !caminho.toLowerCase().endsWith(".md");
}

/** Id da aba de um arquivo que não é nota. */
export function idDoArquivo(caminho: string): IdArquivo {
  return `${PREFIXO_ARQUIVO}${caminho}`;
}

/** Caminho do arquivo de uma aba de arquivo. */
export function caminhoDoArquivo(id: IdArquivo): string {
  return id.slice(PREFIXO_ARQUIVO.length);
}

/** Nome do arquivo: último segmento do caminho, com a extensão. */
export function nomeDoArquivo(caminho: string): string {
  const partes = caminho.split("/");
  return partes[partes.length - 1] ?? caminho;
}

/** Caminho do arquivo de uma aba de nota, quadro ou de arquivo; módulo devolve null. */
export function caminhoDaAba(id: IdAba): string | null {
  if (ehIdNota(id)) return caminhoDaNota(id);
  if (ehIdQuadro(id)) return caminhoDoQuadro(id);
  if (ehIdArquivo(id)) return caminhoDoArquivo(id);
  return null;
}

/** Indica se o valor é o id de uma aba conhecida (módulo, nota, quadro ou arquivo). */
export function ehIdAba(valor: unknown): valor is IdAba {
  return ehIdModulo(valor) || ehIdNota(valor) || ehIdQuadro(valor) || ehIdArquivo(valor);
}

/** Nome da nota: último segmento do caminho, sem a extensão ".md". */
export function nomeDaNota(caminho: string): string {
  const partes = caminho.split("/");
  const ultimo = partes[partes.length - 1] ?? caminho;
  return ultimo.toLowerCase().endsWith(".md") ? ultimo.slice(0, -3) : ultimo;
}

/** Rótulo de uma aba: o do módulo, o nome da nota/quadro ou o nome do arquivo com a extensão. */
export function rotuloDaAba(id: IdAba): string {
  if (ehIdModulo(id)) return definicaoDoModulo(id).rotulo;
  if (ehIdQuadro(id)) return nomeDaNota(caminhoDoQuadro(id));
  if (ehIdArquivo(id)) return nomeDoArquivo(caminhoDoArquivo(id));
  return nomeDaNota(caminhoDaNota(id));
}

/** Seção do painel de Configurações. */
export interface SecaoConfiguracao {
  id: string;
  rotulo: string;
}

export const SECOES_CONFIGURACAO: readonly SecaoConfiguracao[] = [
  { id: "cfg-agentes", rotulo: "Agentes e tools" },
  { id: "cfg-busca", rotulo: "Busca com IA" },
  { id: "cfg-animacoes", rotulo: "Animações" },
  { id: "cfg-logs", rotulo: "Logs" },
  { id: "cfg-scripts", rotulo: "Scripts" },
  { id: "cfg-kanban", rotulo: "Kanban" },
  { id: "cfg-moldes", rotulo: "Moldes" },
  { id: "cfg-sticky", rotulo: "Sticky Notes e Foco" },
  { id: "cfg-indice", rotulo: "Índice do cofre" },
  { id: "cfg-caminhos-cofre", rotulo: "Caminhos do cofre" },
  { id: "cfg-pastas-indexadas", rotulo: "Pastas indexadas" },
  { id: "cfg-pastas-projeto", rotulo: "Pastas de projeto" },
  { id: "cfg-politicas", rotulo: "Políticas" },
  { id: "cfg-seguranca", rotulo: "Segurança e senha" },
  { id: "cfg-atalhos", rotulo: "Atalhos" },
  { id: "cfg-ditado", rotulo: "Ditado por voz" },
  { id: "cfg-documentacao", rotulo: "Documentação" },
  { id: "cfg-catalogo-modulos", rotulo: "Catálogo de módulos" },
  { id: "cfg-atualizacao", rotulo: "Atualização" },
  { id: "cfg-relatorio", rotulo: "Relatório de uso" },
];

/** Seções do painel de Segredos. */
export const SECOES_SEGREDOS: readonly SecaoConfiguracao[] = [
  { id: "seg-estado", rotulo: "Estado" },
  { id: "seg-segredos", rotulo: "Segredos" },
  { id: "seg-valores", rotulo: "Values" },
  { id: "seg-agrupamentos", rotulo: "Agrupamentos" },
  { id: "seg-gerar-documento", rotulo: "Gerar documento" },
  { id: "seg-importar", rotulo: "Importar" },
  { id: "seg-instancias", rotulo: "Instâncias" },
  { id: "seg-tools", rotulo: "Tools de API" },
  { id: "seg-requests", rotulo: "Requests" },
];
