import { useEffect, useSyncExternalStore } from "react";
import {
  catalogoApiDesatualizado,
  catalogoApiResumo,
  mensagemDeErro,
  recarregarCatalogoApi,
  type CatalogoApiResumo,
} from "../../api";

/**
 * Cache do catálogo de API (instâncias, tools e requests) na interface (AIE-52).
 *
 * A primeira abertura busca o resumo no backend (que também guarda cache). Depois disso as telas
 * mostram o cache na hora e só perguntam ao backend se algum `.db` ou nota mudou; quando mudou,
 * recarregam em segundo plano sem esconder o que já está na tela.
 */
export interface EstadoCatalogo {
  dados: CatalogoApiResumo | null;
  /** Primeira carga, sem nada para mostrar ainda. */
  carregando: boolean;
  /** Recarga em segundo plano, com os dados antigos na tela. */
  atualizando: boolean;
  erro: string | null;
}

export interface FontesCatalogo {
  ler: () => Promise<CatalogoApiResumo>;
  desatualizado: () => Promise<boolean>;
  recarregar: () => Promise<CatalogoApiResumo>;
}

export interface CacheCatalogo {
  estado: () => EstadoCatalogo;
  assinar: (ouvinte: () => void) => () => void;
  /** Garante os dados: busca se não houver; se houver, confere se estão desatualizados. */
  garantir: () => Promise<void>;
  /** Relê pacotes e notas do disco (botão Atualizar). */
  recarregar: () => Promise<void>;
  /** Relê o resumo do backend em segundo plano (o cofre de segredos mudou). */
  invalidar: () => void;
  /** Esquece tudo (cofre travado). */
  limpar: () => void;
}

const ESTADO_INICIAL: EstadoCatalogo = {
  dados: null,
  carregando: false,
  atualizando: false,
  erro: null,
};

export function criarCacheCatalogo(fontes: FontesCatalogo): CacheCatalogo {
  let estado: EstadoCatalogo = ESTADO_INICIAL;
  const ouvintes = new Set<() => void>();
  let emVoo: Promise<void> | null = null;
  // Cada troca de dados ganha uma geração: uma resposta antiga não sobrescreve uma mais nova.
  let geracao = 0;

  function mudar(parcial: Partial<EstadoCatalogo>) {
    estado = { ...estado, ...parcial };
    for (const ouvinte of ouvintes) ouvinte();
  }

  /** Recarga visível em segundo plano: os dados antigos continuam na tela. */
  async function emSegundoPlano(tarefa: () => Promise<CatalogoApiResumo>) {
    mudar({ atualizando: true });
    return tarefa();
  }

  function executar(tarefa: () => Promise<CatalogoApiResumo | null>): Promise<void> {
    if (emVoo) return emVoo;
    const minha = ++geracao;
    mudar(estado.dados ? { erro: null } : { carregando: true, erro: null });
    emVoo = tarefa()
      .then((dados) => {
        if (minha !== geracao) return;
        mudar({ ...(dados ? { dados } : {}), carregando: false, atualizando: false });
      })
      .catch((e: unknown) => {
        if (minha !== geracao) return;
        mudar({ erro: mensagemDeErro(e), carregando: false, atualizando: false });
      })
      .finally(() => {
        emVoo = null;
      });
    return emVoo;
  }

  return {
    estado: () => estado,
    assinar(ouvinte) {
      ouvintes.add(ouvinte);
      return () => {
        ouvintes.delete(ouvinte);
      };
    },
    garantir() {
      if (!estado.dados) return executar(fontes.ler);
      return executar(async () =>
        (await fontes.desatualizado()) ? emSegundoPlano(fontes.recarregar) : null,
      );
    },
    recarregar() {
      return executar(() => (estado.dados ? emSegundoPlano(fontes.recarregar) : fontes.recarregar()));
    },
    invalidar() {
      if (estado.dados) void executar(fontes.ler);
    },
    limpar() {
      geracao++;
      emVoo = null;
      mudar(ESTADO_INICIAL);
    },
  };
}

export const cacheCatalogo = criarCacheCatalogo({
  ler: catalogoApiResumo,
  desatualizado: catalogoApiDesatualizado,
  recarregar: recarregarCatalogoApi,
});

/**
 * Estado do catálogo para as telas; ao montar (e com `ativo`), mostra o cache e confere
 * atualizações. `ativo` falso só observa, sem buscar (cofre travado).
 */
export function useCatalogoApi(
  ativo = true,
  cache: CacheCatalogo = cacheCatalogo,
): EstadoCatalogo {
  const estado = useSyncExternalStore(cache.assinar, cache.estado, cache.estado);
  useEffect(() => {
    if (ativo) void cache.garantir();
  }, [ativo, cache]);
  return estado;
}
