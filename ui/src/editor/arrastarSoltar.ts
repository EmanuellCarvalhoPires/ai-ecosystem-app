/*
 * Arrastar e soltar arquivos no editor de notas:
 * - Do Windows Explorer: grava na pasta de anexos do cofre (`nota_anexar_bytes`)
 *   e insere `![[arquivo]]` no ponto onde foi solto.
 * - Da árvore lateral do cofre: não duplica o arquivo; insere `![[arquivo]]`
 *   para arquivos em geral e `[[nota]]` (ou `![[nota]]` com Shift) para `.md`.
 */
import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import type { EntradaArvore } from "../navegacao/apiNavegacao";
import type { AnexoCriado } from "./apiNotas";

/** Caracteres que quebram um wikilink quando aparecem no nome curto do arquivo. */
const CARACTERES_DE_LINK = /[[\]|#]/;

const CLASSE_ARRASTANDO_SOBRE = "editor-nota-soltando";

/** Texto inserido ao soltar um arquivo copiado do Windows Explorer. */
export function textoDoAnexoSolto(anexo: { nome: string; caminho?: string }): string {
  const alvo = CARACTERES_DE_LINK.test(anexo.nome) && anexo.caminho ? anexo.caminho : anexo.nome;
  return `![[${alvo}]]`;
}

/**
 * Monta o wikilink ou embed de um arquivo vindo da árvore lateral do cofre.
 * Notas `.md` entram como `[[nota]]` (ou `![[nota]]` com Shift); demais arquivos
 * entram sempre como `![[arquivo]]`. Usa nome curto quando único no cofre.
 */
export function textoDoArquivoDaArvore(
  caminhoNoCofre: string,
  shiftPressionado: boolean,
  entradas?: readonly Pick<EntradaArvore, "caminho" | "eh_pasta">[],
): string {
  const normalizado = caminhoNoCofre.replace(/\\/g, "/").replace(/^\/+/, "");
  const ultimo = normalizado.slice(normalizado.lastIndexOf("/") + 1);
  const ehNotaMd = /\.md$/i.test(ultimo);

  let duplicado = false;
  if (entradas) {
    let ocorrencias = 0;
    const procurado = ultimo.toLowerCase();
    for (const entrada of entradas) {
      if (entrada.eh_pasta) continue;
      const nomeEntrada = entrada.caminho.slice(entrada.caminho.lastIndexOf("/") + 1).toLowerCase();
      if (nomeEntrada === procurado) {
        ocorrencias++;
        if (ocorrencias > 1) {
          duplicado = true;
          break;
        }
      }
    }
  }

  const usarCaminhoCompleto = duplicado || CARACTERES_DE_LINK.test(ultimo);
  const bruto = usarCaminhoCompleto ? normalizado : ultimo;
  const alvo = ehNotaMd ? bruto.replace(/\.md$/i, "") : bruto;
  const usarEmbed = !ehNotaMd || shiftPressionado;
  return usarEmbed ? `![[${alvo}]]` : `[[${alvo}]]`;
}

/** Insere texto na posição indicada do editor, atualizando seleção e rolagem. */
export function inserirTextoNoPonto(visao: EditorView, posicao: number, texto: string): void {
  const segura = Math.max(0, Math.min(posicao, visao.state.doc.length));
  visao.dispatch({
    changes: { from: segura, to: segura, insert: texto },
    selection: { anchor: segura + texto.length },
    userEvent: "input.drop",
    scrollIntoView: true,
  });
}

export interface DependenciasArrastarSoltar {
  somenteLeitura: () => boolean;
  anexarBytes: (arquivo: File) => Promise<AnexoCriado>;
  listarArvore: () => Promise<EntradaArvore[]>;
  aoAvisar: (mensagem: string) => void;
}

export type ResultadoSoltura = "anexado" | "inserido-cofre" | "ignorado" | "somente-leitura";

/** Processa uma soltura de arquivos (Explorer) ou texto (árvore lateral / texto comum). */
export async function processarSolturaNoEditor(
  visao: EditorView,
  posicao: number,
  dados: {
    arquivos: readonly File[];
    textoPlano: string;
    shiftPressionado: boolean;
  },
  deps: DependenciasArrastarSoltar,
): Promise<ResultadoSoltura> {
  if (deps.somenteLeitura()) {
    deps.aoAvisar("A nota está somente leitura e não aceita alterações.");
    return "somente-leitura";
  }

  if (dados.arquivos.length > 0) {
    const insercoes: string[] = [];
    for (const arquivo of dados.arquivos) {
      try {
        const criado = await deps.anexarBytes(arquivo);
        insercoes.push(textoDoAnexoSolto(criado));
      } catch (erro) {
        const msg = erro instanceof Error ? erro.message : String(erro);
        deps.aoAvisar(`Não foi possível anexar ${arquivo.name}: ${msg}`);
      }
    }
    if (insercoes.length > 0) {
      inserirTextoNoPonto(visao, posicao, insercoes.join("\n"));
      visao.focus();
      return "anexado";
    }
    return "ignorado";
  }

  const textoBruto = dados.textoPlano;
  const candidato = textoBruto.trim().replace(/\\/g, "/");
  if (candidato && !candidato.includes("\n")) {
    try {
      const entradas = await deps.listarArvore();
      const entrada = entradas.find((e) => e.caminho === candidato);
      if (entrada) {
        if (entrada.eh_pasta) return "ignorado";
        const link = textoDoArquivoDaArvore(entrada.caminho, dados.shiftPressionado, entradas);
        inserirTextoNoPonto(visao, posicao, link);
        visao.focus();
        return "inserido-cofre";
      }
    } catch {
      // Sem acesso à árvore: segue como texto comum abaixo.
    }
  }

  if (textoBruto !== "") {
    inserirTextoNoPonto(visao, posicao, textoBruto);
    visao.focus();
  }
  return "ignorado";
}

function efeitoDeSolturaPermitido(dt: DataTransfer): DataTransfer["dropEffect"] {
  const permitido = dt.effectAllowed;
  if (permitido === "move") return "move";
  if (permitido === "link") return "link";
  return "copy";
}

/** Extensão do CodeMirror que aceita soltura de arquivos do Explorer e da árvore do cofre. */
export function extensaoArrastarSoltar(deps: DependenciasArrastarSoltar): Extension {
  let arrastoInterno = false;

  const limparDestaque = (visao: EditorView) => {
    visao.dom.classList.remove(CLASSE_ARRASTANDO_SOBRE);
  };

  return EditorView.domEventHandlers({
    dragstart() {
      arrastoInterno = true;
      return false;
    },
    dragend(_evento, visao) {
      arrastoInterno = false;
      limparDestaque(visao);
      return false;
    },
    dragover(evento, visao) {
      if (arrastoInterno) return false;
      const dt = evento.dataTransfer;
      if (!dt) return false;
      const tipos = Array.from(dt.types ?? []);
      if (!tipos.includes("Files") && !tipos.includes("text/plain")) return false;
      evento.preventDefault();
      dt.dropEffect = efeitoDeSolturaPermitido(dt);
      if (!deps.somenteLeitura()) {
        visao.dom.classList.add(CLASSE_ARRASTANDO_SOBRE);
      }
      return true;
    },
    dragleave(evento, visao) {
      const destino = evento.relatedTarget;
      if (destino instanceof Node && visao.dom.contains(destino)) return false;
      limparDestaque(visao);
      return false;
    },
    drop(evento, visao) {
      limparDestaque(visao);
      if (arrastoInterno) {
        arrastoInterno = false;
        return false;
      }
      const dt = evento.dataTransfer;
      if (!dt) return false;

      const arquivos = Array.from(dt.files ?? []);
      const textoPlano = dt.getData("text/plain");
      if (arquivos.length === 0 && !textoPlano) return false;

      evento.preventDefault();
      evento.stopPropagation();

      const posicao =
        visao.posAtCoords({ x: evento.clientX, y: evento.clientY }, false) ??
        visao.state.selection.main.head;
      const shiftPressionado = evento.shiftKey;

      void processarSolturaNoEditor(
        visao,
        posicao,
        { arquivos, textoPlano, shiftPressionado },
        deps,
      );
      return true;
    },
  });
}
