/**
 * @vitest-environment happy-dom
 */
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock, confirmarMock, ouvintes } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  confirmarMock: vi.fn(),
  ouvintes: new Map<string, Array<(evento: { payload: unknown }) => void>>(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (evento: string, cb: (e: { payload: unknown }) => void) => {
    const lista = ouvintes.get(evento) ?? [];
    lista.push(cb);
    ouvintes.set(evento, lista);
    return () => {
      const atual = ouvintes.get(evento);
      if (atual) {
        const idx = atual.indexOf(cb);
        if (idx >= 0) atual.splice(idx, 1);
      }
    };
  }),
}));

vi.mock("../componentes/DialogoConfirmacao", () => ({
  confirmar: (opcoes: unknown) => confirmarMock(opcoes),
}));

import { EVENTO_COFRE } from "../navegacao/apiNavegacao";
import { EditorNota } from "./EditorNota";
import { obterEditor } from "./registroEditores";

async function aguardar(condicao: () => boolean, tentativas = 40) {
  for (let i = 0; i < tentativas; i++) {
    if (condicao()) return;
    await act(async () => {
      await new Promise((r) => setTimeout(r, 15));
    });
  }
  throw new Error("Condição esperada não foi atingida dentro do tempo limite.");
}

describe("EditorNota", () => {
  let raiz: Root | null = null;
  let conteiner: HTMLDivElement | null = null;
  let versaoDisco: string | null = "v1";
  let textoDisco = "---\ntags: [teste]\n---\nConteúdo inicial";
  let resultadoSalvar: unknown = { resultado: "gravado", versao: "v3", mtime_ms: 3000 };

  const caminho = "Notas/teste.md";

  let restaurarDispatch: (() => void) | null = null;

  beforeEach(() => {
    // No happy-dom, `Selection.collapse` dispara `selectionchange` sincronamente durante
    // `EditorView.update`, causando reentrância infinita no `DOMObserver` do CodeMirror.
    const dispatchOriginal = document.dispatchEvent.bind(document);
    const spyDispatch = vi.spyOn(document, "dispatchEvent").mockImplementation((evento: Event) => {
      if (evento.type === "selectionchange") return true;
      return dispatchOriginal(evento);
    });
    restaurarDispatch = () => spyDispatch.mockRestore();

    invokeMock.mockReset();
    confirmarMock.mockReset();
    ouvintes.clear();
    versaoDisco = "v1";
    textoDisco = "---\ntags: [teste]\n---\nConteúdo inicial";
    resultadoSalvar = { resultado: "gravado", versao: "v3", mtime_ms: 3000 };
    localStorage.clear();

    invokeMock.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "nota_ler":
          return {
            caminho,
            texto: textoDisco,
            fim_de_linha: "lf",
            bom: false,
            versao: versaoDisco ?? "v1",
            tamanho: textoDisco.length,
            mtime_ms: 1000,
            somente_leitura: false,
            motivo_somente_leitura: null,
          };
        case "nota_versao":
          return versaoDisco === null ? null : { versao: versaoDisco, mtime_ms: 1000 };
        case "nota_salvar":
          return resultadoSalvar;
        case "nota_localizar_movida":
          return null;
        case "propostas_listar":
          return [];
        case "propriedades_ler":
          return {
            existe: true,
            valida: true,
            erro: null,
            itens: [{ chave: "tags", valor: { tipo: "lista", valor: ["teste"] } }],
          };
        case "propriedades_conhecidas":
          return [];
        case "git_editor_contexto":
          return { em_repositorio: false, repositorio_id: null, caminho_relativo: null };
        case "agrupamentos_listar":
        case "segredos_listar":
        case "valores_listar":
        case "pacotes_instalados":
          return [];
        default:
          return null;
      }
    });
  });

  afterEach(() => {
    act(() => {
      raiz?.unmount();
    });
    restaurarDispatch?.();
    restaurarDispatch = null;
    conteiner?.remove();
    raiz = null;
    conteiner = null;
    document.body.innerHTML = "";
  });

  async function montarEditor() {
    conteiner = document.createElement("div");
    document.body.appendChild(conteiner);
    raiz = createRoot(conteiner);

    const aoMudarSituacao = vi.fn();
    act(() => {
      raiz!.render(
        <EditorNota
          caminho={caminho}
          ativo={true}
          mostrarPainelLateral={false}
          aoAbrirNota={vi.fn()}
          aoMudarSituacao={aoMudarSituacao}
        />,
      );
    });

    await aguardar(() => obterEditor(caminho) !== undefined);
    return { aoMudarSituacao };
  }

  function emitirEventoCofre() {
    const lista = ouvintes.get(EVENTO_COFRE) ?? [];
    act(() => {
      for (const cb of lista) {
        cb({ payload: { tudo: true, caminhos: [] } });
      }
    });
  }

  async function colocarEmConflito() {
    const controle = obterEditor(caminho)!;
    act(() => {
      controle.inserirNoCursor?.(" edição local");
    });
    expect(controle.situacao()).toBe("sujo");

    versaoDisco = "v2";
    textoDisco = "---\ntags: [teste]\n---\nAlteração externa";
    emitirEventoCofre();

    await aguardar(() =>
      Boolean(conteiner?.querySelector(".banner-editor-alerta")?.textContent?.includes("alterada fora do app")),
    );
    expect(controle.situacao()).toBe("conflito");
  }

  it("exige confirmação perigosa antes de Manter a minha versão ou Recarregar do disco em conflito e não executa se cancelado", async () => {
    await montarEditor();
    await colocarEmConflito();

    const chamadasSalvarAntes = invokeMock.mock.calls.filter(([c]) => c === "nota_salvar").length;
    const chamadasLerAntes = invokeMock.mock.calls.filter(([c]) => c === "nota_ler").length;

    const botoes = Array.from(
      conteiner!.querySelectorAll<HTMLButtonElement>(".banner-editor-alerta button"),
    );
    const botaoRecarregar = botoes.find((b) => b.textContent?.includes("Recarregar do disco"))!;
    const botaoManter = botoes.find((b) => b.textContent?.includes("Manter a minha versão"))!;
    expect(botaoRecarregar).toBeDefined();
    expect(botaoManter).toBeDefined();

    // Cancelar "Manter a minha versão" não grava em disco.
    confirmarMock.mockResolvedValueOnce(false);
    await act(async () => {
      botaoManter.click();
    });
    expect(confirmarMock).toHaveBeenCalledTimes(1);
    expect(confirmarMock).toHaveBeenLastCalledWith(
      expect.objectContaining({
        perigosa: true,
        mensagem: expect.stringMatching(/sobrescrever/i),
      }),
    );
    expect(invokeMock.mock.calls.filter(([c]) => c === "nota_salvar").length).toBe(chamadasSalvarAntes);
    expect(obterEditor(caminho)!.situacao()).toBe("conflito");

    // Cancelar "Recarregar do disco" não recarrega nem descarta edições locais.
    confirmarMock.mockResolvedValueOnce(false);
    await act(async () => {
      botaoRecarregar.click();
    });
    expect(confirmarMock).toHaveBeenCalledTimes(2);
    expect(confirmarMock).toHaveBeenLastCalledWith(
      expect.objectContaining({
        perigosa: true,
        mensagem: expect.stringMatching(/descartar/i),
      }),
    );
    expect(invokeMock.mock.calls.filter(([c]) => c === "nota_ler").length).toBe(chamadasLerAntes);
    expect(obterEditor(caminho)!.lerTexto?.()).toContain("edição local");
    expect(obterEditor(caminho)!.situacao()).toBe("conflito");

    // Confirmar "Manter a minha versão" grava normalmente.
    confirmarMock.mockResolvedValueOnce(true);
    await act(async () => {
      botaoManter.click();
    });
    await aguardar(() => invokeMock.mock.calls.filter(([c]) => c === "nota_salvar").length === chamadasSalvarAntes + 1);
    expect(obterEditor(caminho)!.situacao()).toBe("limpo");
  });

  it("executa Recarregar do disco somente após confirmação positiva em conflito", async () => {
    await montarEditor();
    await colocarEmConflito();

    const chamadasLerAntes = invokeMock.mock.calls.filter(([c]) => c === "nota_ler").length;
    const botaoRecarregar = Array.from(
      conteiner!.querySelectorAll<HTMLButtonElement>(".banner-editor-alerta button"),
    ).find((b) => b.textContent?.includes("Recarregar do disco"))!;

    confirmarMock.mockResolvedValueOnce(true);
    await act(async () => {
      botaoRecarregar.click();
    });

    await aguardar(() => invokeMock.mock.calls.filter(([c]) => c === "nota_ler").length === chamadasLerAntes + 1);
    expect(obterEditor(caminho)!.lerTexto?.()).toContain("Alteração externa");
    expect(obterEditor(caminho)!.situacao()).toBe("limpo");
  });

  it("desabilita os controles de BarraEdicao, PainelPropriedades e TituloNotaTopo quando situacao === 'apagada'", async () => {
    await montarEditor();

    // Aguarda a leitura inicial das propriedades (debounce de 120 ms).
    await aguardar(() => conteiner?.querySelector(".propriedades-linha") !== null);

    // Simula arquivo apagado no disco.
    versaoDisco = null;
    emitirEventoCofre();
    await aguardar(() => obterEditor(caminho)?.situacao() === "apagada");

    // BarraEdicao: botões de edição ficam desabilitados.
    const botaoNegrito = conteiner!.querySelector<HTMLButtonElement>(
      'button[aria-label="Negrito (Ctrl+B)"]',
    );
    const botaoTitulo = conteiner!.querySelector<HTMLButtonElement>(
      'button[aria-label="Título (H1/H2/H3)"]',
    );
    const botaoTabela = conteiner!.querySelector<HTMLButtonElement>(
      'button[aria-label="Inserir tabela"]',
    );
    expect(botaoNegrito?.disabled).toBe(true);
    expect(botaoTitulo?.disabled).toBe(true);
    expect(botaoTabela?.disabled).toBe(true);

    // Popover "Mais ▾" mantém itens de edição desabilitados.
    const botaoMais = conteiner!.querySelector<HTMLButtonElement>("button.botao-edicao-mais")!;
    act(() => {
      botaoMais.click();
    });
    const itemDesfazer = Array.from(
      document.body.querySelectorAll<HTMLButtonElement>(".barra-mais-popover button.barra-mais-item"),
    ).find((b) => b.textContent?.includes("Desfazer"));
    expect(itemDesfazer?.disabled).toBe(true);

    // PainelPropriedades: campos e botão de remoção desabilitados; adicionar propriedade oculto.
    const campoChave = conteiner!.querySelector<HTMLInputElement>("input.propriedades-chave");
    const selectTipo = conteiner!.querySelector<HTMLSelectElement>("select.propriedades-tipo-select");
    const botaoRemoverProp = conteiner!.querySelector<HTMLButtonElement>("button.propriedades-remover");
    const botaoAdicionarProp = conteiner!.querySelector<HTMLButtonElement>(
      "button.propriedades-adicionar",
    );
    expect(campoChave?.disabled).toBe(true);
    expect(selectTipo?.disabled).toBe(true);
    expect(botaoRemoverProp?.disabled).toBe(true);
    expect(botaoAdicionarProp).toBeNull();

    // TituloNotaTopo: botão de renomear título desabilitado.
    const botaoTituloNota = conteiner!.querySelector<HTMLButtonElement>("button.titulo-nota-botao");
    expect(botaoTituloNota?.disabled).toBe(true);
  });
});
