/*
 * Barra de edição do editor de notas (Onda 1 · Areia).
 * Expõe na barra principal apenas os comandos essenciais de escrita + botão
 * "Mais ▾" com popover flutuante que concentra todas as ações secundárias
 * (histórico, pincel, estilo, blocos, cores, alinhamento, edição, ferramentas
 * de texto e utilitários), mantendo 100% da funcionalidade sem poluir a barra.
 * Menus, popovers e paletas são desenhados em portal (document.body).
 */
import { redo, undo } from "@codemirror/commands";
import type { EditorView } from "@codemirror/view";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type FocusEvent,
  type KeyboardEvent,
  type MouseEvent as ReactMouseEvent,
} from "react";
import { createPortal } from "react-dom";
import {
  Baseline,
  Bold,
  Brackets,
  ChevronDown,
  ChevronRight,
  ClipboardPaste,
  Code,
  Copy,
  Eye,
  FileCode,
  GitCommitHorizontal,
  Heading,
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
  MessageSquareQuote,
  Minimize,
  Minus,
  MoveDown,
  MoveUp,
  PaintBucket,
  Paintbrush,
  PanelLeftClose,
  Paperclip,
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
import { MenuSuspenso, posicionarJuntoDaAncora, type ItemMenu } from "./barra/MenuSuspenso";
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

/** Submenu de títulos: H1/H2/H3 em destaque e H4/H5/H6 logo abaixo. */
const ITENS_TITULO: ItemMenu[] = [
  { id: "h1", rotulo: "Título 1", icone: Heading1, atalho: "Ctrl+Alt+1" },
  { id: "h2", rotulo: "Título 2", icone: Heading2, atalho: "Ctrl+Alt+2" },
  { id: "h3", rotulo: "Título 3", icone: Heading3, atalho: "Ctrl+Alt+3" },
  { id: "h4", rotulo: "Título 4", icone: Heading4, separadorAntes: true },
  { id: "h5", rotulo: "Título 5", icone: Heading5 },
  { id: "h6", rotulo: "Título 6", icone: Heading6 },
];

/** Submenu de lista: não ordenada, ordenada, checklist, alternância e recuo. */
const ITENS_LISTA: ItemMenu[] = [
  { id: "naoOrdenada", rotulo: "Lista não ordenada", icone: List, atalho: "Ctrl+Shift+8" },
  { id: "ordenada", rotulo: "Lista ordenada", icone: ListOrdered, atalho: "Ctrl+Shift+7" },
  { id: "checklist", rotulo: "Checklist", icone: ListChecks, atalho: "Ctrl+Shift+9" },
  { id: "ciclar", rotulo: "Alternar lista e checklist", icone: ListChecks, separadorAntes: true },
  { id: "renumerar", rotulo: "Renumerar lista ordenada", icone: ListRestart },
  { id: "indentar", rotulo: "Indentar lista", icone: ListIndentIncrease, separadorAntes: true },
  { id: "desindentar", rotulo: "Desindentar lista", icone: ListIndentDecrease },
];

/** Botão simples da barra (um comando por clique). */
function BotaoEdicao({
  rotulo,
  icone: Icone,
  aoClicar,
  desabilitado,
  pressionado,
  classeExtra,
}: {
  rotulo: string;
  icone: LucideIcon;
  aoClicar: () => void;
  desabilitado: boolean;
  pressionado?: boolean;
  classeExtra?: string;
}) {
  return (
    <button
      type="button"
      className={classeExtra ? `botao-edicao ${classeExtra}` : "botao-edicao"}
      aria-label={rotulo}
      title={rotulo}
      aria-pressed={pressionado}
      disabled={desabilitado}
      onMouseDown={(e) => e.preventDefault()}
      onClick={aoClicar}
    >
      <Icone strokeWidth={1.75} aria-hidden />
    </button>
  );
}

/** Item de ação dentro do popover "Mais ▾". */
function ItemMais({
  rotulo,
  icone: Icone,
  atalho,
  aoClicar,
  desabilitado,
  ativo,
}: {
  rotulo: string;
  icone: LucideIcon;
  atalho?: string;
  aoClicar: () => void;
  desabilitado?: boolean;
  ativo?: boolean;
}) {
  return (
    <button
      type="button"
      className={ativo ? "barra-mais-item barra-mais-item-ativo" : "barra-mais-item"}
      aria-pressed={ativo}
      disabled={desabilitado}
      onMouseDown={(e) => e.preventDefault()}
      onClick={aoClicar}
    >
      <Icone strokeWidth={1.75} aria-hidden />
      <span className="barra-mais-item-rotulo">{rotulo}</span>
      {atalho ? <span className="barra-mais-item-atalho">{atalho}</span> : null}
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
  const [maisAberto, setMaisAberto] = useState(false);
  const [textToolsAberto, setTextToolsAberto] = useState(false);
  const barraRef = useRef<HTMLDivElement | null>(null);
  const ativoRef = useRef<HTMLButtonElement | null>(null);
  const botaoMaisRef = useRef<HTMLButtonElement | null>(null);
  const popoverMaisRef = useRef<HTMLDivElement | null>(null);
  const edicaoDesabilitada = visao === null || somenteLeitura;

  const montarPopoverMais = useCallback((elemento: HTMLDivElement | null) => {
    popoverMaisRef.current = elemento;
    if (elemento && botaoMaisRef.current) posicionarJuntoDaAncora(elemento, botaoMaisRef.current);
  }, []);

  // Fecha o popover "Mais ▾" ao clicar fora (mantendo aberto quando o clique é na paleta de cores), rolar fora ou redimensionar.
  useEffect(() => {
    if (!maisAberto) return;
    const aoPressionar = (evento: MouseEvent) => {
      const alvo = evento.target;
      if (!(alvo instanceof Node)) return;
      if (popoverMaisRef.current?.contains(alvo) || botaoMaisRef.current?.contains(alvo)) return;
      if (alvo instanceof Element && alvo.closest(".paleta-cores, .menu-suspenso")) return;
      setMaisAberto(false);
    };
    const aoRolar = (evento: Event) => {
      const alvo = evento.target;
      if (alvo instanceof Node && popoverMaisRef.current?.contains(alvo)) return;
      if (alvo instanceof Element && alvo.closest(".paleta-cores, .menu-suspenso")) return;
      setMaisAberto(false);
    };
    const aoRedimensionar = () => setMaisAberto(false);
    document.addEventListener("mousedown", aoPressionar, true);
    window.addEventListener("scroll", aoRolar, true);
    window.addEventListener("resize", aoRedimensionar);
    return () => {
      document.removeEventListener("mousedown", aoPressionar, true);
      window.removeEventListener("scroll", aoRolar, true);
      window.removeEventListener("resize", aoRedimensionar);
    };
  }, [maisAberto]);

  // Foco inicial dentro do popover "Mais ▾" ao abrir.
  useEffect(() => {
    if (!maisAberto) {
      setTextToolsAberto(false);
      return;
    }
    const primeiro = popoverMaisRef.current?.querySelector<HTMLButtonElement>(
      "button:not(:disabled)",
    );
    (primeiro ?? popoverMaisRef.current)?.focus({ preventScroll: true });
  }, [maisAberto]);

  // Roving tabindex: a barra inteira tem uma só parada de Tab; as setas movem entre botões.
  useEffect(() => {
    const barra = barraRef.current;
    if (!barra) return;
    const botoes = Array.from(barra.querySelectorAll<HTMLButtonElement>("button.botao-edicao:not(:disabled)"));
    if (botoes.length === 0) {
      ativoRef.current = null;
      return;
    }
    const indiceAtual = ativoRef.current ? botoes.indexOf(ativoRef.current) : -1;
    const indiceAtivo = indiceAtual >= 0 ? indiceAtual : 0;
    botoes.forEach((b, i) => {
      b.tabIndex = i === indiceAtivo ? 0 : -1;
    });
    ativoRef.current = botoes[indiceAtivo] ?? null;
  }, [edicaoDesabilitada, modo, gitDisponivel, somenteLeitura]);

  function aoFocarBotaoBarra(evento: FocusEvent<HTMLDivElement>) {
    const alvo = evento.target;
    if (!(alvo instanceof HTMLButtonElement) || !alvo.classList.contains("botao-edicao") || alvo.disabled) {
      return;
    }
    const barra = barraRef.current;
    if (!barra) return;
    const botoes = Array.from(barra.querySelectorAll<HTMLButtonElement>("button.botao-edicao:not(:disabled)"));
    if (!botoes.includes(alvo)) return;
    botoes.forEach((b) => {
      b.tabIndex = b === alvo ? 0 : -1;
    });
    ativoRef.current = alvo;
  }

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
    ativoRef.current = botoes[destino] ?? null;
    botoes[destino]?.focus();
  }

  /** Executa um comando síncrono sobre a visão e devolve o foco ao editor. */
  function executar(comando: Comando) {
    if (!visao || edicaoDesabilitada) return;
    comando({ state: visao.state, dispatch: visao.dispatch.bind(visao) });
    visao.focus();
  }

  /** Executa um comando a partir do popover "Mais ▾" e o fecha. */
  function executarDoMais(comando: Comando) {
    setMaisAberto(false);
    executar(comando);
  }

  /** Texto da faixa principal da seleção (para pré-preencher os modais). */
  function textoSelecionado(): string {
    if (!visao) return "";
    const { from, to } = visao.state.selection.main;
    return visao.state.sliceDoc(from, to);
  }

  // Pincel de formatação: primeiro clique copia o formato da seleção; o segundo aplica.
  function aoPincel() {
    setMaisAberto(false);
    if (!visao || edicaoDesabilitada) return;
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
    setMaisAberto(false);
    if (!visao || edicaoDesabilitada) return;
    const resultado = await anexarArquivoNoEditor(visao);
    if (resultado === "anexado") visao.focus();
  }

  // Área de transferência (cortar/copiar/colar já cuidam do próprio despacho).
  async function aoCopiar() {
    setMaisAberto(false);
    if (!visao) return;
    await copiarSelecao(visao, areaReal);
    visao.focus();
  }

  // Cores: validar sempre com validarCor antes de aplicar.
  function aoAplicarCorFonte(cor: string) {
    if (edicaoDesabilitada) return;
    const valida = validarCor(cor);
    setMaisAberto(false);
    if (visao && valida !== null) executar(aplicarCorFonte(valida));
  }

  function aoEscolherCorFonte(cor: string) {
    if (edicaoDesabilitada) return;
    setCorFonte(cor);
    aoAplicarCorFonte(cor);
  }

  function aoRemoverCorFonte() {
    setMaisAberto(false);
    if (visao && !edicaoDesabilitada) executar(removerCor("fonte"));
  }

  function aoAplicarCorFundo(cor: string) {
    if (edicaoDesabilitada) return;
    const valida = validarCor(cor);
    setMaisAberto(false);
    if (visao && valida !== null) executar(aplicarCorFundo(valida));
  }

  function aoEscolherCorFundo(cor: string) {
    if (edicaoDesabilitada) return;
    setCorFundo(cor);
    aoAplicarCorFundo(cor);
  }

  function aoRemoverCorFundo() {
    setMaisAberto(false);
    if (visao && !edicaoDesabilitada) executar(removerCor("fundo"));
  }

  // Escolha de item nos submenus diretos da barra.
  function aoEscolherTitulo(id: string) {
    switch (id) {
      case "h1":
        executar(alternarTitulo(1));
        break;
      case "h2":
        executar(alternarTitulo(2));
        break;
      case "h3":
        executar(alternarTitulo(3));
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

  function aoEscolherLista(id: string) {
    switch (id) {
      case "checklist":
        executar(alternarPrefixoLinha("tarefa"));
        break;
      case "ciclar":
        executar(ciclarListaEChecklist);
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

  function aoEscolherTextTools(ferramenta: FerramentaTexto) {
    setMaisAberto(false);
    if (ferramenta.parametros && ferramenta.parametros.length > 0) {
      setFerramentaComParametros(ferramenta);
      return;
    }
    executar(aplicarFerramenta((texto) => ferramenta.executar(texto, {})));
  }

  function aoTeclarPopoverMais(evento: KeyboardEvent<HTMLDivElement>) {
    if (evento.key === "Escape") {
      evento.preventDefault();
      evento.stopPropagation();
      setMaisAberto(false);
      botaoMaisRef.current?.focus();
    }
  }

  function aoDesfocarPopoverMais(evento: FocusEvent<HTMLDivElement>) {
    const destino = evento.relatedTarget;
    if (destino instanceof Node && popoverMaisRef.current?.contains(destino)) return;
    if (destino instanceof Element && destino.closest(".paleta-cores")) return;
    if (destino === null && popoverMaisRef.current?.contains(document.activeElement)) return;
    setMaisAberto(false);
  }

  function aoClicarNaBarraCapture(evento: ReactMouseEvent<HTMLDivElement>) {
    if (!maisAberto) return;
    const alvo = evento.target;
    if (!(alvo instanceof Element)) return;
    const botao = alvo.closest("button");
    if (!botao || botaoMaisRef.current?.contains(botao)) return;
    setMaisAberto(false);
  }

  const IconeModo = modo === "preview" ? FileCode : Eye;
  const textoModo = modo === "preview" ? "Ver código-fonte" : "Ver prévia";
  const rotuloModo =
    modo === "preview"
      ? "Ver código-fonte (Ctrl+E)"
      : "Ver prévia (Ctrl+E)";
  const emFoco = telaCheiaDaCasca.telaCheia === "foco";
  const maisTemEstadoAtivo =
    formatoPincel !== null || blameAtivo || telaCheiaDaCasca.telaCheia === "trabalho";

  return (
    <>
      <div
        ref={barraRef}
        className="barra-edicao"
        role="toolbar"
        aria-label="Formatação"
        onClickCapture={aoClicarNaBarraCapture}
        onFocusCapture={aoFocarBotaoBarra}
        onKeyDown={aoTeclarBarra}
      >
        <div className="barra-edicao-comandos">
          {/* Essenciais diretos: Negrito, Itálico, Título (H1/H2/H3), Lista, Link, Callout, Tabela */}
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
          <MenuSuspenso
            rotulo="Título (H1/H2/H3)"
            icone={Heading}
            itens={ITENS_TITULO}
            aoEscolher={aoEscolherTitulo}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" aria-hidden />
          <MenuSuspenso
            rotulo="Lista"
            icone={List}
            itens={ITENS_LISTA}
            aoEscolher={aoEscolherLista}
            desabilitado={edicaoDesabilitada}
          />
          <BotaoEdicao
            rotulo="Inserir link (Ctrl+K)"
            icone={Link}
            aoClicar={() => {
              if (visao && !edicaoDesabilitada) {
                setModal({ tipo: "link", textoInicial: textoSelecionado() });
              }
            }}
            desabilitado={edicaoDesabilitada}
          />
          <BotaoEdicao
            rotulo="Inserir callout"
            icone={MessageSquareQuote}
            aoClicar={() => {
              if (visao && !edicaoDesabilitada) {
                setModal({ tipo: "callout", textoInicial: textoSelecionado() });
              }
            }}
            desabilitado={edicaoDesabilitada}
          />
          <BotaoEdicao
            rotulo="Inserir tabela"
            icone={Table}
            aoClicar={() => executar(inserirTabela())}
            desabilitado={edicaoDesabilitada}
          />
          <span className="barra-edicao-separador" aria-hidden />

          {/* Menu "Mais ▾" com todas as ações secundárias */}
          <button
            ref={botaoMaisRef}
            type="button"
            className="botao-edicao botao-edicao-mais"
            aria-label="Mais ferramentas de formatação"
            title="Mais ferramentas de formatação"
            aria-haspopup="dialog"
            aria-expanded={maisAberto}
            data-ativo={maisTemEstadoAtivo ? "true" : undefined}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => setMaisAberto((atual) => !atual)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown" && !maisAberto) {
                e.preventDefault();
                setMaisAberto(true);
              }
            }}
          >
            <span>Mais</span>
            <ChevronDown className="botao-menu-seta" strokeWidth={1.75} aria-hidden />
          </button>

          {/* Ditado por voz (mantido montado para não interromper gravação ativa; retorna null se desligado). */}
          {edicaoDesabilitada ? null : (
            <BotaoDitado
              className="botao-edicao ditado-microfone-barra"
              tabIndex={-1}
              alvo={() => visao?.contentDOM ?? null}
            />
          )}
        </div>

        <div className="barra-edicao-fixos">
          <button
            type="button"
            className="botao-edicao botao-edicao-modo"
            aria-label={rotuloModo}
            title={rotuloModo}
            aria-pressed={modo === "fonte"}
            onMouseDown={(e) => e.preventDefault()}
            onClick={aoAlternarModo}
          >
            <IconeModo strokeWidth={1.75} aria-hidden />
            <span>{textoModo}</span>
          </button>

          <BotaoEdicao
            rotulo={emFoco ? "Sair da tela cheia" : "Tela cheia"}
            icone={emFoco ? Minimize : Maximize}
            aoClicar={telaCheiaDaCasca.aoAlternarFoco}
            desabilitado={false}
            pressionado={emFoco}
            classeExtra="botao-edicao-tela-cheia"
          />
        </div>
      </div>

      {/* Popover flutuante "Mais ▾" (renderizado em portal para não ser cortado pela barra). */}
      {maisAberto
        ? createPortal(
            <div
              ref={montarPopoverMais}
              className="barra-mais-popover"
              role="dialog"
              aria-label="Mais ferramentas de formatação"
              tabIndex={-1}
              onKeyDown={aoTeclarPopoverMais}
              onBlur={aoDesfocarPopoverMais}
            >
              <div className="barra-mais-secao">
                <span className="barra-mais-titulo">Histórico e formato</span>
                <div className="barra-mais-lista">
                  <ItemMais
                    rotulo="Desfazer"
                    icone={Undo2}
                    atalho="Ctrl+Z"
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(undo)}
                  />
                  <ItemMais
                    rotulo="Refazer"
                    icone={Redo2}
                    atalho="Ctrl+Y"
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(redo)}
                  />
                  <ItemMais
                    rotulo={
                      formatoPincel === null
                        ? "Pincel de formatação (copiar)"
                        : "Pincel de formatação (aplicar)"
                    }
                    icone={Paintbrush}
                    desabilitado={edicaoDesabilitada}
                    ativo={formatoPincel !== null}
                    aoClicar={aoPincel}
                  />
                  <ItemMais
                    rotulo="Limpar formatação"
                    icone={RemoveFormatting}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(limparFormatacao)}
                  />
                </div>
              </div>

              <div className="barra-mais-separador" role="separator" />

              <div className="barra-mais-secao">
                <span className="barra-mais-titulo">Texto e estilo</span>
                <div className="barra-mais-lista">
                  <ItemMais
                    rotulo="Tachado"
                    icone={Strikethrough}
                    atalho="Ctrl+Shift+X"
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(alternarEnvolver("~~"))}
                  />
                  <ItemMais
                    rotulo="Sublinhado"
                    icone={Underline}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(alternarSublinhado)}
                  />
                  <ItemMais
                    rotulo="Destaque"
                    icone={Highlighter}
                    atalho="Ctrl+Shift+H"
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(alternarEnvolver("=="))}
                  />
                  <ItemMais
                    rotulo="Sobrescrito"
                    icone={Superscript}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(alternarSobrescrito)}
                  />
                  <ItemMais
                    rotulo="Subscrito"
                    icone={Subscript}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(alternarSubscrito)}
                  />
                </div>
              </div>

              <div className="barra-mais-separador" role="separator" />

              <div className="barra-mais-secao">
                <span className="barra-mais-titulo">Código e inserção</span>
                <div className="barra-mais-lista">
                  <ItemMais
                    rotulo="Código inline"
                    icone={Code}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(alternarEnvolver("`"))}
                  />
                  <ItemMais
                    rotulo="Bloco de código"
                    icone={SquareCode}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(inserirBlocoDeCodigo())}
                  />
                  <ItemMais
                    rotulo="Citação"
                    icone={Quote}
                    atalho="Ctrl+Shift+."
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(alternarPrefixoLinha("citacao"))}
                  />
                  <ItemMais
                    rotulo="Régua horizontal"
                    icone={Minus}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(inserirRegua)}
                  />
                  <ItemMais
                    rotulo="Wikilink"
                    icone={Brackets}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(inserirWikilink)}
                  />
                  <ItemMais
                    rotulo="Embed"
                    icone={Image}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(inserirEmbed)}
                  />
                  <ItemMais
                    rotulo="Anexar arquivo"
                    icone={Paperclip}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => void aoAnexar()}
                  />
                  <ItemMais
                    rotulo="Matemática inline"
                    icone={Sigma}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(alternarMatematicaInline)}
                  />
                  <ItemMais
                    rotulo="Bloco de matemática"
                    icone={SquareFunction}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(inserirBlocoMatematico)}
                  />
                </div>
              </div>

              <div className="barra-mais-separador" role="separator" />

              <div className="barra-mais-secao">
                <span className="barra-mais-titulo">Cores e alinhamento</span>
                <div className="barra-mais-linha-controles">
                  <div className="barra-mais-grupo-controle">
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
                  </div>
                  <span className="barra-edicao-separador" aria-hidden />
                  <div className="barra-mais-grupo-controle" role="group" aria-label="Alinhamento">
                    <BotaoEdicao
                      rotulo="Alinhar à esquerda"
                      icone={TextAlignStart}
                      desabilitado={edicaoDesabilitada}
                      aoClicar={() => executarDoMais(alinhar("left"))}
                    />
                    <BotaoEdicao
                      rotulo="Centralizar"
                      icone={TextAlignCenter}
                      desabilitado={edicaoDesabilitada}
                      aoClicar={() => executarDoMais(alinhar("center"))}
                    />
                    <BotaoEdicao
                      rotulo="Alinhar à direita"
                      icone={TextAlignEnd}
                      desabilitado={edicaoDesabilitada}
                      aoClicar={() => executarDoMais(alinhar("right"))}
                    />
                    <BotaoEdicao
                      rotulo="Justificar"
                      icone={TextAlignJustify}
                      desabilitado={edicaoDesabilitada}
                      aoClicar={() => executarDoMais(alinhar("justify"))}
                    />
                  </div>
                </div>
              </div>

              <div className="barra-mais-separador" role="separator" />

              <div className="barra-mais-secao">
                <span className="barra-mais-titulo">Edição e linhas</span>
                <div className="barra-mais-lista">
                  <ItemMais
                    rotulo="Cortar"
                    icone={Scissors}
                    atalho="Ctrl+X"
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => {
                      setMaisAberto(false);
                      if (visao) void cortarSelecao(visao, areaReal);
                    }}
                  />
                  <ItemMais
                    rotulo="Copiar"
                    icone={Copy}
                    atalho="Ctrl+C"
                    desabilitado={visao === null}
                    aoClicar={() => void aoCopiar()}
                  />
                  <ItemMais
                    rotulo="Colar"
                    icone={ClipboardPaste}
                    atalho="Ctrl+V"
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => {
                      setMaisAberto(false);
                      if (visao) void colarNaSelecao(visao, areaReal);
                    }}
                  />
                  <ItemMais
                    rotulo="Mover linha para cima"
                    icone={MoveUp}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(trocarLinhaParaCima)}
                  />
                  <ItemMais
                    rotulo="Mover linha para baixo"
                    icone={MoveDown}
                    desabilitado={edicaoDesabilitada}
                    aoClicar={() => executarDoMais(trocarLinhaParaBaixo)}
                  />
                </div>
              </div>

              <div className="barra-mais-separador" role="separator" />

              <div className="barra-mais-secao">
                <button
                  type="button"
                  className="barra-mais-item barra-mais-subsecao-toggle"
                  aria-expanded={textToolsAberto}
                  disabled={edicaoDesabilitada}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => setTextToolsAberto((v) => !v)}
                >
                  <Wand strokeWidth={1.75} aria-hidden />
                  <span className="barra-mais-item-rotulo">Ferramentas de texto</span>
                  {textToolsAberto ? (
                    <ChevronDown className="barra-mais-subsecao-seta" strokeWidth={1.75} aria-hidden />
                  ) : (
                    <ChevronRight className="barra-mais-subsecao-seta" strokeWidth={1.75} aria-hidden />
                  )}
                </button>
                {textToolsAberto ? (
                  <div className="barra-mais-sublista">
                    {catalogoTextTools.map((ferramenta, indice) => (
                      <div key={ferramenta.id}>
                        {indice > 0 && ferramenta.grupo !== catalogoTextTools[indice - 1].grupo ? (
                          <div className="barra-mais-separador" role="separator" />
                        ) : null}
                        <button
                          type="button"
                          className="barra-mais-item barra-mais-subitem"
                          disabled={edicaoDesabilitada}
                          onMouseDown={(e) => e.preventDefault()}
                          onClick={() => aoEscolherTextTools(ferramenta)}
                        >
                          <span className="barra-mais-item-rotulo">{ferramenta.rotulo}</span>
                        </button>
                      </div>
                    ))}
                  </div>
                ) : null}
              </div>

              <div className="barra-mais-separador" role="separator" />

              <div className="barra-mais-secao">
                <span className="barra-mais-titulo">Visualização</span>
                <div className="barra-mais-lista">
                  {gitDisponivel && !somenteLeitura && aoAlternarBlame ? (
                    <ItemMais
                      rotulo={
                        blameAtivo
                          ? "Ocultar autoria por linha (Blame)"
                          : "Mostrar autoria por linha (Blame)"
                      }
                      icone={GitCommitHorizontal}
                      ativo={blameAtivo}
                      aoClicar={() => {
                        setMaisAberto(false);
                        aoAlternarBlame();
                      }}
                    />
                  ) : null}
                  <ItemMais
                    rotulo="Modo trabalho (esconder painéis)"
                    icone={PanelLeftClose}
                    ativo={telaCheiaDaCasca.telaCheia === "trabalho"}
                    aoClicar={() => {
                      setMaisAberto(false);
                      telaCheiaDaCasca.aoAlternarTrabalho();
                    }}
                  />
                </div>
              </div>
            </div>,
            document.body,
          )
        : null}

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
