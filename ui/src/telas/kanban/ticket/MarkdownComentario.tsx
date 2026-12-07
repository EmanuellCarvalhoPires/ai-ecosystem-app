import { memo, useMemo, type MouseEvent } from "react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { Square, SquareCheck } from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { linkResolver } from "../../../editor/apiNotas";
import { LinkExterno } from "../../../links/ChipLink";
import { ehUrlExterna } from "../../../links/urls";
import type { DestinoNota } from "../../../editor/registroEditores";
import { separarAlvo } from "../../../navegacao/sumario";
import { avisar } from "../../comum/avisos";
import { useKanban } from "../ContextoKanban";
import { transformarUrlComentario } from "./urlsComentario";
import { converterWikilinksParaMarkdown } from "./ticketModal";

interface PropsMarkdownComentario {
  texto: string;
  /** Caminho do ticket, base para resolver os [[wikilinks]] relativos. */
  caminhoTicket: string;
  /** Navegação customizada para wikilinks (ex.: salvar rascunho e fechar o modal do ticket). */
  aoAbrirNota?: (caminhoNota: string, destino?: DestinoNota) => void;
}

/**
 * AIE-62: comentário do ticket renderizado como Markdown (negrito, listas, código, links, tabelas,
 * citações e tarefas). HTML cru não é interpretado e as URLs passam por lista de protocolos seguros.
 */
export const MarkdownComentario = memo(function MarkdownComentario({
  texto,
  caminhoTicket,
  aoAbrirNota: aoAbrirNotaProp,
}: PropsMarkdownComentario) {
  const { aoAbrirNota: aoAbrirNotaContexto } = useKanban();
  const markdown = useMemo(() => converterWikilinksParaMarkdown(texto), [texto]);

  const componentes = useMemo<Components>(() => {
    function aoClicarWikilink(e: MouseEvent<HTMLAnchorElement>, alvo: string) {
      e.preventDefault();
      e.stopPropagation();
      const separado = separarAlvo(alvo);
      linkResolver(separado.nota || caminhoTicket, caminhoTicket)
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

    return {
      a: ({ href, children }) => {
        if (href?.startsWith("wikilink:")) {
          let alvo = href.slice("wikilink:".length);
          try {
            alvo = decodeURIComponent(alvo);
          } catch {
            // mantém o alvo como veio
          }
          return (
            <a href={href} className="internal-link" onClick={(e) => aoClicarWikilink(e, alvo)}>
              {children}
            </a>
          );
        }
        if (ehUrlExterna(href)) {
          return <LinkExterno href={href}>{children}</LinkExterno>;
        }
        if (href) {
          return (
            <a href={href} target="_blank" rel="noopener noreferrer">
              {children}
            </a>
          );
        }
        return <span>{children}</span>;
      },
      // Comentário não carrega mídia: a imagem vira o texto alternativo.
      img: ({ alt }) => <span>{alt}</span>,
      input: ({ checked }) =>
        checked ? (
          <SquareCheck
            className="ai-kanban-md-tarefa"
            size={14}
            strokeWidth={1.75}
            role="img"
            aria-label="Feito"
          />
        ) : (
          <Square
            className="ai-kanban-md-tarefa"
            size={14}
            strokeWidth={1.75}
            role="img"
            aria-label="Pendente"
          />
        ),
    };
  }, [aoAbrirNotaProp, aoAbrirNotaContexto, caminhoTicket]);

  return (
    <Markdown
      remarkPlugins={[remarkGfm]}
      urlTransform={transformarUrlComentario}
      components={componentes}
    >
      {markdown}
    </Markdown>
  );
});
