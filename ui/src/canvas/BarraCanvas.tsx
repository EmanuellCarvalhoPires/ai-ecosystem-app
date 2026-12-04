// Barra flutuante de ferramentas do canvas: novo cartão, adicionar nota,
// agrupar, cor, excluir, desfazer e refazer. Só aparece com o canvas editável.
import { useEffect, useRef, useState } from "react";
import { FileText, Group, Palette, Redo2, StickyNote, Trash2, Undo2 } from "lucide-react";
import { notasSugerir } from "../editor/apiNotas";
import type { SugestaoNota } from "../editor/apiNotas";

/** Espera entre a digitação e a busca de sugestões. */
const ATRASO_SUGESTOES_MS = 120;
/** Sugestões de nota mostradas, no máximo. */
const LIMITE_SUGESTOES = 20;

/** As seis cores do Obsidian, na ordem dos números. */
const CORES: { valor: string; nome: string }[] = [
  { valor: "1", nome: "vermelho" },
  { valor: "2", nome: "laranja" },
  { valor: "3", nome: "amarelo" },
  { valor: "4", nome: "verde" },
  { valor: "5", nome: "ciano" },
  { valor: "6", nome: "roxo" },
];

export interface PropsBarraCanvas {
  podeAgrupar: boolean;
  temSelecao: boolean;
  podeDesfazer: boolean;
  podeRefazer: boolean;
  /** Incrementado pela tela (ex.: botão do estado vazio) para abrir o seletor de nota. */
  abrirSeletorNota?: number;
  aoNovoCartao: () => void;
  aoAdicionarNota: (caminho: string) => void;
  aoAgrupar: () => void;
  aoDefinirCor: (cor: string | null) => void;
  aoExcluir: () => void;
  aoDesfazer: () => void;
  aoRefazer: () => void;
}

type Menu = "nota" | "cor" | null;

/** Seletor simples de nota: campo de busca e lista de sugestões. */
function SeletorNota({ aoEscolher, aoFechar }: { aoEscolher: (caminho: string) => void; aoFechar: () => void }) {
  const [consulta, setConsulta] = useState("");
  const [sugestoes, setSugestoes] = useState<SugestaoNota[]>([]);
  const [indice, setIndice] = useState(0);

  useEffect(() => {
    let vivo = true;
    const timer = window.setTimeout(() => {
      notasSugerir(consulta, LIMITE_SUGESTOES)
        .then((lista) => {
          if (!vivo) return;
          setSugestoes(lista);
          setIndice(0);
        })
        .catch(() => {
          if (vivo) setSugestoes([]);
        });
    }, ATRASO_SUGESTOES_MS);
    return () => {
      vivo = false;
      window.clearTimeout(timer);
    };
  }, [consulta]);

  return (
    <div className="canvas-barra-menu canvas-seletor-nota">
      <input
        type="text"
        aria-label="Buscar nota"
        placeholder="Buscar nota..."
        value={consulta}
        autoFocus
        onChange={(e) => setConsulta(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            e.stopPropagation();
            aoFechar();
          } else if (e.key === "Enter") {
            e.preventDefault();
            const escolhida = sugestoes[indice];
            if (escolhida) aoEscolher(escolhida.caminho);
          } else if (e.key === "ArrowDown") {
            e.preventDefault();
            setIndice((i) => Math.min(i + 1, Math.max(0, sugestoes.length - 1)));
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            setIndice((i) => Math.max(0, i - 1));
          }
        }}
      />
      {sugestoes.length === 0 ? (
        <p className="legenda">Nenhuma nota encontrada.</p>
      ) : (
        <ul role="listbox" aria-label="Notas">
          {sugestoes.map((s, i) => (
            <li key={s.caminho} role="presentation">
              <button
                type="button"
                role="option"
                aria-selected={i === indice}
                onMouseEnter={() => setIndice(i)}
                onClick={() => aoEscolher(s.caminho)}
              >
                <span>{s.nome}</span>
                {s.pasta !== "" && <span className="canvas-seletor-pasta">{s.pasta}</span>}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

export function BarraCanvas({
  podeAgrupar,
  temSelecao,
  podeDesfazer,
  podeRefazer,
  abrirSeletorNota = 0,
  aoNovoCartao,
  aoAdicionarNota,
  aoAgrupar,
  aoDefinirCor,
  aoExcluir,
  aoDesfazer,
  aoRefazer,
}: PropsBarraCanvas) {
  const [menu, setMenu] = useState<Menu>(null);
  const [pedidoSeletorAnterior, setPedidoSeletorAnterior] = useState(abrirSeletorNota);
  const barraRef = useRef<HTMLDivElement | null>(null);
  const menuCor = menu === "cor" && temSelecao;

  if (abrirSeletorNota !== pedidoSeletorAnterior) {
    setPedidoSeletorAnterior(abrirSeletorNota);
    if (abrirSeletorNota > 0) setMenu("nota");
  }

  // Clique fora da barra fecha o menu aberto.
  useEffect(() => {
    if (menu === null) return;
    function aoApertar(e: PointerEvent) {
      if (e.target instanceof Node && barraRef.current?.contains(e.target)) return;
      setMenu(null);
    }
    window.addEventListener("pointerdown", aoApertar, true);
    return () => window.removeEventListener("pointerdown", aoApertar, true);
  }, [menu]);

  function alternar(qual: Exclude<Menu, null>) {
    setMenu((m) => (m === qual ? null : qual));
  }

  return (
    <div ref={barraRef} className="canvas-barra" role="toolbar" aria-label="Ferramentas do canvas">
      {menu === "nota" && (
        <SeletorNota
          aoFechar={() => setMenu(null)}
          aoEscolher={(caminho) => {
            setMenu(null);
            aoAdicionarNota(caminho);
          }}
        />
      )}
      {menuCor && (
        <div className="canvas-barra-menu canvas-menu-cores" role="menu" aria-label="Cores">
          <button
            type="button"
            role="menuitem"
            className="canvas-sem-cor"
            aria-label="Sem cor"
            title="Sem cor"
            onClick={() => {
              setMenu(null);
              aoDefinirCor(null);
            }}
          >
            Sem cor
          </button>
          {CORES.map((c) => {
            const rotulo = `Cor ${c.valor} (${c.nome})`;
            return (
              <button
                key={c.valor}
                type="button"
                role="menuitem"
                className="canvas-cor-bolinha"
                style={{ background: `var(--canvas-cor-${c.valor})` }}
                aria-label={rotulo}
                title={rotulo}
                onClick={() => {
                  setMenu(null);
                  aoDefinirCor(c.valor);
                }}
              />
            );
          })}
        </div>
      )}

      <button type="button" aria-label="Novo cartão" title="Novo cartão (duplo clique)" onClick={aoNovoCartao}>
        <StickyNote aria-hidden />
      </button>
      <button
        type="button"
        aria-label="Adicionar nota"
        title="Adicionar nota do cofre"
        aria-expanded={menu === "nota"}
        onClick={() => alternar("nota")}
      >
        <FileText aria-hidden />
      </button>
      <button
        type="button"
        aria-label="Agrupar seleção"
        title="Agrupar seleção"
        disabled={!podeAgrupar}
        onClick={aoAgrupar}
      >
        <Group aria-hidden />
      </button>
      <button
        type="button"
        aria-label="Cor"
        title="Cor da seleção"
        aria-expanded={menuCor}
        disabled={!temSelecao}
        onClick={() => alternar("cor")}
      >
        <Palette aria-hidden />
      </button>
      <button type="button" aria-label="Excluir" title="Excluir seleção (Delete)" disabled={!temSelecao} onClick={aoExcluir}>
        <Trash2 aria-hidden />
      </button>
      <span className="canvas-barra-separador" aria-hidden />
      <button type="button" aria-label="Desfazer" title="Desfazer (Ctrl+Z)" disabled={!podeDesfazer} onClick={aoDesfazer}>
        <Undo2 aria-hidden />
      </button>
      <button type="button" aria-label="Refazer" title="Refazer (Ctrl+Y)" disabled={!podeRefazer} onClick={aoRefazer}>
        <Redo2 aria-hidden />
      </button>
    </div>
  );
}
