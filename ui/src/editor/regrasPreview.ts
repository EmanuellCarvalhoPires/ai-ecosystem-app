import type { SyntaxNode, SyntaxNodeRef, Tree } from "@lezer/common";
import { analisarAbertura, ehTagDeLinha, nomeDoFechamento } from "./htmlSeguro";
import type { AberturaHtml, AlinhamentoHtml, TagHtml } from "./htmlSeguro";
import { ehUrlExterna, normalizarUrlSolta } from "../links/urls";

/*
 * Regras do live preview, sem dependência do DOM nem de @codemirror/view:
 * recebem o documento, a árvore sintática e as seleções e devolvem marcas
 * simples. O adaptador (livePreview.ts) converte as marcas em decorações.
 */

/** Intervalo de posições do documento (from inclusivo, to exclusivo). */
export interface Faixa {
  from: number;
  to: number;
}

/** Linha do documento (o Line do @codemirror/state satisfaz). */
export interface LinhaDoc {
  from: number;
  to: number;
  number: number;
}

/** Documento mínimo usado pelas regras (o Text do @codemirror/state satisfaz). */
export interface Documento {
  length: number;
  sliceString(de: number, ate: number): string;
  lineAt(pos: number): LinhaDoc;
}

export type ModoEditor = "preview" | "fonte";

export interface OpcoesPreview {
  modo: ModoEditor;
  /** Diz se o alvo (sem a seção) existe; undefined = ainda não se sabe. */
  resolvido?: (alvo: string) => boolean | undefined;
}

export type MarcaPreview =
  | { tipo: "ocultar"; de: number; ate: number }
  | { tipo: "classe"; de: number; ate: number; classe: string; atributos?: Record<string, string> }
  | { tipo: "linha"; posicao: number; classe: string; atributos?: Record<string, string> } // posicao = início da linha
  | { tipo: "tarefa"; de: number; ate: number; marcada: boolean; rotulo?: string }
  | { tipo: "marcador"; de: number; ate: number }
  | { tipo: "regua"; de: number; ate: number }
  | { tipo: "frontmatter"; de: number; ate: number }
  /**
   * Botão de copiar de um bloco de código cercado (só no modo preview).
   * `posicao` = início de uma linha VISÍVEL do bloco (a de abertura quando a cerca
   * aparece; a primeira de código quando a cerca está colapsada), onde o widget
   * é ancorado; `de`/`ate` = texto interno, sem as cercas nem a quebra final.
   */
  | { tipo: "copiar"; posicao: number; de: number; ate: number; linguagem: string | null }
  /**
   * Ícone e título padrão (ou seta de recolher) de um callout na primeira linha,
   * substituindo `[!tipo]` (e o sinal `+`/`-`) quando o cursor está fora da linha.
   */
  | {
      tipo: "calloutCabecalho";
      de: number;
      ate: number;
      tipoCallout: string;
      tituloPadrao: string | null;
      colapso: "aberto" | "fechado" | null;
      posicaoSinal: number | null;
    }
  /**
   * Widget de imagem ou nota embutida (`![[...]]` ou `![alt](caminho)`), exibido
   * logo após o fim do link quando o cursor não toca o elemento.
   */
  | {
      tipo: "embedMidia";
      posicao: number;
      alvo: string;
      legenda: string | null;
      larguraPx: number | null;
      ehImagemMarkdown: boolean;
    }
  /**
   * Mini card inline de uma URL solta (AIE-41), no lugar do texto da URL quando o
   * cursor não toca o trecho. `url` já vem normalizada (http, https ou mailto).
   */
  | { tipo: "chipLink"; de: number; ate: number; url: string };

/** Geometria de um bloco de código cercado (FencedCode). */
interface LimitesDoBloco {
  /** Linha da cerca de abertura. */
  abertura: LinhaDoc;
  /** Linha da cerca de fechamento; null se o bloco não foi fechado. */
  fechamento: LinhaDoc | null;
  /** Número da última linha de código; igual ao da abertura se não há código. */
  ultimaCodigo: number;
  /** Texto interno: do início da primeira linha de código ao fim da última. */
  de: number;
  ate: number;
  /** Texto do CodeInfo, ou null. */
  linguagem: string | null;
}

/** Calcula a geometria de um FencedCode; sem fechamento, o fim do nó é o fim do conteúdo. */
function limitesDoBloco(doc: Documento, no: SyntaxNode): LimitesDoBloco {
  const abertura = doc.lineAt(no.from);
  const partes = filhos(no);
  const cercas = partes.filter((f) => f.name === "CodeMark");
  const fechamento = cercas.length >= 2 ? doc.lineAt(cercas[cercas.length - 1].from) : null;
  const info = partes.find((f) => f.name === "CodeInfo");
  const linguagemBruta = info ? doc.sliceString(info.from, info.to).trim() : "";
  const de = Math.min(abertura.to + 1, doc.length);
  const fimBruto = fechamento ? fechamento.from - 1 : Math.min(no.to, doc.length);
  return {
    abertura,
    fechamento,
    ultimaCodigo: fechamento ? fechamento.number - 1 : doc.lineAt(no.to).number,
    de,
    ate: Math.max(de, fimBruto),
    linguagem: linguagemBruta === "" ? null : linguagemBruta,
  };
}

/** Texto interno de um bloco de código cercado (FencedCode), sem as cercas. */
export function textoInternoDoBloco(doc: Documento, no: SyntaxNode): string {
  const { de, ate } = limitesDoBloco(doc, no);
  return doc.sliceString(de, ate);
}

/** Nome das marcas de cada elemento inline delimitado. */
const MARCAS_INLINE: Record<string, { marca: string; classe: string }> = {
  StrongEmphasis: { marca: "EmphasisMark", classe: "cm-aie-negrito" },
  Emphasis: { marca: "EmphasisMark", classe: "cm-aie-italico" },
  Strikethrough: { marca: "StrikethroughMark", classe: "cm-aie-tachado" },
  Destaque: { marca: "DestaqueMarca", classe: "cm-aie-destaque" },
};

/** Classe do miolo de cada tag HTML inline da lista fechada. */
const CLASSES_HTML: Record<Exclude<TagHtml, "center" | "p">, string> = {
  u: "cm-aie-sublinhado",
  sup: "cm-aie-sup",
  sub: "cm-aie-sub",
  mark: "cm-aie-marca-cor",
  font: "cm-aie-fonte-cor",
};

/** Classe de linha de cada alinhamento (center e p align). */
const CLASSES_ALINHAMENTO: Record<AlinhamentoHtml, string> = {
  center: "cm-aie-alinhar-centro",
  left: "cm-aie-alinhar-esquerda",
  right: "cm-aie-alinhar-direita",
  justify: "cm-aie-alinhar-justificar",
};

/** Classe esmaecida das tags HTML visíveis (cursor no elemento ou modo fonte). */
const CLASSE_HTML_MARCA = "cm-aie-html-marca";

/** Primeira linha de um callout, depois do "> ". */
const REGEX_CALLOUT = /^\[!([\w-]+)\]([+-]?)\s*(.*)$/;

/** Texto exato do marcador de callout, que o Lezer lê como link. */
const REGEX_MARCADOR_CALLOUT = /^\[![\w-]+\]$/;

/** Filhos diretos de um nó. */
function filhos(no: SyntaxNode): SyntaxNode[] {
  const lista: SyntaxNode[] = [];
  for (let filho = no.firstChild; filho; filho = filho.nextSibling) lista.push(filho);
  return lista;
}

/** Diz se o nó tem um ancestral com o nome dado. */
function temAncestral(no: SyntaxNode, nome: string): boolean {
  for (let pai = no.parent; pai; pai = pai.parent) {
    if (pai.name === nome) return true;
  }
  return false;
}

/** Chave de uma marca para ordenação. */
function posicaoDaMarca(marca: MarcaPreview): number {
  return marca.tipo === "linha" || marca.tipo === "copiar" || marca.tipo === "embedMidia"
    ? marca.posicao
    : marca.de;
}

/** Chave textual estável de uma marca, para descartar repetições exatas. */
function chaveDaMarca(marca: MarcaPreview): string {
  const partes: string[] = [marca.tipo];
  if (marca.tipo === "linha") partes.push(String(marca.posicao));
  else if (marca.tipo === "embedMidia") {
    partes.push(
      String(marca.posicao),
      marca.alvo,
      marca.legenda ?? "",
      String(marca.larguraPx ?? ""),
      String(marca.ehImagemMarkdown),
    );
  } else partes.push(String(marca.de), String(marca.ate));
  if (marca.tipo === "classe" || marca.tipo === "linha") {
    partes.push(marca.classe);
    if (marca.atributos) {
      const chaves = Object.keys(marca.atributos).sort();
      for (const chave of chaves) partes.push(`${chave}=${marca.atributos[chave]}`);
    }
  }
  if (marca.tipo === "tarefa") partes.push(String(marca.marcada));
  if (marca.tipo === "chipLink") partes.push(marca.url);
  if (marca.tipo === "copiar") partes.push(String(marca.posicao), marca.linguagem ?? "");
  if (marca.tipo === "calloutCabecalho") {
    partes.push(
      marca.tipoCallout,
      marca.tituloPadrao ?? "",
      marca.colapso ?? "",
      String(marca.posicaoSinal ?? ""),
    );
  }
  return partes.join("\u0000");
}

/** Alguma faixa da lista toca o intervalo `[de, ate]` (inclusive nas bordas). */
export function faixaTocada(de: number, ate: number, faixas: readonly Faixa[]): boolean {
  return faixas.some((f) => f.from <= ate && f.to >= de);
}

/**
 * Decide se uma tabela em `[tabela.from, tabela.to]` deve aparecer em texto
 * bruto (sem widget) por ser tocada por alguma proposta ou seleção.
 */
export function tabelaDeveFicarBruta(
  tabela: Faixa,
  propostas: readonly Faixa[],
  selecoes: readonly Faixa[] = [],
): boolean {
  return (
    faixaTocada(tabela.from, tabela.to, propostas) ||
    faixaTocada(tabela.from, tabela.to, selecoes)
  );
}

/**
 * Calcula as marcas do live preview.
 *
 * `faixa` limita a travessia da árvore (null = documento todo). A lista sai
 * ordenada pela posição inicial e sem repetições exatas.
 */
export function calcularMarcas(
  doc: Documento,
  arvore: Tree,
  selecoes: readonly Faixa[],
  faixa: Faixa | null,
  opcoes: OpcoesPreview,
): MarcaPreview[] {
  const marcas: MarcaPreview[] = [];
  const preview = opcoes.modo === "preview";
  // Nível de lista por início de linha (o item mais interno prevalece).
  const niveisDeLista = new Map<number, number>();

  const texto = (de: number, ate: number): string => doc.sliceString(de, ate);

  /** Alguma seleção toca o intervalo (inclusive nas bordas). */
  const toca = (de: number, ate: number): boolean =>
    selecoes.some((s) => s.from <= ate && s.to >= de);

  /** Alguma seleção toca a linha que contém a posição. */
  const tocaLinha = (pos: number): boolean => {
    const linha = doc.lineAt(pos);
    return toca(linha.from, linha.to);
  };

  /** Avança sobre espaços e tabulações, sem passar do fim da linha. */
  const fimDosEspacos = (pos: number, maximo = Infinity): number => {
    const fimDaLinha = doc.lineAt(pos).to;
    let i = pos;
    while (i < fimDaLinha && i - pos < maximo) {
      const c = texto(i, i + 1);
      if (c !== " " && c !== "\t") break;
      i++;
    }
    return i;
  };

  const ocultar = (de: number, ate: number): void => {
    if (de < ate) marcas.push({ tipo: "ocultar", de, ate });
  };

  const classe = (
    de: number,
    ate: number,
    nome: string,
    atributos?: Record<string, string>,
  ): void => {
    if (de >= ate) return;
    marcas.push(atributos ? { tipo: "classe", de, ate, classe: nome, atributos } : { tipo: "classe", de, ate, classe: nome });
  };

  const linha = (posicao: number, nome: string, atributos?: Record<string, string>): void => {
    marcas.push(atributos ? { tipo: "linha", posicao, classe: nome, atributos } : { tipo: "linha", posicao, classe: nome });
  };

  /**
   * Percorre as linhas do intervalo [de, ate], limitadas à faixa visível.
   * O callback recebe a linha e se ela é a primeira ou a última do intervalo.
   */
  const paraCadaLinha = (
    de: number,
    ate: number,
    callback: (l: LinhaDoc, primeira: boolean, ultima: boolean) => void,
  ): void => {
    const numeroInicial = doc.lineAt(de).number;
    const numeroFinal = doc.lineAt(ate).number;
    const inicio = faixa ? Math.max(de, Math.min(faixa.from, doc.length)) : de;
    const fim = faixa ? Math.min(ate, Math.max(faixa.to, 0)) : ate;
    if (inicio > fim) return;
    let atual = doc.lineAt(inicio);
    for (;;) {
      callback(atual, atual.number === numeroInicial, atual.number === numeroFinal);
      if (atual.to >= fim || atual.to >= doc.length) break;
      atual = doc.lineAt(atual.to + 1);
    }
  };

  /**
   * Bloco de código cercado: classes de linha e das cercas, nada mais dentro.
   *
   * No preview, fora do cursor as linhas das cercas ganham `cm-aie-codigo-cerca-linha`
   * (o CSS colapsa a linha; o texto continua no documento) e os cantos arredondados
   * passam para a primeira e a última linha de código (`-topo`/`-base`). Com o cursor
   * no bloco as cercas ficam visíveis (`-inicio`/`-fim`). Bloco sem código não colapsa
   * (sumiria por inteiro) e bloco sem fechamento não tem linha de fechamento a colapsar.
   * O botão de copiar (marca `copiar`) só existe no preview.
   */
  const tratarCodigoCercado = (no: SyntaxNode, comBotao: boolean): void => {
    const limites = limitesDoBloco(doc, no);
    const { abertura, fechamento, ultimaCodigo } = limites;
    const haCodigo = ultimaCodigo > abertura.number;
    const fimDoBloco = fechamento ? fechamento.to : doc.lineAt(no.to).to;
    const colapsado = comBotao && haCodigo && !toca(abertura.from, fimDoBloco);
    paraCadaLinha(no.from, no.to, (l) => {
      linha(l.from, "cm-aie-codigo");
      if (l.number === abertura.number) {
        linha(l.from, "cm-aie-codigo-inicio");
        if (!fechamento && !haCodigo) linha(l.from, "cm-aie-codigo-fim");
        if (colapsado) linha(l.from, "cm-aie-codigo-cerca-linha");
        return;
      }
      if (fechamento && l.number === fechamento.number) {
        linha(l.from, "cm-aie-codigo-fim");
        if (colapsado) linha(l.from, "cm-aie-codigo-cerca-linha");
        return;
      }
      if (colapsado) {
        if (l.number === abertura.number + 1) linha(l.from, "cm-aie-codigo-topo");
        if (l.number === ultimaCodigo) linha(l.from, "cm-aie-codigo-base");
      } else if (!fechamento && l.number === ultimaCodigo) {
        // Sem fechamento a última linha de código fecha o bloco.
        linha(l.from, "cm-aie-codigo-fim");
      }
    });
    if (comBotao) {
      marcas.push({
        tipo: "copiar",
        // A linha de abertura colapsada não aparece: ancora na primeira de código.
        posicao: colapsado ? Math.min(abertura.to + 1, doc.length) : abertura.from,
        de: limites.de,
        ate: limites.ate,
        linguagem: limites.linguagem,
      });
    }
    for (const filho of filhos(no)) {
      if (filho.name === "CodeMark" || filho.name === "CodeInfo") {
        classe(filho.from, filho.to, "cm-aie-codigo-cerca");
      }
    }
  };

  const tratarTabela = (no: SyntaxNode): void => {
    paraCadaLinha(no.from, no.to, (l) => linha(l.from, "cm-aie-tabela"));
  };

  /**
   * Abertura e fechamento de um nó HtmlFormatacao, relidos do documento e
   * validados de novo (htmlSeguro.ts); null se algo não confere.
   */
  const lerHtml = (
    no: SyntaxNode,
  ): { abre: SyntaxNode; fecha: SyntaxNode; abertura: AberturaHtml } | null => {
    const partes = filhos(no);
    const abre = partes.find((f) => f.name === "HtmlAbre");
    const fecha = partes.find((f) => f.name === "HtmlFecha");
    if (!abre || !fecha) return null;
    const abertura = analisarAbertura(texto(abre.from, abre.to));
    if (!abertura || nomeDoFechamento(texto(fecha.from, fecha.to)) !== abertura.tag) return null;
    return { abre, fecha, abertura };
  };

  /**
   * HTML inline da lista fechada (preview). Fora do cursor as tags somem; com o
   * cursor elas aparecem esmaecidas e o miolo mantém o efeito. center e p align
   * (linha inteira) viram classe de linha; u, sup, sub, mark e font, classe no
   * miolo. O `style` só vem de estiloDeFundo/estiloDeCorFonte (já validado).
   */
  const tratarHtml = (no: SyntaxNode): void => {
    const lido = lerHtml(no);
    if (!lido) return;
    const { abre, fecha, abertura } = lido;
    const tag = abertura.tag;
    let tocado: boolean;
    if (ehTagDeLinha(tag)) {
      if (!abertura.alinhamento) return;
      linha(doc.lineAt(no.from).from, CLASSES_ALINHAMENTO[abertura.alinhamento]);
      // Elemento de linha inteira: mesma regra dos títulos (cursor na linha).
      tocado = tocaLinha(no.from);
    } else {
      const nomeClasse = CLASSES_HTML[tag];
      if (abertura.estilo) classe(abre.to, fecha.from, nomeClasse, { style: abertura.estilo });
      else classe(abre.to, fecha.from, nomeClasse);
      tocado = toca(no.from, no.to);
    }
    if (tocado) {
      classe(abre.from, abre.to, CLASSE_HTML_MARCA);
      classe(fecha.from, fecha.to, CLASSE_HTML_MARCA);
    } else {
      ocultar(abre.from, abre.to);
      ocultar(fecha.from, fecha.to);
    }
  };

  /** Modo fonte: só classes que ajudam a ler o texto cru. */
  const entrarFonte = (ref: SyntaxNodeRef): boolean | void => {
    const no = ref.node;
    switch (ref.name) {
      case "Frontmatter":
        paraCadaLinha(no.from, no.to, (l) => linha(l.from, "cm-aie-frontmatter-fonte"));
        return false;
      case "FencedCode":
        tratarCodigoCercado(no, false);
        return false;
      case "InlineCode":
        return false;
      case "Table":
        tratarTabela(no);
        return;
      case "HtmlFormatacao": {
        // Só as tags esmaecidas: nada oculto e nenhum estilo no miolo.
        const lido = lerHtml(no);
        if (lido) {
          classe(lido.abre.from, lido.abre.to, CLASSE_HTML_MARCA);
          classe(lido.fecha.from, lido.fecha.to, CLASSE_HTML_MARCA);
        }
        return;
      }
    }
  };

  /** Título ATX: classe de linha e # oculto fora do cursor. */
  const tratarTituloAtx = (no: SyntaxNode, nivel: number): void => {
    const linhaDoTitulo = doc.lineAt(no.from);
    linha(linhaDoTitulo.from, `cm-aie-h${nivel}`);
    if (tocaLinha(no.from)) return;
    const marcasDoTitulo = filhos(no).filter((f) => f.name === "HeaderMark");
    marcasDoTitulo.forEach((marca, indice) => {
      if (indice === 0) {
        ocultar(marca.from, fimDosEspacos(marca.to));
      } else {
        // Sequência de fechamento ("# Título ##"): some junto com os espaços antes.
        let inicio = marca.from;
        while (inicio > linhaDoTitulo.from && /[ \t]/.test(texto(inicio - 1, inicio))) inicio--;
        ocultar(inicio, marca.to);
      }
    });
  };

  const tratarTituloSetext = (no: SyntaxNode, nivel: number): void => {
    const sublinhado = filhos(no)
      .filter((f) => f.name === "HeaderMark")
      .pop();
    const fimDoTexto = sublinhado ? Math.max(no.from, sublinhado.from - 1) : no.to;
    paraCadaLinha(no.from, fimDoTexto, (l) => linha(l.from, `cm-aie-h${nivel}`));
    if (sublinhado) {
      paraCadaLinha(sublinhado.from, sublinhado.to, (l) =>
        linha(l.from, "cm-aie-setext-sublinhado"),
      );
    }
  };

  /** Negrito, itálico, tachado e destaque. */
  const tratarDelimitado = (no: SyntaxNode, nomeMarca: string, nomeClasse: string): void => {
    const marcasDoNo = filhos(no).filter((f) => f.name === nomeMarca);
    if (marcasDoNo.length < 2) return;
    const abre = marcasDoNo[0];
    const fecha = marcasDoNo[marcasDoNo.length - 1];
    classe(abre.to, fecha.from, nomeClasse);
    if (!toca(no.from, no.to)) {
      ocultar(abre.from, abre.to);
      ocultar(fecha.from, fecha.to);
    }
  };

  const tratarCodigoInline = (no: SyntaxNode): void => {
    const marcasDoNo = filhos(no).filter((f) => f.name === "CodeMark");
    if (marcasDoNo.length < 2) {
      classe(no.from, no.to, "cm-aie-codigo-inline");
      return;
    }
    const abre = marcasDoNo[0];
    const fecha = marcasDoNo[marcasDoNo.length - 1];
    classe(abre.to, fecha.from, "cm-aie-codigo-inline");
    if (!toca(no.from, no.to)) {
      ocultar(abre.from, abre.to);
      ocultar(fecha.from, fecha.to);
    }
  };

  /** Diz se o link é o marcador "[!tipo]" do início de um callout. */
  const ehMarcadorDeCallout = (no: SyntaxNode): boolean => {
    if (!REGEX_MARCADOR_CALLOUT.test(texto(no.from, no.to))) return false;
    if (!temAncestral(no, "Blockquote")) return false;
    const inicioDaLinha = doc.lineAt(no.from).from;
    return /^[\s>]*$/.test(texto(inicioDaLinha, no.from));
  };

  /** Link e imagem Markdown. */
  const tratarLink = (no: SyntaxNode, imagem: boolean): void => {
    const partes = filhos(no);
    const marcasDoNo = partes.filter((f) => f.name === "LinkMark");
    const abre = marcasDoNo[0];
    const fecha = marcasDoNo.find((m) => texto(m.from, m.to) === "]");
    if (!abre || !fecha) return;
    if (toca(no.from, no.to)) {
      classe(no.from, no.to, imagem ? "cm-aie-imagem" : "cm-aie-link-bruto");
      return;
    }
    ocultar(abre.from, abre.to);
    ocultar(fecha.from, no.to);
    if (imagem) {
      classe(abre.to, fecha.from, "cm-aie-imagem-alt");
    } else {
      // Link externo (AIE-41): o destino vai em data-href para o clique abrir no navegador.
      const noDestino = partes.find((f) => f.name === "URL");
      const destino = noDestino ? texto(noDestino.from, noDestino.to).trim() : "";
      if (ehUrlExterna(destino)) {
        classe(abre.to, fecha.from, "cm-aie-link", { "data-href": destino });
      } else {
        classe(abre.to, fecha.from, "cm-aie-link");
      }
    }
    if (imagem) {
      const noUrl = partes.find((f) => f.name === "URL");
      const urlBruta = noUrl ? texto(noUrl.from, noUrl.to).trim() : "";
      const altBruto = texto(abre.to, fecha.from).trim();
      const larguraMatch = /^(?:(.*)\|)?(\d{2,4})(?:x\d{2,4})?$/.exec(altBruto);
      const larguraPx = larguraMatch ? Number(larguraMatch[2]) : null;
      const legenda = larguraMatch ? (larguraMatch[1]?.trim() || null) : (altBruto || null);
      if (urlBruta !== "") {
        marcas.push({
          tipo: "embedMidia",
          posicao: no.to,
          alvo: urlBruta,
          legenda,
          larguraPx,
          ehImagemMarkdown: true,
        });
      }
    }
  };

  const tratarWikilink = (no: SyntaxNode): void => {
    const partes = filhos(no);
    const alvo = partes.find((f) => f.name === "WikilinkAlvo");
    const apelido = partes.find((f) => f.name === "WikilinkAlias");
    const marcasDoNo = partes.filter((f) => f.name === "WikilinkMarca");
    if (!alvo || marcasDoNo.length < 2) return;
    if (toca(no.from, no.to)) {
      classe(no.from, no.to, "cm-aie-wikilink-bruto");
      return;
    }
    const textoAlvo = texto(alvo.from, alvo.to);
    const alvoSemSecao = textoAlvo.split("#")[0];
    const pendente = alvoSemSecao !== "" && opcoes.resolvido?.(alvoSemSecao) === false;
    const nomeClasse = pendente ? "cm-aie-wikilink cm-aie-wikilink-pendente" : "cm-aie-wikilink";
    const atributos = { "data-alvo": textoAlvo };
    const fecha = marcasDoNo[marcasDoNo.length - 1];
    if (apelido) {
      ocultar(no.from, apelido.from);
      classe(apelido.from, apelido.to, nomeClasse, atributos);
    } else {
      ocultar(marcasDoNo[0].from, marcasDoNo[0].to);
      classe(alvo.from, alvo.to, nomeClasse, atributos);
    }
    ocultar(fecha.from, fecha.to);
  };

  const tratarEmbed = (no: SyntaxNode): void => {
    const partes = filhos(no);
    const alvo = partes.find((f) => f.name === "EmbedAlvo");
    const abre = partes.find((f) => f.name === "EmbedMarca");
    if (!alvo || !abre) return;
    if (toca(no.from, no.to)) {
      classe(no.from, no.to, "cm-aie-embed-bruto");
      return;
    }
    const textoAlvo = texto(alvo.from, alvo.to);
    ocultar(abre.from, abre.to);
    classe(alvo.from, alvo.to, "cm-aie-embed", { "data-alvo": textoAlvo });
    // Do fim do alvo ao fim: "]]" e, se houver, a opção depois do "|".
    ocultar(alvo.to, no.to);
    const sufixo = texto(alvo.to, Math.max(alvo.to, no.to - 2));
    const opcao = sufixo.startsWith("|") ? sufixo.slice(1).trim() : "";
    const larguraMatch = /^(?:(.*)\|)?(\d{2,4})(?:x\d{2,4})?$/.exec(opcao);
    const larguraPx = larguraMatch ? Number(larguraMatch[2]) : null;
    const legenda = larguraMatch ? (larguraMatch[1]?.trim() || null) : (opcao || null);
    if (textoAlvo.trim() !== "") {
      marcas.push({
        tipo: "embedMidia",
        posicao: no.to,
        alvo: textoAlvo,
        legenda,
        larguraPx,
        ehImagemMarkdown: false,
      });
    }
  };

  const tratarCitacao = (no: SyntaxNode): void => {
    const primeira = doc.lineAt(no.from);
    const textoPrimeira = texto(no.from, primeira.to);
    const prefixoMatch = /^>\s?/.exec(textoPrimeira);
    const deslocamentoConteudo = prefixoMatch ? prefixoMatch[0].length : 0;
    const conteudo = textoPrimeira.slice(deslocamentoConteudo);
    const callout = REGEX_CALLOUT.exec(conteudo);
    const tipo = callout ? callout[1].toLowerCase() : null;
    const sinal = callout ? callout[2] : "";
    const tituloCustom = callout ? callout[3].trim() : "";
    const colapso: "aberto" | "fechado" | null =
      sinal === "+" ? "aberto" : sinal === "-" ? "fechado" : null;
    const blocoTocado = toca(no.from, no.to);
    const primeiraTocada = toca(primeira.from, primeira.to);

    if (tipo && callout && !primeiraTocada) {
      const inicioMarcador = no.from + deslocamentoConteudo;
      const tamanhoMarcadorESinal = 3 + callout[1].length + sinal.length; // "[!tipo]" + sinal
      const posAposSinal = inicioMarcador + tamanhoMarcadorESinal;
      const fimMarcador = tituloCustom !== "" ? fimDosEspacos(posAposSinal, 1) : posAposSinal;
      const tituloPadrao =
        tituloCustom === "" ? tipo.charAt(0).toUpperCase() + tipo.slice(1) : null;
      const posicaoSinal =
        sinal === "+" || sinal === "-" ? inicioMarcador + 3 + callout[1].length : null;
      marcas.push({
        tipo: "calloutCabecalho",
        de: inicioMarcador,
        ate: fimMarcador,
        tipoCallout: tipo,
        tituloPadrao,
        colapso,
        posicaoSinal,
      });
    }

    paraCadaLinha(no.from, no.to, (l, ehPrimeira) => {
      linha(l.from, "cm-aie-citacao");
      if (tipo) {
        linha(l.from, `cm-aie-callout cm-aie-callout-${tipo}`);
        if (ehPrimeira) {
          linha(l.from, "cm-aie-callout-titulo");
        } else if (colapso === "fechado" && !blocoTocado) {
          linha(l.from, "cm-aie-callout-corpo-fechado");
        }
      }
    });
  };

  const tratarItemDeLista = (no: SyntaxNode): void => {
    let nivel = 1;
    for (let pai = no.parent; pai; pai = pai.parent) {
      if (pai.name === "ListItem") nivel++;
    }
    // O item externo é visitado antes; o interno sobrescreve as suas linhas.
    paraCadaLinha(no.from, no.to, (l) => niveisDeLista.set(l.from, nivel));
  };

  const tratarMarcaDeLista = (no: SyntaxNode): void => {
    const item = no.parent;
    const lista = item?.parent;
    if (!item || !lista) return;
    if (lista.name === "OrderedList") {
      classe(no.from, no.to, "cm-aie-marca-lista");
      return;
    }
    if (tocaLinha(no.from)) return;
    const ehTarefa = filhos(item).some((f) => f.name === "Task");
    if (ehTarefa) ocultar(no.from, fimDosEspacos(no.to));
    else marcas.push({ tipo: "marcador", de: no.from, ate: no.to });
  };

  const tratarMarcadorDeTarefa = (no: SyntaxNode): void => {
    const de = no.from;
    const ate = no.to;
    const marcada = /^\[[xX]\]$/.test(texto(de, ate));
    const dentro = selecoes.some(
      (s) => (de < s.from && s.from < ate) || (s.from === de && s.to === ate),
    );
    const fimLinha = doc.lineAt(ate).to;
    const rotulo = texto(ate, fimLinha).trim();
    if (!dentro) marcas.push({ tipo: "tarefa", de, ate, marcada, rotulo });
    if (marcada) classe(ate, fimLinha, "cm-aie-tarefa-feita");
  };

  /** Modo preview: todas as regras. */
  const entrarPreview = (ref: SyntaxNodeRef): boolean | void => {
    const no = ref.node;
    const nome = ref.name;

    const delimitado = MARCAS_INLINE[nome];
    if (delimitado) {
      tratarDelimitado(no, delimitado.marca, delimitado.classe);
      return;
    }

    const atx = /^ATXHeading([1-6])$/.exec(nome);
    if (atx) {
      tratarTituloAtx(no, Number(atx[1]));
      return;
    }

    switch (nome) {
      case "Frontmatter":
        marcas.push({ tipo: "frontmatter", de: no.from, ate: no.to });
        return false;
      case "FencedCode":
        tratarCodigoCercado(no, true);
        return false;
      // "texto\n---" é título Setext por definição do Markdown (igual ao Obsidian):
      // o comportamento fica como está; o botão Régua agora evita esse caso.
      case "SetextHeading1":
      case "SetextHeading2":
        tratarTituloSetext(no, nome === "SetextHeading1" ? 1 : 2);
        return;
      case "InlineCode":
        tratarCodigoInline(no);
        return false;
      case "Comentario":
        classe(no.from, no.to, "cm-aie-comentario");
        return false;
      case "Etiqueta":
        classe(no.from, no.to, "cm-aie-etiqueta");
        return false;
      case "HtmlFormatacao":
        // Continua nos filhos: o miolo pode ter negrito, links etc.
        tratarHtml(no);
        return;
      case "Link":
        // O "[!tipo]" do callout fica como texto (a linha já ganha as classes).
        if (ehMarcadorDeCallout(no)) return false;
        tratarLink(no, false);
        return;
      case "Image":
        tratarLink(no, true);
        return;
      case "URL": {
        if (no.parent?.name === "Link" || no.parent?.name === "Image") return;
        // URL solta (ou <url>) vira mini card quando o cursor está fora (AIE-41).
        const url = normalizarUrlSolta(texto(no.from, no.to));
        const autolink = no.parent?.name === "Autolink" ? no.parent : null;
        const de = autolink ? autolink.from : no.from;
        const ate = autolink ? autolink.to : no.to;
        if (url !== null && !toca(de, ate)) {
          marcas.push({ tipo: "chipLink", de, ate, url });
          return;
        }
        classe(no.from, no.to, "cm-aie-url", url !== null ? { "data-href": url } : undefined);
        return;
      }
      case "Wikilink":
        tratarWikilink(no);
        return false;
      case "Embed":
        tratarEmbed(no);
        return false;
      case "Blockquote":
        tratarCitacao(no);
        return;
      case "QuoteMark":
        if (!tocaLinha(no.from)) ocultar(no.from, fimDosEspacos(no.to, 1));
        return;
      case "ListItem":
        tratarItemDeLista(no);
        return;
      case "ListMark":
        tratarMarcaDeLista(no);
        return;
      case "TaskMarker":
        tratarMarcadorDeTarefa(no);
        return;
      case "HorizontalRule":
        linha(doc.lineAt(no.from).from, "cm-aie-linha-regua");
        if (tocaLinha(no.from)) classe(no.from, no.to, "cm-aie-regua-bruta");
        else marcas.push({ tipo: "regua", de: no.from, ate: no.to });
        return;
      case "Table":
        tratarTabela(no);
        return;
      case "TableDelimiter":
        // Só a linha separadora é filha direta da tabela; os "|" das células
        // ficam dentro de TableHeader/TableRow e ganham cor discreta, para a
        // tabela bruta (cursor nela, ou dentro de citação/lista) ficar legível.
        // A tabela renderizada (widget) é feita pelo campo de estado em livePreview.ts.
        if (no.parent?.name === "Table") {
          paraCadaLinha(no.from, no.to, (l) => linha(l.from, "cm-aie-tabela-delimitador"));
        } else if (no.parent?.name === "TableHeader" || no.parent?.name === "TableRow") {
          classe(no.from, no.to, "cm-aie-tabela-barra");
        }
        return;
    }
  };

  const entrar = preview ? entrarPreview : entrarFonte;
  if (faixa) {
    arvore.iterate({ from: faixa.from, to: faixa.to, enter: entrar });
  } else {
    arvore.iterate({ enter: entrar });
  }

  for (const [posicao, nivel] of niveisDeLista) {
    linha(posicao, "cm-aie-lista", { style: `--aie-nivel: ${nivel}` });
  }

  return normalizar(doc, marcas);
}

/**
 * Garante que nenhuma ocultação atravesse quebra de linha (divide nos "\n"),
 * ordena pela posição inicial e remove repetições exatas.
 */
function normalizar(doc: Documento, marcas: MarcaPreview[]): MarcaPreview[] {
  const divididas: MarcaPreview[] = [];
  for (const marca of marcas) {
    if (marca.tipo !== "ocultar") {
      divididas.push(marca);
      continue;
    }
    const trecho = doc.sliceString(marca.de, marca.ate);
    if (!trecho.includes("\n")) {
      divididas.push(marca);
      continue;
    }
    let inicio = marca.de;
    for (const pedaco of trecho.split("\n")) {
      const fim = inicio + pedaco.length;
      if (fim > inicio) divididas.push({ tipo: "ocultar", de: inicio, ate: fim });
      inicio = fim + 1;
    }
  }

  const vistas = new Set<string>();
  const unicas: MarcaPreview[] = [];
  for (const marca of divididas) {
    const chave = chaveDaMarca(marca);
    if (vistas.has(chave)) continue;
    vistas.add(chave);
    unicas.push(marca);
  }
  // sort é estável: marcas na mesma posição mantêm a ordem de criação.
  return unicas.sort((a, b) => posicaoDaMarca(a) - posicaoDaMarca(b));
}
