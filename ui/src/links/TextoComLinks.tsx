import { Fragment, useMemo } from "react";
import { ChipLink } from "./ChipLink";
import { dividirTextoEmLinks } from "./urls";

/** Texto simples (ex.: comentário do ticket) com as URLs soltas trocadas por mini cards. */
export function TextoComLinks({ texto }: { texto: string }) {
  const trechos = useMemo(() => dividirTextoEmLinks(texto), [texto]);
  return (
    <>
      {trechos.map((t, i) =>
        t.tipo === "texto" ? <Fragment key={i}>{t.texto}</Fragment> : <ChipLink key={i} url={t.url} />,
      )}
    </>
  );
}
