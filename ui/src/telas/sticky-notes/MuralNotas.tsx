// Corpo do módulo na visão Mural: grade de cartões com as notas ativas, a barra de busca do
// corpo (só quando o corpo é estreito e o painel esquerdo não aparece) e os estados de
// primeira vez, busca sem resultado, carregando e erro.
import { useEffect, useMemo, useState } from "react";
import { Archive, CircleAlert, FileSearch, Plus, RefreshCw, Search, StickyNote, Timer, X } from "lucide-react";
import { CartaoNota } from "./CartaoNota";
import { criarNotaSticky, abrirFilaDeFoco, alternarArquivadas, alternarCor, definirBusca, limparFiltroCor } from "./estadoSticky";
import type { EstadoSticky } from "./estadoSticky";
import { useJanelas, janelaDaNota } from "./estadoSticky";
import { useFoco } from "./estadoFoco";
import { recarregarNotas, useNotas } from "./estadoNotas";
import { FiltroCor } from "./FiltroCor";
import { textoPendentes } from "./focoLogica";
import { contarPorCor, filtrarNotas, notasArquivadas, notasAtivas } from "./notasLogica";

/** Hora local em ms, atualizada a cada minuto (para "editada há 5 min"). */
export function useAgoraMinuto(): number {
  const [agora, setAgora] = useState(() => Date.now());
  useEffect(() => {
    const intervalo = window.setInterval(() => setAgora(Date.now()), 60_000);
    return () => window.clearInterval(intervalo);
  }, []);
  return agora;
}

function Esqueletos() {
  return (
    <div className="sn-mural" aria-busy="true" aria-label="Lendo as notas">
      {[0, 1, 2].map((i) => (
        <div key={i} className="sn-esqueleto" aria-hidden="true">
          <div className="sn-sk t" />
          <div className="sn-sk l" />
          <div className="sn-sk l" />
          <div className="sn-sk l curta" />
        </div>
      ))}
    </div>
  );
}

export function MuralNotas({ ui, pasta }: { ui: EstadoSticky; pasta: string }) {
  const { notas, carregada, erro } = useNotas();
  const { janelas } = useJanelas();
  const { foco } = useFoco();
  const agoraMs = useAgoraMinuto();

  const ativas = useMemo(() => notasAtivas(notas), [notas]);
  const arquivadas = useMemo(() => notasArquivadas(notas), [notas]);
  const filtro = useMemo(() => ({ busca: ui.busca, cores: ui.cores }), [ui.busca, ui.cores]);
  const visiveis = useMemo(() => filtrarNotas(ativas, filtro), [ativas, filtro]);
  const arquivadasVisiveis = useMemo(() => filtrarNotas(arquivadas, filtro), [arquivadas, filtro]);
  const contagens = useMemo(() => contarPorCor(ativas), [ativas]);
  const pendentes = foco?.fila.pendentes.length ?? 0;
  const filtrando = ui.busca.trim() !== "" || ui.cores.length > 0;

  if (!carregada) return <Esqueletos />;

  if (erro !== null && notas.length === 0) {
    return (
      <div className="sn-aviso sn-aviso-erro" role="alert">
        <CircleAlert className="icone-md" strokeWidth={1.75} aria-hidden />
        <div className="sn-aviso-corpo">
          <strong>Não consegui ler a pasta {pasta}/</strong>
          <span>{erro}</span>
          <div className="sn-aviso-acoes">
            <button type="button" className="sn-botao" onClick={() => void recarregarNotas()}>
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Tentar de novo
            </button>
          </div>
        </div>
      </div>
    );
  }

  if (ativas.length === 0 && arquivadas.length === 0) {
    return (
      <div className="sn-cartao">
        <div className="sn-estado-vazio">
          <StickyNote strokeWidth={1.75} aria-hidden />
          <strong>Nenhuma nota ainda</strong>
          <p>
            As notas ficam na pasta <code className="sn-referencia">{pasta}/</code> do cofre, um arquivo .md por nota.
          </p>
          <button type="button" className="sn-botao sn-botao-primario" onClick={() => void criarNotaSticky()}>
            <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
            <span>Nova nota</span>
          </button>
          <p className="legenda">
            Atalho: <span className="sn-atalho">Ctrl+N</span>
          </p>
        </div>
      </div>
    );
  }

  const semResultado = filtrando && visiveis.length === 0 && arquivadasVisiveis.length === 0;

  return (
    <>
      <div className="sn-barra-estreita">
        <label className="sn-busca">
          <Search className="icone-sm" strokeWidth={1.75} aria-hidden />
          <input
            className="sn-campo"
            type="search"
            placeholder="Buscar notas"
            aria-label="Buscar notas"
            value={ui.busca}
            onChange={(e) => definirBusca(e.target.value)}
          />
        </label>
        <FiltroCor
          contagens={contagens}
          selecionadas={ui.cores}
          aoAlternar={alternarCor}
          aoLimpar={limparFiltroCor}
          classeBotao="sn-btn-icone sn-btn-borda"
          estreito
        />
        <button type="button" className="sn-botao sn-fila" onClick={abrirFilaDeFoco}>
          <Timer className="icone-sm" strokeWidth={1.75} aria-hidden />
          <span>Fila de Foco</span>
          <span className="sn-contagem">{textoPendentes(pendentes)}</span>
        </button>
        <button type="button" className="sn-botao" aria-expanded={ui.arquivadasAbertas} onClick={alternarArquivadas}>
          <Archive className="icone-sm" strokeWidth={1.75} aria-hidden />
          <span>Arquivadas</span>
          <span className="sn-contagem">{arquivadas.length}</span>
        </button>
      </div>

      {erro !== null && (
        <div className="sn-aviso sn-aviso-alerta" role="alert">
          <CircleAlert className="icone-md" strokeWidth={1.75} aria-hidden />
          <div className="sn-aviso-corpo">
            <strong>Não consegui atualizar a lista</strong>
            <span>{erro}</span>
            <div className="sn-aviso-acoes">
              <button type="button" className="sn-botao" onClick={() => void recarregarNotas()}>
                <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
                Tentar de novo
              </button>
            </div>
          </div>
        </div>
      )}

      {semResultado ? (
        <div className="sn-cartao">
          <div className="sn-estado-vazio">
            <FileSearch strokeWidth={1.75} aria-hidden />
            <strong>
              {ui.busca.trim() !== "" ? `Nenhuma nota com "${ui.busca.trim()}"` : "Nenhuma nota nas cores marcadas"}
            </strong>
            <p>
              {ui.busca.trim() !== ""
                ? "A busca olha o título e o texto das notas. Confira a escrita ou mostre todas de novo."
                : "Marque outras cores no filtro ou mostre todas de novo."}
            </p>
            <button
              type="button"
              className="sn-botao"
              onClick={() => {
                definirBusca("");
                limparFiltroCor();
              }}
            >
              <X className="icone-sm" strokeWidth={1.75} aria-hidden />
              <span>{ui.busca.trim() !== "" ? "Limpar busca" : "Limpar filtro"}</span>
            </button>
          </div>
        </div>
      ) : (
        <>
          {visiveis.length > 0 && (
            <section className="sn-mural" aria-label="Notas">
              {visiveis.map((nota, i) => (
                <CartaoNota
                  key={nota.id}
                  nota={nota}
                  indice={i}
                  janela={janelaDaNota(janelas, nota.id)}
                  agoraMs={agoraMs}
                />
              ))}
            </section>
          )}
          {ui.arquivadasAbertas && arquivadasVisiveis.length > 0 && (
            <section className="sn-mural-arquivadas" aria-label="Notas arquivadas">
              <h2 className="sn-secao-titulo">Arquivadas ({arquivadasVisiveis.length})</h2>
              <div className="sn-mural">
                {arquivadasVisiveis.map((nota, i) => (
                  <CartaoNota
                    key={nota.id}
                    nota={nota}
                    indice={i}
                    janela={janelaDaNota(janelas, nota.id)}
                    agoraMs={agoraMs}
                  />
                ))}
              </div>
            </section>
          )}
        </>
      )}
    </>
  );
}
