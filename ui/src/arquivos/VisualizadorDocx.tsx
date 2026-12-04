// Visualizador de .docx: renderiza blocos estruturados (títulos, parágrafos com
// formatação inline, listas com marcadores/numeradas, tabelas com mesclagem e imagens). Só leitura.
import { Fragment, useCallback, type ReactNode } from "react";
import { FileText } from "lucide-react";
import {
  documentoDocx,
  type BlocoDocx,
  type LinhaDocx,
  type ParagrafoDocx,
  type TrechoDocx,
} from "./apiArquivos";
import {
  agruparBlocosDocx,
  nivelDoTitulo,
  type BlocoDocxAgrupado,
  type ListaDocxAgrupada,
} from "./grade";
import { CabecalhoArquivo, Carregando, ErroCarga, FaixaSomenteLeitura } from "./PartesVisualizador";
import { useCarga } from "./useCarga";
import type { PropsVisualizador } from "./visualizadores";

type TagTitulo = "h1" | "h2" | "h3" | "h4" | "h5" | "h6";

/** Permite apenas URLs http(s) ou mailto em links externos. */
function urlSegura(link: string | undefined): string | undefined {
  if (!link) return undefined;
  const aparado = link.trim();
  return /^(https?:|mailto:)/i.test(aparado) ? aparado : undefined;
}

/** Classe CSS de alinhamento do parágrafo, quando houver. */
function classeAlinhamento(alinhamento: string | undefined): string | undefined {
  if (alinhamento === "centro") return "docx-alinha-centro";
  if (alinhamento === "direita") return "docx-alinha-direita";
  if (alinhamento === "justificado") return "docx-alinha-justificado";
  return undefined;
}

/** Renderiza o texto de um trecho respeitando quebras de linha (\n). */
function TextoComQuebras({ texto }: { texto: string }) {
  if (!texto.includes("\n")) return <>{texto}</>;
  const partes = texto.split("\n");
  return (
    <>
      {partes.map((parte, indice) => (
        <Fragment key={indice}>
          {indice > 0 && <br />}
          {parte}
        </Fragment>
      ))}
    </>
  );
}

/** Renderiza um trecho formatado (texto com estilos ou imagem embutida). */
function TrechoView({ trecho }: { trecho: TrechoDocx }) {
  if (trecho.imagem) {
    const img = trecho.imagem;
    return (
      <img
        className="docx-imagem"
        src={`data:${img.tipo_mime};base64,${img.dados}`}
        alt={img.descricao ?? "Imagem do documento"}
        width={img.largura}
        height={img.altura}
      />
    );
  }
  let no: ReactNode = <TextoComQuebras texto={trecho.texto} />;
  if (trecho.codigo) no = <code className="docx-codigo">{no}</code>;
  if (trecho.negrito) no = <strong>{no}</strong>;
  if (trecho.italico) no = <em>{no}</em>;
  if (trecho.sublinhado) no = <u>{no}</u>;
  if (trecho.tachado) no = <s>{no}</s>;
  if (trecho.sobrescrito) no = <sup>{no}</sup>;
  if (trecho.subscrito) no = <sub>{no}</sub>;
  const href = urlSegura(trecho.link);
  if (href) {
    no = (
      <a href={href} target="_blank" rel="noreferrer">
        {no}
      </a>
    );
  }
  return <>{no}</>;
}

function ConteudoParagrafo({ trechos }: { trechos: TrechoDocx[] }) {
  return (
    <>
      {trechos.map((trecho, indice) => (
        <TrechoView key={indice} trecho={trecho} />
      ))}
    </>
  );
}

function ParagrafoView({ paragrafo }: { paragrafo: ParagrafoDocx }) {
  const alinha = classeAlinhamento(paragrafo.alinhamento);
  if (paragrafo.variante === "titulo") {
    return (
      <h1 className={["docx-titulo-principal", alinha].filter(Boolean).join(" ")}>
        <ConteudoParagrafo trechos={paragrafo.trechos} />
      </h1>
    );
  }
  if (paragrafo.variante === "subtitulo") {
    return (
      <p className={["docx-subtitulo", alinha].filter(Boolean).join(" ")}>
        <ConteudoParagrafo trechos={paragrafo.trechos} />
      </p>
    );
  }
  if (paragrafo.variante === "citacao") {
    return (
      <blockquote className={["docx-citacao", alinha].filter(Boolean).join(" ")}>
        <ConteudoParagrafo trechos={paragrafo.trechos} />
      </blockquote>
    );
  }
  const nivel = nivelDoTitulo(paragrafo);
  if (nivel !== null) {
    const Titulo = `h${nivel}` as TagTitulo;
    return (
      <Titulo className={alinha}>
        <ConteudoParagrafo trechos={paragrafo.trechos} />
      </Titulo>
    );
  }
  return (
    <p className={alinha}>
      <ConteudoParagrafo trechos={paragrafo.trechos} />
    </p>
  );
}

function ListaView({ lista }: { lista: ListaDocxAgrupada }) {
  const TagLista = lista.ordenada ? "ol" : "ul";
  return (
    <TagLista className="docx-lista">
      {lista.itens.map((item, indice) => (
        <li key={indice}>
          {item.paragrafo.trechos.length > 0 && (
            <ConteudoParagrafo trechos={item.paragrafo.trechos} />
          )}
          {item.sublistas.map((sub, subIndice) => (
            <ListaView key={subIndice} lista={sub} />
          ))}
        </li>
      ))}
    </TagLista>
  );
}

function LinhasTabela({ linhas, comoCabecalho }: { linhas: LinhaDocx[]; comoCabecalho: boolean }) {
  return (
    <>
      {linhas.map((linha, indiceLinha) => (
        <tr key={indiceLinha}>
          {linha.celulas.map((celula, indiceCelula) => {
            if (celula.oculta) return null;
            const TagCelula = comoCabecalho || linha.cabecalho ? "th" : "td";
            const blocosCelula: BlocoDocx[] = celula.paragrafos.map((p) => ({
              tipo: "paragrafo",
              ...p,
            }));
            const agrupados = agruparBlocosDocx(blocosCelula);
            return (
              <TagCelula
                key={indiceCelula}
                colSpan={celula.colspan > 1 ? celula.colspan : undefined}
                rowSpan={celula.rowspan > 1 ? celula.rowspan : undefined}
              >
                {agrupados.map((bloco, i) => (
                  <BlocoAgrupadoView key={i} bloco={bloco} />
                ))}
              </TagCelula>
            );
          })}
        </tr>
      ))}
    </>
  );
}

function TabelaView({ linhas }: { linhas: LinhaDocx[] }) {
  let qtdCabecalho = 0;
  while (qtdCabecalho < linhas.length && linhas[qtdCabecalho].cabecalho) {
    qtdCabecalho++;
  }
  const cabecalho = linhas.slice(0, qtdCabecalho);
  const corpo = linhas.slice(qtdCabecalho);
  return (
    <div className="docx-tabela-rolagem">
      <table className="docx-tabela">
        {cabecalho.length > 0 && (
          <thead>
            <LinhasTabela linhas={cabecalho} comoCabecalho />
          </thead>
        )}
        {corpo.length > 0 && (
          <tbody>
            <LinhasTabela linhas={corpo} comoCabecalho={false} />
          </tbody>
        )}
      </table>
    </div>
  );
}

function BlocoAgrupadoView({ bloco }: { bloco: BlocoDocxAgrupado }) {
  if (bloco.tipo === "paragrafo") return <ParagrafoView paragrafo={bloco.paragrafo} />;
  if (bloco.tipo === "lista") return <ListaView lista={bloco.lista} />;
  return <TabelaView linhas={bloco.linhas} />;
}

export function VisualizadorDocx({ caminho }: PropsVisualizador) {
  const carregar = useCallback(() => documentoDocx(caminho), [caminho]);
  const { estado, tentarDeNovo } = useCarga(caminho, carregar);

  const blocosAgrupados =
    estado.situacao === "pronto" ? agruparBlocosDocx(estado.valor.blocos) : [];

  return (
    <div className="visualizador-arquivo">
      <CabecalhoArquivo caminho={caminho} icone={<FileText aria-hidden />} somenteLeitura />
      <FaixaSomenteLeitura />
      <div className="corpo-arquivo" tabIndex={0} aria-label="Conteúdo do documento">
        {estado.situacao === "carregando" && <Carregando />}
        {estado.situacao === "erro" && (
          <ErroCarga mensagem={estado.mensagem} aoTentarDeNovo={tentarDeNovo} />
        )}
        {estado.situacao === "pronto" && (
          <article className="documento-docx">
            {estado.valor.avisos.map((aviso, indice) => (
              <p key={indice} className="aviso docx-aviso">
                {aviso}
              </p>
            ))}
            {blocosAgrupados.length === 0 ? (
              <p className="legenda">Este documento não tem texto visível.</p>
            ) : (
              blocosAgrupados.map((bloco, indice) => (
                <BlocoAgrupadoView key={indice} bloco={bloco} />
              ))
            )}
          </article>
        )}
      </div>
    </div>
  );
}
