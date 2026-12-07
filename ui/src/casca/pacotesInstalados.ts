// Armazém reativo único e registro dos módulos opcionais instalados (ADR 0030 §2).
import { useCallback } from "react";
import { criarArmazem, escutarEventoTauri, useArmazem } from "../estado/armazem";
import { chamarComando, mensagemDeErro } from "../transporte/ipc";
import { MODULOS } from "./modulos";

export const URL_CATALOGO_MODULOS =
  "https://raw.githubusercontent.com/EmanuellCarvalhoPires/ai-ecosystem-modulos/main/catalogo.json";

export const EVENTO_MODULOS_MUDARAM = "modulos-mudaram";

export interface ModuloInstalado {
  id: string;
  nome: string;
  versao: string;
  descricao: string;
  tem_tools_ia: boolean;
  entrevista_pendente: boolean;
  skill_id?: string | null;
  palavras_destrave?: string[];
  capacidades?: string[];
}

export interface ItemCatalogo {
  id: string;
  nome: string;
  descricao: string;
  versao: string;
  tem_tools_ia: boolean;
  url_zip: string;
  tamanho_bytes: number;
  sha256: string;
}

const PACOTES_DE_MODULOS: Record<string, string> = {};
for (const modulo of MODULOS) {
  if (modulo.pacoteOpcional !== undefined) {
    PACOTES_DE_MODULOS[modulo.id] = modulo.pacoteOpcional;
    PACOTES_DE_MODULOS[`abrir-${modulo.id}`] = modulo.pacoteOpcional;
  }
}

/** Id na casca ou na configuração → id do pacote opcional. Sem entrada, fica sempre visível. */
export const PACOTE_POR_ID: Record<string, string> = {
  ...PACOTES_DE_MODULOS,
  "busca-ia": "busca-ia-local",
  "cfg-busca": "busca-ia-local",
  "cfg-moldes": "moldes",
  "cfg-sticky": "sticky-foco-ditado",
  "cfg-ditado": "sticky-foco-ditado",
  "abrir-busca-ia": "busca-ia-local",
};

export interface EstadoModulosOpcionais {
  modulos: readonly ModuloInstalado[];
  ids: ReadonlySet<string>;
  carregando: boolean;
  carregado: boolean;
  erro: string | null;
}

const INICIAL: EstadoModulosOpcionais = {
  modulos: [],
  ids: new Set(),
  carregando: false,
  carregado: false,
  erro: null,
};

let sequencia = 0;

function aplicarLista(modulos: readonly ModuloInstalado[]): EstadoModulosOpcionais {
  return {
    modulos,
    ids: new Set(modulos.map((m) => m.id)),
    carregando: false,
    carregado: true,
    erro: null,
  };
}

export async function listarModulosInstalados(): Promise<ModuloInstalado[]> {
  return chamarComando<ModuloInstalado[]>("modulos_listar");
}

export async function recarregarModulosInstalados(): Promise<ModuloInstalado[]> {
  const minha = ++sequencia;
  armazemModulos.definir((e) => ({ ...e, carregando: true }));
  try {
    const lista = await listarModulosInstalados();
    if (minha !== sequencia) return lista;
    armazemModulos.definir(() => aplicarLista(lista));
    return lista;
  } catch (erro) {
    if (minha === sequencia) {
      armazemModulos.definir((e) => ({
        ...e,
        carregando: false,
        carregado: true,
        erro: mensagemDeErro(erro),
      }));
    }
    throw erro;
  }
}

export function consultarCatalogoModulos(url: string = URL_CATALOGO_MODULOS): Promise<ItemCatalogo[]> {
  return chamarComando<ItemCatalogo[]>("modulos_consultar_catalogo", { url });
}

export async function instalarModuloZip(
  caminho: string,
  sha256: string | null = null,
  tamanho: number | null = null,
): Promise<ModuloInstalado> {
  const instalado = await chamarComando<ModuloInstalado>("modulos_instalar_zip", {
    caminho,
    sha256,
    tamanho,
  });
  await recarregarModulosInstalados().catch(() => undefined);
  return instalado;
}

export async function instalarModuloUrl(
  item: Pick<ItemCatalogo, "url_zip" | "sha256" | "tamanho_bytes">,
): Promise<ModuloInstalado> {
  const instalado = await chamarComando<ModuloInstalado>("modulos_instalar_url", {
    url: item.url_zip,
    sha256: item.sha256,
    tamanho: item.tamanho_bytes,
  });
  await recarregarModulosInstalados().catch(() => undefined);
  return instalado;
}

export async function desinstalarModulo(id: string): Promise<void> {
  await chamarComando<void>("modulos_desinstalar", { id });
  await recarregarModulosInstalados().catch(() => undefined);
}

export const armazemModulos = criarArmazem<EstadoModulosOpcionais>(INICIAL, () => {
  void recarregarModulosInstalados().catch(() => undefined);
  return escutarEventoTauri(EVENTO_MODULOS_MUDARAM, () => {
    void recarregarModulosInstalados().catch(() => undefined);
  });
});

/** Estado completo dos módulos opcionais instalados (lista, carregamento, erro e recarga). */
export function useModulosInstalados(): EstadoModulosOpcionais & {
  recarregar: () => Promise<ModuloInstalado[]>;
} {
  const estado = useArmazem(armazemModulos);
  const recarregar = useCallback(() => recarregarModulosInstalados(), []);
  return { ...estado, recarregar };
}

/** Ids dos pacotes opcionais instalados. Vazio até a lista chegar; atualiza ao vivo. */
export function usePacotesInstalados(): ReadonlySet<string> {
  return useArmazem(armazemModulos, (e) => e.ids);
}

/** O item aparece. Itens sem pacote opcional aparecem sempre. */
export function pacoteVisivel(id: string, instalados: ReadonlySet<string>): boolean {
  const pacote = PACOTE_POR_ID[id];
  return pacote === undefined || instalados.has(pacote);
}
