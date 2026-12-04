// Painel esquerdo do módulo Sticky Notes e Foco: cabeçalho com Nova nota, busca, filtro por cor e a
// lista (Fila de Foco, Todas as notas, as notas com bolinha de cor e ícone de janela, Arquivadas).
import { useMemo } from "react";
import { ChevronRight, PictureInPicture2, Plus, Search, StickyNote, Timer, X } from "lucide-react";
import { navegarPorSetas } from "../comum/navegacaoLista";
import type { NotaAdesiva } from "./apiSticky";
import { useFoco } from "./estadoFoco";
import { useNotas } from "./estadoNotas";
import {
  abrirFilaDeFoco,
  abrirMural,
  abrirNotaSticky,
  alternarArquivadas,
  alternarCor,
  criarNotaSticky,
  definirBusca,
  janelaDaNota,
  limparFiltroCor,
  useJanelas,
  useSticky,
} from "./estadoSticky";
import { FiltroCor } from "./FiltroCor";
import { textoPendentes } from "./focoLogica";
import { contarPorCor, filtrarNotas, notasArquivadas, notasAtivas } from "./notasLogica";
import { classeDaCor } from "./SeletorCor";

function ItemNota({ nota, ativa, destacada }: { nota: NotaAdesiva; ativa: boolean; destacada: boolean }) {
  return (
    <li className={ativa ? "ativo" : undefined} aria-current={ativa ? "page" : undefined}>
      <button
        type="button"
        className={`sn-item ${classeDaCor(nota.cor)}`}
        data-item-nota=""
        title={destacada ? `${nota.titulo} (destacada na área de trabalho)` : nota.titulo}
        onClick={() => abrirNotaSticky(nota.id)}
      >
        <span className="sn-bolinha" aria-hidden />
        <span className="titulo">{nota.titulo}</span>
        {destacada && (
          <PictureInPicture2
            className="icone-sm sn-destaque-janela"
            strokeWidth={1.75}
            role="img"
            aria-label="Destacada na área de trabalho"
          />
        )}
      </button>
    </li>
  );
}

export function ListaStickyPainel() {
  const ui = useSticky();
  const { notas, carregada } = useNotas();
  const { janelas } = useJanelas();
  const { foco } = useFoco();

  const ativas = useMemo(() => notasAtivas(notas), [notas]);
  const arquivadas = useMemo(() => notasArquivadas(notas), [notas]);
  const filtro = useMemo(() => ({ busca: ui.busca, cores: ui.cores }), [ui.busca, ui.cores]);
  const visiveis = useMemo(() => filtrarNotas(ativas, filtro), [ativas, filtro]);
  const arquivadasVisiveis = useMemo(() => filtrarNotas(arquivadas, filtro), [arquivadas, filtro]);
  const contagens = useMemo(() => contarPorCor(ativas), [ativas]);
  const pendentes = foco?.fila.pendentes.length ?? 0;
  const filtrando = ui.busca.trim() !== "" || ui.cores.length > 0;

  return (
    <div className="painel-modulo sn-raiz sn-painel">
      <div className="sn-z3-cab">
        <span>Sticky Notes e Foco</span>
        <button
          type="button"
          className="sn-btn-icone"
          aria-label="Nova nota"
          title="Nova nota (Ctrl+N)"
          onClick={() => void criarNotaSticky()}
        >
          <Plus aria-hidden strokeWidth={1.75} />
        </button>
      </div>

      <div className="sn-ferramentas" role="search">
        <label className="sn-busca">
          <Search className="icone-sm" strokeWidth={1.75} aria-hidden />
          <input
            className="sn-campo"
            type="search"
            placeholder="Buscar notas"
            aria-label="Buscar notas"
            title="Buscar notas"
            value={ui.busca}
            onChange={(e) => definirBusca(e.target.value)}
          />
          {ui.busca !== "" && (
            <button type="button" className="sn-btn-icone sn-limpar" aria-label="Limpar busca" onClick={() => definirBusca("")}>
              <X aria-hidden strokeWidth={1.75} />
            </button>
          )}
        </label>
        <FiltroCor
          contagens={contagens}
          selecionadas={ui.cores}
          aoAlternar={alternarCor}
          aoLimpar={limparFiltroCor}
        />
      </div>

      <ul className="sn-lista" onKeyDown={(e) => navegarPorSetas(e, "button.sn-item")}>
        <li className={ui.visao === "foco" ? "ativo" : undefined} aria-current={ui.visao === "foco" ? "page" : undefined}>
          <button type="button" className="sn-item" onClick={abrirFilaDeFoco}>
            <Timer className="icone-md" strokeWidth={1.75} aria-hidden />
            <span className="titulo">Fila de Foco</span>
            <span className="sn-contagem">{textoPendentes(pendentes)}</span>
          </button>
        </li>
        <li className={ui.visao === "mural" ? "ativo" : undefined} aria-current={ui.visao === "mural" ? "page" : undefined}>
          <button type="button" className="sn-item" onClick={abrirMural}>
            <StickyNote className="icone-md" strokeWidth={1.75} aria-hidden />
            <span className="titulo">Todas as notas</span>
            <span className="sn-contagem">{ativas.length}</span>
          </button>
        </li>
        <li className="sn-rotulo-lista" aria-hidden="true">
          Notas
        </li>
        {visiveis.map((nota) => (
          <ItemNota
            key={nota.id}
            nota={nota}
            ativa={ui.visao === "nota" && ui.notaId === nota.id}
            destacada={janelaDaNota(janelas, nota.id) !== undefined}
          />
        ))}
        {carregada && ativas.length === 0 && <li className="sn-vazio-lista legenda">Nenhuma nota ainda.</li>}
        {carregada && ativas.length > 0 && visiveis.length === 0 && filtrando && (
          <li className="sn-vazio-lista legenda">Nenhuma nota combina com a busca.</li>
        )}
        {arquivadas.length > 0 && (
          <>
            <li className="sn-sep" role="separator" />
            <li>
              <button
                type="button"
                className="sn-item"
                aria-expanded={ui.arquivadasAbertas}
                onClick={alternarArquivadas}
              >
                <ChevronRight className="icone-sm sn-chevron" strokeWidth={1.75} aria-hidden />
                <span className="titulo">Arquivadas ({arquivadas.length})</span>
              </button>
            </li>
            {ui.arquivadasAbertas &&
              arquivadasVisiveis.map((nota) => (
                <ItemNota
                  key={nota.id}
                  nota={nota}
                  ativa={ui.visao === "nota" && ui.notaId === nota.id}
                  destacada={janelaDaNota(janelas, nota.id) !== undefined}
                />
              ))}
          </>
        )}
      </ul>
    </div>
  );
}
