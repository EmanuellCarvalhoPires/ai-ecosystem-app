/*
 * Barra de edição do editor de notas, espelhando a barra do plugin Obsidian
 * "editing-toolbar". Reúne os comandos e componentes já prontos do marco M11.1:
 * formatação (básica e avançada), edição de linhas, Text Tools, pincel de
 * formatação, anexo de arquivo e os componentes de menu, paleta de cores e
 * modais. Menus e paletas são desenhados em portal (document.body) para não
 * serem cortados pelo overflow-x da barra; os modais seguem o padrão
 * `.fundo-modal`/`.modal`.
 */
import { redo, undo } from "@codemirror/commands";
import type { EditorView } from "@codemirror/view";
import { createContext, useContext, useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  Baseline,
  Blocks,
  Bold,
  Brackets,
  ClipboardPaste,
  Code,
  Copy,
  Eye,
  FileCode,
  GitCommitHorizontal,
  Heading1,
  Heading2,
  Heading3,
  Heading4,
  Heading5,
  Heading6,
  Highlighter,
  Image,
  Italic,
  Link,
  List,
  ListChecks,
  ListIndentDecrease,
  ListIndentIncrease,
  ListOrdered,
  ListRestart,
  Maximize,
  MessageSquare,
  MessageSquareQuote,
  Minimize,
  Minus,
  MoveDown,
  MoveUp,
  PaintBucket,
  Paintbrush,
  Paperclip,
  Pencil,
  Quote,
  Redo2,
  RemoveFormatting,
  Scissors,
  Sigma,
  SquareCode,
  SquareFunction,
  Strikethrough,
  Subscript,
  Superscript,
  Table,
  TextAlignCenter,
  TextAlignEnd,
  TextAlignJustify,
  TextAlignStart,
  Underline,
  Undo2,
  Wand,
  type LucideIcon,
} from "lucide-react";
import type { TelaCheia } from "../casca/estadoCasca";
import {
  alternarEnvolver,
  alternarPrefixoLinha,
  alternarTitulo,
  inserirRegua,
  inserirTabela,
  inserirWikilink,
  type Comando,
} from "./formatacao";
import {
  alinhar,
  alternarMatematicaInline,
  alternarSobrescrito,
  alternarSubscrito,
  alternarSublinhado,
  aplicarCorFonte,
  aplicarCorFundo,
  inserirBlocoDeCodigo,
  inserirBlocoMatematico,
  inserirCallout,
  inserirEmbed,
  inserirLinkCompleto,
  limparFormatacao,
  removerCor,
} from "./formatacaoAvancada";
import {
  ciclarListaEChecklist,
  desindentarLista,
  indentarLista,
  renumerarListaOrdenada,
  trocarLinhaParaBaixo,
  trocarLinhaParaCima,
} from "./edicaoLinhas";
import { aplicarFerramenta, catalogoTextTools, type FerramentaTexto } from "./textTools";
import { areaReal, colarNaSelecao, copiarSelecao, cortarSelecao } from "./areaTransferencia";
import { aplicarFormato, lerFormato, type FormatoCopiado } from "./pincel";
import { anexarArquivoNoEditor } from "./anexar";
import { validarCor } from "./htmlSeguro";
import type { ModoEditor } from "./regrasPreview";
import { MenuSuspenso, type ItemMenu } from "./barra/MenuSuspenso";
import { SeletorDeCor } from "./barra/PaletaCores";
import { BotaoDitado } from "../ditado/BotaoDitado";
import { ModalCallout, type ValoresCallout } from "./barra/ModalCallout";
import { ModalLink, type ValoresLink } from "./barra/ModalLink";
import { ModalParametros } from "./barra/ModalParametros";
import { corPadraoFonte, corPadraoFundo, paletaFonte, paletaFundo } from "./barra/paletasCores";

/** Estado e ações de tela cheia fornecidos pela casca à barra de edição. */
export interface TelaCheiaDaCasca {
  telaCheia: TelaCheia;
  aoAlternarFoco: () => void;
  aoAlternarTrabalho: () => void;
}

/** Contexto da casca consumido pelos botões de tela cheia da barra de edição. */
export const ContextoTelaCheia = createContext<TelaCheiaDaCasca>({
  telaCheia: "nenhum",
  aoAlternarFoco: () => undefined,
  aoAlternarTrabalho: () => undefined,
});

/** Submenu de títulos: H1, H4, H5 e H6 (H2 e H3 são botões fixos da barra). */
const ITENS_TITULO: ItemMenu[] = [
  { id: "h1", rotulo: "Título 1", icone: Heading1, atalho: "Ctrl+Alt+1" },
  { id: "h4", rotulo: "Título 4", icone: Heading4 },
  { id: "h5", rotulo: "Título 5", icone: Heading5 },
  { id: "h6", rotulo: "Título 6", icone: Heading6 },
];

/** Submenu de edição: área de transferência e movimentação de linhas. */
const ITENS_EDICAO: ItemMenu[] = [
  { id: "cortar", rotulo: "Cortar", icone: Scissors, atalho: "Ctrl+X" },
  { id: "copiar", rotulo: "Copiar", icone: Copy, atalho: "Ctrl+C" },
  { id: "colar", rotulo: "Colar", icone: ClipboardPaste, atalho: "Ctrl+V" },
  { id: "linhaCima", rotulo: "Mover linha para cima", icone: MoveUp, separadorAntes: true },
  { id: "linhaBaixo", rotulo: "Mover linha para baixo", icone: MoveDown },
];

/** Submenu "balão": citação e callout. */
const ITENS_BALAO: ItemMenu[] = [
  { id: "citacao", rotulo: "Citação", icone: Quote, atalho: "Ctrl+Shift+." },
  { id: "callout", rotulo: "Callout", icone: MessageSquare },
];

/** Submenu de blocos: marcações HTML inline, blocos, links, régua e matemática. */
const ITENS_BLOCOS: ItemMenu[] = [
  { id: "sobrescrito", rotulo: "Sobrescrito", icone: Superscript },
  { id: "subscrito", rotulo: "Subscrito", icone: Subscript },
  { id: "codigoInline", rotulo: "Código inline", icone: Code },
  { id: "blocoCodigo", rotulo: "Bloco de código", icone: SquareCode },
  { id: "wikilink", rotulo: "Wikilink", icone: Brackets, separadorAntes: true },
  { id: "embed", rotulo: "Embed", icone: Image },
  { id: "link", rotulo: "Link", icone: Link, atalho: "Ctrl+K" },
  { id: "divisor", rotulo: "Régua horizontal", icone: Minus, separadorAntes: true },
  { id: "matematicaInline", rotulo: "Matemática inline", icone: Sigma, separadorAntes: true },
  { id: "blocoMatematico", rotulo: "Bloco de matemática", icone: SquareFunction },
];

/** Submenu de lista: checklist, renumerar, listas e recuo. */
const ITENS_LISTA: ItemMenu[] = [
  { id: "checklist", rotulo: "Checklist", icone: ListChecks, atalho: "Ctrl+Shift+9" },
  { id: "renumerar", rotulo: "Renumerar lista ordenada", icone: ListRestart },
  { id: "ordenada", rotulo: "Lista ordenada", icone: ListOrdered, atalho: "Ctrl+Shift+7", separadorAntes: true },
  { id: "naoOrdenada", rotulo: "Lista não ordenada", icone: List, atalho: "Ctrl+Shift+8" },
  { id: "indentar", rotulo: "Indentar lista", icone: ListIndentIncrease, separadorAntes: true },
  { id: "desindentar", rotulo: "Desindentar lista", icone: ListIndentDecrease },
];

/** Submenu de alinhamento de linha. */
const ITENS_ALINHAMENTO: ItemMenu[] = [
  { id: "esquerda", rotulo: "Alinhar à esquerda", icone: TextAlignStart },
  { id: "centro", rotulo: "Centralizar", icone: TextAlignCenter },
  { id: "direita", rotulo: "Alinhar à direita", icone: TextAlignEnd },
  { id: "justificar", rotulo: "Justificar", icone: TextAlignJustify },
];

/** Itens do submenu Text Tools, derivados do catálogo (separadores por grupo). */
const ITENS_TEXT_TOOLS: ItemMenu[] = catalogoTextTools.map((ferramenta, indice) => ({
  id: ferramenta.id,
  rotulo: ferramenta.rotulo,
  separadorAntes: indice > 0 && ferramenta.grupo !== catalogoTextTools[indice - 1].grupo,
}));

/** Botão simples da barra (um comando por clique). */
function BotaoEdicao({
  rotulo,
  icone: Icone,
  aoClicar,
  desabilitado,
  pressionado,
}: {
  rotulo: string;
  icone: LucideIcon;
  aoClicar: () => void;
  desabilitado: boolean;
  pressionado?: boolean;
}) {
  return (
    <button
      type="button"
      className="botao-edicao"
      aria-label={rotulo}
      title={rotulo}
      aria-pressed={pressionado}
      disabled={desabilitado}
      onMouseDown={(e) => e.preventDefault()}
      onClick={aoClicar}
    >
      <Icone aria-hidden />
    </button>
  );
}

/** Tipo do modal aberto na barra (link ou callout), com o texto selecionado. */
type ModalEdicao =
  | { tipo: "link"; textoInicial: string }
  | { tipo: "callout"; textoInicial: string };

/** Barra de formatação do editor de notas. */
export function BarraEdicao({
  visao,
  modo,
  somenteLeitura = false,
  aoAlternarModo,
  gitDisponivel = false,
  blameAtivo = false,
  aoAlternarBlame,
}: {
  visao: EditorView | null;
  modo: ModoEditor;
  somenteLeitura?: boolean;
  aoAlternarModo: () => void;
  gitDisponivel?: boolean;
  blameAtivo?: boolean;
  aoAlternarBlame?: () => void;
}) {
  const telaCheiaDaCasca = useContext(ContextoTelaCheia);
  const [formatoPincel, setFormatoPincel] = useState<FormatoCopiado | null>(null);
  const [corFonte, setCorFonte] = useState(corPadraoFonte);
  const [corFundo, setCorFundo] = useState(corPadraoFundo);
  const [modal, setModal] = useState<ModalEdicao | null>(null);
  const [ferramentaComParametros, setFerramentaComParametros] = useState<FerramentaTexto | null>(
    null,
  );
  const barraRef = useRef<HTMLDivElement | null>(null);
  const edicaoDesabilitada = visao === null || somenteLeitura;

  // Roving tabindex: a barra inteira tem uma só parada de Tab; as setas movem entre botões.
  useEffect(() => {
    const barra = barraRef.current;
    if (!barra) return;
    const botoes = Array.from(barra.querySelectorAll<HTMLButtonElement>("button.botao-edicao:not(:disabled)"));
    if (botoes.length === 0) return;
    const temAtivo = botoes.some((b) => b.tabIndex === 0);
    botoes.forEach((b, i) => {
      b.tabIndex = temAtivo ? (b.tabIndex === 0 ? 0 : -1) : i === 0 ? 0 : -1;
    });
  }, [edicaoDesabilitada, modo]);

  function aoTeclarBarra(evento: KeyboardEvent<HTMLDivElement>) {
    const { key } = evento;
    if (key !== "ArrowRight" && key !== "ArrowLeft" && key !== "Home" && key !== "End") return;
    const barra = barraRef.current;
    if (!barra) return;
    const botoes = Array.from(barra.querySelectorAll<HTMLButtonElement>("button.botao-edicao:not(:disabled)"));
    if (botoes.length === 0) return;
    const atual = botoes.indexOf(document.activeElement as HTMLButtonElement);
    if (atual < 0) return;
    evento.preventDefault();
    let destino = atual;
    if (key === "ArrowRight") destino = (atual + 1) % botoes.length;
    else if (key === "ArrowLeft") destino = (atual - 1 + botoes.length) % botoes.length;
    else if (key === "Home") destino = 0;
    else if (key === "End") destino = botoes.length - 1;
    botoes.forEach((b, i) => {
      b.tabIndex = i === destino ? 0 : -1;
    });
    botoes[destino]?.focus();
  }

  /** Executa um comando síncrono sobre a visão e devolve o foco ao editor. */
  function executar(comando: Comando) {
    if (!visao) return;
    comando({ state: visao.state, dispatch: visao.dispatch.bind(visao) });
    visao.focus();
  }

  /** Texto da faixa principal da seleção (para pré-preencher os modais). */
  function textoSelecionado(): string {
    if (!visao) return "";
    const { from, to } = visao.state.selection.main;
    return visao.state.sliceDoc(from, to);
  }

  // Pincel de formatação: primeiro clique copia o formato da seleção; o segundo aplica.
  function aoPincel() {
    if (!visao) return;
    if (formatoPincel === null) {
      const lido = lerFormato(visao.state);
      if (lido !== null) setFormatoPincel(lido);
      visao.focus();
      return;
    }
    executar(aplicarFormato(formatoPincel));
    setFormatoPincel(null);
  }

  // Anexar arquivo: diálogo do Tauri + comando nota_anexar + inserção do link.
  async function aoAnexar() {
    if (!visao) return;
    const resultado = await anexarArquivoNoEditor(visao);
    if (resultado === "anexado") visao.focus();
  }

  // Área de transferência (cortar/copiar/colar já cuidam do próprio despacho).
  async function aoCopiar() {
    if (!visao) return;
    await copiarSelecao(visao, areaReal);
    visao.focus();
  }

  // Cores: validar sempre com validarCor antes de aplicar.
  function aoAplicarCorFonte(cor: string) {
    const valida = validarCor(cor);
    if (visao && valida !== null) executar(aplicarCorFonte(valida));
  }

  function aoEscolherCorFonte(cor: string) {
    setCorFonte(cor);
    aoAplicarCorFonte(cor);
  }

  function aoRemoverCorFonte() {
    if (visao) executar(removerCor("fonte"));
  }

  function aoAplicarCorFundo(cor: string) {
    const valida = validarCor(cor);
    if (visao && valida !== null) executar(aplicarCorFundo(valida));
  }

  function aoEscolherCorFundo(cor: string) {
    setCorFundo(cor);
    aoAplicarCorFundo(cor);
  }

  function aoRemoverCorFundo() {
    if (visao) executar(removerCor("fundo"));
  }

  // Escolha de item nos submenus.
  function aoEscolherTitulo(id: string) {
    switch (id) {
      case "h1":
        executar(alternarTitulo(1));
        break;
      case "h4":
        executar(alternarTitulo(4));
        break;
      case "h5":
        executar(alternarTitulo(5));
        break;
      case "h6":
        executar(alternarTitulo(6));
        break;
    }
  }

  function aoEscolherEdicao(id: string) {
    switch (id) {
      case "cortar":
        if (visao) void cortarSelecao(visao, areaReal);
        break;
      case "copiar":
        void aoCopiar();
        break;
      case "colar":
        if (visao) void colarNaSelecao(visao, areaReal);
        break;
      case "linhaCima":
        executar(trocarLinhaParaCima);
        break;
      case "linhaBaixo":
        executar(trocarLinhaParaBaixo);
        break;
    }
  }

  function aoEscolherBalao(id: string) {
    switch (id) {
      case "citacao":
        executar(alternarPrefixoLinha("citacao"));
        break;
      case "callout":
        if (visao) setModal({ tipo: "callout", textoInicial: textoSelecionado() });
        break;
    }
  }

  function aoEscolherBlocos(id: string) {
    switch (id) {
      case "sobrescrito":
        executar(alternarSobrescrito);
        break;
      case "subscrito":
        executar(alternarSubscrito);
        break;
      case "codigoInline":
        executar(alternarEnvolver("`"));
        break;
      case "blocoCodigo":
        executar(inserirBlocoDeCodigo());
        break;
      case "wikilink":
        executar(inserirWikilink);
        break;
      case "embed":
        executar(inserirEmbed);
        break;
      case "link":
        if (visao) setModal({ tipo: "link", textoInicial: textoSelecionado() });
        break;
      case "divisor":
        executar(inserirRegua);
        break;
      case "matematicaInline":
        executar(alternarMatematicaInline);
        break;
      case "blocoMatematico":
        executar(inserirBlocoMatematico);
        break;
    }
  }

  function aoEscolherLista(id: string) {
    switch (id) {
      case "checklist":
        executar(alternarPrefixoLinha("tarefa"));
        break;
      case "renumerar":
        executar(renumerarListaOrdenada);
        break;
      case "ordenada":
        executar(alternarPrefixoLinha("ol"));
        break;
      case "naoOrdenada":
        executar(alternarPrefixoLinha("ul"));
        break;
      case "indentar":
        executar(indentarLista);
        break;
      case "desindentar":
        executar(desindentarLista);
        break;
    }
  }

  function aoEscolherAlinhamento(id: string) {
    switch (id) {
      case "esquerda":
        executar(alinhar("left"));
        break;
      case "centro":
        executar(alinhar("center"));
        break;
      case "direita":
        executar(alinhar("right"));
        break;
      case "justificar":
        executar(alinhar("justify"));
        break;
    }
  }

  function aoEscolherTextTools(id: string) {
    const ferramenta = catalogoTextTools.find((f) => f.id === id);
    if (!ferramenta) return;
    if (ferramenta.parametros && ferramenta.parametros.length > 0) {
      setFerramentaComParametros(ferramenta);
      return;
    }
    executar(aplicarFerramenta((texto) => ferramenta.executar(texto, {})));
  }

  const IconeModo = modo === "preview" ? FileCode : Eye;
  const rotuloModo =
    modo === "preview"
      ? "Ver código-fonte (Ctrl+E)"
      : "Ver visualização (Ctrl+E)";

  return (
    <>
      <div
        ref={barraRef}
        className="barra-edicao"
        role="toolbar"
        aria-label="Formatação"
        onKeyDown={aoTeclarBarra}
      >
        <div className="barra-edicao-comandos">
          {/* 1. Desfazer/refazer */}
          <BotaoEdicao
            rotulo="Desfazer (Ctrl+Z)"
            icone={Undo2}
            aoClicar={() => executar(undo)}
            desabilitado={edicaoDesabilitada}
          />
          <BotaoEdicao
            rotulo="Refazer (Ctrl+Y)"
            icone={Redo2}
            aoClicar={() => executar(redo)}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 2. Pincel de formatação e limpar formatação */}
          <BotaoEdicao
            rotulo={
              formatoPincel === null
                ? "Pincel de formatação (copiar formato)"
                : "Pincel de formatação (aplicar formato)"
            }
            icone={Paintbrush}
            aoClicar={aoPincel}
            desabilitado={edicaoDesabilitada}
            pressionado={formatoPincel !== null}
          />
          <BotaoEdicao
            rotulo="Limpar formatação"
            icone={RemoveFormatting}
            aoClicar={() => executar(limparFormatacao)}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 3. Títulos H2/H3 + submenu Hn (H1/H4/H5/H6) */}
          <BotaoEdicao
            rotulo="Título 2 (Ctrl+Alt+2)"
            icone={Heading2}
            aoClicar={() => executar(alternarTitulo(2))}
            desabilitado={edicaoDesabilitada}
          />
          <BotaoEdicao
            rotulo="Título 3 (Ctrl+Alt+3)"
            icone={Heading3}
            aoClicar={() => executar(alternarTitulo(3))}
            desabilitado={edicaoDesabilitada}
          />
          <MenuSuspenso
            rotulo="Títulos"
            icone={Heading1}
            itens={ITENS_TITULO}
            aoEscolher={aoEscolherTitulo}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 4. Negrito, itálico, tachado, sublinhado, destaque */}
          <BotaoEdicao
            rotulo="Negrito (Ctrl+B)"
            icone={Bold}
            aoClicar={() => executar(alternarEnvolver("**"))}
            desabilitado={edicaoDesabilitada}
          />
          <BotaoEdicao
            rotulo="Itálico (Ctrl+I)"
            icone={Italic}
            aoClicar={() => executar(alternarEnvolver("*"))}
            desabilitado={edicaoDesabilitada}
          />
          <BotaoEdicao
            rotulo="Tachado (Ctrl+Shift+X)"
            icone={Strikethrough}
            aoClicar={() => executar(alternarEnvolver("~~"))}
            desabilitado={edicaoDesabilitada}
          />
          <BotaoEdicao
            rotulo="Sublinhado"
            icone={Underline}
            aoClicar={() => executar(alternarSublinhado)}
            desabilitado={edicaoDesabilitada}
          />
          <BotaoEdicao
            rotulo="Destaque (Ctrl+Shift+H)"
            icone={Highlighter}
            aoClicar={() => executar(alternarEnvolver("=="))}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 5. Submenu Text Tools */}
          <MenuSuspenso
            rotulo="Ferramentas de texto"
            icone={Wand}
            itens={ITENS_TEXT_TOOLS}
            aoEscolher={aoEscolherTextTools}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 6. Submenu de edição (área de transferência e mover linhas) */}
          <MenuSuspenso
            rotulo="Edição"
            icone={Pencil}
            itens={ITENS_EDICAO}
            aoEscolher={aoEscolherEdicao}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 7. Anexar arquivo */}
          <BotaoEdicao
            rotulo="Anexar arquivo"
            icone={Paperclip}
            aoClicar={() => void aoAnexar()}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 8. Inserir tabela */}
          <BotaoEdicao
            rotulo="Inserir tabela"
            icone={Table}
            aoClicar={() => executar(inserirTabela())}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 9. Alternar lista/checklist */}
          <BotaoEdicao
            rotulo="Alternar lista e checklist"
            icone={ListChecks}
            aoClicar={() => executar(ciclarListaEChecklist)}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 10. Submenu balão (citação e callout) */}
          <MenuSuspenso
            rotulo="Citação e callout"
            icone={MessageSquareQuote}
            itens={ITENS_BALAO}
            aoEscolher={aoEscolherBalao}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 11. Submenu de blocos */}
          <MenuSuspenso
            rotulo="Blocos"
            icone={Blocks}
            itens={ITENS_BLOCOS}
            aoEscolher={aoEscolherBlocos}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 12. Submenu de lista */}
          <MenuSuspenso
            rotulo="Lista"
            icone={List}
            itens={ITENS_LISTA}
            aoEscolher={aoEscolherLista}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 13. Submenu de alinhamento */}
          <MenuSuspenso
            rotulo="Alinhamento"
            icone={TextAlignCenter}
            itens={ITENS_ALINHAMENTO}
            aoEscolher={aoEscolherAlinhamento}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" />

          {/* 14. Cor da fonte */}
          <SeletorDeCor
            rotulo="Cor da fonte"
            icone={Baseline}
            corAtual={corFonte}
            paleta={paletaFonte}
            aoAplicar={aoAplicarCorFonte}
            aoEscolherCor={aoEscolherCorFonte}
            aoRemover={aoRemoverCorFonte}
            desabilitado={edicaoDesabilitada}
          />

          {/* 15. Cor de fundo */}
          <SeletorDeCor
            rotulo="Cor de fundo"
            icone={PaintBucket}
            corAtual={corFundo}
            paleta={paletaFundo}
            aoAplicar={aoAplicarCorFundo}
            aoEscolherCor={aoEscolherCorFundo}
            aoRemover={aoRemoverCorFundo}
            desabilitado={edicaoDesabilitada}
          />

          {/* 16. Ditado por voz (AIE-91: saiu do topo da coluna lateral); o texto entra no editor. */}
          {edicaoDesabilitada ? null : (
            <BotaoDitado
              className="botao-edicao ditado-microfone-barra"
              tabIndex={-1}
              alvo={() => visao?.contentDOM ?? null}
            />
          )}
        </div>

        <div className="barra-edicao-fixos">
          {gitDisponivel && !somenteLeitura && aoAlternarBlame && (
            <BotaoEdicao
              rotulo={blameAtivo ? "Ocultar autoria por linha (Blame)" : "Mostrar autoria por linha (Blame)"}
              icone={GitCommitHorizontal}
              aoClicar={aoAlternarBlame}
              desabilitado={false}
              pressionado={blameAtivo}
            />
          )}
          <button
            type="button"
            className="botao-edicao"
            aria-label={rotuloModo}
            title={rotuloModo}
            aria-pressed={modo === "fonte"}
            onMouseDown={(e) => e.preventDefault()}
            onClick={aoAlternarModo}
          >
            <IconeModo aria-hidden />
          </button>

          {/* 17. Tela cheia: foco (Fullscreen API) e trabalho (sem laterais). */}
          <span className="barra-edicao-separador" />
          <BotaoEdicao
            rotulo="Modo foco (tela cheia)"
            icone={Maximize}
            aoClicar={telaCheiaDaCasca.aoAlternarFoco}
            desabilitado={false}
            pressionado={telaCheiaDaCasca.telaCheia === "foco"}
          />
          <BotaoEdicao
            rotulo="Modo trabalho (esconder painéis)"
            icone={Minimize}
            aoClicar={telaCheiaDaCasca.aoAlternarTrabalho}
            desabilitado={false}
            pressionado={telaCheiaDaCasca.telaCheia === "trabalho"}
          />
        </div>
      </div>

      {/* Modais (renderizados fora da barra para não serem cortados pelo overflow-x). */}
      <ModalLink
        aberto={modal?.tipo === "link"}
        textoInicial={modal?.tipo === "link" ? modal.textoInicial : ""}
        aoCancelar={() => {
          setModal(null);
          visao?.focus();
        }}
        aoConfirmar={(valores: ValoresLink) => {
          setModal(null);
          executar(inserirLinkCompleto(valores));
        }}
      />
      <ModalCallout
        aberto={modal?.tipo === "callout"}
        textoInicial={modal?.tipo === "callout" ? modal.textoInicial : ""}
        aoCancelar={() => {
          setModal(null);
          visao?.focus();
        }}
        aoConfirmar={(valores: ValoresCallout) => {
          setModal(null);
          executar(inserirCallout(valores));
        }}
      />
      <ModalParametros
        aberto={ferramentaComParametros !== null}
        titulo={ferramentaComParametros?.rotulo ?? ""}
        parametros={ferramentaComParametros?.parametros ?? []}
        aoCancelar={() => {
          setFerramentaComParametros(null);
          visao?.focus();
        }}
        aoConfirmar={(valores: Record<string, string>) => {
          const ferramenta = ferramentaComParametros;
          setFerramentaComParametros(null);
          if (ferramenta) executar(aplicarFerramenta((texto) => ferramenta.executar(texto, valores)));
          else visao?.focus();
        }}
      />
    </>
  );
}
