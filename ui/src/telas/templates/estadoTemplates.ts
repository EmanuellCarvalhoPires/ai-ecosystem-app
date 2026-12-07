import { criarArmazem, useArmazem } from "../../estado/armazem";
import { mensagemDeErro } from "../../transporte/ipc";
import { moldesListar, type ResultadoLista } from "./apiMoldes";

export interface EstadoTemplates {
  lista: ResultadoLista | null;
  erroLista: string | null;
  atualizando: boolean;
  busca: string;
  idEscolhido: string | null;
  recentes: string[];
  contagemCampos: Record<string, number>;
}

const MAX_RECENTES = 3;

const armazem = criarArmazem<EstadoTemplates>({
  lista: null,
  erroLista: null,
  atualizando: false,
  busca: "",
  idEscolhido: null,
  recentes: [],
  contagemCampos: {},
});

/** Callback registrado pela tela ativa para confirmar descarte de rascunho ao trocar de molde. */
let confirmarTrocaAtual: ((novoId: string) => Promise<boolean>) | null = null;

function atualizar(parcial: Partial<EstadoTemplates>) {
  armazem.definir((atual) => ({ ...atual, ...parcial }));
}

export function useEstadoTemplates(): EstadoTemplates {
  return useArmazem(armazem);
}

export function carregarListaMoldes() {
  if (armazem.ler().atualizando) return;
  atualizar({ atualizando: true });
  moldesListar()
    .then((res) => {
      const atualContagens = { ...armazem.ler().contagemCampos };
      for (const m of res.templates) {
        const qtd =
          typeof m.fields_count === "number"
            ? m.fields_count
            : typeof m.field_count === "number"
              ? m.field_count
              : Array.isArray(m.fields)
                ? m.fields.length
                : undefined;
        if (qtd !== undefined) {
          atualContagens[m.id] = qtd;
        }
      }
      atualizar({
        lista: res,
        erroLista: null,
        atualizando: false,
        contagemCampos: atualContagens,
      });
    })
    .catch((e: unknown) => {
      atualizar({ erroLista: mensagemDeErro(e), atualizando: false });
    });
}

export function definirBuscaMoldes(busca: string) {
  atualizar({ busca });
}

export function registrarContagemCamposMolde(id: string, quantidade: number) {
  const atual = armazem.ler().contagemCampos;
  if (atual[id] === quantidade) return;
  atualizar({ contagemCampos: { ...atual, [id]: quantidade } });
}

export function registrarConfirmacaoTrocaMolde(
  fn: ((novoId: string) => Promise<boolean>) | null,
) {
  confirmarTrocaAtual = fn;
}

export async function escolherMoldePainel(novoId: string) {
  if (novoId === armazem.ler().idEscolhido) return;
  if (confirmarTrocaAtual) {
    const ok = await confirmarTrocaAtual(novoId);
    if (!ok) return;
  }
  const anteriores = armazem.ler().recentes.filter((id) => id !== novoId);
  const recentes = [novoId, ...anteriores].slice(0, MAX_RECENTES);
  atualizar({ idEscolhido: novoId, recentes });
}
