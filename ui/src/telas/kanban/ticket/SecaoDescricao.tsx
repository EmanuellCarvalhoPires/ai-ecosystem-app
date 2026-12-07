import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
} from "react";
import { createPortal } from "react-dom";
import { AlignLeft, Check, Image as IconeImagem, ImageOff, Loader2, ZoomIn } from "lucide-react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { mensagemDeErro } from "../../../api";
import { arquivoLerBinario } from "../../../consultas/apiConsultas";
import { linkResolver } from "../../../editor/apiNotas";
import { useSugestoesReferencia } from "../../../editor/SugestoesReferencia";
import { LinkExterno } from "../../../links/ChipLink";
import { ehUrlExterna } from "../../../links/urls";
import type { DestinoNota } from "../../../editor/registroEditores";
import { separarAlvo } from "../../../navegacao/sumario";
import { avisar } from "../../comum/avisos";
import { atualizarTicketComHistorico } from "../acoesKanban";
import { kanbanAnexar, kanbanLerAnexo, kanbanRemoverAnexo, type Anexo, type Ticket } from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import {
  adquirirImagemDescricao,
  chaveImagemDescricao,
  urlImagemEmCache,
} from "./cacheImagemDescricao";
import {
  PREFIXO_IMAGEM_COFRE,
  decodificarAlvoImagem,
  encontrarAnexoAdicionado,
  extrairImagensColadas,
  extrairImagensDaDescricao,
  formatarReferenciaImagem,
  inserirTextoNoCursor,
  prepararMarkdownDescricao,
  type AlvoImagemDecodificado,
} from "./descricaoImagens";
import {
  HistoricoColagens,
  acaoDeHistorico,
  type ColagemImagem,
  type ItemColagem,
} from "./historicoColagens";
import { LightboxAnexo, type EstadoLightbox } from "./SecaoAnexos";
import { mimeDeImagem, nomeArquivoParaAnexar } from "./vinculos";
import "./secaoDescricao.css";
import { ComDitado } from "../../../ditado/BotaoDitado";

export interface PropsSecaoDescricao {
  ticket: Ticket;
  caminhoQuadro: string;
  editando: boolean;
  rascunho: string | null;
  aoIniciarEdicao: (rascunhoInicial: string) => void;
  aoMudarRascunho: (valor: string) => void;
  aoEncerrarEdicao: () => void;
  aoAdotarTicket: (ticket: Ticket) => void;
  /** Navegação customizada para wikilinks (ex.: descarregar descrição e fechar o modal do ticket). */
  aoAbrirNota?: (caminhoNota: string, destino?: DestinoNota) => void;
}

const PLUGINS_REMARK = [remarkGfm];

const PROTOCOLO_SEGURO = new RegExp(
  `^(https?:|mailto:|wikilink:|${PREFIXO_IMAGEM_COFRE.replace("://", ":")}|#|/)`,
  "i",
);

function transformarUrlSegura(url: string): string {
  const limpa = url.trim();
  if (!limpa) return "";
  if (PROTOCOLO_SEGURO.test(limpa) || !limpa.includes(":")) return limpa;
  return "";
}

async function lerBytesImagemCofre(
  alvo: string,
  caminhoTicket: string,
): Promise<ArrayBuffer> {
  if (alvo.startsWith(".ai-kanban/anexos/")) {
    return kanbanLerAnexo(alvo);
  }
  const resolvido = await linkResolver(alvo, caminhoTicket).catch(() => null);
  const candidato = resolvido ?? alvo;
  if (candidato.startsWith(".ai-kanban/anexos/")) {
    return kanbanLerAnexo(candidato);
  }
  return arquivoLerBinario(candidato);
}

/** Hook que resolve uma imagem do cofre (ou URL externa) em URL pronta para `<img>`. */
function useUrlImagemDescricao(
  info: Pick<AlvoImagemDecodificado, "tipo" | "alvo">,
  caminhoTicket: string,
): { url: string | null; carregando: boolean; erro: boolean } {
  const chave = info.tipo === "cofre" ? chaveImagemDescricao(caminhoTicket, info.alvo) : null;
  // AIE-65: a URL vem do cache compartilhado; remontar o componente não volta ao "Carregando"
  // nem lê o arquivo de novo (a troca de altura reposicionava a descrição a cada renderização).
  const [resultado, setResultado] = useState<{
    chave: string | null;
    url: string | null;
    erro: boolean;
  }>({ chave: null, url: null, erro: false });

  const alvo = info.alvo;
  useEffect(() => {
    if (chave === null) return;
    let ativo = true;
    const concessao = adquirirImagemDescricao(chave, async () => {
      const bytes = await lerBytesImagemCofre(alvo, caminhoTicket);
      return new Blob([bytes], { type: mimeDeImagem(alvo) });
    });
    concessao.promessa
      .then((url) => {
        if (ativo) setResultado({ chave, url: url || null, erro: url === "" });
      })
      .catch(() => {
        if (ativo) setResultado({ chave, url: null, erro: true });
      });
    return () => {
      ativo = false;
      concessao.liberar();
    };
  }, [chave, alvo, caminhoTicket]);

  if (info.tipo === "externa") return { url: info.alvo, carregando: false, erro: false };
  if (info.tipo === "invalida" || chave === null) return { url: null, carregando: false, erro: true };

  const url = urlImagemEmCache(chave) ?? (resultado.chave === chave ? resultado.url : null);
  const erro = url === null && resultado.chave === chave && resultado.erro;
  return { url, carregando: url === null && !erro, erro };
}

/** Dados que a imagem do Markdown precisa; vão por contexto para o componente `img` não mudar nunca. */
interface ValorImagensDescricao {
  anexos: readonly Anexo[];
  caminhoTicket: string;
  aoAbrirLightbox: (estado: EstadoLightbox) => void;
}

const ContextoImagensDescricao = createContext<ValorImagensDescricao>({
  anexos: [],
  caminhoTicket: "",
  aoAbrirLightbox: () => undefined,
});

/** Renderiza uma imagem inline no Markdown da descrição com leitura via cofre e lightbox. */
function ImagemDescricao({ src, alt }: { src?: string; alt?: string }) {
  const { anexos, caminhoTicket, aoAbrirLightbox } = useContext(ContextoImagensDescricao);
  const info = useMemo(() => decodificarAlvoImagem(src, anexos), [src, anexos]);
  const { url, carregando, erro } = useUrlImagemDescricao(info, caminhoTicket);
  const nome =
    alt?.trim() ||
    (info.alvo ? info.alvo.split(/[\\/]/).pop() ?? info.alvo : "Imagem");

  if (erro) {
    return (
      <span className="ai-kanban-desc-img-estado">
        <ImageOff size={15} strokeWidth={1.75} aria-hidden />
        <span>Imagem não encontrada: {nome}</span>
      </span>
    );
  }

  if (carregando || !url) {
    return (
      <span className="ai-kanban-desc-img-estado is-carregando">
        <Loader2 size={15} strokeWidth={1.75} className="ai-kanban-desc-girar" aria-hidden />
        <span>Carregando imagem…</span>
      </span>
    );
  }

  return (
    <span className="ai-kanban-desc-img-wrap">
      <button
        type="button"
        className="ai-kanban-desc-img-btn"
        aria-label={`Ampliar imagem: ${nome}`}
        title={nome}
        onClick={(e) => {
          e.preventDefault();
          e.stopPropagation();
          aoAbrirLightbox({ src: url, nome, abridor: e.currentTarget });
        }}
      >
        <img
          className="ai-kanban-desc-img"
          src={url}
          alt={nome}
          style={info.larguraPx ? { maxWidth: `${info.larguraPx}px` } : undefined}
        />
        <span className="ai-kanban-desc-img-zoom" aria-hidden>
          <ZoomIn size={14} strokeWidth={1.75} />
        </span>
      </button>
    </span>
  );
}

/** Componentes do Markdown da descrição. Ficam fora do componente (identidade fixa): se mudassem a
 * cada renderização, o React remontaria todas as imagens e links a cada alteração (AIE-65). */
function criarComponentesMarkdown(
  aoClicarWikilink: { current: (e: MouseEvent<HTMLAnchorElement>, alvo: string) => void },
): Components {
  return {
    a: ({ href, children }) => {
      if (href?.startsWith("wikilink:")) {
        const alvo = decodeURIComponent(href.slice("wikilink:".length));
        return (
          <a
            href={href}
            className="internal-link"
            onClick={(e) => aoClicarWikilink.current(e, alvo)}
          >
            {children}
          </a>
        );
      }
      // Links externos (AIE-41): URL solta vira mini card; abrem no navegador padrão.
      if (ehUrlExterna(href)) {
        return <LinkExterno href={href}>{children}</LinkExterno>;
      }
      return (
        <a
          href={href}
          target="_blank"
          rel="noopener noreferrer"
          onClick={(e) => e.stopPropagation()}
        >
          {children}
        </a>
      );
    },
    img: ({ src, alt }) => <ImagemDescricao src={src} alt={alt} />,
  };
}

/** Miniatura ao vivo exibida dentro do campo de edição da descrição. */
function CartaoPreviewImagemEditor({
  tipo,
  alvo,
  alt,
  caminhoTicket,
  aoAbrirLightbox,
}: {
  tipo: "externa" | "cofre";
  alvo: string;
  alt: string;
  caminhoTicket: string;
  aoAbrirLightbox: (estado: EstadoLightbox) => void;
}) {
  const info = useMemo(() => ({ tipo, alvo }), [tipo, alvo]);
  const { url, carregando, erro } = useUrlImagemDescricao(info, caminhoTicket);

  return (
    <button
      type="button"
      className="ai-kanban-desc-preview-card"
      aria-label={`Ampliar preview: ${alt}`}
      title={alt}
      disabled={!url}
      onClick={(e) => {
        e.preventDefault();
        e.stopPropagation();
        if (url) {
          aoAbrirLightbox({ src: url, nome: alt, abridor: e.currentTarget });
        }
      }}
    >
      <div className="ai-kanban-desc-preview-midia">
        {erro ? (
          <ImageOff size={18} strokeWidth={1.75} aria-hidden />
        ) : carregando || !url ? (
          <Loader2 size={18} strokeWidth={1.75} className="ai-kanban-desc-girar" aria-hidden />
        ) : (
          <img className="ai-kanban-desc-preview-img" src={url} alt={alt} />
        )}
      </div>
      <span className="ai-kanban-desc-preview-legenda">{alt}</span>
    </button>
  );
}

/** Primeiro ancestral com rolagem vertical (o corpo do modal do ticket). */
function ancestralRolavel(el: HTMLElement): HTMLElement | null {
  for (let pai = el.parentElement; pai; pai = pai.parentElement) {
    const { overflowY } = getComputedStyle(pai);
    if ((overflowY === "auto" || overflowY === "scroll") && pai.scrollHeight > pai.clientHeight) {
      return pai;
    }
  }
  return null;
}

/** Altura que o texto pede, medida sem deixar a altura anterior (e a rolagem) mudar na tela. */
function medirAlturaTexto(ta: HTMLTextAreaElement): number {
  const anterior = ta.style.height;
  ta.style.height = "auto";
  const altura = ta.scrollHeight;
  ta.style.height = anterior;
  return altura;
}

/** Seção de descrição em Markdown renderizado, com edição ao clicar, preview de imagens e Ctrl+V. */
export function SecaoDescricao({
  ticket,
  caminhoQuadro,
  editando,
  rascunho,
  aoIniciarEdicao,
  aoMudarRascunho,
  aoEncerrarEdicao,
  aoAdotarTicket,
  aoAbrirNota: aoAbrirNotaProp,
}: PropsSecaoDescricao) {
  const { editavel, recarregar, aoAbrirNota: aoAbrirNotaContexto } = useKanban();

  const [salvoRecente, setSalvoRecente] = useState(false);
  const [colandoImagem, setColandoImagem] = useState(0);
  const [lightbox, setLightbox] = useState<EstadoLightbox | null>(null);

  const raizRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<HTMLDivElement>(null);
  const editorRef = useRef<HTMLTextAreaElement>(null);
  const timerSalvoRef = useRef<number | undefined>(undefined);
  const focoPendenteRef = useRef<"editor" | "view" | null>(null);
  // AIE-91: Ctrl+Z na descrição também desfaz a colagem de imagem (referência e anexo).
  const historicoColagensRef = useRef(new HistoricoColagens());
  const operandoHistoricoRef = useRef(false);

  const textoSalvo = ticket.description || "";
  const textoEmEdicao = rascunho ?? textoSalvo;
  const textoEmEdicaoRef = useRef(textoEmEdicao);
  const menuReferencias = useSugestoesReferencia({
    campoRef: editorRef,
    valor: textoEmEdicao,
    aoMudar: aoMudarRascunho,
  });
  textoEmEdicaoRef.current = textoEmEdicao;

  const ticketRef = useRef(ticket);
  ticketRef.current = ticket;

  useEffect(() => {
    setLightbox(null);
  }, [ticket.filePath]);

  // O histórico das colagens vale para uma edição de um ticket: ao encerrar ou trocar, recomeça.
  useEffect(() => {
    if (!editando) historicoColagensRef.current.limpar();
  }, [editando]);
  useEffect(() => {
    historicoColagensRef.current.limpar();
  }, [ticket.filePath]);

  useEffect(() => {
    return () => {
      window.clearTimeout(timerSalvoRef.current);
    };
  }, []);

  useEffect(() => {
    if (!editando) return;
    if (focoPendenteRef.current === "editor") {
      focoPendenteRef.current = null;
      const id = window.requestAnimationFrame(() => {
        const ta = editorRef.current;
        if (!ta) return;
        ta.focus();
        ta.setSelectionRange(ta.value.length, ta.value.length);
      });
      return () => window.cancelAnimationFrame(id);
    }
  }, [editando]);

  useEffect(() => {
    if (editando) return;
    if (focoPendenteRef.current === "view") {
      focoPendenteRef.current = null;
      const id = window.requestAnimationFrame(() => {
        viewRef.current?.focus();
      });
      return () => window.cancelAnimationFrame(id);
    }
  }, [editando]);

  useLayoutEffect(() => {
    if (!editando) return;
    const ta = editorRef.current;
    if (!ta) return;
    // AIE-65: medir com `height: auto` encolhe a página por um instante e o navegador corrige a rolagem
    // do modal; guardar e devolver a rolagem evita o pulo a cada caractere digitado.
    const rolavel = ancestralRolavel(ta);
    const rolagem = rolavel?.scrollTop ?? 0;
    const alvo = Math.min(Math.max(medirAlturaTexto(ta), 110), 420);
    if (ta.style.height !== `${alvo}px`) ta.style.height = `${alvo}px`;
    if (rolavel && rolavel.scrollTop !== rolagem) rolavel.scrollTop = rolagem;
  }, [editando, rascunho]);

  const markdownPreparado = useMemo(
    () => prepararMarkdownDescricao(textoSalvo),
    [textoSalvo],
  );

  const imagensNoRascunho = useMemo(
    () => (editando ? extrairImagensDaDescricao(textoEmEdicao, ticket.attachments ?? []) : []),
    [editando, textoEmEdicao, ticket.attachments],
  );

  const anexarEInserirImagens = useCallback(
    async (
      imagens: readonly File[],
      inicioSel: number,
      fimSel: number,
      iniciarSeFechado: boolean,
    ) => {
      if (!editavel || imagens.length === 0) return;

      const textoBaseInicial = textoEmEdicaoRef.current;
      if (iniciarSeFechado) {
        focoPendenteRef.current = "editor";
        aoIniciarEdicao(textoBaseInicial);
      }

      setColandoImagem((n) => n + imagens.length);
      const referencias: string[] = [];
      const itensColagem: ItemColagem[] = [];
      const agora = new Date();
      let ticketMaisRecente = ticketRef.current;

      try {
        for (let i = 0; i < imagens.length; i++) {
          const original = imagens[i];
          const nome = nomeArquivoParaAnexar(original.name, original.type, i, agora);
          const arquivo =
            nome === original.name
              ? original
              : new File([original], nome, { type: original.type || "image/png" });

          try {
            const anexosAntes = ticketMaisRecente.attachments ?? [];
            const atualizado = await kanbanAnexar(
              ticketMaisRecente.filePath,
              caminhoQuadro,
              arquivo,
            );
            const adicionado = encontrarAnexoAdicionado(anexosAntes, atualizado);
            ticketMaisRecente = atualizado;
            aoAdotarTicket(atualizado);
            if (adicionado) {
              referencias.push(formatarReferenciaImagem(adicionado));
              itensColagem.push({ arquivo, caminhoAnexo: adicionado.path });
            }
          } catch (err) {
            avisar(`Não foi possível anexar ${nome}: ${mensagemDeErro(err)}`, {
              tipo: "erro",
              duracaoMs: 8000,
            });
          }
        }

        if (referencias.length > 0) {
          const insercao = referencias.join("\n");
          const baseAtual = textoEmEdicaoRef.current;
          const { texto, cursor } = inserirTextoNoCursor(
            baseAtual,
            inicioSel,
            fimSel,
            insercao,
          );
          textoEmEdicaoRef.current = texto;
          aoMudarRascunho(texto);
          historicoColagensRef.current.registrar({
            textoAntes: baseAtual,
            textoDepois: texto,
            inicio: inicioSel,
            fim: fimSel,
            itens: itensColagem,
          });

          window.requestAnimationFrame(() => {
            const ta = editorRef.current;
            if (!ta) return;
            ta.focus();
            ta.setSelectionRange(cursor, cursor);
          });

          avisar(
            referencias.length === 1
              ? "Imagem colada na descrição."
              : `${referencias.length} imagens coladas na descrição.`,
            { tipo: "sucesso" },
          );
          await recarregar();
        }
      } finally {
        setColandoImagem((n) => Math.max(0, n - imagens.length));
      }
    },
    [
      editavel,
      caminhoQuadro,
      aoIniciarEdicao,
      aoAdotarTicket,
      aoMudarRascunho,
      recarregar,
    ],
  );

  /** Ctrl+Z numa colagem: tira a referência do texto e apaga os anexos que ela criou. */
  const desfazerColagem = useCallback(
    async (colagem: ColagemImagem) => {
      operandoHistoricoRef.current = true;
      try {
        historicoColagensRef.current.confirmarDesfeita();
        textoEmEdicaoRef.current = colagem.textoAntes;
        aoMudarRascunho(colagem.textoAntes);
        window.requestAnimationFrame(() => {
          const ta = editorRef.current;
          if (!ta) return;
          ta.focus();
          ta.setSelectionRange(colagem.inicio, colagem.inicio);
        });

        let atual = ticketRef.current;
        for (const item of colagem.itens) {
          try {
            atual = await kanbanRemoverAnexo(atual.filePath, item.caminhoAnexo);
            ticketRef.current = atual;
            aoAdotarTicket(atual);
          } catch (err) {
            avisar(`Não foi possível remover o anexo ${item.arquivo.name}: ${mensagemDeErro(err)}`, {
              tipo: "erro",
              duracaoMs: 8000,
            });
          }
        }
        avisar("Desfeito: imagem e anexo removidos.", { tipo: "info", duracaoMs: 2200 });
        await recarregar();
      } finally {
        operandoHistoricoRef.current = false;
      }
    },
    [aoAdotarTicket, aoMudarRascunho, recarregar],
  );

  /** Ctrl+Y depois de desfazer: anexa os arquivos de novo e devolve a referência ao texto. */
  const refazerColagem = useCallback(
    async (colagem: ColagemImagem) => {
      operandoHistoricoRef.current = true;
      try {
        const referencias: string[] = [];
        const itens: ItemColagem[] = [];
        let atual = ticketRef.current;
        for (const item of colagem.itens) {
          try {
            const anexosAntes = atual.attachments ?? [];
            const atualizado = await kanbanAnexar(atual.filePath, caminhoQuadro, item.arquivo);
            const adicionado = encontrarAnexoAdicionado(anexosAntes, atualizado);
            atual = atualizado;
            ticketRef.current = atualizado;
            aoAdotarTicket(atualizado);
            if (adicionado) {
              referencias.push(formatarReferenciaImagem(adicionado));
              itens.push({ arquivo: item.arquivo, caminhoAnexo: adicionado.path });
            }
          } catch (err) {
            avisar(`Não foi possível anexar ${item.arquivo.name}: ${mensagemDeErro(err)}`, {
              tipo: "erro",
              duracaoMs: 8000,
            });
          }
        }
        if (referencias.length === 0) return;

        const { texto, cursor } = inserirTextoNoCursor(
          colagem.textoAntes,
          colagem.inicio,
          colagem.fim,
          referencias.join("\n"),
        );
        historicoColagensRef.current.confirmarRefeita({ ...colagem, textoDepois: texto, itens });
        textoEmEdicaoRef.current = texto;
        aoMudarRascunho(texto);
        window.requestAnimationFrame(() => {
          const ta = editorRef.current;
          if (!ta) return;
          ta.focus();
          ta.setSelectionRange(cursor, cursor);
        });
        avisar("Refeito: imagem e anexo recriados.", { tipo: "info", duracaoMs: 2200 });
        await recarregar();
      } finally {
        operandoHistoricoRef.current = false;
      }
    },
    [aoAdotarTicket, aoMudarRascunho, caminhoQuadro, recarregar],
  );

  /** Ctrl+Z e Ctrl+Y no campo: trata só a colagem de imagem; o resto continua com o campo. */
  function tratarHistoricoDaColagem(e: KeyboardEvent<HTMLTextAreaElement>): boolean {
    const acao = acaoDeHistorico(e.nativeEvent);
    if (acao === null || operandoHistoricoRef.current || colandoImagem > 0) return false;
    const texto = textoEmEdicaoRef.current;
    if (acao === "desfazer") {
      const colagem = historicoColagensRef.current.proximaParaDesfazer(texto);
      if (!colagem) return false;
      e.preventDefault();
      void desfazerColagem(colagem);
      return true;
    }
    const colagem = historicoColagensRef.current.proximaParaRefazer(texto);
    if (!colagem) return false;
    e.preventDefault();
    void refazerColagem(colagem);
    return true;
  }

  // Captura Ctrl+V na janela antes do listener global do ModalTicket quando o foco está na descrição.
  useEffect(() => {
    if (!editavel) return;

    function aoColarNaDescricao(e: ClipboardEvent) {
      if (document.querySelector(".fundo-modal, .menu-suspenso")) return;
      const alvo = e.target instanceof Node ? e.target : null;
      const noEditor = Boolean(editando && editorRef.current && alvo === editorRef.current);
      const naVisualizacao = Boolean(
        !editando && viewRef.current && alvo === viewRef.current,
      );
      if (!noEditor && !naVisualizacao) return;

      const imagens = extrairImagensColadas(e.clipboardData);
      if (imagens.length === 0) return;

      e.preventDefault();
      e.stopPropagation();

      if (noEditor && editorRef.current) {
        const inicio = editorRef.current.selectionStart ?? textoEmEdicaoRef.current.length;
        const fim = editorRef.current.selectionEnd ?? inicio;
        void anexarEInserirImagens(imagens, inicio, fim, false);
      } else {
        const fimTexto = textoEmEdicaoRef.current.length;
        void anexarEInserirImagens(imagens, fimTexto, fimTexto, true);
      }
    }

    window.addEventListener("paste", aoColarNaDescricao, true);
    return () => window.removeEventListener("paste", aoColarNaDescricao, true);
  }, [editavel, editando, anexarEInserirImagens]);

  function iniciar() {
    if (!editavel) return;
    focoPendenteRef.current = "editor";
    aoIniciarEdicao(textoSalvo);
  }

  function cancelar() {
    focoPendenteRef.current = "view";
    aoEncerrarEdicao();
  }

  async function salvar() {
    if (!editavel || colandoImagem > 0) return;
    const novoTexto = (rascunho ?? textoSalvo).trim();
    focoPendenteRef.current = "view";
    aoEncerrarEdicao();

    try {
      const atualizado = await atualizarTicketComHistorico(ticket, caminhoQuadro, {
        descricao: novoTexto,
      });
      aoAdotarTicket(atualizado);
      setSalvoRecente(true);
      window.clearTimeout(timerSalvoRef.current);
      timerSalvoRef.current = window.setTimeout(() => setSalvoRecente(false), 2200);
      avisar("Descrição salva.", { tipo: "sucesso" });
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  const aoClicarWikilinkRef = useRef<(e: MouseEvent<HTMLAnchorElement>, alvo: string) => void>(
    () => undefined,
  );
  const componentesMarkdown = useMemo(
    () => criarComponentesMarkdown(aoClicarWikilinkRef),
    [],
  );
  const valorImagens = useMemo<ValorImagensDescricao>(
    () => ({
      anexos: ticket.attachments ?? [],
      caminhoTicket: ticket.filePath,
      aoAbrirLightbox: setLightbox,
    }),
    [ticket.attachments, ticket.filePath],
  );

  function aoClicarWikilink(e: MouseEvent<HTMLAnchorElement>, alvo: string) {
    e.preventDefault();
    e.stopPropagation();
    const separado = separarAlvo(alvo);
    const notaAlvo = separado.nota || ticket.filePath;
    linkResolver(notaAlvo, ticket.filePath)
      .then((resolvido) => {
        if (resolvido) {
          if (aoAbrirNotaProp) {
            aoAbrirNotaProp(resolvido, separado.destino ?? undefined);
          } else {
            aoAbrirNotaContexto(resolvido, separado.destino ?? undefined, true);
          }
        } else {
          avisar("Nota não encontrada no cofre.", { tipo: "aviso" });
        }
      })
      .catch((err: unknown) => {
        avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
      });
  }

  aoClicarWikilinkRef.current = aoClicarWikilink;

  const sujo =
    editando && rascunho !== null && rascunho.trim() !== textoSalvo.trim();
  const containerModal = raizRef.current?.closest(".ai-kanban-modal") ?? null;

  return (
    <div ref={raizRef} className="ai-kanban-section">
      <div className="ai-kanban-section-header-row">
        <div className="ai-kanban-section-header">
          <span className="ai-kanban-section-icon" aria-hidden>
            <AlignLeft size={18} strokeWidth={1.75} />
          </span>
          <span>Descrição</span>
        </div>

        <span
          className={`ai-kanban-saved-indicator${salvoRecente ? " is-visible" : ""}`}
          aria-live="polite"
        >
          {salvoRecente && (
            <>
              <span className="ai-kanban-saved-icon" aria-hidden>
                <Check size={13} strokeWidth={1.75} />
              </span>
              <span>Salvo</span>
            </>
          )}
        </span>
      </div>

      <div className="ai-kanban-section-body">
        {!editando ? (
          <div
            ref={viewRef}
            className={`ai-kanban-desc-view ${textoSalvo.trim() ? "markdown-rendered" : "is-empty"}`}
            role={editavel ? "button" : undefined}
            tabIndex={editavel ? 0 : undefined}
            aria-label={editavel ? "Editar descrição" : undefined}
            title={editavel ? "Editar descrição" : undefined}
            onClick={(e) => {
              const alvo = e.target instanceof HTMLElement ? e.target : null;
              if (alvo?.closest("a, button")) {
                e.stopPropagation();
                return;
              }
              iniciar();
            }}
            onKeyDown={(e) => {
              if (!editavel) return;
              if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
                e.preventDefault();
                iniciar();
              }
            }}
          >
            {textoSalvo.trim() ? (
              <ContextoImagensDescricao.Provider value={valorImagens}>
              <Markdown
                remarkPlugins={PLUGINS_REMARK}
                urlTransform={transformarUrlSegura}
                components={componentesMarkdown}
              >
                {markdownPreparado}
              </Markdown>
              </ContextoImagensDescricao.Provider>
            ) : (
              <span className="ai-kanban-desc-placeholder">
                Adicione uma descrição mais detalhada…
              </span>
            )}
          </div>
        ) : (
          <>
            <div className="ai-kanban-desc-editor-wrap">
              <ComDitado>
                <textarea
                  ref={editorRef}
                  className="ai-kanban-desc-editor"
                  placeholder="Adicione uma descrição mais detalhada…"
                  aria-label="Descrição"
                  rows={5}
                  value={textoEmEdicao}
                  onChange={(e) => aoMudarRascunho(e.target.value)}
                  onKeyDown={(e) => {
                    if (menuReferencias.aoTeclar(e)) return;
                    if (tratarHistoricoDaColagem(e)) return;
                    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                      e.preventDefault();
                      void salvar();
                    } else if (e.key === "Escape") {
                      e.stopPropagation();
                      if (sujo) {
                        avisar(
                          "Há alterações não salvas. Use Ctrl+Enter para salvar ou o botão Cancelar.",
                          { tipo: "aviso" },
                        );
                      } else {
                        cancelar();
                      }
                    }
                  }}
                />
              </ComDitado>
              {menuReferencias.menu}

              {(imagensNoRascunho.length > 0 || colandoImagem > 0) && (
                <div className="ai-kanban-desc-preview-bar">
                  <div className="ai-kanban-desc-preview-titulo">
                    {colandoImagem > 0 ? (
                      <>
                        <Loader2
                          size={14}
                          strokeWidth={1.75}
                          className="ai-kanban-desc-girar"
                          aria-hidden
                        />
                        <span>Anexando imagem…</span>
                      </>
                    ) : (
                      <>
                        <IconeImagem size={14} strokeWidth={1.75} aria-hidden />
                        <span>
                          {imagensNoRascunho.length === 1
                            ? "Preview da imagem"
                            : `Preview das imagens (${imagensNoRascunho.length})`}
                        </span>
                      </>
                    )}
                  </div>

                  {imagensNoRascunho.length > 0 && (
                    <div className="ai-kanban-desc-preview-lista">
                      {imagensNoRascunho.map((img) => (
                        <CartaoPreviewImagemEditor
                          key={img.chave}
                          tipo={img.tipo}
                          alvo={img.alvo}
                          alt={img.alt}
                          caminhoTicket={ticket.filePath}
                          aoAbrirLightbox={setLightbox}
                        />
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>

            <div className="ai-kanban-desc-actions">
              <button
                type="button"
                className="ai-kanban-btn-primary"
                disabled={colandoImagem > 0}
                onClick={(e) => {
                  e.preventDefault();
                  void salvar();
                }}
              >
                Salvar
              </button>
              <button
                type="button"
                className="ai-kanban-btn-secondary"
                onClick={(e) => {
                  e.preventDefault();
                  cancelar();
                }}
              >
                Cancelar
              </button>
              <span className="ai-kanban-hint">
                Ctrl+Enter para salvar · Ctrl+V cola imagem
              </span>
            </div>
          </>
        )}
      </div>

      {lightbox &&
        (containerModal ? (
          createPortal(
            <LightboxAnexo estado={lightbox} aoFechar={() => setLightbox(null)} />,
            containerModal,
          )
        ) : (
          <div className="ai-kanban-desc-lightbox-fixo">
            <LightboxAnexo estado={lightbox} aoFechar={() => setLightbox(null)} />
          </div>
        ))}
    </div>
  );
}
