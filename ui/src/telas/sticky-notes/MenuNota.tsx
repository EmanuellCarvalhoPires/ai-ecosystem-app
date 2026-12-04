// Menu ⋯ de uma nota (no cartão do mural e no cabeçalho da nota aberta) e o seletor de cor em submenu.
// Abre ancorado ao botão, fecha com Esc, clique fora ou ao escolher; um menu aberto por vez.
import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { Archive, ArchiveRestore, ChevronRight, Ellipsis, Palette, PictureInPicture2, Pencil, Trash2, type LucideIcon } from "lucide-react";
import type { CorNota, EstadoJanela, NotaAdesiva } from "./apiSticky";
import { posicionarPopover } from "./posicaoPopover";
import { SeletorCor } from "./SeletorCor";
import { NOMES_COR } from "./notasLogica";

/** Fecha o popover com Esc ou clique fora; devolve o foco ao botão ao fechar por Esc. */
export function usePopoverAncorado(aberto: boolean, aoFechar: () => void, botao: RefObject<HTMLElement | null>) {
  const raiz = useRef<HTMLDivElement>(null);
  const fecharRef = useRef(aoFechar);
  useEffect(() => {
    fecharRef.current = aoFechar;
  });
  useEffect(() => {
    if (!aberto) return;
    function aoClicarFora(e: PointerEvent) {
      const alvo = e.target;
      if (!(alvo instanceof Node)) return;
      if (raiz.current?.contains(alvo) || botao.current?.contains(alvo)) return;
      fecharRef.current();
    }
    function aoTeclar(e: globalThis.KeyboardEvent) {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      fecharRef.current();
      botao.current?.focus();
    }
    document.addEventListener("pointerdown", aoClicarFora, true);
    document.addEventListener("keydown", aoTeclar, true);
    return () => {
      document.removeEventListener("pointerdown", aoClicarFora, true);
      document.removeEventListener("keydown", aoTeclar, true);
    };
  }, [aberto, botao]);
  return raiz;
}

/**
 * Mantém o popover dentro da janela: abre para cima se faltar espaço embaixo, limita a altura (com
 * rolagem interna) e empurra na horizontal se passaria da borda. Escreve `--pop-max-h` e `--pop-dx`
 * no elemento e a classe `sn-abre-cima`; o CSS faz o resto. `versao` refaz a conta quando o
 * conteúdo muda de tamanho (ex.: o seletor de cor abre dentro do menu).
 */
export function usePosicaoPopover(
  aberto: boolean,
  popover: RefObject<HTMLElement | null>,
  botao: RefObject<HTMLElement | null>,
  alinhar: "direita" | "esquerda",
  versao: unknown = null,
) {
  useLayoutEffect(() => {
    const el = popover.current;
    const ancora = botao.current;
    if (!aberto || el === null || ancora === null) return;
    function ajustar() {
      if (el === null || ancora === null) return;
      const raiz = document.documentElement;
      const posicao = posicionarPopover(
        ancora.getBoundingClientRect(),
        { largura: el.offsetWidth, altura: el.scrollHeight + (el.offsetHeight - el.clientHeight) },
        { largura: raiz.clientWidth, altura: raiz.clientHeight },
        alinhar,
      );
      el.classList.toggle("sn-abre-cima", posicao.vertical === "cima");
      el.style.setProperty("--pop-max-h", `${posicao.maxAltura}px`);
      el.style.setProperty("--pop-dx", `${posicao.deslocamentoX}px`);
    }
    ajustar();
    window.addEventListener("resize", ajustar);
    return () => window.removeEventListener("resize", ajustar);
  }, [aberto, popover, botao, alinhar, versao]);
}

/** Item do menu; `submenuCor` abre o seletor de cor logo abaixo do item, dentro do próprio menu. */
export interface ItemAcao {
  id: string;
  rotulo: string;
  icone: LucideIcon;
  atalho?: string;
  perigo?: boolean;
  separadorAntes?: boolean;
  aoClicar?: () => void;
  submenuCor?: { cor: CorNota; aoEscolher: (cor: CorNota) => void };
}

function navegarNoMenu(e: KeyboardEvent<HTMLDivElement>) {
  const itens = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>('button[role="menuitem"]:not(:disabled)'));
  if (itens.length === 0) return;
  const atual = itens.indexOf(document.activeElement as HTMLButtonElement);
  let proximo: number | null = null;
  if (e.key === "ArrowDown") proximo = atual < 0 ? 0 : (atual + 1) % itens.length;
  else if (e.key === "ArrowUp") proximo = atual <= 0 ? itens.length - 1 : atual - 1;
  else if (e.key === "Home") proximo = 0;
  else if (e.key === "End") proximo = itens.length - 1;
  if (proximo === null) return;
  e.preventDefault();
  itens[proximo]?.focus();
}

/** Botão ⋯ com o menu de ações. */
export function MenuAcoes({
  rotuloBotao,
  rotuloMenu,
  itens,
  classeBotao = "sn-btn-icone",
  classeMenu = "",
  dica = "Mais ações",
  icone,
}: {
  rotuloBotao: string;
  rotuloMenu: string;
  itens: readonly ItemAcao[];
  classeBotao?: string;
  classeMenu?: string;
  dica?: string;
  icone?: ReactNode;
}) {
  const [aberto, setAberto] = useState(false);
  const [corAberta, setCorAberta] = useState(false);
  const botao = useRef<HTMLButtonElement>(null);
  const idMenu = useId();
  const raiz = usePopoverAncorado(
    aberto,
    () => {
      setAberto(false);
      setCorAberta(false);
    },
    botao,
  );

  usePosicaoPopover(aberto, raiz, botao, "direita", corAberta);

  useEffect(() => {
    if (!aberto) return;
    raiz.current?.querySelector<HTMLButtonElement>('button[role="menuitem"]')?.focus();
  }, [aberto, raiz]);

  function fechar() {
    setAberto(false);
    setCorAberta(false);
  }

  return (
    <span className="sn-ancora">
      <button
        ref={botao}
        type="button"
        className={`${classeBotao}${aberto ? " sn-ativo" : ""}`}
        aria-label={rotuloBotao}
        aria-haspopup="menu"
        aria-expanded={aberto}
        aria-controls={aberto ? idMenu : undefined}
        title={dica}
        onClick={() => setAberto((a) => !a)}
      >
        {icone ?? <Ellipsis aria-hidden strokeWidth={1.75} />}
      </button>
      {aberto && (
        <div
          ref={raiz}
          id={idMenu}
          className={`sn-popover sn-menu ${classeMenu}`}
          role="menu"
          aria-label={rotuloMenu}
          onKeyDown={navegarNoMenu}
        >
          {itens.map((item) => {
            const Icone = item.icone;
            return (
              <div key={item.id} className={item.submenuCor ? "sn-sub" : undefined}>
                {item.separadorAntes && <div className="sn-menu-sep" role="separator" />}
                <button
                  type="button"
                  role="menuitem"
                  className={`sn-menu-item${item.perigo ? " perigo" : ""}${item.submenuCor && corAberta ? " sel" : ""}`}
                  aria-haspopup={item.submenuCor ? "menu" : undefined}
                  aria-expanded={item.submenuCor ? corAberta : undefined}
                  onClick={() => {
                    if (item.submenuCor) {
                      setCorAberta((c) => !c);
                      return;
                    }
                    fechar();
                    item.aoClicar?.();
                  }}
                  onKeyDown={(e) => {
                    if (item.submenuCor && (e.key === "ArrowRight" || e.key === "Enter" || e.key === " ")) {
                      e.preventDefault();
                      setCorAberta(true);
                    } else if (item.submenuCor && e.key === "ArrowLeft") {
                      setCorAberta(false);
                    }
                  }}
                >
                  <Icone className="icone-sm" strokeWidth={1.75} aria-hidden />
                  <span>{item.rotulo}</span>
                  {item.atalho && <span className="sn-atalho">{item.atalho}</span>}
                  {item.submenuCor && <ChevronRight className="icone-sm sn-chevron" strokeWidth={1.75} aria-hidden />}
                </button>
                {item.submenuCor && corAberta && (
                  <div className="sn-submenu" role="group" aria-label="Cor da nota">
                    <SeletorCor
                      valor={item.submenuCor.cor}
                      aoEscolher={(c) => {
                        item.submenuCor?.aoEscolher(c);
                        fechar();
                      }}
                    />
                    <p className="legenda">Cor atual: {NOMES_COR[item.submenuCor.cor]}</p>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </span>
  );
}

export interface AcoesDoMenu {
  aoAbrir?: () => void;
  aoDestacar: () => void;
  aoCor: (cor: CorNota) => void;
  aoArquivar: () => void;
  aoExcluir: () => void;
}

/** Itens do menu do cartão do mural. */
export function itensMenuCartao(nota: NotaAdesiva, janela: EstadoJanela | undefined, a: AcoesDoMenu): ItemAcao[] {
  return [
    { id: "abrir", rotulo: "Abrir", icone: Pencil, atalho: "Enter", aoClicar: a.aoAbrir },
    {
      id: "destacar",
      rotulo: janela ? "Trazer janela para frente" : "Destacar em janela",
      icone: PictureInPicture2,
      aoClicar: a.aoDestacar,
    },
    { id: "cor", rotulo: "Cor", icone: Palette, submenuCor: { cor: nota.cor, aoEscolher: a.aoCor } },
    {
      id: "arquivar",
      rotulo: nota.arquivada ? "Desarquivar" : "Arquivar",
      icone: nota.arquivada ? ArchiveRestore : Archive,
      separadorAntes: true,
      aoClicar: a.aoArquivar,
    },
    { id: "excluir", rotulo: "Excluir", icone: Trash2, atalho: "Del", perigo: true, aoClicar: a.aoExcluir },
  ];
}

/** Itens do menu ⋯ do cabeçalho da nota aberta. */
export function itensMenuCabecalho(
  nota: NotaAdesiva,
  a: { aoArquivar: () => void; aoAbrirNoEditor: () => void; aoExcluir: () => void },
): ItemAcao[] {
  return [
    {
      id: "arquivar",
      rotulo: nota.arquivada ? "Desarquivar" : "Arquivar",
      icone: nota.arquivada ? ArchiveRestore : Archive,
      atalho: "Ctrl+Shift+A",
      aoClicar: a.aoArquivar,
    },
    { id: "editor", rotulo: "Abrir no editor de notas", icone: Pencil, aoClicar: a.aoAbrirNoEditor },
    { id: "excluir", rotulo: "Excluir nota", icone: Trash2, perigo: true, separadorAntes: true, aoClicar: a.aoExcluir },
  ];
}
