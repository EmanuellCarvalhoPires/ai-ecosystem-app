import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import ReactMarkdown, { defaultUrlTransform, type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import {
  ChevronLeft,
  ChevronRight,
  Copy,
  FileCode2,
  FileEdit,
  FileText,
  ImageOff,
  PanelLeft,
  RefreshCw,
  ScrollText,
  Terminal,
  User,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { mensagemDeErro } from "../../api";
import { AgentBadge } from "../../componentes/AgentBadge";
import { Modal } from "../../componentes/Modal";
import { ScreenHeader, type VisaoScreenHeader } from "../../componentes/ScreenHeader";
import { arquivoLerBinario } from "../../consultas/apiConsultas";
import { linkResolver, notaLer } from "../../editor/apiNotas";
import type { DestinoNota } from "../../editor/registroEditores";
import { formatarMomento } from "../../formatos";
import { executarComando } from "../../casca/comandos";
import { IconeIaLocal } from "../../componentes/IconeIaLocal";
import {
  iaLocalLogLer,
  sessaoBruto,
  sessaoLer,
  sessaoNotaLog,
  type BrutoSessao,
  type DetalheSessao,
  type ImagemSessao,
  type ResumoSessao,
} from "./apiSessoes";
import { ConversaIaLocal } from "./ConversaIaLocal";
import {
  carregarListaSessoes,
  chaveDaSessao,
  iniciarAtualizacaoSessoes,
  publicarDetalheSessao,
  useEstadoSessoes,
} from "./estadoSessoes";
import { ORIGEM_IA_LOCAL, type DetalheIaLocal } from "./iaLocal";
import {
  agruparEventos,
  agruparTurnosVisuais,
  dataUrlDaImagemSessao,
  idCurto,
  mensagemErroSessao,
  mimeImagemPorCaminho,
  pastaDoProjeto,
  prepararMarkdownComImagens,
  PREFIXO_IMAGEM_COFRE,
  removerFrontmatterMarkdown,
  resumoDaAtividade,
  rotuloAgente,
  rotuloPapel,
  rotuloTipoFilha,
  separarRodapeControle,
} from "./sessoes";
import "./sessoes.css";

type VisaoSessao = "conversa" | "markdown" | "bruto";

interface ItemLightbox {
  url: string;
  nome: string;
}

interface EstadoLightbox {
  itens: ItemLightbox[];
  indice: number;
}

const VISOES_SESSAO: readonly VisaoScreenHeader[] = [
  { id: "conversa", rotulo: "Conversa" },
  { id: "markdown", rotulo: "Markdown" },
  { id: "bruto", rotulo: "Bruto" },
];

function transformarUrlSessao(url: string): string {
  if (url.startsWith(PREFIXO_IMAGEM_COFRE)) return url;
  return defaultUrlTransform(url);
}

/** Mapeamento base de Markdown para conversa (títulos até h3, tabelas com rolagem horizontal). */
const COMPONENTES_MARKDOWN_BASE: Components = {
  h1: ({ children }) => <h3 className="log-md-h">{children}</h3>,
  h2: ({ children }) => <h3 className="log-md-h">{children}</h3>,
  h3: ({ children }) => <h4 className="log-md-h">{children}</h4>,
  h4: ({ children }) => <h5 className="log-md-h">{children}</h5>,
  table: ({ children }) => (
    <div className="log-md-tabela-wrap">
      <table>{children}</table>
    </div>
  ),
  a: ({ href, children }) => (
    <a href={href} target="_blank" rel="noreferrer">
      {children}
    </a>
  ),
};

/** Carrega uma imagem do cofre via `linkResolver` + `arquivoLerBinario` e abre o lightbox ao clicar. */
function ImagemMarkdownSessao({
  src,
  alt,
  caminhoNota,
  aoAbrirLightbox,
}: {
  src?: string;
  alt?: string;
  caminhoNota: string | null;
  aoAbrirLightbox: (url: string, nome: string) => void;
}) {
  const [urlBlob, setUrlBlob] = useState<string | null>(null);
  const [erro, setErro] = useState(false);

  const info = useMemo(() => {
    if (!src) return null;
    if (src.startsWith(PREFIXO_IMAGEM_COFRE)) {
      const semPrefixo = src.slice(PREFIXO_IMAGEM_COFRE.length);
      const [brutoAlvo, fragmento] = semPrefixo.split("#");
      let alvo: string;
      try {
        alvo = decodeURIComponent(brutoAlvo);
      } catch {
        alvo = brutoAlvo;
      }
      const larguraMatch = fragmento?.match(/^w=(\d+)$/);
      const larguraPx = larguraMatch ? Number(larguraMatch[1]) : null;
      return { tipo: "cofre" as const, alvo, larguraPx };
    }
    if (/^(?:https?:|data:|blob:)/i.test(src)) {
      return { tipo: "externa" as const, alvo: src, larguraPx: null };
    }
    return { tipo: "cofre" as const, alvo: src, larguraPx: null };
  }, [src]);

  useEffect(() => {
    if (!info || info.tipo !== "cofre") return;
    let ativo = true;
    let blobCriado: string | null = null;
    setErro(false);
    setUrlBlob(null);

    const carregar = async () => {
      let resolvido: string | null;
      try {
        resolvido = await linkResolver(info.alvo, caminhoNota ?? "");
      } catch {
        resolvido = null;
      }
      const candidato =
        resolvido ?? info.alvo.replace(/\\/g, "/").replace(/^\.\//, "").replace(/^\/+/, "");
      const bytes = await arquivoLerBinario(candidato);
      if (!ativo) return;
      const mime = mimeImagemPorCaminho(candidato) ?? "image/png";
      blobCriado = URL.createObjectURL(new Blob([bytes], { type: mime }));
      setUrlBlob(blobCriado);
    };

    void carregar().catch(() => {
      if (ativo) setErro(true);
    });

    return () => {
      ativo = false;
      if (blobCriado !== null) URL.revokeObjectURL(blobCriado);
    };
  }, [info, caminhoNota]);

  if (!info) return null;

  const nome =
    alt && alt.trim().length > 0
      ? alt.trim()
      : (info.alvo.split(/[\\/]/).pop() ?? info.alvo);

  if (info.tipo === "externa") {
    return (
      <span className="log-markdown-imagem-wrap">
        <button
          type="button"
          className="log-markdown-imagem-botao"
          aria-label={`Ampliar imagem ${nome}`}
          onClick={() => aoAbrirLightbox(info.alvo, nome)}
        >
          <img className="log-markdown-imagem" src={info.alvo} alt={nome} />
        </button>
      </span>
    );
  }

  if (erro) {
    return (
      <span className="log-imagem-ausente">
        <ImageOff size={14} strokeWidth={1.75} aria-hidden />
        <span>Imagem não encontrada: {nome}</span>
      </span>
    );
  }

  if (!urlBlob) {
    return <span className="log-imagem-ausente">Carregando imagem...</span>;
  }

  const estiloLargura =
    info.larguraPx !== null && info.larguraPx >= 24 && info.larguraPx <= 2400
      ? { maxWidth: `${info.larguraPx}px` }
      : undefined;

  return (
    <span className="log-markdown-imagem-wrap">
      <button
        type="button"
        className="log-markdown-imagem-botao"
        aria-label={`Ampliar imagem ${nome}`}
        onClick={() => aoAbrirLightbox(urlBlob, nome)}
      >
        <img className="log-markdown-imagem" src={urlBlob} alt={nome} style={estiloLargura} />
      </button>
    </span>
  );
}

/** Grade de miniaturas clicáveis de um bloco da conversa. */
function GradeImagensSessao({
  imagens,
  classeExtra,
  aoAbrirLightbox,
}: {
  imagens: ImagemSessao[];
  classeExtra?: string;
  aoAbrirLightbox: (itens: ItemLightbox[], indice: number) => void;
}) {
  const itensValidos = useMemo(() => {
    const lista: ItemLightbox[] = [];
    for (const img of imagens) {
      const url = dataUrlDaImagemSessao(img);
      if (url) lista.push({ url, nome: img.nome });
    }
    return lista;
  }, [imagens]);

  if (itensValidos.length === 0) return null;

  return (
    <div className={classeExtra ? `log-imagens-grade ${classeExtra}` : "log-imagens-grade"}>
      {itensValidos.map((item, idx) => (
        <button
          key={`${item.nome}-${idx}`}
          type="button"
          className="log-imagem-cartao"
          aria-label={`Ampliar imagem ${item.nome}`}
          onClick={() => aoAbrirLightbox(itensValidos, idx)}
        >
          <img className="log-imagem-miniatura" src={item.url} alt={item.nome} loading="lazy" />
          <span className="log-imagem-legenda" title={item.nome}>
            {item.nome}
          </span>
        </button>
      ))}
    </div>
  );
}

/** Modal lightbox acessível para inspecionar imagens da sessão em tamanho ampliado. */
function LightboxSessao({
  estado,
  aoMudarIndice,
  aoFechar,
}: {
  estado: EstadoLightbox;
  aoMudarIndice: (novoIndice: number) => void;
  aoFechar: () => void;
}) {
  const [tamanhoReal, setTamanhoReal] = useState(false);
  const total = estado.itens.length;
  const indiceAtual = Math.max(0, Math.min(estado.indice, total - 1));
  const atual = estado.itens[indiceAtual];

  useEffect(() => {
    setTamanhoReal(false);
  }, [indiceAtual, atual?.url]);

  useEffect(() => {
    if (total <= 1) return;
    function aoTeclar(e: KeyboardEvent) {
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        aoMudarIndice((indiceAtual - 1 + total) % total);
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        aoMudarIndice((indiceAtual + 1) % total);
      }
    }
    window.addEventListener("keydown", aoTeclar);
    return () => window.removeEventListener("keydown", aoTeclar);
  }, [indiceAtual, total, aoMudarIndice]);

  if (!atual) return null;

  return (
    <Modal
      fecharNoFundo
      aoFechar={aoFechar}
      rotulo={`Visualização da imagem ${atual.nome}`}
      classeModal="sessoes-lightbox-modal"
      nivel="dialogo"
    >
      <div className="sessoes-lightbox-cabecalho">
        <span className="sessoes-lightbox-titulo" title={atual.nome}>
          {atual.nome}
        </span>
        <div className="sessoes-lightbox-controles">
          {total > 1 && (
            <>
              <button
                type="button"
                className="botao"
                aria-label="Imagem anterior"
                title="Anterior"
                onClick={() => aoMudarIndice((indiceAtual - 1 + total) % total)}
              >
                <ChevronLeft className="icone-sm" strokeWidth={1.75} aria-hidden />
              </button>
              <span className="sessoes-lightbox-contador">
                {indiceAtual + 1} / {total}
              </span>
              <button
                type="button"
                className="botao"
                aria-label="Próxima imagem"
                title="Próxima"
                onClick={() => aoMudarIndice((indiceAtual + 1) % total)}
              >
                <ChevronRight className="icone-sm" strokeWidth={1.75} aria-hidden />
              </button>
            </>
          )}
          <button
            type="button"
            className="botao"
            aria-pressed={tamanhoReal}
            onClick={() => setTamanhoReal((v) => !v)}
          >
            {tamanhoReal ? (
              <>
                <ZoomOut className="icone-sm" strokeWidth={1.75} aria-hidden /> Ajustar
              </>
            ) : (
              <>
                <ZoomIn className="icone-sm" strokeWidth={1.75} aria-hidden /> Tamanho real
              </>
            )}
          </button>
          <button
            type="button"
            className="botao"
            data-foco-inicial
            aria-label="Fechar visualização"
            title="Fechar (Esc)"
            onClick={aoFechar}
          >
            <X className="icone-sm" strokeWidth={1.75} aria-hidden />
          </button>
        </div>
      </div>
      <div className="sessoes-lightbox-palco">
        <img
          className={
            tamanhoReal
              ? "sessoes-lightbox-imagem sessoes-lightbox-imagem-real"
              : "sessoes-lightbox-imagem"
          }
          src={atual.url}
          alt={atual.nome}
        />
      </div>
    </Modal>
  );
}

/** Hora ou data e hora da última modificação da sessão. */
function momentoDaSessao(sessao: ResumoSessao): string {
  return formatarMomento(new Date(sessao.mtime_ms).toISOString());
}

/** Formata tamanho em bytes para KB/MB de forma legível. */
function formatarTamanhoBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

/**
 * Área central de Logs de Sessão (componente LogChat + visões Markdown e Bruto):
 * cabeçalho unificado na zona 5 com seletor segmentado e leitura rolável na zona 6.
 */
export function TelaSessoes({
  ativo = true,
  esquerdaAberta = true,
  aoMostrarLista,
  aoAbrirNota,
}: {
  ativo?: boolean;
  esquerdaAberta?: boolean;
  aoMostrarLista?: () => void;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
}) {
  const { lista, atualizando, escolhida, filtro } = useEstadoSessoes();
  const [visao, setVisao] = useState<VisaoSessao>("conversa");
  const [chaveCarregada, setChaveCarregada] = useState<string | null>(null);
  const [detalhe, setDetalhe] = useState<DetalheSessao | null>(null);
  const [detalheIa, setDetalheIa] = useState<DetalheIaLocal | null>(null);
  const [recargaIa, setRecargaIa] = useState(0);
  const [erroDetalhe, setErroDetalhe] = useState<string | null>(null);
  const [caminhoNota, setCaminhoNota] = useState<string | null>(null);
  const [textoMarkdown, setTextoMarkdown] = useState<string | null>(null);
  const [erroMarkdown, setErroMarkdown] = useState<string | null>(null);
  const [carregandoMarkdown, setCarregandoMarkdown] = useState(false);
  const [bruto, setBruto] = useState<BrutoSessao | null>(null);
  const [erroBruto, setErroBruto] = useState<string | null>(null);
  const [carregandoBruto, setCarregandoBruto] = useState(false);
  const [copiado, setCopiado] = useState(false);
  const [brutoCopiado, setBrutoCopiado] = useState(false);
  const [avisoCopia, setAvisoCopia] = useState("");
  const [lightbox, setLightbox] = useState<EstadoLightbox | null>(null);
  const contadorDetalhe = useRef(0);
  const timerCopiaId = useRef<number | null>(null);
  const timerCopiaBruto = useRef<number | null>(null);
  const timerAvisoCopia = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerCopiaId.current !== null) window.clearTimeout(timerCopiaId.current);
      if (timerCopiaBruto.current !== null) window.clearTimeout(timerCopiaBruto.current);
      if (timerAvisoCopia.current !== null) window.clearTimeout(timerAvisoCopia.current);
    };
  }, []);

  // Atualiza a lista na abertura e a cada 30 s enquanto a aba está ativa.
  useEffect(() => {
    if (!ativo) return;
    return iniciarAtualizacaoSessoes();
  }, [ativo]);

  const sessaoEscolhida = useMemo(
    () => (lista ?? []).find((s) => chaveDaSessao(s) === escolhida) ?? null,
    [lista, escolhida],
  );
  const agenteEscolhido = sessaoEscolhida?.agente ?? null;
  const idEscolhido = sessaoEscolhida?.id ?? null;
  const mtimeEscolhida = sessaoEscolhida?.mtime_ms ?? null;

  // Limpa o estado anterior imediatamente ao trocar de sessão.
  if (escolhida !== chaveCarregada) {
    setChaveCarregada(escolhida);
    setDetalhe(null);
    setDetalheIa(null);
    setErroDetalhe(null);
    setCaminhoNota(null);
    setTextoMarkdown(null);
    setErroMarkdown(null);
    setCarregandoMarkdown(false);
    setBruto(null);
    setErroBruto(null);
    setCarregandoBruto(false);
    setCopiado(false);
    setBrutoCopiado(false);
    setAvisoCopia("");
    setLightbox(null);
  }

  // Lê a sessão escolhida; relê quando a lista mostra que o arquivo mudou.
  useEffect(() => {
    if (agenteEscolhido === null || idEscolhido === null) return;
    const numero = ++contadorDetalhe.current;
    const chave = `${agenteEscolhido}:${idEscolhido}`;
    if (agenteEscolhido === ORIGEM_IA_LOCAL) {
      iaLocalLogLer(idEscolhido)
        .then((d) => {
          if (numero !== contadorDetalhe.current) return;
          setDetalheIa(d);
          setErroDetalhe(null);
          publicarDetalheSessao({ chave, sessao: null, ia: d });
        })
        .catch((e: unknown) => {
          if (numero !== contadorDetalhe.current) return;
          setDetalheIa(null);
          setErroDetalhe(mensagemDeErro(e));
        });
      return;
    }
    sessaoLer(agenteEscolhido, idEscolhido)
      .then((d) => {
        if (numero !== contadorDetalhe.current) return;
        setDetalhe(d);
        setErroDetalhe(null);
        publicarDetalheSessao({ chave, sessao: d, ia: null });
      })
      .catch((e: unknown) => {
        if (numero !== contadorDetalhe.current) return;
        setDetalhe(null);
        setErroDetalhe(mensagemDeErro(e));
      });
  }, [agenteEscolhido, idEscolhido, mtimeEscolhida, recargaIa]);

  // Um log da IA local gravado ao vivo é relido a cada 2 s até a pergunta terminar.
  const aoVivoIa = detalheIa?.meta.estado === "ao_vivo";
  useEffect(() => {
    if (!aoVivoIa || !ativo) return;
    const intervalo = window.setInterval(() => setRecargaIa((n) => n + 1), 2000);
    return () => window.clearInterval(intervalo);
  }, [aoVivoIa, ativo]);

  // Procura a nota de log da sessão escolhida no índice do cofre.
  useEffect(() => {
    if (idEscolhido === null) return;
    let ativoPedido = true;
    sessaoNotaLog(idEscolhido)
      .then((c) => {
        if (ativoPedido) setCaminhoNota(c);
      })
      .catch(() => {
        if (ativoPedido) setCaminhoNota(null);
      });
    return () => {
      ativoPedido = false;
    };
  }, [idEscolhido]);

  // Carrega a nota Markdown sob demanda quando a visão "Markdown" está ativa.
  useEffect(() => {
    if (visao !== "markdown" || !caminhoNota) return;
    let ativoPedido = true;
    setCarregandoMarkdown(true);
    setErroMarkdown(null);
    notaLer(caminhoNota)
      .then((n) => {
        if (!ativoPedido) return;
        setTextoMarkdown(n.texto);
      })
      .catch((e: unknown) => {
        if (!ativoPedido) return;
        setErroMarkdown(mensagemDeErro(e));
      })
      .finally(() => {
        if (ativoPedido) setCarregandoMarkdown(false);
      });
    return () => {
      ativoPedido = false;
    };
  }, [visao, caminhoNota]);

  // Carrega o arquivo bruto (JSONL ou dump .db) sob demanda na visão "Bruto".
  useEffect(() => {
    if (visao !== "bruto" || agenteEscolhido === null || idEscolhido === null) return;
    let ativoPedido = true;
    setCarregandoBruto(true);
    setErroBruto(null);
    sessaoBruto(agenteEscolhido, idEscolhido)
      .then((res) => {
        if (!ativoPedido) return;
        setBruto(res);
      })
      .catch((e: unknown) => {
        if (!ativoPedido) return;
        setErroBruto(mensagemDeErro(e));
      })
      .finally(() => {
        if (ativoPedido) setCarregandoBruto(false);
      });
    return () => {
      ativoPedido = false;
    };
  }, [visao, agenteEscolhido, idEscolhido, mtimeEscolhida]);

  const blocosConversa = useMemo(() => (detalhe ? agruparEventos(detalhe.eventos) : []), [detalhe]);
  const turnosVisuais = useMemo(() => agruparTurnosVisuais(blocosConversa), [blocosConversa]);

  function aoTeclarVisao(evento: ReactKeyboardEvent<HTMLDivElement>) {
    const atual = Math.max(0, VISOES_SESSAO.findIndex((v) => v.id === visao));
    let destino: number | null = null;
    if (evento.key === "ArrowRight") destino = (atual + 1) % VISOES_SESSAO.length;
    else if (evento.key === "ArrowLeft") destino = (atual - 1 + VISOES_SESSAO.length) % VISOES_SESSAO.length;
    else if (evento.key === "Home") destino = 0;
    else if (evento.key === "End") destino = VISOES_SESSAO.length - 1;
    if (destino === null) return;
    evento.preventDefault();
    setVisao(VISOES_SESSAO[destino].id as VisaoSessao);
    evento.currentTarget.querySelectorAll<HTMLElement>('[role="tab"]')[destino]?.focus();
  }

  const markdownPreparado = useMemo(
    () =>
      textoMarkdown !== null
        ? prepararMarkdownComImagens(removerFrontmatterMarkdown(textoMarkdown))
        : null,
    [textoMarkdown],
  );

  const componentesMarkdownNota = useMemo<Components>(
    () => ({
      ...COMPONENTES_MARKDOWN_BASE,
      img: ({ src, alt }) => (
        <ImagemMarkdownSessao
          src={src}
          alt={alt}
          caminhoNota={caminhoNota}
          aoAbrirLightbox={(url, nome) => setLightbox({ itens: [{ url, nome }], indice: 0 })}
        />
      ),
    }),
    [caminhoNota],
  );

  function anunciarCopia(mensagem: string) {
    setAvisoCopia(mensagem);
    if (timerAvisoCopia.current !== null) window.clearTimeout(timerAvisoCopia.current);
    timerAvisoCopia.current = window.setTimeout(() => {
      setAvisoCopia("");
      timerAvisoCopia.current = null;
    }, 2400);
  }

  function copiarId() {
    if (idEscolhido === null) return;
    navigator.clipboard
      .writeText(idEscolhido)
      .then(() => {
        setCopiado(true);
        anunciarCopia("ID da sessão copiado.");
        if (timerCopiaId.current !== null) window.clearTimeout(timerCopiaId.current);
        timerCopiaId.current = window.setTimeout(() => {
          setCopiado(false);
          timerCopiaId.current = null;
        }, 2000);
      })
      .catch(() => setCopiado(false));
  }

  function copiarBruto() {
    if (!bruto) return;
    navigator.clipboard
      .writeText(bruto.conteudo)
      .then(() => {
        setBrutoCopiado(true);
        anunciarCopia("Conteúdo bruto copiado.");
        if (timerCopiaBruto.current !== null) window.clearTimeout(timerCopiaBruto.current);
        timerCopiaBruto.current = window.setTimeout(() => {
          setBrutoCopiado(false);
          timerCopiaBruto.current = null;
        }, 2000);
      })
      .catch(() => setBrutoCopiado(false));
  }

  if (sessaoEscolhida === null) {
    const semLogsIaLocal =
      filtro.origem === "ia-local" && lista !== null && !lista.some((s) => s.agente === ORIGEM_IA_LOCAL);
    return (
      <div className="tela-estrutura-fixa tela-sessoes">
        <ScreenHeader
          classeExtra="sessoes-cabecalho"
          titulo="Logs de Sessão"
          meta="Histórico de conversas do Claude Code, do Antigravity e da IA local."
          acoes={
            !esquerdaAberta && aoMostrarLista ? (
              <button type="button" className="botao" onClick={aoMostrarLista}>
                <PanelLeft className="icone-sm" strokeWidth={1.75} aria-hidden /> Mostrar lista
              </button>
            ) : undefined
          }
        />
        <div className="tela-estrutura-corpo-leitura">
          {semLogsIaLocal ? (
            <div className="estado-vazio-tela">
              <IconeIaLocal size={32} />
              <h2>Nenhum log da IA local ainda</h2>
              <p className="legenda">Faça uma pergunta na Busca com IA. O log dela aparece aqui na hora.</p>
              <button type="button" className="botao botao-primario" onClick={() => executarComando("abrir-busca-ia")}>
                Abrir Busca com IA
              </button>
            </div>
          ) : (
            <div className="estado-vazio-tela">
              <ScrollText className="icone-lg" strokeWidth={1.75} aria-hidden />
              <h2>Nenhuma sessão selecionada</h2>
              <p className="legenda">
                Escolha uma conversa na lista à esquerda para ler no formato de chat, ver a nota Markdown ou inspecionar o arquivo bruto.
              </p>
            </div>
          )}
        </div>
      </div>
    );
  }

  const ehIaLocal = sessaoEscolhida.agente === ORIGEM_IA_LOCAL;
  const pasta = pastaDoProjeto(sessaoEscolhida.cwd);
  const turnosMeta = ehIaLocal ? (detalheIa?.meta.turnos ?? null) : (detalhe?.turnos ?? null);
  const partesMeta = [
    ehIaLocal ? (detalheIa?.meta.modelo_nome ?? null) : null,
    turnosMeta !== null ? `${turnosMeta} ${turnosMeta === 1 ? "turno" : "turnos"}` : null,
    momentoDaSessao(sessaoEscolhida),
    pasta,
  ].filter(Boolean);

  return (
    <div className="tela-estrutura-fixa tela-sessoes">
      <div className="sessoes-topo">
        <ScreenHeader
          classeExtra="sessoes-cabecalho"
          titulo={sessaoEscolhida.titulo}
          selo={
            <span className="sessao-cabecalho-selos">
              <span className="sessao-selo-agente">
                <AgentBadge agente={sessaoEscolhida.agente} tamanho={16} decorativo />
                <span>{rotuloAgente(sessaoEscolhida.agente)}</span>
              </span>
              {sessaoEscolhida.tipo_filha && (
                <span className="sessao-selo-tipo">{rotuloTipoFilha(sessaoEscolhida.tipo_filha)}</span>
              )}
            </span>
          }
          meta={partesMeta.join(" · ")}
          acoes={
            <>
              {!esquerdaAberta && aoMostrarLista && (
                <button type="button" className="botao" onClick={aoMostrarLista}>
                  <PanelLeft className="icone-sm" strokeWidth={1.75} aria-hidden /> Lista
                </button>
              )}
              {caminhoNota && (
                <button
                  type="button"
                  className="botao botao-primario"
                  onClick={() => aoAbrirNota(caminhoNota)}
                  onMouseDown={(e) => {
                    if (e.button === 1) e.preventDefault();
                  }}
                  onAuxClick={(e) => {
                    if (e.button === 1) {
                      e.preventDefault();
                      aoAbrirNota(caminhoNota, undefined, true);
                    }
                  }}
                >
                  <FileText className="icone-sm" strokeWidth={1.75} aria-hidden /> Abrir nota de log
                </button>
              )}
              <button
                type="button"
                className="botao"
                title={`Copiar ID da sessão: ${sessaoEscolhida.id}`}
                onClick={copiarId}
              >
                <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                <span className="sessao-id-texto">{copiado ? "Copiado" : "Copiar ID"}</span>
              </button>
              <span className="sessoes-status-copia" role="status" aria-live="polite">
                {avisoCopia}
              </span>
              <button
                type="button"
                className="botao sessoes-botao-atualizar"
                aria-label="Atualizar sessões"
                title="Atualizar sessões"
                disabled={atualizando}
                onClick={() => carregarListaSessoes()}
              >
                <RefreshCw
                  className={atualizando ? "icone-sm sessoes-girando" : "icone-sm"}
                  strokeWidth={1.75}
                  aria-hidden
                />
              </button>
            </>
          }
        />

        <div className="sessoes-barra-visoes">
          <div
            className="screen-header-segmentado sessoes-segmentado"
            role="tablist"
            aria-label="Visões da sessão"
            onKeyDown={aoTeclarVisao}
          >
            {VISOES_SESSAO.map((v) => {
              const selecionada = v.id === visao;
              return (
                <button
                  key={v.id}
                  type="button"
                  role="tab"
                  aria-selected={selecionada}
                  tabIndex={selecionada ? 0 : -1}
                  className="screen-header-segmento"
                  onClick={() => setVisao(v.id as VisaoSessao)}
                >
                  {v.rotulo}
                </button>
              );
            })}
          </div>
        </div>
      </div>

      <div className="tela-estrutura-corpo-leitura tela-sessoes-corpo">
        {visao === "conversa" && (
          <div className="log-chat">
            {erroDetalhe ? (
              <p className="erro" role="alert">
                {mensagemErroSessao(erroDetalhe)}
              </p>
            ) : ehIaLocal ? (
              detalheIa === null ? (
                <p className="legenda" role="status">
                  Carregando a sessão...
                </p>
              ) : (
                <ConversaIaLocal
                  detalhe={detalheIa}
                  aoAbrirNota={(caminho) => aoAbrirNota(caminho)}
                  aoRecarregar={() => setRecargaIa((n) => n + 1)}
                />
              )
            ) : detalhe === null ? (
              <p className="legenda" role="status">
                Carregando a sessão...
              </p>
            ) : (
              <>
                {detalhe.cortada && (
                  <p className="aviso-modulo">Sessão cortada nos primeiros 2.000 eventos</p>
                )}
                {turnosVisuais.length === 0 ? (
                  <p className="legenda">Nenhum turno visível nesta sessão.</p>
                ) : (
                  <ol className="log-chat-lista">
                    {turnosVisuais.map((turno, i) => {
                      if (turno.tipo === "usuario") {
                        return (
                          <li key={i} className="log-chat-item log-chat-usuario">
                            <div className="log-meta-usuario">
                              <span className="log-usuario-avatar" aria-hidden="true">
                                <User size={13} strokeWidth={1.75} aria-hidden />
                              </span>
                              <strong className="log-usuario-nome">Você</strong>
                              {turno.momento && (
                                <span className="log-usuario-hora">{formatarMomento(turno.momento)}</span>
                              )}
                            </div>
                            {turno.texto && <div className="log-bolha-usuario">{turno.texto}</div>}
                            {turno.imagens && turno.imagens.length > 0 && (
                              <GradeImagensSessao
                                imagens={turno.imagens}
                                aoAbrirLightbox={(itens, indice) => setLightbox({ itens, indice })}
                              />
                            )}
                          </li>
                        );
                      }

                      const { corpo, rodape } = separarRodapeControle(turno.texto);
                      return (
                        <li key={i} className="log-chat-item log-chat-ia">
                          <div className="log-ia-cabecalho">
                            <AgentBadge agente={detalhe.resumo.agente} tamanho={24} decorativo />
                            <strong className="log-ia-nome">
                              {rotuloPapel("assistente", detalhe.resumo.agente)}
                            </strong>
                            {turno.momento && (
                              <span className="log-ia-hora">{formatarMomento(turno.momento)}</span>
                            )}
                          </div>
                          {turno.atividades.length > 0 && (
                            <div className="log-ia-atividades">
                              {turno.atividades.map((ativ, idxAtiv) => {
                                const resumo = resumoDaAtividade(ativ.comandos.length, ativ.arquivos.length);
                                return (
                                  <details key={idxAtiv} className="log-atividade">
                                    <summary className="log-atividade-resumo">
                                      <ChevronRight
                                        className="log-atividade-seta"
                                        size={14}
                                        strokeWidth={1.75}
                                        aria-hidden
                                      />
                                      {ativ.comandos.length > 0 ? (
                                        <Terminal size={13} strokeWidth={1.75} aria-hidden />
                                      ) : (
                                        <FileEdit size={13} strokeWidth={1.75} aria-hidden />
                                      )}
                                      <span>{resumo}</span>
                                      {ativ.momento && (
                                        <span className="log-atividade-hora">
                                          {formatarMomento(ativ.momento)}
                                        </span>
                                      )}
                                    </summary>
                                    <div className="log-atividade-corpo">
                                      {ativ.comandos.length > 0 && (
                                        <ul className="log-atividade-lista">
                                          {ativ.comandos.map((cmd, idx) => (
                                            <li key={`c-${idx}`} className="mono">
                                              {cmd}
                                            </li>
                                          ))}
                                        </ul>
                                      )}
                                      {ativ.arquivos.length > 0 && (
                                        <ul className="log-atividade-lista">
                                          {ativ.arquivos.map((arq, idx) => (
                                            <li key={`a-${idx}`} className="mono">
                                              {arq}
                                            </li>
                                          ))}
                                        </ul>
                                      )}
                                    </div>
                                  </details>
                                );
                              })}
                            </div>
                          )}
                          {corpo && (
                            <div className="log-markdown">
                              <ReactMarkdown
                                remarkPlugins={[remarkGfm]}
                                components={COMPONENTES_MARKDOWN_BASE}
                              >
                                {corpo}
                              </ReactMarkdown>
                            </div>
                          )}
                          {turno.imagens && turno.imagens.length > 0 && (
                            <GradeImagensSessao
                              imagens={turno.imagens}
                              classeExtra="log-imagens-grade-ia"
                              aoAbrirLightbox={(itens, indice) => setLightbox({ itens, indice })}
                            />
                          )}
                          {rodape && <p className="log-rodape-controle">{rodape}</p>}
                        </li>
                      );
                    })}
                  </ol>
                )}
              </>
            )}
          </div>
        )}

        {visao === "markdown" && (
          <div className="log-visao-markdown">
            {!caminhoNota ? (
              <div className="estado-vazio-tela">
                <FileText className="icone-lg" strokeWidth={1.75} aria-hidden />
                <h2>Sem nota de log vinculada</h2>
                <p className="legenda">
                  Nenhuma nota Markdown no cofre referencia o id desta sessão ({idCurto(sessaoEscolhida.id)}).
                </p>
              </div>
            ) : carregandoMarkdown ? (
              <p className="legenda" role="status">
                Carregando nota Markdown...
              </p>
            ) : erroMarkdown ? (
              <p className="erro" role="alert">
                {erroMarkdown}
              </p>
            ) : textoMarkdown !== null ? (
              <>
                <div className="log-visao-barra">
                  <span className="mono legenda">{caminhoNota}</span>
                  <button
                    type="button"
                    className="botao"
                    onClick={() => aoAbrirNota(caminhoNota)}
                  >
                    <FileText className="icone-sm" strokeWidth={1.75} aria-hidden /> Abrir no editor
                  </button>
                </div>
                <article className="log-markdown log-markdown-nota">
                  <ReactMarkdown
                    remarkPlugins={[remarkGfm]}
                    urlTransform={transformarUrlSessao}
                    components={componentesMarkdownNota}
                  >
                    {markdownPreparado ?? ""}
                  </ReactMarkdown>
                </article>
              </>
            ) : null}
          </div>
        )}

        {visao === "bruto" && (
          <div className="log-visao-bruto">
            {carregandoBruto ? (
              <p className="legenda" role="status">
                Lendo arquivo bruto da sessão...
              </p>
            ) : erroBruto ? (
              <p className="erro" role="alert">
                {erroBruto}
              </p>
            ) : bruto ? (
              <>
                <div className="log-visao-barra">
                  <div className="log-bruto-meta">
                    <span className="sessao-selo-tipo">
                      <FileCode2 size={12} strokeWidth={1.75} aria-hidden />{" "}
                      {bruto.formato === "db" ? "SQLite .db" : "JSONL"}
                    </span>
                    <span className="mono legenda log-bruto-caminho" title={bruto.caminho}>
                      {bruto.caminho}
                    </span>
                    <span className="legenda">{formatarTamanhoBytes(bruto.tamanho)}</span>
                    {bruto.truncado && (
                      <span className="sessao-selo-aviso">Exibindo primeiros 512 KB</span>
                    )}
                  </div>
                  <button type="button" className="botao" onClick={copiarBruto}>
                    <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                    <span>{brutoCopiado ? "Copiado" : "Copiar"}</span>
                  </button>
                </div>
                <pre className="log-bruto-codigo">{bruto.conteudo}</pre>
              </>
            ) : null}
          </div>
        )}
      </div>
      {lightbox && (
        <LightboxSessao
          estado={lightbox}
          aoMudarIndice={(indice) =>
            setLightbox((atual) => (atual ? { ...atual, indice } : null))
          }
          aoFechar={() => setLightbox(null)}
        />
      )}
    </div>
  );
}
