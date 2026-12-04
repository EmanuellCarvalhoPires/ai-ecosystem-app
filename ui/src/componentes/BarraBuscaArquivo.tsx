import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type RefObject,
} from "react";
import type { EditorView } from "@codemirror/view";
import { CaseSensitive, ChevronDown, ChevronUp, X } from "lucide-react";
import {
  definirBuscaEditor,
  irParaOcorrencia,
  limparBuscaEditor,
  obterEstadoBusca,
} from "../editor/buscaEditor";

/** Evento global disparado quando o usuário aciona Ctrl+F para buscar no arquivo ativo. */
export const EVENTO_ABRIR_BUSCA_ARQUIVO = "aie2:abrir-busca-arquivo";

const CHAVE_HIGHLIGHT_GERAL = "aie-busca-matches";
const CHAVE_HIGHLIGHT_ATIVA = "aie-busca-ativa";
const LIMITE_OCORRENCIAS_DOM = 5_000;
const LIMITE_SELECAO_INICIAL = 120;

interface PropsCorpoBarra {
  termo: string;
  diferenciarCaixa: boolean;
  total: number;
  indiceAtivo: number;
  inputRef: RefObject<HTMLInputElement | null>;
  className?: string;
  style?: CSSProperties;
  aoMudarTermo: (termo: string) => void;
  aoAlternarCaixa: () => void;
  aoAnterior: () => void;
  aoProxima: () => void;
  aoFechar: () => void;
}

/** Interface visual compartilhada da barra flutuante de busca in-file. */
function CorpoBarraBusca({
  termo,
  diferenciarCaixa,
  total,
  indiceAtivo,
  inputRef,
  className,
  style,
  aoMudarTermo,
  aoAlternarCaixa,
  aoAnterior,
  aoProxima,
  aoFechar,
}: PropsCorpoBarra) {
  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>) {
    if (evento.key === "Escape") {
      evento.preventDefault();
      evento.stopPropagation();
      aoFechar();
      return;
    }
    if ((evento.ctrlKey || evento.metaKey) && evento.key.toLowerCase() === "f") {
      evento.preventDefault();
      evento.stopPropagation();
      inputRef.current?.focus();
      inputRef.current?.select();
      return;
    }
    if (evento.key === "F3") {
      evento.preventDefault();
      evento.stopPropagation();
      if (evento.shiftKey) aoAnterior();
      else aoProxima();
    }
  }

  function aoTeclarInput(evento: KeyboardEvent<HTMLInputElement>) {
    if (evento.key === "Enter") {
      evento.preventDefault();
      evento.stopPropagation();
      if (evento.shiftKey) aoAnterior();
      else aoProxima();
    }
  }

  const semResultados = termo !== "" && total === 0;
  const contadorTexto =
    termo === "" ? "" : total === 0 ? "0 de 0" : `${indiceAtivo + 1} de ${total}`;

  return (
    <div
      className={className ? `barra-busca-arquivo ${className}` : "barra-busca-arquivo"}
      style={style}
      role="search"
      aria-label="Buscar no arquivo"
      onKeyDown={aoTeclar}
    >
      <input
        ref={inputRef}
        type="text"
        className="barra-busca-arquivo-campo"
        aria-label="Buscar no arquivo"
        placeholder="Buscar no arquivo..."
        value={termo}
        onChange={(e) => aoMudarTermo(e.target.value)}
        onKeyDown={aoTeclarInput}
      />
      {contadorTexto !== "" ? (
        <span
          className={
            semResultados
              ? "barra-busca-arquivo-contador barra-busca-arquivo-sem-resultados"
              : "barra-busca-arquivo-contador"
          }
          aria-live="polite"
        >
          {contadorTexto}
        </span>
      ) : null}
      <button
        type="button"
        className="barra-busca-arquivo-botao"
        aria-pressed={diferenciarCaixa}
        aria-label="Diferenciar maiúsculas e minúsculas"
        title="Diferenciar maiúsculas e minúsculas"
        onClick={aoAlternarCaixa}
      >
        <CaseSensitive className="lucide" strokeWidth={1.75} aria-hidden />
      </button>
      <button
        type="button"
        className="barra-busca-arquivo-botao"
        aria-label="Ocorrência anterior"
        title="Ocorrência anterior (Shift+Enter)"
        disabled={total === 0}
        onClick={aoAnterior}
      >
        <ChevronUp className="lucide" strokeWidth={1.75} aria-hidden />
      </button>
      <button
        type="button"
        className="barra-busca-arquivo-botao"
        aria-label="Próxima ocorrência"
        title="Próxima ocorrência (Enter)"
        disabled={total === 0}
        onClick={aoProxima}
      >
        <ChevronDown className="lucide" strokeWidth={1.75} aria-hidden />
      </button>
      <button
        type="button"
        className="barra-busca-arquivo-botao"
        aria-label="Fechar busca"
        title="Fechar busca (Esc)"
        onClick={aoFechar}
      >
        <X className="lucide" strokeWidth={1.75} aria-hidden />
      </button>
    </div>
  );
}

/**
 * Barra de busca integrada a uma instância CodeMirror 6 (EditorNota / EditorTexto).
 * Quando `ativo` é true, intercepta o evento global de busca com `preventDefault()`
 * para que o fallback DOM não abra por cima.
 */
export function BarraBuscaEditor({
  visao,
  ativo,
}: {
  visao: EditorView | null;
  ativo: boolean;
}) {
  const [visaoAberta, setVisaoAberta] = useState<EditorView | null>(null);
  const [termo, setTermo] = useState("");
  const [diferenciarCaixa, setDiferenciarCaixa] = useState(false);
  const [total, setTotal] = useState(0);
  const [indiceAtivo, setIndiceAtivo] = useState(-1);

  const aberta = visao !== null && visaoAberta === visao;

  const inputRef = useRef<HTMLInputElement | null>(null);
  const visaoRef = useRef(visao);
  const ativoRef = useRef(ativo);
  const termoRef = useRef(termo);
  const caixaRef = useRef(diferenciarCaixa);

  useLayoutEffect(() => {
    visaoRef.current = visao;
    ativoRef.current = ativo;
    termoRef.current = termo;
    caixaRef.current = diferenciarCaixa;
  });

  const aplicarEstado = useCallback(
    (estado: { ocorrencias: readonly unknown[]; indiceAtivo: number }) => {
      setTotal(estado.ocorrencias.length);
      setIndiceAtivo(estado.indiceAtivo);
    },
    [],
  );

  useEffect(() => {
    function aoAbrirBusca(evento: Event) {
      const v = visaoRef.current;
      if (!ativoRef.current || !v) return;
      evento.preventDefault();

      const selecao = v.state.selection.main;
      let termoInicial = termoRef.current;
      if (!selecao.empty && selecao.to - selecao.from <= LIMITE_SELECAO_INICIAL) {
        const selecionado = v.state.sliceDoc(selecao.from, selecao.to);
        if (!selecionado.includes("\n")) {
          termoInicial = selecionado;
          setTermo(selecionado);
        }
      }

      setVisaoAberta(v);
      if (termoInicial !== "") {
        const estado = definirBuscaEditor(v, {
          termo: termoInicial,
          diferenciarCaixa: caixaRef.current,
        });
        aplicarEstado(estado);
      } else {
        aplicarEstado(obterEstadoBusca(v.state));
      }

      requestAnimationFrame(() => {
        inputRef.current?.focus();
        inputRef.current?.select();
      });
    }

    window.addEventListener(EVENTO_ABRIR_BUSCA_ARQUIVO, aoAbrirBusca, true);
    return () => window.removeEventListener(EVENTO_ABRIR_BUSCA_ARQUIVO, aoAbrirBusca, true);
  }, [aplicarEstado]);

  function aoMudarTermo(novoTermo: string) {
    setTermo(novoTermo);
    if (!visao) return;
    const estado = definirBuscaEditor(visao, {
      termo: novoTermo,
      diferenciarCaixa,
    });
    aplicarEstado(estado);
  }

  function aoAlternarCaixa() {
    const novaCaixa = !diferenciarCaixa;
    setDiferenciarCaixa(novaCaixa);
    if (!visao) return;
    const estado = definirBuscaEditor(visao, {
      termo,
      diferenciarCaixa: novaCaixa,
    });
    aplicarEstado(estado);
  }

  function aoAnterior() {
    if (!visao) return;
    aplicarEstado(irParaOcorrencia(visao, -1));
  }

  function aoProxima() {
    if (!visao) return;
    aplicarEstado(irParaOcorrencia(visao, 1));
  }

  function aoFechar() {
    setVisaoAberta(null);
    setTotal(0);
    setIndiceAtivo(-1);
    if (visao) {
      limparBuscaEditor(visao);
      requestAnimationFrame(() => visao.focus());
    }
  }

  if (!aberta || !visao) return null;

  return (
    <CorpoBarraBusca
      termo={termo}
      diferenciarCaixa={diferenciarCaixa}
      total={total}
      indiceAtivo={indiceAtivo}
      inputRef={inputRef}
      aoMudarTermo={aoMudarTermo}
      aoAlternarCaixa={aoAlternarCaixa}
      aoAnterior={aoAnterior}
      aoProxima={aoProxima}
      aoFechar={aoFechar}
    />
  );
}

/* ---------- Busca DOM para abas sem CodeMirror ---------- */

function escaparRegex(texto: string): string {
  return texto.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function elementoVisivel(el: HTMLElement, raiz: HTMLElement): boolean {
  let atual: HTMLElement | null = el;
  while (atual && atual !== raiz.parentElement) {
    if (atual.hidden) return false;
    const estilo = window.getComputedStyle(atual);
    if (estilo.display === "none" || estilo.visibility === "hidden") return false;
    if (atual === raiz) break;
    atual = atual.parentElement;
  }
  return true;
}

function coletarOcorrenciasDom(
  raiz: HTMLElement,
  termo: string,
  diferenciarCaixa: boolean,
): Range[] {
  if (termo === "") return [];
  const flags = diferenciarCaixa ? "g" : "gi";
  const regex = new RegExp(escaparRegex(termo), flags);
  const ranges: Range[] = [];

  const walker = document.createTreeWalker(raiz, NodeFilter.SHOW_TEXT);
  let atual = walker.nextNode();
  while (atual !== null) {
    const pai = atual.parentElement;
    if (
      pai &&
      !pai.closest("script, style, noscript, template, .barra-busca-arquivo") &&
      elementoVisivel(pai, raiz)
    ) {
      const texto = atual.nodeValue ?? "";
      if (texto !== "") {
        regex.lastIndex = 0;
        let match: RegExpExecArray | null;
        while ((match = regex.exec(texto)) !== null) {
          const range = document.createRange();
          range.setStart(atual, match.index);
          range.setEnd(atual, match.index + match[0].length);
          ranges.push(range);
          if (ranges.length >= LIMITE_OCORRENCIAS_DOM) return ranges;
        }
      }
    }
    atual = walker.nextNode();
  }
  return ranges;
}

function suportaHighlights(): boolean {
  return (
    typeof Highlight !== "undefined" &&
    typeof CSS !== "undefined" &&
    "highlights" in CSS &&
    CSS.highlights !== undefined
  );
}

function limparHighlightsDom(): void {
  if (!suportaHighlights()) return;
  CSS.highlights.delete(CHAVE_HIGHLIGHT_GERAL);
  CSS.highlights.delete(CHAVE_HIGHLIGHT_ATIVA);
}

function aplicarHighlightsDom(ranges: readonly Range[], indiceAtivo: number): void {
  if (!suportaHighlights()) return;
  if (ranges.length === 0) {
    limparHighlightsDom();
    return;
  }
  const gerais = ranges.filter((_, i) => i !== indiceAtivo);
  if (gerais.length > 0) {
    CSS.highlights.set(CHAVE_HIGHLIGHT_GERAL, new Highlight(...gerais));
  } else {
    CSS.highlights.delete(CHAVE_HIGHLIGHT_GERAL);
  }
  const ativa = indiceAtivo >= 0 ? ranges[indiceAtivo] : undefined;
  if (ativa) {
    CSS.highlights.set(CHAVE_HIGHLIGHT_ATIVA, new Highlight(ativa));
  } else {
    CSS.highlights.delete(CHAVE_HIGHLIGHT_ATIVA);
  }
}

function encontrarContainerRolavel(el: HTMLElement | null, raiz: HTMLElement): HTMLElement | null {
  let atual = el;
  while (atual && atual !== raiz.parentElement) {
    const estilo = window.getComputedStyle(atual);
    const podeY =
      (estilo.overflowY === "auto" || estilo.overflowY === "scroll") &&
      atual.scrollHeight > atual.clientHeight;
    if (podeY) return atual;
    if (atual === raiz) break;
    atual = atual.parentElement;
  }
  const conteudoAbas = raiz.closest(".conteudo-abas");
  if (
    conteudoAbas instanceof HTMLElement &&
    conteudoAbas.scrollHeight > conteudoAbas.clientHeight
  ) {
    return conteudoAbas;
  }
  return null;
}

function rolarParaRange(range: Range, raiz: HTMLElement): void {
  const pai =
    range.startContainer instanceof HTMLElement
      ? range.startContainer
      : range.startContainer.parentElement;
  if (!pai) return;

  const container = encontrarContainerRolavel(pai, raiz);
  if (!container) {
    pai.scrollIntoView({ block: "nearest", inline: "nearest" });
    return;
  }
  const rectRange = range.getBoundingClientRect();
  const rectCont = container.getBoundingClientRect();
  if (rectRange.height === 0 && rectRange.width === 0) return;

  const margem = 24;
  if (rectRange.top < rectCont.top + margem || rectRange.bottom > rectCont.bottom - margem) {
    const delta =
      rectRange.top - rectCont.top - container.clientHeight / 2 + rectRange.height / 2;
    container.scrollTop += delta;
  }
}

function calcularPosicaoPainel(painel: HTMLElement): CSSProperties | undefined {
  const ancora = painel.closest<HTMLElement>(".conteudo-abas") ?? painel;
  const rect = ancora.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return undefined;
  return {
    top: Math.max(0, Math.round(rect.top) + 8),
    right: Math.max(8, Math.round(window.innerWidth - rect.right) + 16),
  };
}

/**
 * Barra de busca flutuante de fallback para abas que não usam CodeMirror
 * (ex.: visualizadores de DOCX, PDF em texto, planilhas, logs, telas de módulo).
 */
export function BarraBuscaDom() {
  const [aberta, setAberta] = useState(false);
  const [termo, setTermo] = useState("");
  const [diferenciarCaixa, setDiferenciarCaixa] = useState(false);
  const [total, setTotal] = useState(0);
  const [indiceAtivo, setIndiceAtivo] = useState(-1);
  const [estiloPosicao, setEstiloPosicao] = useState<CSSProperties | undefined>(undefined);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const painelRef = useRef<HTMLElement | null>(null);
  const rangesRef = useRef<Range[]>([]);
  const ultimoFocoRef = useRef<HTMLElement | null>(null);
  const termoRef = useRef(termo);
  const caixaRef = useRef(diferenciarCaixa);

  useLayoutEffect(() => {
    termoRef.current = termo;
    caixaRef.current = diferenciarCaixa;
  });

  const executarBusca = useCallback(
    (termoAlvo: string, caixaAlvo: boolean, indiceDesejado?: number) => {
      const painel = painelRef.current;
      if (!painel || !painel.isConnected || painel.hidden) {
        rangesRef.current = [];
        limparHighlightsDom();
        setTotal(0);
        setIndiceAtivo(-1);
        return;
      }

      const ranges = coletarOcorrenciasDom(painel, termoAlvo, caixaAlvo);
      rangesRef.current = ranges;
      const qtd = ranges.length;
      if (qtd === 0) {
        limparHighlightsDom();
        setTotal(0);
        setIndiceAtivo(-1);
        return;
      }

      const proximoIndice =
        indiceDesejado === undefined
          ? 0
          : ((indiceDesejado % qtd) + qtd) % qtd;
      setTotal(qtd);
      setIndiceAtivo(proximoIndice);
      aplicarHighlightsDom(ranges, proximoIndice);
      rolarParaRange(ranges[proximoIndice], painel);
    },
    [],
  );

  const fecharBusca = useCallback((devolverFoco: boolean) => {
    setAberta(false);
    setTotal(0);
    setIndiceAtivo(-1);
    rangesRef.current = [];
    limparHighlightsDom();
    if (devolverFoco) {
      const alvo = ultimoFocoRef.current;
      const painel = painelRef.current;
      requestAnimationFrame(() => {
        if (alvo && alvo.isConnected && painel?.contains(alvo)) {
          alvo.focus();
        } else if (painel && painel.isConnected && !painel.hidden) {
          painel.focus();
        }
      });
    }
    painelRef.current = null;
  }, []);

  useEffect(() => {
    function aoAbrirBusca(evento: Event) {
      if (evento.defaultPrevented) return;
      // Aguarda os listeners síncronos (inclusive em fase de captura) das abas CodeMirror.
      queueMicrotask(() => {
        if (evento.defaultPrevented) return;
        const painel = document.querySelector<HTMLElement>(".painel-aba:not([hidden])");
        if (!painel) return;

        if (document.activeElement instanceof HTMLElement && !document.activeElement.closest(".barra-busca-arquivo")) {
          ultimoFocoRef.current = document.activeElement;
        }
        painelRef.current = painel;

        let termoInicial = termoRef.current;
        const selecao = window.getSelection();
        if (selecao && !selecao.isCollapsed) {
          const textoSel = selecao.toString();
          if (
            textoSel.length > 0 &&
            textoSel.length <= LIMITE_SELECAO_INICIAL &&
            !textoSel.includes("\n") &&
            selecao.anchorNode &&
            painel.contains(selecao.anchorNode)
          ) {
            termoInicial = textoSel;
            setTermo(textoSel);
          }
        }

        setEstiloPosicao(calcularPosicaoPainel(painel));
        setAberta(true);
        if (termoInicial !== "") {
          executarBusca(termoInicial, caixaRef.current);
        } else {
          limparHighlightsDom();
          setTotal(0);
          setIndiceAtivo(-1);
        }

        requestAnimationFrame(() => {
          inputRef.current?.focus();
          inputRef.current?.select();
        });
      });
    }

    window.addEventListener(EVENTO_ABRIR_BUSCA_ARQUIVO, aoAbrirBusca);
    return () => {
      window.removeEventListener(EVENTO_ABRIR_BUSCA_ARQUIVO, aoAbrirBusca);
      limparHighlightsDom();
    };
  }, [executarBusca]);

  // Acompanha redimensionamento e troca/ocultação da aba ativa.
  useEffect(() => {
    if (!aberta) return;
    const painel = painelRef.current;
    if (!painel) return;

    function atualizarOuFechar() {
      const p = painelRef.current;
      if (!p || !p.isConnected || p.hidden) {
        fecharBusca(false);
        return;
      }
      setEstiloPosicao(calcularPosicaoPainel(p));
    }

    const observador = new MutationObserver(atualizarOuFechar);
    if (painel.parentElement) {
      observador.observe(painel.parentElement, {
        attributes: true,
        attributeFilter: ["hidden"],
        childList: true,
        subtree: true,
      });
    }

    window.addEventListener("resize", atualizarOuFechar);
    return () => {
      observador.disconnect();
      window.removeEventListener("resize", atualizarOuFechar);
    };
  }, [aberta, fecharBusca]);

  function aoMudarTermo(novoTermo: string) {
    setTermo(novoTermo);
    executarBusca(novoTermo, diferenciarCaixa);
  }

  function aoAlternarCaixa() {
    const novaCaixa = !diferenciarCaixa;
    setDiferenciarCaixa(novaCaixa);
    executarBusca(termo, novaCaixa);
  }

  function navegar(delta: 1 | -1) {
    const painel = painelRef.current;
    if (!painel) return;
    const ranges = rangesRef.current;
    if (ranges.length === 0) {
      executarBusca(termo, diferenciarCaixa);
      return;
    }
    const qtd = ranges.length;
    const base = indiceAtivo >= 0 ? indiceAtivo : delta > 0 ? -1 : 0;
    const proximo = (((base + delta) % qtd) + qtd) % qtd;
    setIndiceAtivo(proximo);
    aplicarHighlightsDom(ranges, proximo);
    rolarParaRange(ranges[proximo], painel);
  }

  if (!aberta) return null;

  return (
    <CorpoBarraBusca
      className="barra-busca-arquivo-dom"
      style={estiloPosicao}
      termo={termo}
      diferenciarCaixa={diferenciarCaixa}
      total={total}
      indiceAtivo={indiceAtivo}
      inputRef={inputRef}
      aoMudarTermo={aoMudarTermo}
      aoAlternarCaixa={aoAlternarCaixa}
      aoAnterior={() => navegar(-1)}
      aoProxima={() => navegar(1)}
      aoFechar={() => fecharBusca(true)}
    />
  );
}
