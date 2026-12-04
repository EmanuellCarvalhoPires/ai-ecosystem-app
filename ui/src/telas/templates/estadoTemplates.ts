import { useSyncExternalStore } from "react";
import { mensagemDeErro } from "../../api";
import { moldesListar, type ResultadoLista } from "./apiMoldes";

export interface EstadoTemplates {
  lista: ResultadoLista | null;
  erroLista: string | null;
  atualizando: boolean;
  busca: string;
  idEscolhido: string | null;
  /** Callback registrado pela tela ativa para confirmar descarte de rascunho ao trocar de molde. */
  confirmarTroca: ((novoId: string) => Promise<boolean>) | null;
}

let estado: EstadoTemplates = {
  lista: null,
  erroLista: null,
  atualizando: false,
  busca: "",
  idEscolhido: null,
  confirmarTroca: null,
};

const ouvintes = new Set<() => void>();

function emitir() {
  for (const fn of ouvintes) fn();
}

function atualizar(parcial: Partial<EstadoTemplates>) {
  estado = { ...estado, ...parcial };
  emitir();
}

export function useEstadoTemplates(): EstadoTemplates {
  return useSyncExternalStore(
    (cb) => {
      ouvintes.add(cb);
      return () => ouvintes.delete(cb);
    },
    () => estado,
  );
}

export function carregarListaMoldes() {
  if (estado.atualizando) return;
  atualizar({ atualizando: true });
  moldesListar()
    .then((res) => {
      atualizar({ lista: res, erroLista: null, atualizando: false });
    })
    .catch((e: unknown) => {
      atualizar({ erroLista: mensagemDeErro(e), atualizando: false });
    });
}

export function definirBuscaMoldes(busca: string) {
  atualizar({ busca });
}

export function registrarConfirmacaoTrocaMolde(
  fn: ((novoId: string) => Promise<boolean>) | null,
) {
  estado = { ...estado, confirmarTroca: fn };
}

export async function escolherMoldePainel(novoId: string) {
  if (novoId === estado.idEscolhido) return;
  if (estado.confirmarTroca) {
    const ok = await estado.confirmarTroca(novoId);
    if (!ok) return;
  }
  atualizar({ idEscolhido: novoId });
}
