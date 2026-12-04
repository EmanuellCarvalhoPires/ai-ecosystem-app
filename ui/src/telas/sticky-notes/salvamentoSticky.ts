// Decisões puras do salvamento automático das notas adesivas: texto do indicador e o que fazer
// quando a nota chega do disco enquanto o usuário edita. Sem DOM nem Tauri.
import { horaLocal } from "./notasLogica";

export type SituacaoSalvamento = "salvo" | "sujo" | "salvando" | "erro" | "conflito";

/** Espera, em ms, depois da última tecla antes de gravar. */
export const ESPERA_SALVAR_MS = 800;

/** Texto do indicador do cabeçalho: "Salvo às 10:42", "Salvando…", "Não foi possível salvar". */
export function rotuloSalvamento(situacao: SituacaoSalvamento, atualizadaEm: string): string {
  switch (situacao) {
    case "salvando":
      return "Salvando…";
    case "sujo":
      return "Alterações não salvas";
    case "erro":
      return "Não foi possível salvar";
    case "conflito":
      return "Salvamento pausado";
    default: {
      const hora = horaLocal(atualizadaEm);
      return hora === "" ? "Salvo" : `Salvo às ${hora}`;
    }
  }
}

export type DecisaoMudancaExterna = "ignorar" | "aplicar" | "conflito";

/**
 * Uma versão da nota chegou do disco (evento ou recarga). Se é a que já conhecemos, tem o
 * mesmo texto que o nosso ou o mesmo que já tínhamos do disco (só mudou cor ou arquivada), ignora; se não há edição pendente, aplica em silêncio; senão é conflito.
 */
export function decidirMudancaExterna(entrada: {
  situacao: SituacaoSalvamento;
  versaoConhecida: string;
  versaoDisco: string;
  corpoLocal: string;
  corpoDisco: string;
  /** Último texto que sabemos estar no disco (lido ou salvo por nós). */
  corpoConhecido: string;
}): DecisaoMudancaExterna {
  if (entrada.versaoDisco === entrada.versaoConhecida) return "ignorar";
  if (entrada.corpoDisco === entrada.corpoLocal) return "ignorar";
  // Só mudou algo que não é o texto (cor, arquivada): não há o que conciliar.
  if (entrada.corpoDisco === entrada.corpoConhecido) return "ignorar";
  return entrada.situacao === "salvo" ? "aplicar" : "conflito";
}

/** Situação no vocabulário do registro de editores da casca (usado ao fechar e sair do app). */
export function situacaoParaCasca(
  situacao: SituacaoSalvamento,
): "limpo" | "sujo" | "salvando" | "conflito" | "erro" {
  switch (situacao) {
    case "salvo":
      return "limpo";
    default:
      return situacao;
  }
}
