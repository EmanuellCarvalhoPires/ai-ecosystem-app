// Seção Atualização: chamadas ao backend e a regra do que a seção mostra.
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

export interface ResultadoAtualizacao {
  ok: boolean;
  mensagem: string;
  quando: string;
  exe: string | null;
}

export interface EstadoAtualizacao {
  versao: string;
  exe_atual: string;
  exe_atual_gerado: string | null;
  exe_instalado: string | null;
  rodando_instalado: boolean;
  instalador: string | null;
  instalador_existe: boolean;
  instalador_gerado: string | null;
  instalador_mais_novo: boolean;
  instalador_sugerido: string | null;
  ultimo_resultado: ResultadoAtualizacao | null;
}

export function atualizacaoEstado(): Promise<EstadoAtualizacao> {
  return invoke<EstadoAtualizacao>("atualizacao_estado");
}

export function atualizacaoDefinirInstalador(caminho: string | null): Promise<EstadoAtualizacao> {
  return invoke<EstadoAtualizacao>("atualizacao_definir_instalador", { caminho });
}

/** Dispara a atualização: o app salva, fecha, instala e reabre. */
export function atualizacaoExecutar(): Promise<void> {
  return invoke<void>("atualizacao_executar");
}

/** Abre o seletor de arquivos do Windows filtrado em .exe. Devolve null se cancelar. */
export async function escolherInstalador(): Promise<string | null> {
  const escolha = await open({
    multiple: false,
    directory: false,
    title: "Escolha o instalador do AI Ecosystem (...-setup.exe)",
    filters: [{ name: "Instalador", extensions: ["exe"] }],
  });
  return typeof escolha === "string" ? escolha : null;
}

export type TomAviso = "ok" | "alerta" | "erro" | "neutro";

export interface AvisoAtualizacao {
  tom: TomAviso;
  texto: string;
}

/** Avisos da seção, do mais importante para o menos. */
export function avisosAtualizacao(e: EstadoAtualizacao): AvisoAtualizacao[] {
  const avisos: AvisoAtualizacao[] = [];
  if (e.instalador === null) {
    avisos.push({ tom: "neutro", texto: "Escolha o instalador para poder atualizar por aqui." });
  } else if (!e.instalador_existe) {
    avisos.push({ tom: "erro", texto: "O instalador escolhido não existe mais. Escolha de novo." });
  } else if (e.instalador_mais_novo) {
    avisos.push({ tom: "ok", texto: "Há uma build mais nova que o app aberto. Clique em Atualizar agora." });
  } else {
    avisos.push({ tom: "neutro", texto: "O instalador não é mais novo que o app aberto." });
  }
  if (e.exe_instalado === null) {
    avisos.push({
      tom: "alerta",
      texto: "O app ainda não está instalado. A primeira atualização instala e passa a abrir a versão instalada.",
    });
  } else if (!e.rodando_instalado) {
    avisos.push({
      tom: "alerta",
      texto: "Você está usando o executável direto, não o app instalado. Ao atualizar, o app instalado é que reabre.",
    });
  }
  return avisos;
}

/** Pode clicar em Atualizar agora: há instalador válido. */
export function podeAtualizar(e: EstadoAtualizacao): boolean {
  return e.instalador !== null && e.instalador_existe;
}
