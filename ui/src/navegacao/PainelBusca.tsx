// Visão "Busca" do painel esquerdo: procura texto em todas as notas do cofre,
// agrupa os resultados por nota e marca as palavras da consulta nos trechos.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ChevronRight, Search } from "lucide-react";
import { mensagemDeErro } from "../api";
import { MenuContexto } from "../casca/MenuContexto";
import { itensMenuAbrirNota, propsAberturaItem } from "../casca/menuAbrirNota";
import type { DestinoNota } from "../editor/registroEditores";
import { useEventoTauri } from "../estado/armazem";
import { cofreBuscar, EVENTO_COFRE, type ResultadoBusca } from "./apiNavegacao";
import { agruparResultados, destacar } from "./busca";

/** Atraso entre a digitação e a busca. */
const ATRASO_BUSCA_MS = 250;
/** Atraso da nova busca depois de uma mudança no cofre. */
const ATRASO_COFRE_MS = 1000;
/** Máximo de resultados pedidos ao índice. */
const LIMITE_RESULTADOS = 50;
/**
 * Último pedido da IA já aplicado (AIE-72). Fica fora do componente porque a visão se remonta ao
 * trocar de painel, e o pedido da IA não pode voltar a valer a cada volta.
 */
let ultimaConsultaIaAplicada = 0;
/** Chave da consulta guardada na sessão. */
const CHAVE_CONSULTA = "aie2.busca.consulta";

function lerConsulta(): string {
  try {
    return sessionStorage.getItem(CHAVE_CONSULTA) ?? "";
  } catch {
    return "";
  }
}

function gravarConsulta(consulta: string): void {
  try {
    sessionStorage.setItem(CHAVE_CONSULTA, consulta);
  } catch {
    // Sem armazenamento: a consulta vale só enquanto a visão está aberta.
  }
}

/** Texto com as palavras da consulta marcadas (segmentos, nunca HTML). */
function TextoDestacado({ texto, consulta }: { texto: string; consulta: string }) {
  return (
    <>
      {destacar(texto, consulta).map((segmento, indice) =>
        segmento.destacado ? (
          <mark key={indice} className="busca-destaque">
            {segmento.texto}
          </mark>
        ) : (
          <span key={indice}>{segmento.texto}</span>
        ),
      )}
    </>
  );
}

/** Painel de busca no cofre. */
export function PainelBusca({
  pedidoFoco,
  pedidoConsulta = null,
  aoAbrirNota,
}: {
  /** Contador: cada aumento leva o foco ao campo de busca. */
  pedidoFoco: number;
  /** AIE-72: texto que a IA pediu para escrever no campo; cada pedido novo (`n`) é aplicado uma vez. */
  pedidoConsulta?: { texto: string; n: number } | null;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
}) {
  const [consulta, setConsulta] = useState(lerConsulta);
  const [resultados, setResultados] = useState<ResultadoBusca[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [recolhidos, setRecolhidos] = useState<ReadonlySet<string>>(new Set());
  const [menu, setMenu] = useState<{ x: number; y: number; caminho: string; destino?: DestinoNota } | null>(null);
  const fecharMenu = useCallback(() => setMenu(null), []);
  const campoRef = useRef<HTMLInputElement>(null);
  // Cada busca ganha um número; só a resposta da última é aplicada.
  const contador = useRef(0);
  // Consulta mais recente, para o recarregamento disparado pelo cofre.
  const consultaRef = useRef(consulta);

  // Foca o campo ao montar e a cada pedido.
  useEffect(() => {
    campoRef.current?.focus();
  }, [pedidoFoco]);

  useEffect(() => {
    consultaRef.current = consulta;
  }, [consulta]);

  // AIE-72: a IA preencheu a busca. A consulta nova troca a anterior e a busca roda sozinha.
  useEffect(() => {
    if (pedidoConsulta === null || pedidoConsulta.n <= ultimaConsultaIaAplicada) return;
    ultimaConsultaIaAplicada = pedidoConsulta.n;
    setConsulta(pedidoConsulta.texto);
    gravarConsulta(pedidoConsulta.texto);
    campoRef.current?.focus();
  }, [pedidoConsulta]);

  // Busca a cada mudança da consulta, com atraso; a anterior fica sem efeito.
  useEffect(() => {
    contador.current += 1;
    if (consulta.trim() === "") return;
    const espera = window.setTimeout(() => executar(consulta), ATRASO_BUSCA_MS);
    return () => window.clearTimeout(espera);

    function executar(texto: string) {
      const pedido = ++contador.current;
      cofreBuscar(texto, LIMITE_RESULTADOS)
        .then((lista) => {
          if (pedido !== contador.current) return;
          setResultados(lista);
          setErro(null);
        })
        .catch((e: unknown) => {
          if (pedido !== contador.current) return;
          setResultados(null);
          setErro(mensagemDeErro(e));
        });
    }
  }, [consulta]);

  // Mudança no cofre: refaz a busca atual, com atraso, enquanto a visão existe.
  const vivoRef = useRef(true);
  const timerCofreRef = useRef<number | null>(null);

  useEffect(() => {
    vivoRef.current = true;
    const atual = contador;
    return () => {
      vivoRef.current = false;
      // Descarta respostas que chegarem depois de a visão sair.
      atual.current += 1;
      if (timerCofreRef.current !== null) window.clearTimeout(timerCofreRef.current);
    };
  }, []);

  useEventoTauri(EVENTO_COFRE, () => {
    if (timerCofreRef.current !== null) window.clearTimeout(timerCofreRef.current);
    timerCofreRef.current = window.setTimeout(() => {
      timerCofreRef.current = null;
      const texto = consultaRef.current;
      if (texto.trim() === "") return;
      const pedido = ++contador.current;
      cofreBuscar(texto, LIMITE_RESULTADOS)
        .then((lista) => {
          if (!vivoRef.current || pedido !== contador.current) return;
          setResultados(lista);
          setErro(null);
        })
        .catch((e: unknown) => {
          if (!vivoRef.current || pedido !== contador.current) return;
          setResultados(null);
          setErro(mensagemDeErro(e));
        });
    }, ATRASO_COFRE_MS);
  });

  const grupos = useMemo(() => agruparResultados(resultados ?? []), [resultados]);
  const vazia = consulta.trim() === "";

  function aoDigitar(valor: string) {
    setConsulta(valor);
    gravarConsulta(valor);
    if (valor.trim() === "") {
      setResultados(null);
      setErro(null);
    }
  }

  function alternarGrupo(caminho: string) {
    setRecolhidos((atual) => {
      const novo = new Set(atual);
      if (!novo.delete(caminho)) novo.add(caminho);
      return novo;
    });
  }

  return (
    <div className="busca-painel">
      <div className="busca-campo">
        <Search aria-hidden />
        <input
          ref={campoRef}
          type="text"
          className="campo"
          aria-label="Buscar no cofre"
          placeholder="Buscar no cofre"
          value={consulta}
          onChange={(e) => aoDigitar(e.target.value)}
        />
      </div>
      {vazia ? (
        <p className="legenda">Digite para buscar texto em todas as notas.</p>
      ) : erro !== null ? (
        <p className="legenda" role="alert">
          {erro}
        </p>
      ) : resultados === null ? (
        <p className="legenda" role="status">
          Buscando...
        </p>
      ) : resultados.length === 0 ? (
        <p className="legenda">Nenhum resultado.</p>
      ) : (
        <>
          <p className="legenda busca-contagem" role="status">
            {resultados.length >= LIMITE_RESULTADOS
              ? `Mostrando os ${LIMITE_RESULTADOS} primeiros em ${grupos.length === 1 ? "1 nota" : `${grupos.length} notas`} — refine a busca`
              : `${resultados.length === 1 ? "1 resultado" : `${resultados.length} resultados`} em ${grupos.length === 1 ? "1 nota" : `${grupos.length} notas`}`}
          </p>
          <ul className="lista-painel" aria-label="Resultados da busca">
            {grupos.map((grupo) => {
              const recolhido = recolhidos.has(grupo.caminho);
              return (
                <li key={grupo.caminho} className="busca-grupo">
                  <div className="arvore-linha">
                    <button
                      type="button"
                      className="arvore-botao"
                      aria-expanded={!recolhido}
                      aria-label={recolhido ? "Expandir resultados da nota" : "Recolher resultados da nota"}
                      onClick={() => alternarGrupo(grupo.caminho)}
                    >
                      {recolhido ? <ChevronRight aria-hidden /> : <ChevronDown aria-hidden />}
                    </button>
                    <button
                      type="button"
                      className="busca-grupo-nome"
                      title={grupo.caminho}
                      {...propsAberturaItem(
                        (novaAba) => aoAbrirNota(grupo.caminho, undefined, novaAba),
                        (x, y) => setMenu({ x, y, caminho: grupo.caminho }),
                      )}
                    >
                      <span className="arvore-rotulo">{grupo.nome}</span>
                      {grupo.pasta !== "" && (
                        <span className="item-esmaecido busca-grupo-pasta arvore-rotulo">{grupo.pasta}</span>
                      )}
                    </button>
                  </div>
                  {!recolhido && (
                    <ul className="lista-painel">
                      {grupo.trechos.map((resultado, indice) => {
                        if (resultado.trecho === null) return null;
                        const destino = resultado.linha !== null ? { linha: resultado.linha } : undefined;
                        return (
                          <li key={`${resultado.linha ?? "x"}-${indice}`}>
                            <button
                              type="button"
                              className="busca-trecho"
                              {...propsAberturaItem(
                                (novaAba) => aoAbrirNota(grupo.caminho, destino, novaAba),
                                (x, y) => setMenu({ x, y, caminho: grupo.caminho, destino }),
                              )}
                            >
                              <TextoDestacado texto={resultado.trecho} consulta={consulta} />
                              {resultado.secao_titulo !== null && (
                                <span className="item-esmaecido busca-secao">{resultado.secao_titulo}</span>
                              )}
                            </button>
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </li>
              );
            })}
          </ul>
        </>
      )}
      {menu !== null && (
        <MenuContexto
          x={menu.x}
          y={menu.y}
          itens={itensMenuAbrirNota(
            () => aoAbrirNota(menu.caminho, menu.destino, false),
            () => aoAbrirNota(menu.caminho, menu.destino, true),
            { caminho: menu.caminho },
          )}
          aoFechar={fecharMenu}
        />
      )}
    </div>
  );
}
