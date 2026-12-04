import { describe, expect, it } from "vitest";
import type { Anexo } from "../apiKanban";
import {
  PREFIXO_IMAGEM_COFRE,
  decodificarAlvoImagem,
  encontrarAnexoAdicionado,
  extrairImagensColadas,
  extrairImagensDaDescricao,
  formatarReferenciaImagem,
  inserirTextoNoCursor,
  prepararMarkdownDescricao,
} from "./descricaoImagens";

describe("descricaoImagens", () => {
  it("extrai imagens coladas de files ou de items como fallback", () => {
    const imgFile = { name: "image.png", type: "image/png" } as File;
    const txtFile = { name: "notas.txt", type: "text/plain" } as File;

    expect(
      extrairImagensColadas({
        files: [txtFile, imgFile] as unknown as FileList,
        items: [] as unknown as DataTransferItemList,
      }),
    ).toEqual([imgFile]);

    const itemImg = {
      kind: "file",
      type: "image/jpeg",
      getAsFile: () => imgFile,
    };
    const itemTexto = {
      kind: "string",
      type: "text/plain",
      getAsFile: () => null,
    };
    expect(
      extrairImagensColadas({
        files: [] as unknown as FileList,
        items: [itemTexto, itemImg] as unknown as DataTransferItemList,
      }),
    ).toEqual([imgFile]);

    expect(extrairImagensColadas(null)).toEqual([]);
  });

  it("localiza o anexo recém-adicionado comparando com a lista anterior", () => {
    const antes: Anexo[] = [{ name: "a.png", path: ".ai-kanban/anexos/Q/AIE-1/a.png" }];
    const novo: Anexo = { name: "b.png", path: ".ai-kanban/anexos/Q/AIE-1/b.png" };
    expect(encontrarAnexoAdicionado(antes, { attachments: [...antes, novo] })).toEqual(novo);
    expect(encontrarAnexoAdicionado([], { attachments: [] })).toBeNull();
  });

  it("formata referência Markdown protegendo espaços no caminho e colchetes no alt", () => {
    expect(
      formatarReferenciaImagem({
        name: "print [1].png",
        path: ".ai-kanban/anexos/Meu Quadro/AIE-31/print [1].png",
      }),
    ).toBe("![print 1.png](<.ai-kanban/anexos/Meu Quadro/AIE-31/print [1].png>)");

    expect(
      formatarReferenciaImagem({
        name: "foto.png",
        path: ".ai-kanban/anexos/Quadro/AIE-31/foto.png",
      }),
    ).toBe("![foto.png](.ai-kanban/anexos/Quadro/AIE-31/foto.png)");
  });

  it("insere texto no cursor respeitando seleção e devolvendo nova posição", () => {
    expect(inserirTextoNoCursor("Antes Depois", 6, 6, "![img](x.png) ")).toEqual({
      texto: "Antes ![img](x.png) Depois",
      cursor: 20,
    });
    expect(inserirTextoNoCursor("Texto antigo", 6, 12, "novo")).toEqual({
      texto: "Texto novo",
      cursor: 10,
    });
  });

  it("prepara Markdown da descrição convertendo wikilinks e embeds de imagem fora de código", () => {
    const bruto = [
      "Veja [[Nota|a nota]] e ![[print.png|Captura]] e ![[foto.jpg|280]].",
      "Não mexa em `![[print.png]]`.",
      "```md",
      "![[print.png]]",
      "```",
    ].join("\n");

    const preparado = prepararMarkdownDescricao(bruto);
    expect(preparado).toContain("[a nota](wikilink:Nota)");
    expect(preparado).toContain(`![Captura](${PREFIXO_IMAGEM_COFRE}print.png)`);
    expect(preparado).toContain(`![foto.jpg](${PREFIXO_IMAGEM_COFRE}foto.jpg#w=280)`);
    expect(preparado).toContain("`![[print.png]]`");
    expect(preparado).toContain("```md\n![[print.png]]\n```");
  });

  it("decodifica alvos internos, externos e inválidos resolvendo nomes pelos anexos", () => {
    const anexos: Anexo[] = [
      {
        name: "image-20261125163000.png",
        path: ".ai-kanban/anexos/Quadro/AIE-31/image-20261125163000.png",
      },
    ];

    expect(
      decodificarAlvoImagem(
        `${PREFIXO_IMAGEM_COFRE}image-20261125163000.png#w=320`,
        anexos,
      ),
    ).toEqual({
      tipo: "cofre",
      alvo: ".ai-kanban/anexos/Quadro/AIE-31/image-20261125163000.png",
      larguraPx: 320,
    });

    expect(
      decodificarAlvoImagem(
        ".ai-kanban/anexos/Quadro/AIE-31/image-20261125163000.png",
        anexos,
      ),
    ).toEqual({
      tipo: "cofre",
      alvo: ".ai-kanban/anexos/Quadro/AIE-31/image-20261125163000.png",
      larguraPx: null,
    });

    expect(decodificarAlvoImagem("https://exemplo.com/a.png", anexos)).toEqual({
      tipo: "externa",
      alvo: "https://exemplo.com/a.png",
      larguraPx: null,
    });

    expect(decodificarAlvoImagem("javascript:alert(1)", anexos)).toEqual({
      tipo: "invalida",
      alvo: "",
      larguraPx: null,
    });
  });

  it("extrai referências de imagem da descrição para o preview ao vivo sem duplicar", () => {
    const anexos: Anexo[] = [
      {
        name: "colada.png",
        path: ".ai-kanban/anexos/Board/AIE-31/colada.png",
      },
    ];
    const texto = [
      "Print 1: ![colada.png](<.ai-kanban/anexos/Board/AIE-31/colada.png>)",
      "Repetido via embed: ![[colada.png|Tela principal]]",
      "Externo: ![Logo](https://exemplo.com/logo.png)",
      "Ignorar não-imagem: ![Nota](Anexos/doc.pdf)",
      "`![ignorar](https://exemplo.com/code.png)`",
    ].join("\n");

    const refs = extrairImagensDaDescricao(texto, anexos);
    expect(refs).toEqual([
      {
        chave: "cofre:.ai-kanban/anexos/Board/AIE-31/colada.png",
        alt: "colada.png",
        srcBruto: ".ai-kanban/anexos/Board/AIE-31/colada.png",
        alvo: ".ai-kanban/anexos/Board/AIE-31/colada.png",
        tipo: "cofre",
        larguraPx: null,
      },
      {
        chave: "externa:https://exemplo.com/logo.png",
        alt: "Logo",
        srcBruto: "https://exemplo.com/logo.png",
        alvo: "https://exemplo.com/logo.png",
        tipo: "externa",
        larguraPx: null,
      },
    ]);
  });
});
