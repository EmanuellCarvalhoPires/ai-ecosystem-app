// Listas do painel direito ligadas à nota ativa: as notas que a mencionam e os
// links que saem dela. As duas se recarregam quando o cofre muda.
import { useCallback, useEffect, useState } from "react";
import { mensagemDeErro } from "../api";
import { MenuContexto } from "../casca/MenuContexto";
import { itensMenuAbrirNota, propsAberturaItem } from "../casca/menuAbrirNota";
import type { DestinoNota } from "../editor/registroEditores";
import { aoMudarCofre, notaLinksSaida, notaMencoes, type LinkSaida, type Mencao } from "./apiNavegacao";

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

  useEffect(() => {
    let vivo = true;
    let pedido = 0;
    let timer: number | null = null;
    let parar: (() => void) | null = null;

    function carregar() {
      const meu = ++pedido;
      buscar(caminho)
        .then((lista) => {
          if (vivo && meu === pedido) setCarga({ tipo: "pronta", lista });
        })
        .catch((erro: unknown) => {
          if (vivo && meu === pedido) setCarga({ tipo: "erro", mensagem: mensagemDeErro(erro) });
        });
    }

    setCarga({ tipo: "carregando" });
    carregar();
    aoMudarCofre(() => {
      if (!vivo) return;
      if (timer !== null) window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        timer = null;
        carregar();
      }, ATRASO_COFRE_MS);
    })
      .then((p) => {
        if (vivo) {
          parar = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);

    return () => {
      vivo = false;
      if (timer !== null) window.clearTimeout(timer);
      parar?.();
    };
  }, [caminho, buscar]);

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
