// Prévia formatada e expansível de uma nota .md embutida via `![[Nota]]` ou `![[Nota#Seção]]`.
import { useMemo, useState } from "react";
import { ChevronDown, ChevronRight, ExternalLink, FileText } from "lucide-react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { extrairCorpoNota, prepararMarkdownNotaEmbutida } from "./tiposEmbed";

const URL_SEGURA = /^(https?:|mailto:|wikilink:|#|\/)/i;

function limparUrl(url: string): string {
  const limpa = url.trim();
  if (!limpa) return "";
  if (URL_SEGURA.test(limpa) || !limpa.includes(":")) return limpa;
  return "";
}

export interface PropsNotaEmbutida {
  alvo: string;
  titulo: string;
  textoNota: string;
  aoAbrir: (novaAba: boolean) => void;
  aoAbrirLinkInterno?: (alvo: string, novaAba: boolean) => void;
}

export function NotaEmbutida({
  alvo,
  titulo,
  textoNota,
  aoAbrir,
  aoAbrirLinkInterno,
}: PropsNotaEmbutida) {
  const [aberta, setAberta] = useState(true);
  const [expandidaTotal, setExpandidaTotal] = useState(false);

  const { secao, markdownPreparado, longa } = useMemo(() => {
    const extraido = extrairCorpoNota(textoNota, alvo);
    const preparado = prepararMarkdownNotaEmbutida(extraido.markdown);
    const linhas = preparado === "" ? 0 : preparado.split(/\r?\n/).length;
    return {
      secao: extraido.secao,
      markdownPreparado: preparado,
      longa: linhas > 12 || preparado.length > 750,
    };
  }, [textoNota, alvo]);

  const componentes = useMemo<Components>(
    () => ({
      table: ({ children }) => (
        <div className="cm-aie-embed-nota-tabela-wrap">
          <table>{children}</table>
        </div>
      ),
      a: ({ href, children }) => {
        if (href && href.startsWith("wikilink:")) {
          const destino = decodeURIComponent(href.slice("wikilink:".length));
          return (
            <button
              type="button"
              className="cm-aie-embed-nota-link"
              onClick={(evento) => {
                evento.stopPropagation();
                aoAbrirLinkInterno?.(destino, evento.ctrlKey || evento.metaKey);
              }}
              onAuxClick={(evento) => {
                if (evento.button === 1) {
                  evento.preventDefault();
                  evento.stopPropagation();
                  aoAbrirLinkInterno?.(destino, true);
                }
              }}
            >
              {children}
            </button>
          );
        }
        const segura = href && URL_SEGURA.test(href.trim()) ? href : undefined;
        return segura ? (
          <a href={segura} target="_blank" rel="noreferrer" onClick={(e) => e.stopPropagation()}>
            {children}
          </a>
        ) : (
          <span>{children}</span>
        );
      },
    }),
    [aoAbrirLinkInterno],
  );

  return (
    <div className="cm-aie-embed-nota-cartao cm-aie-embed-cartao">
      <div className="cm-aie-embed-nota-topo">
        <button
          type="button"
          className="cm-aie-embed-acao-icone"
          aria-expanded={aberta}
          aria-label={aberta ? "Recolher prévia da nota" : "Expandir prévia da nota"}
          title={aberta ? "Recolher prévia" : "Expandir prévia"}
          onClick={(evento) => {
            evento.stopPropagation();
            setAberta((v) => !v);
          }}
        >
          {aberta ? (
            <ChevronDown aria-hidden strokeWidth={1.75} />
          ) : (
            <ChevronRight aria-hidden strokeWidth={1.75} />
          )}
        </button>

        <button
          type="button"
          className="cm-aie-embed-nota-titulo-botao"
          onClick={(evento) => {
            evento.stopPropagation();
            aoAbrir(evento.ctrlKey || evento.metaKey);
          }}
          onMouseDown={(evento) => {
            if (evento.button === 1) evento.preventDefault();
          }}
          onAuxClick={(evento) => {
            if (evento.button === 1) {
              evento.preventDefault();
              evento.stopPropagation();
              aoAbrir(true);
            }
          }}
        >
          <FileText aria-hidden strokeWidth={1.75} />
          <span className="cm-aie-embed-nota-titulo">{titulo}</span>
          {secao ? <span className="cm-aie-embed-nota-secao">#{secao}</span> : null}
        </button>

        <button
          type="button"
          className="cm-aie-embed-acao"
          aria-label={`Abrir ${titulo}`}
          title="Abrir nota"
          onClick={(evento) => {
            evento.stopPropagation();
            aoAbrir(false);
          }}
          onMouseDown={(evento) => {
            if (evento.button === 1) evento.preventDefault();
          }}
          onAuxClick={(evento) => {
            if (evento.button === 1) {
              evento.preventDefault();
              evento.stopPropagation();
              aoAbrir(true);
            }
          }}
        >
          <ExternalLink aria-hidden strokeWidth={1.75} />
          <span>Abrir</span>
        </button>
      </div>

      {aberta ? (
        <div
          className={
            expandidaTotal || !longa
              ? "cm-aie-embed-nota-corpo cm-aie-embed-nota-corpo-aberto"
              : "cm-aie-embed-nota-corpo cm-aie-embed-nota-corpo-resumo"
          }
        >
          {markdownPreparado === "" ? (
            <p className="cm-aie-embed-nota-vazia">(Nota vazia)</p>
          ) : (
            <div className="cm-aie-embed-nota-markdown">
              <Markdown remarkPlugins={[remarkGfm]} urlTransform={limparUrl} components={componentes}>
                {markdownPreparado}
              </Markdown>
            </div>
          )}
          {longa ? (
            <div className="cm-aie-embed-nota-rodape">
              <button
                type="button"
                className="cm-aie-embed-nota-expandir"
                aria-expanded={expandidaTotal}
                onClick={(evento) => {
                  evento.stopPropagation();
                  setExpandidaTotal((v) => !v);
                }}
              >
                {expandidaTotal ? "Mostrar menos" : "Expandir conteúdo"}
              </button>
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
