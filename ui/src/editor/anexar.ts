// Anexar arquivo: escolhe um arquivo no computador, copia para a pasta de anexos do cofre e
// insere o link (ou embed) no cursor do editor.
import type { EditorView } from "@codemirror/view";
import { open } from "@tauri-apps/plugin-dialog";
import { notaAnexar, type AnexoCriado } from "./apiNotas";

/** Caracteres que quebram um wikilink quando aparecem no nome do arquivo. */
const CARACTERES_DE_LINK = /[[\]|#]/;

/**
 * Texto Markdown que aponta para o anexo: `![[nome]]` (embed) para imagem, áudio, vídeo e PDF,
 * `[[nome]]` para os demais. Usa só o nome do arquivo, como o Obsidian faz quando o nome é único.
 * Se o nome contém `[`, `]`, `|` ou `#`, usa o caminho completo relativo ao cofre (ex.:
 * `Anexos/a [1].png`), quando ele existe; sem caminho, usa o nome mesmo assim. Como o núcleo
 * (`nome_de_anexo_seguro`) já troca `[`, `]`, `#`, `^` e `|` por "_", esse caso fica raro (só
 * nomes que não vieram do núcleo).
 */
export function textoDoAnexo(anexo: {
  nome: string;
  eh_midia: boolean;
  caminho?: string;
}): string {
  const alvo =
    CARACTERES_DE_LINK.test(anexo.nome) && anexo.caminho
      ? anexo.caminho
      : anexo.nome;
  return anexo.eh_midia ? `![[${alvo}]]` : `[[${alvo}]]`;
}

/** O que `anexarArquivoNoEditor` usa de fora (substituível nos testes). */
export interface DependenciasAnexar {
  /** Abre o seletor de arquivo; devolve o caminho escolhido ou null se cancelado. */
  escolherArquivo: () => Promise<string | null>;
  /** Copia o arquivo para a pasta de anexos do cofre. */
  anexar: (origem: string) => Promise<AnexoCriado>;
}

/** Dependências reais: diálogo do Tauri e comando `nota_anexar`. */
export const dependenciasReais: DependenciasAnexar = {
  escolherArquivo: async () => {
    const escolha = await open({
      multiple: false,
      directory: false,
      title: "Anexar arquivo",
    });
    return typeof escolha === "string" ? escolha : null;
  },
  anexar: notaAnexar,
};

/**
 * Escolhe um arquivo, copia para a pasta de anexos e insere o link no cursor (substituindo a
 * seleção), deixando o cursor depois do texto. Erros do diálogo ou da API sobem sem alterar o
 * documento.
 */
export async function anexarArquivoNoEditor(
  visao: EditorView,
  deps: DependenciasAnexar = dependenciasReais,
): Promise<"anexado" | "cancelado"> {
  const origem = await deps.escolherArquivo();
  if (origem === null) return "cancelado";
  const anexo = await deps.anexar(origem);
  const texto = textoDoAnexo(anexo);
  // A seleção é lida depois da cópia: o usuário pode ter mexido no editor enquanto isso.
  const { from, to } = visao.state.selection.main;
  visao.dispatch({
    changes: { from, to, insert: texto },
    selection: { anchor: from + texto.length },
    userEvent: "input.anexo",
    scrollIntoView: true,
  });
  return "anexado";
}
