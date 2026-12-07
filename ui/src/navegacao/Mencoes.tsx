// Listas do painel direito ligadas à nota ativa: as notas que a mencionam e os
// links que saem dela. As duas se recarregam quando o cofre muda.
import { useCallback, useEffect, useRef, useState } from "react";
import { mensagemDeErro } from "../api";
import { MenuContexto } from "../casca/MenuContexto";
import { itensMenuAbrirNota, propsAberturaItem } from "../casca/menuAbrirNota";
import type { DestinoNota } from "../editor/registroEditores";
import { useEventoTauri } from "../estado/armazem";
import { EVENTO_COFRE, notaLinksSaida, notaMencoes, type LinkSaida, type Mencao } from "./apiNavegacao";

/** Atraso da nova consulta depois de uma mudança no cofre. */
const ATRASO_COFRE_MS = 800;

type Carga<T> =
  | { tipo: "carregando" }
  | { tipo: "erro"; mensagem: string }
  | { tipo: "pronta"; lista: T[] };

/**
 * Consulta a lista da nota ao mudar o caminho e de novo, com atraso, a cada
 * mudança no cofre; respostas antigas são descartadas.
 */
function useListaDaNota<T>(caminho: string, buscar: (caminho: string) => Promise<T[]>): Carga<T> {
  const [carga, setCarga] = useState<Carga<T>>({ tipo: "carregando" });
  const vivoRef = useRef(true);
  const pedidoRef = useRef(0);
  const timerRef = useRef<number | null>(null);

  const carregar = useCallback(() => {
    const meu = ++pedidoRef.current;
    buscar(caminho)
      .then((lista) => {
        if (vivoRef.current && meu === pedidoRef.current) setCarga({ tipo: "pronta", lista });
      })
      .catch((erro: unknown) => {
        if (vivoRef.current && meu === pedidoRef.current) {
          setCarga({ tipo: "erro", mensagem: mensagemDeErro(erro) });
        }
      });
  }, [caminho, buscar]);

  useEffect(() => {
    vivoRef.current = true;
    setCarga({ tipo: "carregando" });
    carregar();

    return () => {
      vivoRef.current = false;
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
    };
  }, [carregar]);

  useEventoTauri(EVENTO_COFRE, () => {
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => {
      timerRef.current = null;
      carregar();
    }, ATRASO_COFRE_MS);
  });

  return carga;
}

/** Nome do arquivo sem a pasta e sem ".md". */
function nomeSemMd(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1).replace(/\.md$/i, "");
}

/** Pasta do arquivo (vazia na raiz do cofre). */
function pastaDe(caminho: string): string {
  const corte = caminho.lastIndexOf("/");
  return corte === -1 ? "" : caminho.slice(0, corte);
}

/** Aviso de carregamento ou de erro; null quando a lista está pronta. */
function AvisoDaCarga<T>({ carga, carregando }: { carga: Carga<T>; carregando: string }) {
  if (carga.tipo === "carregando") {
    return (
      <p className="legenda" role="status">
        {carregando}
      </p>
    );
  }
  if (carga.tipo === "erro") {
    return (
      <p className="legenda" role="alert">
        {carga.mensagem}
      </p>
    );
  }
  return null;
}

/** Notas que citam a nota, agrupadas pela origem, com cada ocorrência. */
export function Mencoes({
  caminho,
  aoAbrirNota,
}: {
  caminho: string;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
}) {
  const carga = useListaDaNota<Mencao>(caminho, notaMencoes);
  const [menu, setMenu] = useState<{ x: number; y: number; caminho: string; destino?: DestinoNota } | null>(null);
  const fecharMenu = useCallback(() => setMenu(null), []);
  if (carga.tipo !== "pronta") return <AvisoDaCarga carga={carga} carregando="Carregando as menções..." />;
  if (carga.lista.length === 0) return <p className="legenda">Nenhuma nota cita esta nota.</p>;
  return (
    <>
      <ul className="lista-painel" aria-label="Menções">
        {carga.lista.map((mencao) => {
          const pasta = pastaDe(mencao.origem);
          return (
            <li key={mencao.origem} className="mencao-grupo">
              <button
                type="button"
                className="painel-direito-item mencao-origem"
                title={mencao.origem}
                {...propsAberturaItem(
                  (novaAba) => aoAbrirNota(mencao.origem, undefined, novaAba),
                  (x, y) => setMenu({ x, y, caminho: mencao.origem }),
                )}
              >
                <span className="mencao-nome">{nomeSemMd(mencao.origem)}</span>
                {pasta !== "" ? <span className="mencao-pasta">{pasta}</span> : null}
              </button>
              <ul className="lista-painel">
                {mencao.ocorrencias.map((ocorrencia, indice) => {
                  const destino = ocorrencia.linha !== null ? { linha: ocorrencia.linha } : undefined;
                  return (
                    <li key={`${ocorrencia.linha ?? "x"}-${indice}`}>
                      <button
                        type="button"
                        className="painel-direito-item mencao-ocorrencia"
                        {...propsAberturaItem(
                          (novaAba) => aoAbrirNota(mencao.origem, destino, novaAba),
                          (x, y) => setMenu({ x, y, caminho: mencao.origem, destino }),
                        )}
                      >
                        {ocorrencia.texto}
                      </button>
                    </li>
                  );
                })}
              </ul>
            </li>
          );
        })}
      </ul>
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
    </>
  );
}

/** Links que saem da nota; os não resolvidos ficam esmaecidos. */
export function LinksSaida({
  caminho,
  aoAbrirNota,
  aoAbrirArquivo,
}: {
  caminho: string;
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
  aoAbrirArquivo: (caminho: string, novaAba?: boolean) => void;
}) {
  const carga = useListaDaNota<LinkSaida>(caminho, notaLinksSaida);
  const [menu, setMenu] = useState<{ x: number; y: number; destino: string } | null>(null);
  const fecharMenu = useCallback(() => setMenu(null), []);
  const abrirDestino = (destino: string, novaAba: boolean) =>
    destino.toLowerCase().endsWith(".md") ? aoAbrirNota(destino, undefined, novaAba) : aoAbrirArquivo(destino, novaAba);
  if (carga.tipo !== "pronta") return <AvisoDaCarga carga={carga} carregando="Carregando os links..." />;
  if (carga.lista.length === 0) return <p className="legenda">Esta nota não tem links.</p>;
  return (
    <>
      <ul className="lista-painel" aria-label="Links de saída">
        {carga.lista.map((link, indice) => {
          const chave = `${link.link}-${link.linha ?? "x"}-${indice}`;
          const destino = link.destino;
          if (destino === null) {
            return (
              <li key={chave} className="painel-direito-item link-nao-resolvido">
                {link.link} (não encontrado)
              </li>
            );
          }
          return (
            <li key={chave}>
              <button
                type="button"
                className="painel-direito-item"
                title={destino}
                {...propsAberturaItem(
                  (novaAba) => abrirDestino(destino, novaAba),
                  (x, y) => setMenu({ x, y, destino }),
                )}
              >
                {link.link}
              </button>
            </li>
          );
        })}
      </ul>
      {menu !== null && (
        <MenuContexto
          x={menu.x}
          y={menu.y}
          itens={itensMenuAbrirNota(
            () => abrirDestino(menu.destino, false),
            () => abrirDestino(menu.destino, true),
            { caminho: menu.destino },
          )}
          aoFechar={fecharMenu}
        />
      )}
    </>
  );
}
