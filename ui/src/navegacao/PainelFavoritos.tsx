// Visão "Favoritos" do painel esquerdo: atalhos para arquivos do cofre, com
// reordenação por arrastar e aviso dos que deixaram de existir. Toda mudança
// passa por favoritosSalvar e usa a lista devolvida.
import { useCallback, useEffect, useRef, useState } from "react";
import { Bookmark, BookmarkMinus, FileText, Folder, LayoutDashboard, SquareKanban, Table, X } from "lucide-react";
import { mensagemDeErro } from "../api";
import { MenuContexto } from "../casca/MenuContexto";
import { itensMenuAbrirNota, propsAberturaItem } from "../casca/menuAbrirNota";
import { useEventoTauri } from "../estado/armazem";
import { kanbanQuadros } from "../telas/kanban/apiKanban";
import { normalizarCaminho } from "../telas/kanban/quadrosConhecidos";
import {
  cofreArvore,
  EVENTO_COFRE,
  favoritosLer,
  favoritosSalvar,
  type Favorito,
} from "./apiNavegacao";
import { alternarFavorito, ehFavorito, moverFavorito } from "./favoritos";

/** Atraso da nova consulta depois de uma mudança no cofre. */
const ATRASO_COFRE_MS = 1000;

/** Nome do arquivo sem a pasta e sem ".md". */
function nomeSemMd(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1).replace(/\.md$/i, "");
}

/** Painel de favoritos. */
export function PainelFavoritos({
  notaAtiva,
  aoAbrirArquivo,
  aoAbrirPasta,
}: {
  /** Caminho da nota da aba ativa; null se a aba ativa não é nota. */
  notaAtiva: string | null;
  aoAbrirArquivo: (caminho: string, novaAba?: boolean) => void;
  /** Mostra a pasta na árvore de arquivos (favoritos que são pastas). */
  aoAbrirPasta: (caminho: string) => void;
}) {
  const [favoritos, setFavoritos] = useState<Favorito[] | null>(null);
  // Caminhos que existem no cofre (arquivos e pastas); null enquanto a árvore não chegou.
  const [existentes, setExistentes] = useState<ReadonlySet<string> | null>(null);
  // Dos caminhos acima, os que são pastas.
  const [pastas, setPastas] = useState<ReadonlySet<string>>(new Set());
  const [quadros, setQuadros] = useState<ReadonlySet<string>>(() => new Set());
  const [erro, setErro] = useState<string | null>(null);
  const [arrastando, setArrastando] = useState<number | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; caminho: string } | null>(null);
  const fecharMenu = useCallback(() => setMenu(null), []);
  const pedido = useRef(0);
  // Lista mais recente, para salvar a partir dela mesmo em tratadores antigos.
  const favoritosRef = useRef<Favorito[]>([]);

  // Carrega favoritos, árvore e quadros ao montar e a cada mudança no cofre (com atraso).
  const vivoRef = useRef(true);
  const timerCofreRef = useRef<number | null>(null);

  const carregar = useCallback(() => {
    const meu = ++pedido.current;
    Promise.all([favoritosLer(), cofreArvore(), kanbanQuadros().catch(() => null)])
      .then(([lista, arvore, listaQuadros]) => {
        if (!vivoRef.current || meu !== pedido.current) return;
        favoritosRef.current = lista;
        setFavoritos(lista);
        setExistentes(new Set(arvore.map((e) => e.caminho)));
        setPastas(new Set(arvore.filter((e) => e.eh_pasta).map((e) => e.caminho)));
        if (listaQuadros !== null) {
          setQuadros(new Set(listaQuadros.quadros.map((q) => normalizarCaminho(q.filePath))));
        }
        setErro(null);
      })
      .catch((e: unknown) => {
        if (!vivoRef.current || meu !== pedido.current) return;
        setErro(mensagemDeErro(e));
      });
  }, []);

  useEffect(() => {
    vivoRef.current = true;
    carregar();

    const contador = pedido;
    return () => {
      vivoRef.current = false;
      contador.current += 1;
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

  /** Salva a nova lista e passa a usar a que o app devolver. */
  function salvar(nova: Favorito[]) {
    const meu = ++pedido.current;
    favoritosSalvar(nova)
      .then((salva) => {
        if (meu !== pedido.current) return;
        favoritosRef.current = salva;
        setFavoritos(salva);
        setErro(null);
      })
      .catch((e: unknown) => {
        if (meu !== pedido.current) return;
        setErro(mensagemDeErro(e));
      });
  }

  function soltar(destino: number) {
    const origem = arrastando;
    setArrastando(null);
    if (origem === null || origem === destino) return;
    salvar(moverFavorito(favoritosRef.current, origem, destino));
  }

  const lista = favoritos ?? [];
  const notaEhFavorita = notaAtiva !== null && ehFavorito(lista, notaAtiva);

  return (
    <div className="favoritos-painel">
      <div className="arvore-barra">
        <button
          type="button"
          className="botao favoritos-alternar"
          disabled={notaAtiva === null || favoritos === null}
          onClick={() => {
            if (notaAtiva !== null) salvar(alternarFavorito(favoritosRef.current, notaAtiva));
          }}
        >
          {notaEhFavorita ? <BookmarkMinus aria-hidden /> : <Bookmark aria-hidden />}
          <span>{notaEhFavorita ? "Tirar a nota atual dos favoritos" : "Favoritar nota atual"}</span>
        </button>
      </div>
      {erro !== null && (
        <p className="legenda" role="alert">
          {erro}
        </p>
      )}
      {favoritos === null ? (
        erro === null && (
          <p className="legenda" role="status">
            Carregando os favoritos...
          </p>
        )
      ) : lista.length === 0 ? (
        <p className="legenda">Nenhum favorito. Use o menu da árvore ou o botão acima.</p>
      ) : (
        <ul className="lista-painel" aria-label="Favoritos">
          {lista.map((favorito, indice) => {
            const falta = existentes !== null && !existentes.has(favorito.caminho);
            const ehPasta = pastas.has(favorito.caminho);
            const caminhoMin = favorito.caminho.toLowerCase();
            const ehKanban = !ehPasta && caminhoMin.endsWith(".md") && quadros.has(normalizarCaminho(favorito.caminho));
            const ehCanvas = !ehPasta && caminhoMin.endsWith(".canvas");
            const ehBase = !ehPasta && caminhoMin.endsWith(".base");
            const nome = favorito.titulo ?? nomeSemMd(favorito.caminho);
            return (
              <li
                key={favorito.caminho}
                className={
                  arrastando === indice
                    ? "arvore-linha favorito-item favorito-arrastando"
                    : "arvore-linha favorito-item"
                }
                draggable
                onDragStart={(e) => {
                  e.dataTransfer.effectAllowed = "move";
                  setArrastando(indice);
                }}
                onDragOver={(e) => {
                  if (arrastando !== null) {
                    e.preventDefault();
                    e.dataTransfer.dropEffect = "move";
                  }
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  soltar(indice);
                }}
                onDragEnd={() => setArrastando(null)}
              >
                {ehPasta ? (
                  <Folder aria-hidden />
                ) : ehKanban ? (
                  <SquareKanban aria-hidden className="arvore-icone-kanban" />
                ) : ehCanvas ? (
                  <LayoutDashboard aria-hidden className="arvore-icone-canvas" />
                ) : ehBase ? (
                  <Table aria-hidden />
                ) : (
                  <FileText aria-hidden />
                )}
                <button
                  type="button"
                  className={falta ? "favorito-abrir item-esmaecido" : "favorito-abrir"}
                  title={
                    falta
                      ? `${favorito.caminho}: o arquivo foi movido, renomeado ou apagado. Remova este favorito com o X.`
                      : ehPasta
                        ? `${favorito.caminho} (pasta): mostrar na árvore`
                        : favorito.caminho
                  }
                  disabled={falta}
                  {...(ehPasta || falta
                    ? { onClick: () => (ehPasta ? aoAbrirPasta(favorito.caminho) : undefined) }
                    : propsAberturaItem(
                        (novaAba) => aoAbrirArquivo(favorito.caminho, novaAba),
                        (x, y) => setMenu({ x, y, caminho: favorito.caminho }),
                      ))}
                >
                  <span className="arvore-rotulo">{nome}</span>
                  {falta && <span className="favorito-ausente">(não encontrado)</span>}
                </button>
                {ehKanban && <span className="arvore-selo-tipo arvore-selo-kanban">KANBAN</span>}
                {ehCanvas && <span className="arvore-selo-tipo">CANVAS</span>}
                {ehBase && <span className="arvore-selo-tipo">BASE</span>}
                <button
                  type="button"
                  className="arvore-botao"
                  aria-label={`Remover ${nome} dos favoritos`}
                  title="Remover dos favoritos"
                  onClick={() => salvar(lista.filter((f) => f.caminho !== favorito.caminho))}
                >
                  <X aria-hidden />
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {menu !== null && (
        <MenuContexto
          x={menu.x}
          y={menu.y}
          itens={itensMenuAbrirNota(
            () => aoAbrirArquivo(menu.caminho, false),
            () => aoAbrirArquivo(menu.caminho, true),
            { caminho: menu.caminho },
          )}
          aoFechar={fecharMenu}
        />
      )}
    </div>
  );
}
