import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

/** Id na casca ou na configuração → id do pacote opcional. Sem entrada, fica sempre visível. */
const PACOTE_POR_ID: Record<string, string> = {
  grafo: "grafo-codigo",
  templates: "moldes",
  stickynotes: "sticky-foco-ditado",
  "busca-ia": "busca-ia-local",
  "cfg-busca": "busca-ia-local",
  "cfg-moldes": "moldes",
  "cfg-sticky": "sticky-foco-ditado",
  "cfg-ditado": "sticky-foco-ditado",
  "abrir-grafo": "grafo-codigo",
  "abrir-templates": "moldes",
  "abrir-stickynotes": "sticky-foco-ditado",
  "abrir-busca-ia": "busca-ia-local",
};

/** Pacotes opcionais instalados. Vazio até a lista chegar, e vazio se nenhum estiver instalado. */
export function usePacotesInstalados(): Set<string> {
  const [ids, setIds] = useState<Set<string>>(() => new Set());
  useEffect(() => {
    let ativo = true;
    invoke<{ id: string }[]>("modulos_listar")
      .then((lista) => {
        if (ativo) setIds(new Set(lista.map((item) => item.id)));
      })
      .catch(() => {
        if (ativo) setIds(new Set());
      });
    return () => {
      ativo = false;
    };
  }, []);
  return ids;
}

/** O item aparece. Itens sem pacote opcional aparecem sempre. */
export function pacoteVisivel(id: string, instalados: ReadonlySet<string>): boolean {
  const pacote = PACOTE_POR_ID[id];
  return pacote === undefined || instalados.has(pacote);
}
