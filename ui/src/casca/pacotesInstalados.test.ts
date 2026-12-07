import { afterEach, describe, expect, it } from "vitest";
import { definirAdaptadorEventosTauri, type OuvinteEventoTauri } from "../estado/armazem";
import { definirAdaptadorIpc } from "../transporte/ipc";
import {
  armazemModulos,
  desinstalarModulo,
  EVENTO_MODULOS_MUDARAM,
  instalarModuloUrl,
  instalarModuloZip,
  PACOTE_POR_ID,
  pacoteVisivel,
  recarregarModulosInstalados,
  type ModuloInstalado,
} from "./pacotesInstalados";

function modulo(id: string, versao = "0.1.0"): ModuloInstalado {
  return {
    id,
    nome: `Módulo ${id}`,
    versao,
    descricao: "",
    tem_tools_ia: false,
    entrevista_pendente: false,
  };
}

function esperarMicrotarefas(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

describe("pacotesInstalados", () => {
  afterEach(() => {
    definirAdaptadorIpc();
    definirAdaptadorEventosTauri();
  });

  it("compartilha uma única carga entre assinantes e atualiza ao vivo no evento modulos-mudaram", async () => {
    let listaAtual: ModuloInstalado[] = [modulo("moldes")];
    let chamadasListar = 0;
    const ouvintesEvento = new Set<OuvinteEventoTauri<unknown>>();

    definirAdaptadorIpc(async <T>(comando: string) => {
      if (comando === "modulos_listar") {
        chamadasListar += 1;
        return listaAtual as T;
      }
      throw new Error(`Comando inesperado: ${comando}`);
    });

    definirAdaptadorEventosTauri(async <T>(evento: string, aoReceber: OuvinteEventoTauri<T>) => {
      if (evento === EVENTO_MODULOS_MUDARAM) {
        const fn = aoReceber as OuvinteEventoTauri<unknown>;
        ouvintesEvento.add(fn);
        return () => {
          ouvintesEvento.delete(fn);
        };
      }
      return () => undefined;
    });

    let notificacoesA = 0;
    let notificacoesB = 0;
    const sairA = armazemModulos.assinar(() => {
      notificacoesA += 1;
    });
    const sairB = armazemModulos.assinar(() => {
      notificacoesB += 1;
    });

    await esperarMicrotarefas();
    expect(chamadasListar).toBe(1);
    expect(armazemModulos.ler().ids).toEqual(new Set(["moldes"]));
    expect(notificacoesA).toBeGreaterThanOrEqual(1);
    expect(notificacoesB).toBeGreaterThanOrEqual(1);

    // Simula instalação em outra janela/fluxo via evento Tauri `modulos-mudaram`.
    listaAtual = [modulo("moldes"), modulo("busca-ia-local")];
    for (const fn of ouvintesEvento) fn({ id: "busca-ia-local" });
    await esperarMicrotarefas();

    expect(chamadasListar).toBe(2);
    expect(armazemModulos.ler().ids).toEqual(new Set(["moldes", "busca-ia-local"]));

    sairA();
    expect(ouvintesEvento.size).toBe(1);
    sairB();
    expect(ouvintesEvento.size).toBe(0);
  });

  it("sincroniza o armazém ao instalar e desinstalar módulos", async () => {
    let listaAtual: ModuloInstalado[] = [];
    const comandos: string[] = [];

    definirAdaptadorIpc(async <T>(comando: string, args?: Record<string, unknown>) => {
      comandos.push(comando);
      if (comando === "modulos_listar") return listaAtual as T;
      if (comando === "modulos_instalar_zip") {
        const novo = modulo("moldes", "0.2.0");
        listaAtual = [novo];
        return novo as T;
      }
      if (comando === "modulos_instalar_url") {
        const novo = modulo("grafo-codigo", "0.3.0");
        listaAtual = [...listaAtual, novo];
        return novo as T;
      }
      if (comando === "modulos_desinstalar") {
        listaAtual = listaAtual.filter((m) => m.id !== args?.id);
        return undefined as T;
      }
      throw new Error(`Comando inesperado: ${comando}`);
    });

    await recarregarModulosInstalados();
    expect(armazemModulos.ler().ids.size).toBe(0);

    await instalarModuloZip("C:/tmp/moldes.zip");
    expect(armazemModulos.ler().ids).toEqual(new Set(["moldes"]));

    await instalarModuloUrl({
      url_zip: "https://exemplo/grafo.zip",
      sha256: "abc",
      tamanho_bytes: 10,
    });
    expect(armazemModulos.ler().ids).toEqual(new Set(["moldes", "grafo-codigo"]));

    await desinstalarModulo("moldes");
    expect(armazemModulos.ler().ids).toEqual(new Set(["grafo-codigo"]));
    expect(comandos).toEqual([
      "modulos_listar",
      "modulos_instalar_zip",
      "modulos_listar",
      "modulos_instalar_url",
      "modulos_listar",
      "modulos_desinstalar",
      "modulos_listar",
    ]);
  });

  it("pacoteVisivel exibe itens do Core sempre e filtra módulos opcionais pelo pacote", () => {
    const nenhum = new Set<string>();
    const comMoldesEBusca = new Set(["moldes", "busca-ia-local"]);

    expect(pacoteVisivel("status", nenhum)).toBe(true);
    expect(pacoteVisivel("cfg-agentes", nenhum)).toBe(true);

    for (const [id, pacote] of Object.entries(PACOTE_POR_ID)) {
      expect(pacoteVisivel(id, nenhum)).toBe(false);
      expect(pacoteVisivel(id, new Set([pacote]))).toBe(true);
    }

    expect(pacoteVisivel("templates", comMoldesEBusca)).toBe(true);
    expect(pacoteVisivel("cfg-busca", comMoldesEBusca)).toBe(true);
    expect(pacoteVisivel("stickynotes", comMoldesEBusca)).toBe(false);
    expect(pacoteVisivel("grafo", comMoldesEBusca)).toBe(false);
  });
});
