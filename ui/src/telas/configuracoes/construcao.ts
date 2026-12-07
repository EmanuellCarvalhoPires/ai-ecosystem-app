// Gerar o instalador de dentro do app (AIE-76): chamadas ao backend e as regras do que a tela mostra.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

export type SituacaoBuild = "rodando" | "concluido" | "erro" | "cancelado" | "interrompido";

export interface RegistroConstrucao {
  situacao: SituacaoBuild;
  repositorio: string;
  iniciado_em: string;
  terminado_em: string | null;
  mensagem: string | null;
  ultimas_linhas: string[];
  instalador: string | null;
  versao: string | null;
}

export interface EstadoConstrucao {
  comando: string;
  repositorio: string | null;
  repositorio_valido: boolean;
  motivo_invalido: string | null;
  sugestao: string | null;
  rodando: boolean;
  registro: RegistroConstrucao | null;
  linhas: string[];
  linhas_total: number;
}

export interface LoteLinhas {
  total: number;
  linhas: string[];
}

/** Máximo de linhas que a tela guarda (o backend guarda o mesmo tanto). */
export const LIMITE_LINHAS_TELA = 1000;

export function construcaoEstado(): Promise<EstadoConstrucao> {
  return invoke<EstadoConstrucao>("construcao_estado");
}

export function construcaoDefinirRepositorio(caminho: string | null): Promise<EstadoConstrucao> {
  return invoke<EstadoConstrucao>("construcao_definir_repositorio", { caminho });
}

export function construcaoIniciar(): Promise<EstadoConstrucao> {
  return invoke<EstadoConstrucao>("construcao_iniciar");
}

export function construcaoCancelar(): Promise<EstadoConstrucao> {
  return invoke<EstadoConstrucao>("construcao_cancelar");
}

export const EVENTO_CONSTRUCAO_LINHAS = "construcao-linhas";
export const EVENTO_CONSTRUCAO_MUDOU = "construcao-mudou";

export function aoChegarLinhas(callback: (lote: LoteLinhas) => void): Promise<UnlistenFn> {
  return listen<LoteLinhas>(EVENTO_CONSTRUCAO_LINHAS, (e) => callback(e.payload));
}

export function aoMudarConstrucao(callback: () => void): Promise<UnlistenFn> {
  return listen<unknown>(EVENTO_CONSTRUCAO_MUDOU, () => callback());
}

/** Abre o seletor de pastas do Windows. Devolve null se cancelar. */
export async function escolherRepositorio(): Promise<string | null> {
  const escolha = await open({
    multiple: false,
    directory: true,
    title: "Escolha a pasta do repositório do AI Ecosystem (a que tem o Cargo.toml)",
  });
  return typeof escolha === "string" ? escolha : null;
}

/** Linhas da saída vistas pela tela e quantas já foram contadas no total. */
export interface SaidaTela {
  linhas: string[];
  total: number;
}

/**
 * Junta um lote à saída. O `total` do lote é a contagem absoluta depois dele: só entram as linhas
 * que a tela ainda não viu, então um lote repetido (ou um que já veio no estado lido) não duplica.
 */
export function aplicarLote(atual: SaidaTela, lote: LoteLinhas): SaidaTela {
  const novas = lote.total - atual.total;
  if (novas <= 0 || lote.linhas.length === 0) return atual;
  const entram = lote.linhas.slice(-Math.min(novas, lote.linhas.length));
  const linhas = [...atual.linhas, ...entram];
  return {
    linhas: linhas.length > LIMITE_LINHAS_TELA ? linhas.slice(-LIMITE_LINHAS_TELA) : linhas,
    total: lote.total,
  };
}

/** Por que o botão "Gerar instalador" está desativado (null quando pode clicar). */
export function motivoDesativado(e: EstadoConstrucao): string | null {
  if (e.rodando) return "Já há um build em andamento.";
  if (e.repositorio === null) {
    return "Escolha a pasta do repositório do app para poder gerar o instalador. Isso só vale para quem desenvolve o app.";
  }
  if (!e.repositorio_valido) {
    return e.motivo_invalido ?? "A pasta do repositório escolhida não é válida. Escolha de novo.";
  }
  return null;
}

export function rotuloSituacao(s: SituacaoBuild): string {
  switch (s) {
    case "rodando":
      return "Gerando o instalador...";
    case "concluido":
      return "Instalador pronto";
    case "erro":
      return "O build falhou";
    case "cancelado":
      return "Build cancelado";
    case "interrompido":
      return "Build interrompido";
  }
}

/** O último build gerou um instalador que ainda pode ser usado. */
export function instaladorPronto(e: EstadoConstrucao): RegistroConstrucao | null {
  const r = e.registro;
  return r !== null && r.situacao === "concluido" && r.instalador !== null ? r : null;
}
