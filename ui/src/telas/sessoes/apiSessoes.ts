// Cliente dos comandos da tela Logs de Sessão (src-tauri/src/sessoes.rs e, para a IA local,
// src-tauri/src/busca.rs).
import { invoke } from "@tauri-apps/api/core";
import { chamarComando } from "../../transporte/ipc";
import {
  infoDaLista,
  ORIGEM_IA_LOCAL,
  type DetalheIaLocal,
  type InfoListaIaLocal,
  type MetaLogIaLocal,
} from "./iaLocal";

/** Tipo de sessão derivada (filha de uma sessão principal). */
export type TipoFilhaSessao = "subagente" | "fork" | "lateral";

/** Resumo de uma sessão na lista lateral. */
export interface ResumoSessao {
  /** "claude", "antigravity", "grok" (Grok Build) ou "ia-local". */
  agente: string;
  id: string;
  titulo: string;
  cwd: string | null;
  mtime_ms: number;
  tamanho: number;
  oculta: boolean;
  /** Id da sessão principal quando esta sessão é filha. */
  pai_id?: string | null;
  /** Classificação da sessão filha ("subagente", "fork" ou "lateral"). */
  tipo_filha?: TipoFilhaSessao | string | null;
  /** Só nos logs da IA local: o que a lista mostra no selo. */
  ia_local?: InfoListaIaLocal;
}

/** Imagem embutida em um evento da linha do tempo. */
export interface ImagemSessao {
  nome: string;
  mime: string;
  dados_base64: string;
}

/** Um evento da linha do tempo de uma sessão. */
export interface EventoSessao {
  /** "usuario", "assistente", "arquivo" ou "comando". */
  tipo: string;
  /** Momento do turno, em RFC 3339. */
  momento: string;
  texto: string;
  imagens?: ImagemSessao[];
}

/** Sessão aberta: resumo e linha do tempo. */
export interface DetalheSessao {
  resumo: ResumoSessao;
  eventos: EventoSessao[];
  turnos: number;
  cortada: boolean;
}

/** Conteúdo bruto de uma sessão (JSONL ou dump do banco .db do Antigravity). */
export interface BrutoSessao {
  /** "jsonl" ou "db". */
  formato: string;
  caminho: string;
  conteudo: string;
  tamanho: number;
  truncado: boolean;
}

/** Dados do painel "Resumo da execução" que a leitura da sessão não traz. */
export interface ExtraResumoSessao {
  /** Modelo que o log registra, quando o formato guarda isso. */
  modelo: string | null;
  tamanho: number;
  caminho: string;
}

/** Lista as sessões dos últimos 30 dias. */
export function sessoesListar(limite?: number): Promise<ResumoSessao[]> {
  return invoke<ResumoSessao[]>("sessoes_listar", { limite: limite ?? null });
}

/** Resumo de um log da IA local no formato da lista de sessões. */
export function resumoDoLogIaLocal(meta: MetaLogIaLocal): ResumoSessao {
  return {
    agente: ORIGEM_IA_LOCAL,
    id: meta.id,
    titulo: meta.titulo === "" ? "Conversa da IA local" : meta.titulo,
    cwd: null,
    mtime_ms: meta.atualizado_ms,
    tamanho: meta.tamanho_jsonl,
    oculta: false,
    ia_local: infoDaLista(meta),
  };
}

/** Logs da IA local, do mais recente ao mais antigo. */
export function iaLocalLogsListar(): Promise<MetaLogIaLocal[]> {
  return chamarComando<MetaLogIaLocal[]>("modulo_ui_comando", {
    id: "busca-ia-local",
    comando: "ia_local_logs_listar",
    argumentos: {},
  });
}

/** Lê um log da IA local por inteiro (resumo e linhas do JSONL). */
export function iaLocalLogLer(id: string): Promise<DetalheIaLocal> {
  return chamarComando<DetalheIaLocal>("modulo_ui_comando", {
    id: "busca-ia-local",
    comando: "ia_local_log_ler",
    argumentos: { id },
  });
}

/** Apaga um log da IA local (único jeito de ele sair do disco). */
export function iaLocalLogApagar(id: string): Promise<void> {
  return chamarComando<void>("modulo_ui_comando", {
    id: "busca-ia-local",
    comando: "ia_local_log_apagar",
    argumentos: { id },
  });
}

/** Lê uma sessão por inteiro. */
export function sessaoLer(agente: string, id: string): Promise<DetalheSessao> {
  return invoke<DetalheSessao>("sessao_ler", { agente, id });
}

/** Lê o conteúdo bruto (JSONL ou dump do .db) da sessão. */
export function sessaoBruto(agente: string, id: string): Promise<BrutoSessao> {
  if (agente === ORIGEM_IA_LOCAL) {
    return chamarComando<BrutoSessao>("modulo_ui_comando", {
      id: "busca-ia-local",
      comando: "ia_local_log_bruto",
      argumentos: { id },
    });
  }
  return invoke<BrutoSessao>("sessao_bruto", { agente, id });
}

/** Caminho da nota de log da sessão, se o índice do cofre achar uma. */
export function sessaoNotaLog(id: string): Promise<string | null> {
  return invoke<string | null>("sessao_nota_log", { id });
}

/** Caminho absoluto do arquivo de log da sessão (JSONL ou .db), sem ler o conteúdo. */
export function sessaoCaminho(agente: string, id: string): Promise<string> {
  if (agente === ORIGEM_IA_LOCAL) return invoke<string>("ia_local_log_caminho", { id });
  return invoke<string>("sessao_caminho", { agente, id });
}

/** Modelo, tamanho e caminho do log de uma sessão do Claude Code ou do Antigravity. */
export function sessaoResumoExtra(agente: string, id: string): Promise<ExtraResumoSessao> {
  return invoke<ExtraResumoSessao>("sessao_resumo_extra", { agente, id });
}

/** Abre o Explorer com o arquivo de log da sessão selecionado. */
export function sessaoAbrirPasta(agente: string, id: string): Promise<void> {
  return invoke<void>("sessao_abrir_pasta", { agente, id });
}
