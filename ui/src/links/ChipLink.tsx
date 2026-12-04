import "./links.css";
import { Globe, Mail } from "lucide-react";
import { useEffect, useState, type MouseEvent, type ReactNode } from "react";
import {
  abrirLinkExternoComAviso,
  buscarPreviaLink,
  previaEmCache,
  type PreviaLink,
} from "./apiLinksExternos";
import { dicaDoChip } from "./chipDom";
import { caminhoCurto, dominioDaUrl, ehLinkSolto, ehUrlWeb } from "./urls";

/** Abre no navegador sem deixar o clique chegar ao contêiner (ex.: entrar em edição). */
function aoClicarExterno(evento: MouseEvent, url: string): void {
  evento.preventDefault();
  evento.stopPropagation();
  abrirLinkExternoComAviso(url);
}

/** Mini card inline de um link externo: ícone, título da página e domínio. */
export function ChipLink({ url }: { url: string }) {
  const web = ehUrlWeb(url);
  const email = url.toLowerCase().startsWith("mailto:");
  const [previa, setPrevia] = useState<PreviaLink | null>(() => previaEmCache(url) ?? null);

  useEffect(() => {
    if (!web) return;
    let ativo = true;
    const pronta = previaEmCache(url);
    if (pronta) {
      setPrevia(pronta);
      return;
    }
    setPrevia(null);
    void buscarPreviaLink(url).then((p) => {
      if (ativo) setPrevia(p);
    });
    return () => {
      ativo = false;
    };
  }, [url, web]);

  const titulo = previa?.titulo ?? null;
  const dominio = email ? url.slice("mailto:".length) : (previa?.dominio ?? dominioDaUrl(url));
  const classes = [
    "aie-chip-link",
    titulo ? "" : "is-sem-titulo",
    previa === null && web ? "is-carregando" : "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <a
      href={url}
      className={classes}
      title={dicaDoChip(url, titulo)}
      aria-label={`${titulo ?? dominio} (link externo)`}
      onClick={(e) => aoClicarExterno(e, url)}
      onAuxClick={(e) => {
        if (e.button === 1) aoClicarExterno(e, url);
      }}
    >
      <span className="aie-chip-link-icone" aria-hidden>
        {email ? <Mail strokeWidth={1.75} /> : <Globe strokeWidth={1.75} />}
      </span>
      {titulo && <span className="aie-chip-link-titulo">{titulo}</span>}
      <span className="aie-chip-link-dominio">
        {titulo || email ? dominio : `${dominio}${caminhoCurto(url, 32)}`}
      </span>
    </a>
  );
}

/** Texto visível de um nó do react-markdown (para saber se o link é uma URL solta). */
function textoDosFilhos(filhos: ReactNode): string {
  if (typeof filhos === "string" || typeof filhos === "number") return String(filhos);
  if (Array.isArray(filhos)) return filhos.map(textoDosFilhos).join("");
  return "";
}

/**
 * Link de um texto Markdown renderizado (descrição do ticket): URL solta vira mini card;
 * link com texto fica sublinhado e abre no navegador padrão.
 */
export function LinkExterno({ href, children }: { href: string; children?: ReactNode }) {
  if (ehLinkSolto(href, textoDosFilhos(children))) return <ChipLink url={href} />;
  return (
    <a
      href={href}
      className="aie-link-externo"
      title={`${href}\nClique para abrir no navegador`}
      onClick={(e) => aoClicarExterno(e, href)}
    >
      {children}
    </a>
  );
}
