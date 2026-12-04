// Nó do canvas: grupo, texto (Markdown simples), arquivo (imagem, nota ou outro),
// link ou tipo desconhecido, com a marca de seleção e o campo de edição do
// texto (cartão) ou do rótulo (grupo). Tudo vira elementos React; nada de HTML cru.
import { memo, useEffect, useState } from "react";
import type { CSSProperties, MouseEvent } from "react";
import { ChevronRight, File, Link } from "lucide-react";
import { arquivoLerBinario } from "../consultas/apiConsultas";
import { linkResolver, notaLer } from "../editor/apiNotas";
import { extrairFrontmatter } from "../editor/frontmatter";
import { blocosMarkdown } from "./markdownSimples";
import type { BlocoMd, ItemListaMd, Segmento } from "./markdownSimples";
import { corDoNo } from "./modeloCanvas";
import type { NoCanvas as DadosNo } from "./modeloCanvas";
import { ComDitado } from "../ditado/BotaoDitado";

/** Altura (em unidades do canvas) de um grupo recolhido. */
const ALTURA_RECOLHIDO = 48;
/** Quantos caracteres do corpo de uma nota aparecem no cartão. */
const LIMITE_PREVIA_NOTA = 1500;
/** Leituras de arquivo em paralelo, no máximo. */
const LEITURAS_SIMULTANEAS = 4;

const TIPOS_IMAGEM: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  svg: "image/svg+xml",
  bmp: "image/bmp",
};

// ---- Fila de leituras ----

let leiturasEmCurso = 0;
const filaDeLeituras: (() => void)[] = [];

/** Executa a leitura respeitando o limite de leituras em paralelo. */
function naFila<T>(tarefa: () => Promise<T>): Promise<T> {
  return new Promise<T>((resolver, rejeitar) => {
    const executar = (): void => {
      leiturasEmCurso++;
      tarefa()
        .then(resolver, rejeitar)
        .finally(() => {
          leiturasEmCurso--;
          filaDeLeituras.shift()?.();
        });
    };
    if (leiturasEmCurso < LEITURAS_SIMULTANEAS) executar();
    else filaDeLeituras.push(executar);
  });
}

// ---- Markdown ----

/** Só http(s) e mailto viram href. */
function hrefSeguro(destino: string | undefined): string | undefined {
  if (destino === undefined) return undefined;
  return /^(https?:|mailto:)/i.test(destino.trim()) ? destino.trim() : undefined;
}

/** Caminho do wikilink sem a seção ou o bloco. */
function alvoDoWikilink(destino: string): string {
  return destino.replace(/[#^].*$/, "").trim();
}

interface PropsLinks {
  caminhoCanvas: string;
  aoAbrirNota: (caminho: string, destino?: undefined, novaAba?: boolean) => void;
}

function Segmentos({ segmentos, caminhoCanvas, aoAbrirNota }: { segmentos: Segmento[] } & PropsLinks) {
  function abrirWikilink(destino: string, novaAba = false) {
    const alvo = alvoDoWikilink(destino);
    if (alvo === "") return;
    linkResolver(alvo, caminhoCanvas)
      .then((caminho) => {
        if (caminho !== null) aoAbrirNota(caminho, undefined, novaAba);
      })
      .catch(() => undefined);
  }

  return (
    <>
      {segmentos.map((s, i) => {
        switch (s.tipo) {
          case "negrito":
            return <strong key={i}>{s.texto}</strong>;
          case "italico":
            return <em key={i}>{s.texto}</em>;
          case "codigo":
            return <code key={i}>{s.texto}</code>;
          case "tachado":
            return <s key={i}>{s.texto}</s>;
          case "link":
            return (
              <a
                key={i}
                href={hrefSeguro(s.destino)}
                tabIndex={-1}
                onClick={(e: MouseEvent) => e.preventDefault()}
                title={s.destino}
              >
                {s.texto}
              </a>
            );
          case "wikilink":
            return (
              <button
                key={i}
                type="button"
                className="botao-link"
                tabIndex={-1}
                onClick={() => abrirWikilink(s.destino ?? s.texto, false)}
                onMouseDown={(e) => {
                  if (e.button === 1) e.preventDefault();
                }}
                onAuxClick={(e) => {
                  if (e.button === 1) {
                    e.preventDefault();
                    abrirWikilink(s.destino ?? s.texto, true);
                  }
                }}
              >
                {s.texto}
              </button>
            );
          default:
            return <span key={i}>{s.texto}</span>;
        }
      })}
    </>
  );
}

/** Itens de lista com nível viram listas aninhadas. */
interface GrupoLista {
  item: ItemListaMd;
  filhos: GrupoLista[];
}

function aninhar(itens: ItemListaMd[]): GrupoLista[] {
  const raiz: GrupoLista[] = [];
  const pilha: { nivel: number; grupo: GrupoLista }[] = [];
  for (const item of itens) {
    const grupo: GrupoLista = { item, filhos: [] };
    while (pilha.length > 0 && pilha[pilha.length - 1].nivel >= item.nivel) pilha.pop();
    if (pilha.length === 0) raiz.push(grupo);
    else pilha[pilha.length - 1].grupo.filhos.push(grupo);
    pilha.push({ nivel: item.nivel, grupo });
  }
  return raiz;
}

function Lista({ grupos, ordenada, ...links }: { grupos: GrupoLista[]; ordenada: boolean } & PropsLinks) {
  const itens = grupos.map((g, i) => (
    <li key={i} className={g.item.tarefa !== null ? "no-canvas-tarefa" : undefined}>
      {g.item.tarefa !== null && <input type="checkbox" disabled checked={g.item.tarefa} />}
      <Segmentos segmentos={g.item.segmentos} {...links} />
      {g.filhos.length > 0 && <Lista grupos={g.filhos} ordenada={ordenada} {...links} />}
    </li>
  ));
  return ordenada ? <ol>{itens}</ol> : <ul>{itens}</ul>;
}

/** Blocos de Markdown simples em elementos React. */
export function BlocosMd({ blocos, ...links }: { blocos: BlocoMd[] } & PropsLinks) {
  return (
    <>
      {blocos.map((bloco, i) => {
        switch (bloco.tipo) {
          case "titulo": {
            const conteudo = <Segmentos segmentos={bloco.segmentos} {...links} />;
            if (bloco.nivel === 1) return <h1 key={i}>{conteudo}</h1>;
            if (bloco.nivel === 2) return <h2 key={i}>{conteudo}</h2>;
            if (bloco.nivel === 3) return <h3 key={i}>{conteudo}</h3>;
            if (bloco.nivel === 4) return <h4 key={i}>{conteudo}</h4>;
            if (bloco.nivel === 5) return <h5 key={i}>{conteudo}</h5>;
            return <h6 key={i}>{conteudo}</h6>;
          }
          case "paragrafo":
            return (
              <p key={i}>
                {bloco.linhas.map((linha, j) => (
                  <span key={j}>
                    {j > 0 && <br />}
                    <Segmentos segmentos={linha} {...links} />
                  </span>
                ))}
              </p>
            );
          case "lista":
            return <Lista key={i} grupos={aninhar(bloco.itens)} ordenada={bloco.ordenada} {...links} />;
          case "citacao":
            return (
              <blockquote key={i}>
                <BlocosMd blocos={bloco.blocos} {...links} />
              </blockquote>
            );
          case "codigo":
            return (
              <pre key={i}>
                <code>{bloco.texto}</code>
              </pre>
            );
          case "regra":
            return <hr key={i} />;
        }
      })}
    </>
  );
}

// ---- Arquivos ----

function nomeDoArquivo(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1);
}

function extensaoDe(caminho: string): string {
  const nome = nomeDoArquivo(caminho);
  const ponto = nome.lastIndexOf(".");
  return ponto <= 0 ? "" : nome.slice(ponto + 1).toLowerCase();
}

function ArquivoNaoEncontrado({ arquivo }: { arquivo: string }) {
  return <p className="erro">Arquivo não encontrado: {arquivo}</p>;
}

/** Imagem lida do cofre por blob; a URL é revogada ao desmontar. */
function ImagemDoNo({ arquivo, tipo }: { arquivo: string; tipo: string }) {
  const [estado, setEstado] = useState<{ url: string } | "carregando" | "erro">("carregando");

  useEffect(() => {
    let vivo = true;
    let url: string | null = null;
    naFila(() => arquivoLerBinario(arquivo))
      .then((buffer) => {
        if (!vivo) return;
        url = URL.createObjectURL(new Blob([buffer], { type: tipo }));
        setEstado({ url });
      })
      .catch(() => {
        if (vivo) setEstado("erro");
      });
    return () => {
      vivo = false;
      if (url !== null) URL.revokeObjectURL(url);
    };
  }, [arquivo, tipo]);

  if (estado === "erro") return <ArquivoNaoEncontrado arquivo={arquivo} />;
  if (estado === "carregando") return <p className="legenda">Carregando...</p>;
  return <img className="no-canvas-imagem" src={estado.url} alt={nomeDoArquivo(arquivo)} draggable={false} />;
}

/** Nota do cofre: título que abre a nota e o começo do corpo. */
function NotaDoNo({ arquivo, ...links }: { arquivo: string } & PropsLinks) {
  const [estado, setEstado] = useState<{ blocos: BlocoMd[] } | "carregando" | "erro">("carregando");

  useEffect(() => {
    let vivo = true;
    naFila(() => notaLer(arquivo))
      .then((nota) => {
        if (!vivo) return;
        const frontmatter = extrairFrontmatter(nota.texto);
        const corpo = frontmatter ? nota.texto.slice(frontmatter.fim) : nota.texto;
        setEstado({ blocos: blocosMarkdown(corpo.slice(0, LIMITE_PREVIA_NOTA)) });
      })
      .catch(() => {
        if (vivo) setEstado("erro");
      });
    return () => {
      vivo = false;
    };
  }, [arquivo]);

  const titulo = nomeDoArquivo(arquivo).replace(/\.md$/i, "");
  return (
    <div className="no-canvas-nota">
      <button
        type="button"
        className="botao-link no-canvas-nota-titulo"
        tabIndex={-1}
        onClick={() => links.aoAbrirNota(arquivo)}
      >
        {titulo}
      </button>
      {estado === "erro" && <ArquivoNaoEncontrado arquivo={arquivo} />}
      {estado === "carregando" && <p className="legenda">Carregando...</p>}
      {typeof estado === "object" && <BlocosMd blocos={estado.blocos} {...links} />}
    </div>
  );
}

function ConteudoArquivo({
  arquivo,
  aoAbrirArquivo,
  ...links
}: { arquivo: string; aoAbrirArquivo: (caminho: string) => void } & PropsLinks) {
  const extensao = extensaoDe(arquivo);
  const tipoImagem = TIPOS_IMAGEM[extensao];
  if (tipoImagem !== undefined) return <ImagemDoNo arquivo={arquivo} tipo={tipoImagem} />;
  if (extensao === "md") return <NotaDoNo arquivo={arquivo} {...links} />;
  return (
    <div className="no-canvas-outro-arquivo">
      <File aria-hidden />
      <span>{nomeDoArquivo(arquivo)}</span>
      <button type="button" className="botao" tabIndex={-1} onClick={() => aoAbrirArquivo(arquivo)}>
        Abrir
      </button>
    </div>
  );
}

// ---- Nó ----

/** Estilo de posição, tamanho, cor e alinhamento do nó. */
function estiloDoNo(no: DadosNo): CSSProperties {
  const estilo: Record<string, string | number> = {
    left: no.x,
    top: no.y,
    width: no.largura,
    height: no.tipo === "group" && no.recolhido ? ALTURA_RECOLHIDO : no.altura,
  };
  const cor = corDoNo(no.cor);
  if (cor !== null) estilo["--cor-no"] = "variavel" in cor ? cor.variavel : cor.hex;
  if (no.alinhamento !== null) estilo.textAlign = no.alinhamento;
  return estilo as CSSProperties;
}

export interface PropsNoCanvas {
  no: DadosNo;
  idDom?: string;
  descricaoAcessivel?: string;
  caminhoCanvas: string;
  aoAbrirNota: (caminho: string) => void;
  aoAbrirArquivo: (caminho: string) => void;
  selecionado: boolean;
  focado?: boolean;
  /** Texto (nó de texto) ou rótulo (grupo) em edição. */
  editando: boolean;
  somenteLeitura: boolean;
  /** O valor do campo em edição mudou (ainda não confirmado). */
  aoMudarRascunho: (id: string, valor: string) => void;
  /** Confirma a edição; `focarArea` devolve o foco à área do canvas (Esc ou Enter). */
  aoConfirmarEdicao: (id: string, valor: string, focarArea: boolean) => void;
}

/** Põe o cursor no fim do campo ao receber o foco. */
function cursorNoFim(campo: HTMLTextAreaElement | HTMLInputElement) {
  const fim = campo.value.length;
  campo.setSelectionRange(fim, fim);
}

function NoCanvasBase({
  no,
  idDom,
  descricaoAcessivel,
  caminhoCanvas,
  aoAbrirNota,
  aoAbrirArquivo,
  selecionado,
  focado = false,
  editando,
  somenteLeitura,
  aoMudarRascunho,
  aoConfirmarEdicao,
}: PropsNoCanvas) {
  const links: PropsLinks = { caminhoCanvas, aoAbrirNota };
  const emEdicao = editando && !somenteLeitura;
  const classe = [
    "no-canvas",
    `no-canvas-${no.tipo || "desconhecido"}`,
    selecionado ? "no-canvas-selecionado" : "",
    focado ? "no-canvas-foco" : "",
  ]
    .filter((c) => c !== "")
    .join(" ");
  const estilo = estiloDoNo(no);

  if (no.tipo === "group") {
    if (no.recolhido) {
      return (
        <div
          id={idDom}
          className={`${classe} no-canvas-recolhido`}
          style={estilo}
          data-id={no.id}
          role="option"
          aria-selected={selecionado}
          aria-label={descricaoAcessivel}
        >
          <ChevronRight aria-hidden />
          <span>{no.rotulo ?? ""}</span>
        </div>
      );
    }
    return (
      <div
        id={idDom}
        className={classe}
        style={estilo}
        data-id={no.id}
        role="option"
        aria-selected={selecionado}
        aria-label={descricaoAcessivel}
      >
        {emEdicao ? (
          <input
            className="no-canvas-rotulo canvas-edicao-rotulo"
            aria-label="Rótulo do grupo"
            defaultValue={no.rotulo ?? ""}
            autoFocus
            onFocus={(e) => cursorNoFim(e.currentTarget)}
            onChange={(e) => aoMudarRascunho(no.id, e.currentTarget.value)}
            onBlur={(e) => aoConfirmarEdicao(no.id, e.currentTarget.value, false)}
            onKeyDown={(e) => {
              if (e.key !== "Escape" && e.key !== "Enter") return;
              e.preventDefault();
              e.stopPropagation();
              aoConfirmarEdicao(no.id, e.currentTarget.value, true);
            }}
          />
        ) : (
          no.rotulo !== null && no.rotulo !== "" && <div className="no-canvas-rotulo">{no.rotulo}</div>
        )}
      </div>
    );
  }

  let conteudo;
  if (no.tipo === "text" && emEdicao) {
    conteudo = (
      <ComDitado>
        <textarea
          className="no-canvas-edicao"
          aria-label="Texto do cartão"
          defaultValue={no.texto ?? ""}
          autoFocus
          spellCheck
          onFocus={(e) => cursorNoFim(e.currentTarget)}
          onChange={(e) => aoMudarRascunho(no.id, e.currentTarget.value)}
          onBlur={(e) => aoConfirmarEdicao(no.id, e.currentTarget.value, false)}
          onKeyDown={(e) => {
            if (e.key !== "Escape") return;
            e.preventDefault();
            e.stopPropagation();
            aoConfirmarEdicao(no.id, e.currentTarget.value, true);
          }}
        />
      </ComDitado>
    );
  } else if (no.tipo === "text") {
    conteudo = <BlocosMd blocos={blocosMarkdown(no.texto ?? "")} {...links} />;
  } else if (no.tipo === "file") {
    conteudo =
      no.arquivo === null || no.arquivo === "" ? (
        <ArquivoNaoEncontrado arquivo="" />
      ) : (
        <ConteudoArquivo key={no.arquivo} arquivo={no.arquivo} aoAbrirArquivo={aoAbrirArquivo} {...links} />
      );
  } else if (no.tipo === "link") {
    const href = hrefSeguro(no.url ?? undefined);
    conteudo = (
      <div className="no-canvas-link">
        <Link aria-hidden />
        {href !== undefined ? (
          <a href={href} target="_blank" rel="noopener noreferrer" tabIndex={-1} title={no.url ?? undefined}>
            {no.url ?? ""}
          </a>
        ) : (
          <span>{no.url ?? ""}</span>
        )}
      </div>
    );
  } else {
    conteudo = <p className="legenda">Tipo de nó não suportado: {no.tipo}</p>;
  }

  return (
    <div
      id={idDom}
      className={`${classe}${emEdicao ? " no-canvas-editando" : ""}`}
      style={estilo}
      data-id={no.id}
      role="option"
      aria-selected={selecionado}
      aria-label={descricaoAcessivel}
    >
      {conteudo}
    </div>
  );
}

/** Nó do canvas; só redesenha quando o nó, a seleção ou a edição dele mudam. */
export const NoCanvas = memo(NoCanvasBase);
