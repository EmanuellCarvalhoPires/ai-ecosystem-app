// Atualização oficial do app (tauri-plugin-updater) e dos módulos opcionais (LANC-10).
import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { salvarTodos } from "../../editor/registroEditores";

export const URL_CATALOGO_MODULOS =
  "https://raw.githubusercontent.com/EmanuellCarvalhoPires/ai-ecosystem-modulos/main/catalogo.json";

export const EVENTO_ATUALIZACOES_MUDARAM = "aie:atualizacoes-mudaram";
const CHAVE_NOVIDADES = "aie:novidades-atualizacao";

export interface AtualizacaoAppDisponivel {
  versao: string;
  notas: string;
  data: string | null;
}

export interface ModuloInstaladoResumo {
  id: string;
  nome: string;
  versao: string;
}

export interface ItemCatalogoRemoto {
  id: string;
  nome: string;
  descricao: string;
  versao: string;
  url_zip: string;
  tamanho_bytes: number;
  sha256: string;
}

export interface AtualizacaoModuloDisponivel {
  id: string;
  nome: string;
  versao_atual: string;
  versao_nova: string;
  url_zip: string;
  tamanho_bytes: number;
  sha256: string;
}

export interface ProgressoDownloadAtualizacao {
  baixadoBytes: number;
  totalBytes: number | null;
  percentual: number | null;
}

export interface EstadoAtualizacoesOficiais {
  app: AtualizacaoAppDisponivel | null;
  modulos: AtualizacaoModuloDisponivel[];
  verificadoEm: string | null;
}

export interface NovidadesVersao {
  versao: string;
  notas: string;
}

let updatePendente: Update | null = null;
let estadoAtual: EstadoAtualizacoesOficiais = {
  app: null,
  modulos: [],
  verificadoEm: null,
};

function notificarMudanca() {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(EVENTO_ATUALIZACOES_MUDARAM));
  }
}

export function obterEstadoAtualizacoesOficiais(): EstadoAtualizacoesOficiais {
  return estadoAtual;
}

export function totalAtualizacoesDisponiveis(): number {
  return (estadoAtual.app ? 1 : 0) + estadoAtual.modulos.length;
}

/** Compara versões no formato X.Y.Z; devolve true quando `candidata` é mais nova que `atual`. */
export function versaoEhMaior(candidata: string, atual: string): boolean {
  const limpar = (v: string) =>
    v
      .trim()
      .replace(/^v/i, "")
      .split("-")[0]
      .split(".")
      .map((n) => Number.parseInt(n, 10) || 0);
  const a = limpar(candidata);
  const b = limpar(atual);
  const max = Math.max(a.length, b.length, 3);
  for (let i = 0; i < max; i += 1) {
    const va = a[i] ?? 0;
    const vb = b[i] ?? 0;
    if (va !== vb) return va > vb;
  }
  return false;
}

export function formatarMegabytes(bytes: number): string {
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(mb >= 10 ? 1 : 2)} MB`;
}

export function registrarNovidadesParaProximoInicio(versao: string, notas: string): void {
  try {
    localStorage.setItem(CHAVE_NOVIDADES, JSON.stringify({ versao, notas }));
  } catch {
    // Sem armazenamento local: segue sem o cartão pós-reinício.
  }
}

/**
 * Devolve as novidades da versão recém-instalada uma única vez quando a versão
 * em execução bate com a registrada antes do reinício.
 */
export function lerNovidadesPendentes(versaoAtual: string): NovidadesVersao | null {
  try {
    const bruto = localStorage.getItem(CHAVE_NOVIDADES);
    if (!bruto) return null;
    const dados = JSON.parse(bruto) as Partial<NovidadesVersao>;
    if (!dados.versao || dados.versao !== versaoAtual) return null;
    return {
      versao: dados.versao,
      notas: (dados.notas ?? "").trim(),
    };
  } catch {
    return null;
  }
}

export function dispensarNovidades(): void {
  try {
    localStorage.removeItem(CHAVE_NOVIDADES);
  } catch {
    // Ignora falha de armazenamento.
  }
}

/** Verifica atualizações dos módulos opcionais instalados contra o catálogo oficial. */
async function verificarModulosOpcionais(): Promise<AtualizacaoModuloDisponivel[]> {
  const instalados = await invoke<ModuloInstaladoResumo[]>("modulos_listar");
  if (instalados.length === 0) return [];
  const catalogo = await invoke<ItemCatalogoRemoto[]>("modulos_consultar_catalogo", {
    url: URL_CATALOGO_MODULOS,
  });
  const porId = new Map(catalogo.map((item) => [item.id, item]));
  const desatualizados: AtualizacaoModuloDisponivel[] = [];
  for (const inst of instalados) {
    const remoto = porId.get(inst.id);
    if (remoto && versaoEhMaior(remoto.versao, inst.versao)) {
      desatualizados.push({
        id: inst.id,
        nome: remoto.nome || inst.nome,
        versao_atual: inst.versao,
        versao_nova: remoto.versao,
        url_zip: remoto.url_zip,
        tamanho_bytes: remoto.tamanho_bytes,
        sha256: remoto.sha256,
      });
    }
  }
  return desatualizados;
}

/**
 * Consulta o manifesto oficial do app e o catálogo dos módulos opcionais.
 * Quando `silencioso` é true (verificação automática ao abrir), falhas de rede
 * são absorvidas sem erro nem aviso na tela.
 */
export async function verificarAtualizacoesOficiais(
  opcoes: { silencioso?: boolean } = {},
): Promise<EstadoAtualizacoesOficiais> {
  const silencioso = opcoes.silencioso ?? false;
  let app: AtualizacaoAppDisponivel | null = null;
  let modulos: AtualizacaoModuloDisponivel[];
  let erroApp: unknown = null;

  try {
    const resultado = await check();
    updatePendente = resultado;
    if (resultado) {
      app = {
        versao: resultado.version,
        notas: (resultado.body ?? "").trim(),
        data: resultado.date ?? null,
      };
    }
  } catch (e) {
    erroApp = e;
    if (!silencioso) {
      throw e;
    }
  }

  try {
    modulos = await verificarModulosOpcionais();
  } catch {
    // Falha no catálogo de módulos não derruba a verificação do app.
    modulos = [];
  }

  if (erroApp && silencioso) {
    return estadoAtual;
  }

  estadoAtual = {
    app,
    modulos,
    verificadoEm: new Date().toISOString(),
  };
  notificarMudanca();
  return estadoAtual;
}

/**
 * Salva todas as notas abertas, baixa e instala a atualização assinada do app
 * e reinicia o AI Ecosystem já na versão nova.
 */
export async function baixarEInstalarAtualizacaoApp(
  aoProgresso?: (progresso: ProgressoDownloadAtualizacao) => void,
): Promise<void> {
  const pendente = updatePendente ?? (await check());
  if (!pendente) {
    throw new Error("Nenhuma atualização disponível para instalar.");
  }
  updatePendente = pendente;

  const salvou = await salvarTodos().catch(() => false);
  if (!salvou) {
    throw new Error(
      "Não foi possível salvar todas as notas abertas. Salve-as antes de reiniciar para atualizar.",
    );
  }

  let baixadoBytes = 0;
  let totalBytes: number | null = null;

  await pendente.downloadAndInstall((evento) => {
    if (evento.event === "Started") {
      totalBytes = evento.data.contentLength ?? null;
      baixadoBytes = 0;
      aoProgresso?.({ baixadoBytes, totalBytes, percentual: totalBytes ? 0 : null });
    } else if (evento.event === "Progress") {
      baixadoBytes += evento.data.chunkLength;
      const percentual =
        totalBytes && totalBytes > 0 ? Math.min(100, Math.round((baixadoBytes / totalBytes) * 100)) : null;
      aoProgresso?.({ baixadoBytes, totalBytes, percentual });
    } else if (evento.event === "Finished") {
      aoProgresso?.({
        baixadoBytes: totalBytes ?? baixadoBytes,
        totalBytes,
        percentual: 100,
      });
    }
  });

  registrarNovidadesParaProximoInicio(pendente.version, (pendente.body ?? "").trim());
  await relaunch();
}

/** Atualiza um módulo opcional específico a partir do catálogo oficial e remove-o da lista pendente. */
export async function atualizarModuloOpcional(modulo: AtualizacaoModuloDisponivel): Promise<void> {
  await invoke("modulos_instalar_url", {
    url: modulo.url_zip,
    sha256: modulo.sha256,
    tamanho: modulo.tamanho_bytes,
  });
  estadoAtual = {
    ...estadoAtual,
    modulos: estadoAtual.modulos.filter((m) => m.id !== modulo.id),
  };
  notificarMudanca();
}
