// Prévia do Markdown no cartão do mural: só leitura. Tarefas viram ícones, [[wikilinks]] e links
// viram texto de link (o clique no cartão abre a nota) e imagens viram o texto alternativo.
import { memo } from "react";
import ReactMarkdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { Square, SquareCheck } from "lucide-react";
import { prepararPrevia, previaEhLonga } from "./notasLogica";

interface NoHast {
  type?: string;
  tagName?: string;
  properties?: Record<string, unknown>;
  children?: NoHast[];
}

function temCaixaMarcada(no: NoHast | undefined): boolean {
  return (no?.children ?? []).some((f) => f.tagName === "input" && f.properties?.checked === true);
}

const COMPONENTES: Components = {
  input: ({ checked }) =>
    checked ? (
      <SquareCheck className="icone-sm" strokeWidth={1.75} role="img" aria-label="Feito" />
    ) : (
      <Square className="icone-sm" strokeWidth={1.75} role="img" aria-label="Pendente" />
    ),
  ul: ({ className, children }) => {
    const tarefas = typeof className === "string" && className.includes("contains-task-list");
    return <ul className={tarefas ? "sn-tarefas" : undefined}>{children}</ul>;
  },
  li: ({ node, className, children }) => {
    const tarefa = typeof className === "string" && className.includes("task-list-item");
    return <li className={tarefa && temCaixaMarcada(node as NoHast | undefined) ? "feita" : undefined}>{children}</li>;
  },
  a: ({ href, children }) => (
    <span className={href?.startsWith("wikilink:") ? "sn-wl" : "sn-link"}>{children}</span>
  ),
  img: ({ alt }) => <span>{alt}</span>,
  h1: ({ children }) => <p className="sn-previa-titulo">{children}</p>,
  h2: ({ children }) => <p className="sn-previa-titulo">{children}</p>,
  h3: ({ children }) => <p className="sn-previa-titulo">{children}</p>,
  h4: ({ children }) => <p className="sn-previa-titulo">{children}</p>,
  h5: ({ children }) => <p className="sn-previa-titulo">{children}</p>,
  h6: ({ children }) => <p className="sn-previa-titulo">{children}</p>,
};

export const PreviaMarkdown = memo(function PreviaMarkdown({ markdown }: { markdown: string }) {
  const texto = prepararPrevia(markdown);
  return (
    <div className={`sn-previa${previaEhLonga(markdown) ? " cortada" : ""}`}>
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={COMPONENTES} urlTransform={(u) => u}>
        {texto}
      </ReactMarkdown>
    </div>
  );
});
