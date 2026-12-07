// Tela de um arquivo .base do Obsidian: a tabela da visão escolhida, calculada
// pelo backend (baseExecutar), com ordenação por coluna, filtros visíveis e recarga automática.
import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowDown, ArrowUp, ArrowUpDown, Filter, RefreshCw, Table } from "lucide-react";
import { mensagemDeErro } from "../api";
import type { PropsVisualizador } from "../arquivos/visualizadores";
import { useEventoTauri } from "../estado/armazem";
import { EVENTO_COFRE } from "../navegacao/apiNavegacao";
import { baseExecutar } from "./apiConsultas";
import type { LinhaBase, ResultadoBase } from "./apiConsultas";
import {
  ordenarLinhasBase,
  pecasDoValor,
  rotuloColunaBase,
  traduzirAvisoBase,
  traduzirErroBase,
} from "./valoresConsulta";
import type { DirecaoOrdem, PecaValor } from "./valoresConsulta";

/** Atraso para refazer a base depois de uma mudança no cofre (junta eventos seguidos). */
const ATRASO_RECARGA_MS = 1000;

type Carga =
  | { tipo: "carregando" }
  | { tipo: "erro"; mensagem: string }
  | { tipo: "pronto"; base: ResultadoBase };

/** Nome do arquivo sem a pasta e sem ".base". */
function nomeDaBase(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1).replace(/\.base$/i, "");
}

/** Texto simples das peças, usado como rótulo do botão do arquivo. */
function textoDasPecas(pecas: PecaValor[]): string {
  return pecas
    .map((p) => (p.tipo === "lista" ? p.itens.map(textoDasPecas).join(", ") : p.texto))
    .join("");
}

/** Peças de um valor: texto solto, links como botões e listas como <ul>. */
function Pecas({
  pecas,
  abrir,
}: {
  pecas: PecaValor[];
  abrir: (alvo: string, novaAba?: boolean) => void;
}) {
  return (
    <>
      {pecas.map((peca, i) => {
        if (peca.tipo === "texto") return <span key={i}>{peca.texto}</span>;
        if (peca.tipo === "link") {
          return (
            <button
              key={i}
              type="button"
              className="botao-link"
              onClick={() => abrir(peca.alvo, false)}
              onMouseDown={(e) => {
                if (e.button === 1) e.preventDefault();
              }}
              onAuxClick={(e) => {
                if (e.button === 1) {
                  e.preventDefault();
                  abrir(peca.alvo, true);
                }
              }}
            >
              {peca.texto}
            </button>
          );
        }
        return (
          <ul key={i} className="tela-base-lista">
            {peca.itens.map((item, j) => (
              <li key={j}>
                <Pecas pecas={item} abrir={abrir} />
              </li>
            ))}
          </ul>
        );
      })}
    </>
  );
}

export function TelaBase({ caminho, ativo, aoAbrirNota, aoAbrirArquivo }: PropsVisualizador) {
  const [carga, setCarga] = useState<Carga>({ tipo: "carregando" });
  const [caminhoDaCarga, setCaminhoDaCarga] = useState(caminho);
  const [visao, setVisao] = useState<string | null>(null);
  const [ordem, setOrdem] = useState<{ idColuna: string; direcao: DirecaoOrdem } | null>(null);
  const [tentativa, setTentativa] = useState(0);
  const [desatualizada, setDesatualizada] = useState(false);
  const contador = useRef(0);
  const ativoRef = useRef(ativo);

  // Trocar de arquivo zera a tela já nesta renderização.
  if (caminhoDaCarga !== caminho) {
    setCaminhoDaCarga(caminho);
    setCarga({ tipo: "carregando" });
    setVisao(null);
    setOrdem(null);
    setDesatualizada(false);
  }

  useEffect(() => {
    ativoRef.current = ativo;
  }, [ativo]);

  // Carga ao montar, ao trocar de arquivo ou de visão e a cada pedido de recarga;
  // respostas antigas são descartadas pelo contador.
  useEffect(() => {
    const id = ++contador.current;
    // "vivo" cobre o desmonte; o contador cobre cargas mais novas disparadas depois.
    let vivo = true;
    baseExecutar(caminho, visao)
      .then((base) => {
        if (vivo && id === contador.current) setCarga({ tipo: "pronto", base });
      })
      .catch((erro: unknown) => {
        if (vivo && id === contador.current) {
          setCarga({ tipo: "erro", mensagem: mensagemDeErro(erro) });
        }
      });
    return () => {
      vivo = false;
    };
  }, [caminho, visao, tentativa]);

  // Mudanças no cofre: recarrega com a aba ativa; senão, marca como desatualizada.
  const timerCofreRef = useRef<number | null>(null);
  const vivoCofreRef = useRef(true);
  useEffect(() => {
    vivoCofreRef.current = true;
    return () => {
      vivoCofreRef.current = false;
      if (timerCofreRef.current !== null) window.clearTimeout(timerCofreRef.current);
    };
  }, []);

  useEventoTauri(EVENTO_COFRE, () => {
    if (timerCofreRef.current !== null) window.clearTimeout(timerCofreRef.current);
    timerCofreRef.current = window.setTimeout(() => {
      timerCofreRef.current = null;
      if (!vivoCofreRef.current) return;
      if (ativoRef.current) setTentativa((t) => t + 1);
      else setDesatualizada(true);
    }, ATRASO_RECARGA_MS);
  });

  // A aba voltou a ser a ativa com a base desatualizada: recarrega.
  useEffect(() => {
    if (!ativo || !desatualizada) return;
    setDesatualizada(false);
    setTentativa((t) => t + 1);
  }, [ativo, desatualizada]);

  function abrir(alvo: string, novaAba = false) {
    if (alvo.toLowerCase().endsWith(".md")) aoAbrirNota(alvo, undefined, novaAba);
    else aoAbrirArquivo(alvo, novaAba);
  }

  function recarregar() {
    setTentativa((t) => t + 1);
  }

  function alternarOrdem(idColuna: string) {
    setOrdem((atual) => {
      if (atual === null || atual.idColuna !== idColuna) return { idColuna, direcao: "asc" };
      if (atual.direcao === "asc") return { idColuna, direcao: "desc" };
      return null;
    });
  }

  const base = carga.tipo === "pronto" ? carga.base : null;

  const linhasExibidas = useMemo(() => {
    if (!base) return [];
    if (!ordem) return base.linhas;
    const indice = base.colunas.findIndex((c) => c.id === ordem.idColuna);
    if (indice < 0) return base.linhas;
    return ordenarLinhasBase(base.linhas, indice, ordem.direcao);
  }, [base, ordem]);

  const cabecalho = (
    <div className="tela-base-cabeca">
      <Table aria-hidden />
      <span className="tela-base-nome">{nomeDaBase(caminho)}</span>
      <span className="legenda tela-base-caminho" title={caminho}>
        {caminho}
      </span>
      <button type="button" className="botao" onClick={recarregar}>
        <RefreshCw aria-hidden />
        Atualizar
      </button>
    </div>
  );

  if (carga.tipo === "carregando") {
    return (
      <div className="tela-base" aria-busy="true">
        {cabecalho}
        <p className="legenda">Carregando a base...</p>
      </div>
    );
  }

  if (carga.tipo === "erro" || base === null) {
    const msg = carga.tipo === "erro" ? carga.mensagem : "Não foi possível carregar a base.";
    const { resumo, detalhe } = traduzirErroBase(msg);
    return (
      <div className="tela-base">
        {cabecalho}
        <p className="erro" role="alert">
          {resumo}
        </p>
        {detalhe !== null && <p className="legenda">{detalhe}</p>}
        <button
          type="button"
          className="botao"
          onClick={() => {
            setCarga({ tipo: "carregando" });
            recarregar();
          }}
        >
          Tentar de novo
        </button>
      </div>
    );
  }

  const visaoAtual = base.visao ?? base.visoes[0]?.nome ?? null;
  const diferente = base.linhas.length !== base.total;
  const filtrosAtivos = base.filtros ?? [];
  const erroTraduzido = base.erro !== null ? traduzirErroBase(base.erro) : null;
  const colunaOrdenada = ordem ? base.colunas.find((c) => c.id === ordem.idColuna) : undefined;

  function celula(linha: LinhaBase, indice: number, id: string) {
    const pecas = pecasDoValor(linha.valores[indice] ?? { tipo: "nulo" });
    if (id === "file.name") {
      const nome = textoDasPecas(pecas) || linha.caminho.slice(linha.caminho.lastIndexOf("/") + 1);
      return (
        <button
          type="button"
          className="botao-link"
          onClick={() => abrir(linha.caminho, false)}
          onMouseDown={(e) => {
            if (e.button === 1) e.preventDefault();
          }}
          onAuxClick={(e) => {
            if (e.button === 1) {
              e.preventDefault();
              abrir(linha.caminho, true);
            }
          }}
        >
          {nome}
        </button>
      );
    }
    return <Pecas pecas={pecas} abrir={abrir} />;
  }

  return (
    <div className="tela-base">
      {cabecalho}
      <div className="tela-base-barra-contexto">
        {base.visoes.length > 1 ? (
          <div className="tela-base-visoes" role="group" aria-label="Visões da base">
            {base.visoes.map((v) => (
              <button
                key={v.nome}
                type="button"
                className="botao"
                aria-pressed={v.nome === visaoAtual}
                onClick={() => {
                  setVisao(v.nome);
                  setOrdem(null);
                }}
              >
                {v.nome}
              </button>
            ))}
          </div>
        ) : null}
        { base.erro === null && (
          <div className="tela-base-filtros" aria-label="Fonte e filtros aplicados">
            <Filter aria-hidden className="icone-sm" />
            {filtrosAtivos.length > 0 ? (
              filtrosAtivos.map((f, i) => (
                <span key={i} className="tag tela-base-chip-filtro">
                  Filtro: {f}
                </span>
              ))
            ) : (
              <span className="legenda">Fonte: todos os arquivos do cofre</span>
            )}
          </div>
        )}
      </div>
      {base.avisos.map((aviso, i) => (
        <p key={i} className="aviso">
          {traduzirAvisoBase(aviso)}
        </p>
      ))}
      {erroTraduzido !== null ? (
        <div className="tela-base-erro-bloco" role="alert">
          <p className="erro">{erroTraduzido.resumo}</p>
          {erroTraduzido.detalhe !== null && <p className="legenda">{erroTraduzido.detalhe}</p>}
        </div>
      ) : null}
      {base.erro === null && base.colunas.length > 0 && base.linhas.length === 0 ? (
        <div className="tela-base-vazia">
          <strong>Nenhum arquivo corresponde aos filtros desta base.</strong>
          <p className="legenda">
            {filtrosAtivos.length > 0
              ? `Filtros aplicados: ${filtrosAtivos.join(" · ")}`
              : "Não há arquivos indexados no cofre para mostrar aqui."}
          </p>
        </div>
      ) : null}
      {base.erro === null && base.colunas.length > 0 && base.linhas.length > 0 ? (
        <div className="tabela-rolagem">
          <table className="tabela" aria-label={`Base ${nomeDaBase(caminho)}`}>
            <thead>
              <tr>
                {base.colunas.map((c) => {
                  const { rotulo, ehFormula } = rotuloColunaBase(c);
                  const ativa = ordem !== null && ordem.idColuna === c.id;
                  const ariaSort = ativa
                    ? ordem.direcao === "asc"
                      ? "ascending"
                      : "descending"
                    : "none";
                  return (
                    <th key={c.id} aria-sort={ariaSort}>
                      <button
                        type="button"
                        className="tela-base-ordenar"
                        onClick={() => alternarOrdem(c.id)}
                        title={
                          ehFormula
                            ? `${rotulo} (fórmula ainda não calculada no app)`
                            : `Ordenar por ${rotulo}`
                        }
                      >
                        <span>{rotulo}</span>
                        {ehFormula && <span className="tela-base-selo-formula">fórmula</span>}
                        {ativa ? (
                          ordem.direcao === "asc" ? (
                            <ArrowUp aria-hidden className="icone-sm" />
                          ) : (
                            <ArrowDown aria-hidden className="icone-sm" />
                          )
                        ) : (
                          <ArrowUpDown aria-hidden className="icone-sm tela-base-icone-ordem-inativo" />
                        )}
                      </button>
                    </th>
                  );
                })}
              </tr>
            </thead>
            <tbody>
              {linhasExibidas.map((linha) => (
                <tr key={linha.caminho}>
                  {base.colunas.map((c, i) => (
                    <td
                      key={c.id}
                      className={i === 0 ? "tela-base-col-principal" : "celula-quebra"}
                    >
                      {celula(linha, i, c.id)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : null}
      {base.erro === null && (
        <p className="legenda">
          {base.total === 1 ? "1 arquivo" : `${base.total} arquivos`}
          {diferente ? ` (mostrando ${base.linhas.length})` : ""}
          {colunaOrdenada && ordem
            ? ` · ordenado por ${rotuloColunaBase(colunaOrdenada).rotulo} (${
                ordem.direcao === "asc" ? "crescente" : "decrescente"
              })`
            : ""}
        </p>
      )}
    </div>
  );
}
