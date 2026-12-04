// Comandos do relatório de uso (AIE-64). Nada aqui envia dados pela rede: o backend grava na
// pasta de dados do app e só exporta o zip para onde a pessoa escolher.
import { invoke } from "@tauri-apps/api/core";

export interface PeriodoDesligado {
  de: string;
  ate: string | null;
}

export interface ConfigRelatorio {
  coleta_ligada: boolean;
  aviso_visto: boolean;
  nome_pessoa: string;
  coleta_desde: string | null;
  periodos_desligada: PeriodoDesligado[];
  ultima_coleta: string | null;
}

export interface EstadoRelatorio {
  config: ConfigRelatorio;
  /** Nome de usuário do Windows, para preencher o nome no aviso. */
  usuario_sistema: string;
  /** Pasta em que o relatório fica guardado. */
  pasta: string;
  pedidos: number;
  bugs: number;
}

export interface ArquivoBug {
  nome: string;
  tipo: "print" | "anexo";
  tamanho: number;
}

export interface Bug {
  id: string;
  titulo: string;
  texto: string;
  criado_em: string;
  versao_app: string;
  arquivos: ArquivoBug[];
}

export interface ResultadoExportacao {
  caminho: string;
  bytes: number;
  pedidos: number;
  bugs: number;
  dias_com_uso: number;
}

/** Tipos de evento de uso da interface aceitos pelo backend. */
export type TipoEvento = "app" | "modulo" | "aba" | "tempo_ativo";

export function relatorioEstado(): Promise<EstadoRelatorio> {
  return invoke<EstadoRelatorio>("relatorio_estado");
}

export function relatorioDefinir(mudanca: {
  coletaLigada?: boolean;
  nomePessoa?: string;
  avisoVisto?: boolean;
}): Promise<EstadoRelatorio> {
  return invoke<EstadoRelatorio>("relatorio_definir", {
    coletaLigada: mudanca.coletaLigada ?? null,
    nomePessoa: mudanca.nomePessoa ?? null,
    avisoVisto: mudanca.avisoVisto ?? null,
  });
}

/** Conta um evento de uso. Falha aqui nunca atrapalha a interface. */
export function relatorioRegistrarEvento(tipo: TipoEvento, chave: string, quantidade = 1): void {
  void invoke<void>("relatorio_registrar_evento", { tipo, chave, quantidade }).catch(() => undefined);
}

/** Envia o pacote binário do bug (veja `montarPacote`). */
export function relatorioBugEnviar(pacote: Uint8Array): Promise<Bug> {
  return invoke<Bug>("relatorio_bug_enviar", pacote);
}

export function relatorioBugsListar(): Promise<Bug[]> {
  return invoke<Bug[]>("relatorio_bugs_listar");
}

export function relatorioBugArquivo(id: string, nome: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("relatorio_bug_arquivo", { id, nome });
}

/** Pergunta onde salvar e grava o zip; `null` quando a pessoa cancela. */
export function relatorioExportar(incluirConversas: boolean): Promise<ResultadoExportacao | null> {
  return invoke<ResultadoExportacao | null>("relatorio_exportar", { incluirConversas });
}
