// Painel de filtros do grafo, sobreposto ao canto superior direito da área do
// desenho: filtros, grupos de cor, opções da tela e forças da simulação.
import { useId, useState } from "react";
import { Play, Plus, RotateCcw, SlidersHorizontal, X } from "lucide-react";
import {
  CORES_GRUPO,
  MAXIMO_GRUPOS,
  PADROES_FORCAS,
  padraoForcasAtivo,
  valoresDoPadraoForcas,
  type CorGrupo,
  type GrupoGrafo,
  type OpcoesGrafoSalvas,
} from "./grafo";

/** Chave do localStorage com o estado aberto ou fechado do painel. */
const CHAVE_PAINEL = "aie2.grafo.painel";

/** Rótulos das cores dos grupos, para os leitores de tela. */
const NOMES_CORES: Record<CorGrupo, string> = {
  "--accent": "destaque",
  "--info": "azul",
  "--success": "verde",
  "--warning": "amarelo",
  "--danger": "vermelho",
};

/** Lê se o painel estava aberto; sem registro, começa aberto. */
function lerAberto(): boolean {
  try {
    return localStorage.getItem(CHAVE_PAINEL) !== "0";
  } catch {
    return true;
  }
}

/** Interruptor com rótulo (role="switch"). */
function Interruptor({
  rotulo,
  marcado,
  aoMudar,
}: {
  rotulo: string;
  marcado: boolean;
  aoMudar: (marcado: boolean) => void;
}) {
  const id = useId();
  return (
    <div className="grafo-linha">
      <span id={id}>{rotulo}</span>
      <button
        type="button"
        role="switch"
        aria-checked={marcado}
        aria-labelledby={id}
        className="grafo-interruptor"
        onClick={() => aoMudar(!marcado)}
      />
    </div>
  );
}

/** Controle deslizante com rótulo e valor à direita. */
function Controle({
  rotulo,
  valor,
  minimo,
  maximo,
  passo,
  formato,
  aoMudar,
}: {
  rotulo: string;
  valor: number;
  minimo: number;
  maximo: number;
  passo: number;
  formato?: (valor: number) => string;
  aoMudar: (valor: number) => void;
}) {
  return (
    <label className="grafo-controle">
      <span className="grafo-controle-topo">
        <span>{rotulo}</span>
        <output>{formato === undefined ? valor : formato(valor)}</output>
      </span>
      <input
        type="range"
        aria-label={rotulo}
        min={minimo}
        max={maximo}
        step={passo}
        value={valor}
        onChange={(e) => aoMudar(Number(e.target.value))}
      />
    </label>
  );
}

const doisDecimais = (valor: number) => valor.toFixed(2);

/** Painel de filtros, grupos, tela e forças do grafo. */
export function PainelFiltrosGrafo({
  opcoes,
  aoMudar,
  aoRestaurar,
  aoAnimar,
  ultimaNota,
  nomeDaUltimaNota,
}: {
  opcoes: OpcoesGrafoSalvas;
  aoMudar: (parcial: Partial<OpcoesGrafoSalvas>) => void;
  aoRestaurar: () => void;
  aoAnimar: () => void;
  /** Nota aberta mais recentemente; sem ela não há grafo local. */
  ultimaNota: string | null;
  nomeDaUltimaNota: string | null;
}) {
  const [aberto, setAberto] = useState(lerAberto);
  const idCorpo = useId();

  function alternar() {
    const novo = !aberto;
    setAberto(novo);
    try {
      localStorage.setItem(CHAVE_PAINEL, novo ? "1" : "0");
    } catch {
      // Sem armazenamento: segue só em memória.
    }
  }

  function mudarGrupo(indice: number, parcial: Partial<GrupoGrafo>) {
    aoMudar({ grupos: opcoes.grupos.map((g, i) => (i === indice ? { ...g, ...parcial } : g)) });
  }

  function criarGrupo() {
    if (opcoes.grupos.length >= MAXIMO_GRUPOS) return;
    const cor = CORES_GRUPO[opcoes.grupos.length % CORES_GRUPO.length] ?? CORES_GRUPO[0];
    aoMudar({ grupos: [...opcoes.grupos, { consulta: "", cor }] });
  }

  return (
    <div className="grafo-painel">
      <button
        type="button"
        className="grafo-painel-alternar"
        aria-expanded={aberto}
        aria-controls={idCorpo}
        aria-label={aberto ? "Recolher os filtros do grafo" : "Abrir os filtros do grafo"}
        title={aberto ? "Recolher os filtros" : "Filtros do grafo"}
        onClick={alternar}
      >
        <SlidersHorizontal aria-hidden />
      </button>
      {aberto && (
        <div id={idCorpo} className="grafo-painel-corpo" role="region" aria-label="Filtros do grafo">
          <section className="grafo-secao" aria-label="Filtros">
            <h3>Filtros</h3>
            <input
              type="text"
              className="campo grafo-filtro"
              aria-label="Procurar arquivos"
              placeholder="Procurar arquivos..."
              value={opcoes.busca}
              onChange={(e) => aoMudar({ busca: e.target.value })}
            />
            <Interruptor rotulo="Tags" marcado={opcoes.tags} aoMudar={(tags) => aoMudar({ tags })} />
            <Interruptor rotulo="Anexos" marcado={opcoes.anexos} aoMudar={(anexos) => aoMudar({ anexos })} />
            <Interruptor
              rotulo="Apenas arquivos existentes"
              marcado={opcoes.apenasExistentes}
              aoMudar={(apenasExistentes) => aoMudar({ apenasExistentes })}
            />
            <Interruptor rotulo="Órfãos" marcado={opcoes.orfas} aoMudar={(orfas) => aoMudar({ orfas })} />
            {ultimaNota !== null && (
              <>
                <Interruptor
                  rotulo={`Grafo local em torno de ${nomeDaUltimaNota ?? ultimaNota}`}
                  marcado={opcoes.local}
                  aoMudar={(local) => aoMudar({ local })}
                />
                {opcoes.local && (
                  <Controle
                    rotulo="Profundidade do grafo local"
                    valor={opcoes.profundidade}
                    minimo={1}
                    maximo={5}
                    passo={1}
                    aoMudar={(profundidade) => aoMudar({ profundidade })}
                  />
                )}
              </>
            )}
          </section>

          <section className="grafo-secao" aria-label="Grupos">
            <h3>Grupos</h3>
            {opcoes.grupos.map((grupo, indice) => (
              <div className="grafo-grupo" key={indice}>
                <div className="grafo-grupo-topo">
                  <input
                    type="text"
                    className="campo grafo-filtro"
                    aria-label={`Consulta do grupo ${indice + 1}`}
                    placeholder="Parte do caminho"
                    value={grupo.consulta}
                    onChange={(e) => mudarGrupo(indice, { consulta: e.target.value })}
                  />
                  <button
                    type="button"
                    className="arvore-botao"
                    aria-label={`Remover o grupo ${indice + 1}`}
                    title="Remover o grupo"
                    onClick={() => aoMudar({ grupos: opcoes.grupos.filter((_, i) => i !== indice) })}
                  >
                    <X aria-hidden />
                  </button>
                </div>
                <div className="grafo-amostras" role="radiogroup" aria-label={`Cor do grupo ${indice + 1}`}>
                  {CORES_GRUPO.map((cor) => (
                    <button
                      key={cor}
                      type="button"
                      role="radio"
                      aria-checked={grupo.cor === cor}
                      aria-label={NOMES_CORES[cor]}
                      title={NOMES_CORES[cor]}
                      className="grafo-amostra"
                      style={{ background: `var(${cor})` }}
                      onClick={() => mudarGrupo(indice, { cor })}
                    />
                  ))}
                </div>
              </div>
            ))}
            <button
              type="button"
              className="botao grafo-botao"
              disabled={opcoes.grupos.length >= MAXIMO_GRUPOS}
              onClick={criarGrupo}
            >
              <Plus aria-hidden />
              <span>Criar novo grupo</span>
            </button>
          </section>

          <section className="grafo-secao" aria-label="Tela">
            <h3>Tela</h3>
            <Interruptor rotulo="Setas" marcado={opcoes.setas} aoMudar={(setas) => aoMudar({ setas })} />
            <Controle
              rotulo="Limite para a visibilidade textual"
              valor={opcoes.limiteTexto}
              minimo={0}
              maximo={1}
              passo={0.05}
              formato={doisDecimais}
              aoMudar={(limiteTexto) => aoMudar({ limiteTexto })}
            />
            <Controle
              rotulo="Tamanho dos nós"
              valor={opcoes.tamanhoNos}
              minimo={0.5}
              maximo={3}
              passo={0.1}
              formato={doisDecimais}
              aoMudar={(tamanhoNos) => aoMudar({ tamanhoNos })}
            />
            <Controle
              rotulo="Grossura dos links"
              valor={opcoes.grossuraLinks}
              minimo={0.5}
              maximo={4}
              passo={0.1}
              formato={doisDecimais}
              aoMudar={(grossuraLinks) => aoMudar({ grossuraLinks })}
            />
            <button type="button" className="botao grafo-botao" onClick={aoAnimar}>
              <Play aria-hidden />
              <span>Animar</span>
            </button>
          </section>

          <section className="grafo-secao" aria-label="Forças">
            <h3>Forças</h3>
            <div className="grafo-presets" role="group" aria-label="Padrões de forças">
              {PADROES_FORCAS.map((padrao) => {
                const ativo = padraoForcasAtivo(opcoes) === padrao.id;
                return (
                  <button
                    key={padrao.id}
                    type="button"
                    className={ativo ? "botao grafo-preset grafo-preset-ativo" : "botao grafo-preset"}
                    aria-pressed={ativo}
                    title={padrao.descricao}
                    onClick={() => aoMudar(valoresDoPadraoForcas(padrao.id))}
                  >
                    {padrao.rotulo}
                  </button>
                );
              })}
            </div>
            <Controle
              rotulo="Força centrípeta"
              valor={opcoes.forcaCentro}
              minimo={0}
              maximo={1}
              passo={0.05}
              formato={doisDecimais}
              aoMudar={(forcaCentro) => aoMudar({ forcaCentro })}
            />
            <Controle
              rotulo="Força de repulsão"
              valor={opcoes.forcaRepulsao}
              minimo={0}
              maximo={200}
              passo={1}
              aoMudar={(forcaRepulsao) => aoMudar({ forcaRepulsao })}
            />
            <Controle
              rotulo="Força dos links"
              valor={opcoes.forcaLinks}
              minimo={0}
              maximo={2}
              passo={0.05}
              formato={doisDecimais}
              aoMudar={(forcaLinks) => aoMudar({ forcaLinks })}
            />
            <Controle
              rotulo="Distância dos links"
              valor={opcoes.distanciaLinks}
              minimo={10}
              maximo={200}
              passo={1}
              aoMudar={(distanciaLinks) => aoMudar({ distanciaLinks })}
            />
          </section>

          <button type="button" className="botao grafo-botao" onClick={aoRestaurar}>
            <RotateCcw aria-hidden />
            <span>Restaurar padrões</span>
          </button>
        </div>
      )}
    </div>
  );
}
