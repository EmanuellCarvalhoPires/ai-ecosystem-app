import { CompletionContext, type Completion } from "@codemirror/autocomplete";
import { EditorState, type TransactionSpec } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import type { SugestaoLink, TituloNota } from "./apiNotas";
import {
  alvoDoWikilinkEm,
  contextoDoLink,
  fonteLinks,
  textoDeAplicacao,
  type ApiLinks,
} from "./wikilinks";

/** Api falsa que registra as chamadas recebidas. */
function apiFalsa(opcoes: {
  sugestoes?: SugestaoLink[];
  caminho?: string | null;
  titulos?: TituloNota[];
}) {
  const chamadas = {
    sugerir: [] as [string, string, number][],
    resolver: [] as [string, string][],
    titulos: [] as string[],
  };
  const api: ApiLinks = {
    async sugerir(consulta, origem, limite) {
      chamadas.sugerir.push([consulta, origem, limite]);
      return opcoes.sugestoes ?? [];
    },
    async resolver(link, origem) {
      chamadas.resolver.push([link, origem]);
      return opcoes.caminho === undefined ? null : opcoes.caminho;
    },
    async titulos(caminho) {
      chamadas.titulos.push(caminho);
      return opcoes.titulos ?? [];
    },
  };
  return { api, chamadas };
}

/** Contexto de autocompletar com o cursor no marcador "|" do texto (removido do documento). */
function contextoEm(texto: string): CompletionContext {
  const pos = texto.indexOf("|");
  const doc = texto.slice(0, pos) + texto.slice(pos + 1);
  return new CompletionContext(EditorState.create({ doc }), pos, false);
}

describe("wikilinks", () => {
  it("contexto detecta colchetes abertos antes do cursor", () => {
    expect(contextoDoLink("veja [[")).toEqual({ modo: "nota", consulta: "" });
    expect(contextoDoLink("veja [[Not")).toEqual({ modo: "nota", consulta: "Not" });
    expect(contextoDoLink("[[a]] e [[Out ro")).toEqual({ modo: "nota", consulta: "Out ro" });
  });

  it("contexto ignora texto sem colchetes abertos ou já fechados", () => {
    expect(contextoDoLink("sem colchetes")).toBeNull();
    expect(contextoDoLink("um [colchete simples")).toBeNull();
    expect(contextoDoLink("[[Nota]] depois")).toBeNull();
    expect(contextoDoLink("[[Nota]] e [[")).toEqual({ modo: "nota", consulta: "" });
  });

  it("contexto com barra vertical não sugere", () => {
    expect(contextoDoLink("[[Nota|ap")).toBeNull();
    expect(contextoDoLink("[[Nota#Seção|ap")).toBeNull();
  });

  it("contexto com cerquilha vira modo seção", () => {
    expect(contextoDoLink("[[Nota#Se")).toEqual({ modo: "secao", nota: "Nota", consulta: "Se" });
    expect(contextoDoLink("[[#")).toEqual({ modo: "secao", nota: "", consulta: "" });
    // Referência de bloco não sugere.
    expect(contextoDoLink("[[Nota#^bl")).toBeNull();
  });

  it("aplicação não duplica os colchetes de fechamento", () => {
    expect(textoDeAplicacao("Nota", "]] resto")).toEqual({ inserir: "Nota", deslocamento: 6 });
    expect(textoDeAplicacao("Nota", "]]")).toEqual({ inserir: "Nota", deslocamento: 6 });
  });

  it("aplicação acrescenta os colchetes e avança o cursor", () => {
    expect(textoDeAplicacao("Nota", "")).toEqual({ inserir: "Nota]]", deslocamento: 6 });
    expect(textoDeAplicacao("Nota", " resto")).toEqual({ inserir: "Nota]]", deslocamento: 6 });
    expect(textoDeAplicacao("Nota", "]")).toEqual({ inserir: "Nota]]", deslocamento: 6 });
  });

  it("aplicação de apelido mantém a barra", () => {
    expect(textoDeAplicacao("Nota|Apelido", "")).toEqual({
      inserir: "Nota|Apelido]]",
      deslocamento: 14,
    });
    expect(textoDeAplicacao("Nota|Apelido", "]]")).toEqual({
      inserir: "Nota|Apelido",
      deslocamento: 14,
    });
  });

  it("clique em texto bruto acha o wikilink sob o cursor", () => {
    const linha = "veja [[Nota#Seção|apelido]] e [[Outra]] fim";
    expect(alvoDoWikilinkEm(linha, 5)).toBe("Nota#Seção");
    expect(alvoDoWikilinkEm(linha, 12)).toBe("Nota#Seção");
    expect(alvoDoWikilinkEm(linha, 27)).toBe("Nota#Seção");
    expect(alvoDoWikilinkEm(linha, 33)).toBe("Outra");
  });

  it("clique fora de wikilink devolve null", () => {
    const linha = "veja [[Nota]] e texto";
    expect(alvoDoWikilinkEm(linha, 2)).toBeNull();
    expect(alvoDoWikilinkEm(linha, 18)).toBeNull();
    expect(alvoDoWikilinkEm("sem links", 3)).toBeNull();
  });

  it("fonte de links usa a api e converte as opções", async () => {
    const { api, chamadas } = apiFalsa({
      sugestoes: [
        {
          texto_link: "Pasta/Nota",
          exibicao: "Nota",
          caminho: "C:/cofre/Pasta/Nota.md",
          pasta: "Pasta",
          alias: null,
        },
        {
          texto_link: "Raiz",
          exibicao: "Raiz",
          caminho: "C:/cofre/Raiz.md",
          pasta: "",
          alias: null,
        },
      ],
    });
    const fonte = fonteLinks(api, () => "origem.md");
    const resultado = await fonte(contextoEm("veja [[No|"));
    expect(chamadas.sugerir).toEqual([["No", "origem.md", 20]]);
    expect(resultado).not.toBeNull();
    expect(resultado?.from).toBe(7);
    expect(resultado?.filter).toBe(false);
    const opcoes = resultado?.options as Completion[];
    expect(opcoes.map((o) => o.label)).toEqual(["Nota", "Raiz"]);
    expect(opcoes.map((o) => o.detail)).toEqual(["Pasta", undefined]);

    // Aplicar a primeira opção substitui a consulta e fecha com "]]".
    let estado = EditorState.create({ doc: "veja [[No" });
    const falsa = {
      state: estado,
      dispatch(spec: TransactionSpec) {
        estado = estado.update(spec).state;
        falsa.state = estado;
      },
    };
    const visao = falsa as unknown as EditorView;
    const aplicar = opcoes[0].apply as (
      v: EditorView,
      c: Completion,
      de: number,
      ate: number,
    ) => void;
    aplicar(visao, opcoes[0], 7, 9);
    expect(estado.doc.toString()).toBe("veja [[Pasta/Nota]]");
    expect(estado.selection.main.head).toBe(estado.doc.length);
  });

  it("fonte de links em modo seção lista os títulos da nota resolvida", async () => {
    const { api, chamadas } = apiFalsa({
      caminho: "C:/cofre/Nota.md",
      titulos: [
        { nivel: 1, texto: "Introdução" },
        { nivel: 2, texto: "Detalhes" },
      ],
    });
    const fonte = fonteLinks(api, () => "origem.md");
    const resultado = await fonte(contextoEm("[[Nota#De|"));
    expect(chamadas.resolver).toEqual([["Nota", "origem.md"]]);
    expect(chamadas.titulos).toEqual(["C:/cofre/Nota.md"]);
    expect(resultado?.from).toBe(7);
    expect(resultado?.filter).toBe(true);
    const opcoes = resultado?.options as Completion[];
    expect(opcoes.map((o) => o.label)).toEqual(["Introdução", "Detalhes"]);
    expect(opcoes.map((o) => o.detail)).toEqual(["#", "##"]);

    // Nota vazia (referência à própria nota) usa a origem.
    await fonte(contextoEm("[[#|"));
    expect(chamadas.resolver[1]).toEqual(["origem.md", "origem.md"]);

    // Nota que não resolve não gera sugestões.
    const semNota = apiFalsa({ caminho: null });
    const vazio = await fonteLinks(semNota.api, () => "origem.md")(contextoEm("[[Nada#|"));
    expect(vazio).toBeNull();
  });

  it("fonte de links fora de colchetes devolve null", async () => {
    const { api, chamadas } = apiFalsa({});
    const fonte = fonteLinks(api, () => "origem.md");
    expect(await fonte(contextoEm("texto comum|"))).toBeNull();
    expect(await fonte(contextoEm("[[Nota]] fim|"))).toBeNull();
    expect(chamadas.sugerir).toEqual([]);
    expect(chamadas.resolver).toEqual([]);
  });
});
