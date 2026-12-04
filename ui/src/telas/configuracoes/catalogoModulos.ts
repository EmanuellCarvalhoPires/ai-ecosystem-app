/** Situação de um item do catálogo em relação aos módulos já instalados. */
export type SituacaoCatalogo = "instalar" | "instalado" | "atualizar";

export interface ReferenciaModulo {
  id: string;
  versao: string;
}

/** Compara o anúncio do catálogo com a lista local. */
export function situacaoCatalogo(
  item: ReferenciaModulo,
  instalados: ReferenciaModulo[],
): SituacaoCatalogo {
  const atual = instalados.find((modulo) => modulo.id === item.id);
  if (atual === undefined) return "instalar";
  if (atual.versao === item.versao) return "instalado";
  return "atualizar";
}
