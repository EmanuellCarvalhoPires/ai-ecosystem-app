// Visão "Tags" do painel esquerdo: árvore das tags do cofre (subtags pelo "/"),
// filtro por texto e a lista de notas da tag escolhida.
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { ChevronDown, ChevronRight, FileText, Search } from "lucide-react";
import { mensagemDeErro } from "../api";
import { MenuContexto } from "../casca/MenuContexto";
import { itensMenuAbrirNota, propsAberturaItem } from "../casca/menuAbrirNota";
import type { DestinoNota } from "../editor/registroEditores";
import { useEventoTauri } from "../estado/armazem";
import { cofreNotasDaTag, cofreTags, EVENTO_COFRE, type TagContagem } from "./apiNavegacao";
import { aninharTags, filtrarTags, type NoTag } from "./tags";

/** Atraso da nova consulta depois de uma mudança no cofre. */
const ATRASO_COFRE_MS = 1000;

/** Nome do arquivo sem a pasta e sem ".md". */
function nomeSemMd(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1).replace(/\.md$/i, "");
}

/** Linhas visíveis da árvore, em ordem, com o nível de cada uma. */
function linhasVisiveis(
  nos: NoTag[],
  abertos: ReadonlySet<string>,
  forcarAbertos: boolean,
  nivel = 0,
): { no: NoTag; nivel: number }[] {
  const linhas: { no: NoTag; nivel: number }[] = [];
  for (const no of nos) {
    linhas.push({ no, nivel });
    if (no.filhos.length > 0 && (forcarAbertos || abertos.has(no.tag))) {
      linhas.push(...linhasVisiveis(no.filhos, abertos, forcarAbertos, nivel + 1));
    }
  }
  return linhas;
}

/** Painel de tags do cofre. */
export function PainelTags({
  aoAbrirNota,
}: {
  aoAbrirNota: (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;
}) {
  const [tags, setTags] = useState<TagContagem[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [filtro, setFiltro] = useState("");
  const [abertos, setAbertos] = useState<ReadonlySet<string>>(new Set());
  const [escolhida, setEscolhida] = useState<string | null>(null);
  const [focoTag, setFocoTag] = useState<string | null>(null);
  const [notas, setNotas] = useState<string[] | null>(null);
  const [erroNotas, setErroNotas] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; caminho: string } | null>(null);
  const fecharMenu = useCallback(() => setMenu(null), []);
  const linhasRef = useRef(new Map<string, HTMLDivElement>());
  // Contadores de pedidos: só a última resposta de cada consulta vale.
  const pedidoTags = useRef(0);
  const pedidoNotas = useRef(0);
  // Tag escolhida mais recente, para o recarregamento disparado pelo cofre.
  const escolhidaRef = useRef<string | null>(null);

  useEffect(() => {
    escolhidaRef.current = escolhida;
  }, [escolhida]);

  // Carrega as tags ao montar e a cada mudança no cofre (com atraso).
  const vivoRef = useRef(true);
  const timerCofreRef = useRef<number | null>(null);

  const carregarNotas = useCallback((tag: string) => {
    const meu = ++pedidoNotas.current;
    cofreNotasDaTag(tag)
      .then((lista) => {
        if (!vivoRef.current || meu !== pedidoNotas.current) return;
        setNotas(lista);
        setErroNotas(null);
      })
      .catch((e: unknown) => {
        if (!vivoRef.current || meu !== pedidoNotas.current) return;
        setNotas(null);
        setErroNotas(mensagemDeErro(e));
      });
  }, []);

  const carregar = useCallback(() => {
    const meu = ++pedidoTags.current;
    cofreTags()
      .then((lista) => {
        if (!vivoRef.current || meu !== pedidoTags.current) return;
        setTags(lista);
        setErro(null);
      })
      .catch((e: unknown) => {
        if (!vivoRef.current || meu !== pedidoTags.current) return;
        setErro(mensagemDeErro(e));
      });
    const atual = escolhidaRef.current;
    if (atual !== null) carregarNotas(atual);
  }, [carregarNotas]);

  useEffect(() => {
    vivoRef.current = true;
    carregar();

    const contadorTags = pedidoTags;
    const contadorNotas = pedidoNotas;
    return () => {
      vivoRef.current = false;
      contadorTags.current += 1;
      contadorNotas.current += 1;
      if (timerCofreRef.current !== null) window.clearTimeout(timerCofreRef.current);
    };
  }, [carregar]);

  useEventoTauri(EVENTO_COFRE, () => {
    if (timerCofreRef.current !== null) window.clearTimeout(timerCofreRef.current);
    timerCofreRef.current = window.setTimeout(() => {
      timerCofreRef.current = null;
      carregar();
    }, ATRASO_COFRE_MS);
  });

  const raiz = useMemo(() => aninharTags(tags ?? []), [tags]);
  const filtrando = filtro.trim() !== "";
  const visiveis = useMemo(() => filtrarTags(raiz, filtro), [raiz, filtro]);
  const linhas = useMemo(
    () => linhasVisiveis(visiveis, abertos, filtrando),
    [visiveis, abertos, filtrando],
  );

  function alternarAberto(tag: string) {
    setAbertos((atual) => {
      const novo = new Set(atual);
      if (!novo.delete(tag)) novo.add(tag);
      return novo;
    });
  }

  function escolher(tag: string) {
    if (escolhida === tag) {
      pedidoNotas.current += 1;
      setEscolhida(null);
      setNotas(null);
      setErroNotas(null);
      return;
    }
    setEscolhida(tag);
    setNotas(null);
    setErroNotas(null);
    const meu = ++pedidoNotas.current;
    cofreNotasDaTag(tag)
      .then((lista) => {
        if (meu === pedidoNotas.current) setNotas(lista);
      })
      .catch((e: unknown) => {
        if (meu === pedidoNotas.current) setErroNotas(mensagemDeErro(e));
      });
  }

  const focavel = useMemo(() => {
    if (focoTag !== null && linhas.some((l) => l.no.tag === focoTag)) return focoTag;
    if (escolhida !== null && linhas.some((l) => l.no.tag === escolhida)) return escolhida;
    return linhas[0]?.no.tag ?? null;
  }, [focoTag, escolhida, linhas]);

  function focarLinha(tag: string) {
    setFocoTag(tag);
    const elemento = linhasRef.current.get(tag);
    if (elemento) {
      elemento.focus();
      elemento.scrollIntoView({ block: "nearest" });
    }
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>, no: NoTag, indice: number) {
    if (evento.key === "Enter" || evento.key === " ") {
      evento.preventDefault();
      setFocoTag(no.tag);
      escolher(no.tag);
    } else if (evento.key === "ArrowDown") {
      evento.preventDefault();
      const proxima = linhas[Math.min(indice + 1, linhas.length - 1)];
      if (proxima) focarLinha(proxima.no.tag);
    } else if (evento.key === "ArrowUp") {
      evento.preventDefault();
      const anterior = linhas[Math.max(indice - 1, 0)];
      if (anterior) focarLinha(anterior.no.tag);
    } else if (evento.key === "Home") {
      evento.preventDefault();
      if (linhas[0]) focarLinha(linhas[0].no.tag);
    } else if (evento.key === "End") {
      evento.preventDefault();
      const ultima = linhas[linhas.length - 1];
      if (ultima) focarLinha(ultima.no.tag);
    } else if (evento.key === "ArrowRight") {
      if (no.filhos.length === 0) return;
      evento.preventDefault();
      if (!filtrando && !abertos.has(no.tag)) {
        alternarAberto(no.tag);
      } else {
        const filho = linhas[indice + 1];
        if (filho && filho.nivel > linhas[indice].nivel) focarLinha(filho.no.tag);
      }
    } else if (evento.key === "ArrowLeft") {
      evento.preventDefault();
      if (no.filhos.length > 0 && !filtrando && abertos.has(no.tag)) {
        alternarAberto(no.tag);
      } else {
        const nivelAtual = linhas[indice].nivel;
        for (let i = indice - 1; i >= 0; i -= 1) {
          if (linhas[i].nivel < nivelAtual) {
            focarLinha(linhas[i].no.tag);
            break;
          }
        }
      }
    }
  }

  return (
    <div className="tags-painel">
      <div className="busca-campo">
        <Search aria-hidden />
        <input
          type="text"
          className="campo"
          aria-label="Filtrar tags"
          placeholder="Filtrar tags"
          value={filtro}
          onChange={(e) => setFiltro(e.target.value)}
        />
      </div>
      {erro !== null ? (
        <p className="legenda" role="alert">
          {erro}
        </p>
      ) : tags === null ? (
        <p className="legenda" role="status">
          Carregando as tags...
        </p>
      ) : tags.length === 0 ? (
        <p className="legenda">Nenhuma tag no cofre.</p>
      ) : linhas.length === 0 ? (
        <p className="legenda">Nenhuma tag corresponde ao filtro.</p>
      ) : (
        <div className="arvore" role="tree" aria-label="Tags do cofre">
          {linhas.map(({ no, nivel }, indice) => {
            const temFilhos = no.filhos.length > 0;
            const aberto = filtrando || abertos.has(no.tag);
            return (
              <div
                key={no.tag}
                ref={(elemento) => {
                  if (elemento) linhasRef.current.set(no.tag, elemento);
                  else linhasRef.current.delete(no.tag);
                }}
                className="arvore-linha tags-item"
                role="treeitem"
                tabIndex={focavel === no.tag ? 0 : -1}
                aria-level={nivel + 1}
                aria-expanded={temFilhos ? aberto : undefined}
                aria-selected={escolhida === no.tag}
                style={{ "--nivel": nivel } as CSSProperties}
                onFocus={() => setFocoTag(no.tag)}
                onClick={() => {
                  setFocoTag(no.tag);
                  escolher(no.tag);
                }}
                onKeyDown={(e) => aoTeclar(e, no, indice)}
              >
                {temFilhos ? (
                  <button
                    type="button"
                    className="arvore-botao tags-seta"
                    tabIndex={-1}
                    aria-label={aberto ? "Recolher subtags" : "Expandir subtags"}
                    onClick={(e) => {
                      e.stopPropagation();
                      alternarAberto(no.tag);
                    }}
                  >
                    {aberto ? <ChevronDown aria-hidden /> : <ChevronRight aria-hidden />}
                  </button>
                ) : (
                  <span className="arvore-sem-seta" aria-hidden />
                )}
                <span className="arvore-rotulo">#{no.nome}</span>
                <span className="item-esmaecido tags-total">{no.total}</span>
              </div>
            );
          })}
        </div>
      )}
      {escolhida !== null && (
        <div className="tags-notas">
          <div className="rotulo-painel">Notas com #{escolhida}</div>
          {erroNotas !== null ? (
            <p className="legenda" role="alert">
              {erroNotas}
            </p>
          ) : notas === null ? (
            <p className="legenda" role="status">
              Carregando as notas...
            </p>
          ) : notas.length === 0 ? (
            <p className="legenda">Nenhuma nota com esta tag.</p>
          ) : (
            <ul className="lista-painel" aria-label={`Notas com #${escolhida}`}>
              {notas.map((caminho) => (
                <li key={caminho}>
                  <button
                    type="button"
                    className="painel-direito-item"
                    title={caminho}
                    {...propsAberturaItem(
                      (novaAba) => aoAbrirNota(caminho, undefined, novaAba),
                      (x, y) => setMenu({ x, y, caminho }),
                    )}
                  >
                    <FileText aria-hidden className="tags-icone-nota" />
                    <span>{nomeSemMd(caminho)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      {menu !== null && (
        <MenuContexto
          x={menu.x}
          y={menu.y}
          itens={itensMenuAbrirNota(
            () => aoAbrirNota(menu.caminho, undefined, false),
            () => aoAbrirNota(menu.caminho, undefined, true),
            { caminho: menu.caminho },
          )}
          aoFechar={fecharMenu}
        />
      )}
    </div>
  );
}
