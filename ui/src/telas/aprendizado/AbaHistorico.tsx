import { useCallback, useEffect, useMemo, useState } from "react";
import { BookOpen, Brain, CircleDot, History, Undo2 } from "lucide-react";
import {
  aprendizadoDesfazer,
  aprendizadoDesfazerRodada,
  aprendizadoDetalheMutacao,
  aprendizadoHistorico,
  mensagemDeErro,
  type DetalheMutacao,
  type EntradaMutacao,
} from "../../api";
import { ModalConfirmacao } from "../comum/Modal";
import { avisar } from "../comum/avisos";
import {
  ehAlvoSkill,
  FILTRO_INICIAL,
  filtrarMutacoes,
  formatarMomento,
  idsDesfeitos,
  montarJornada,
  origensDistintas,
  rotuloOrigem,
  type FiltroMutacoes,
  type MarcoJornada,
} from "./logicaAprendizado";

const ICONE = { className: "icone-sm", strokeWidth: 1.75, "aria-hidden": true } as const;

type Pedido = { tipo: "entrada"; entrada: EntradaMutacao } | { tipo: "rodada"; rodada: string; total: number };
type Retorno = { tipo: "sucesso" | "erro"; texto: string } | null;

function IconeMarco({ tipo }: { tipo: MarcoJornada["tipo"] }) {
  if (tipo === "skill") return <BookOpen {...ICONE} />;
  if (tipo === "memoria") return <Brain {...ICONE} />;
  return <CircleDot {...ICONE} />;
}

/** Linha do tempo dos aprendizados (memórias e skills), agrupada por dia. */
function Jornada({ lista, aoEscolher }: { lista: readonly EntradaMutacao[]; aoEscolher: (id: string) => void }) {
  const dias = useMemo(() => montarJornada(lista, 60), [lista]);
  if (dias.length === 0) {
    return <p className="apr-vazio">Nenhum aprendizado registrado ainda.</p>;
  }
  return (
    <ol className="apr-jornada" aria-label="Linha do tempo dos aprendizados">
      {dias.map((dia) => (
        <li key={dia.dia} className="apr-jornada-dia">
          <h4 className="apr-jornada-data">{new Date(`${dia.dia}T12:00:00`).toLocaleDateString("pt-BR", { dateStyle: "medium" })}</h4>
          <ul className="apr-jornada-marcos">
            {dia.marcos.map((m) => (
              <li key={m.id} className={m.desfeito ? "apr-marco apr-marco-desfeito" : "apr-marco"}>
                <span className={`apr-marco-icone apr-marco-${m.tipo}`}>
                  <IconeMarco tipo={m.tipo} />
                </span>
                <button type="button" className="botao-link apr-marco-titulo" onClick={() => aoEscolher(m.id)}>
                  {m.titulo}
                </button>
                <span className="apr-entrada-meta">
                  {rotuloOrigem(m.origem)}
                  {m.desfeito ? " · desfeito" : ""}
                </span>
              </li>
            ))}
          </ul>
        </li>
      ))}
    </ol>
  );
}

/** Antes e depois de uma entrada, lado a lado. */
function AntesDepois({ detalhe }: { detalhe: DetalheMutacao }) {
  if (detalhe.binario) return <p className="apr-info">Conteúdo binário: não é mostrado.</p>;
  return (
    <div className="apr-diff" aria-label="Antes e depois">
      <figure className="apr-diff-lado">
        <figcaption>Antes</figcaption>
        <pre className="apr-diff-texto apr-diff-antes">{detalhe.antes ?? "(não existia)"}</pre>
      </figure>
      <figure className="apr-diff-lado">
        <figcaption>Depois</figcaption>
        <pre className="apr-diff-texto apr-diff-depois">{detalhe.depois ?? "(removido)"}</pre>
      </figure>
      {detalhe.cortado ? <p className="apr-entrada-meta">Texto longo: só o começo é mostrado.</p> : null}
    </div>
  );
}

/** Aba Histórico & Rollback: jornada, Registro de mutações com filtro, antes/depois e Desfazer. */
export function AbaHistorico() {
  const [lista, setLista] = useState<EntradaMutacao[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [filtro, setFiltro] = useState<FiltroMutacoes>(FILTRO_INICIAL);
  const [escolhida, setEscolhida] = useState<string | null>(null);
  const [detalhe, setDetalhe] = useState<DetalheMutacao | null>(null);
  const [pedido, setPedido] = useState<Pedido | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const [retorno, setRetorno] = useState<Retorno>(null);

  const carregar = useCallback(async () => {
    try {
      setLista(await aprendizadoHistorico());
      setErro(null);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }, []);

  useEffect(() => {
    void carregar();
  }, [carregar]);

  useEffect(() => {
    if (escolhida === null) {
      setDetalhe(null);
      return;
    }
    let vivo = true;
    aprendizadoDetalheMutacao(escolhida)
      .then((d) => {
        if (vivo) setDetalhe(d);
      })
      .catch((e: unknown) => {
        if (vivo) setRetorno({ tipo: "erro", texto: mensagemDeErro(e) });
      });
    return () => {
      vivo = false;
    };
  }, [escolhida]);

  const desfeitos = useMemo(() => idsDesfeitos(lista ?? []), [lista]);
  const filtradas = useMemo(() => filtrarMutacoes(lista ?? [], filtro), [lista, filtro]);
  const origens = useMemo(() => origensDistintas(lista ?? []), [lista]);

  async function confirmarDesfazer(p: Pedido) {
    setPedido(null);
    setOcupado(true);
    try {
      if (p.tipo === "entrada") {
        const r = await aprendizadoDesfazer(p.entrada.id);
        const texto =
          r.conflitos.length > 0
            ? `Desfeito com ressalvas: ${r.conflitos.join("; ")}`
            : `Desfeito: ${p.entrada.resumo}`;
        setRetorno({ tipo: "sucesso", texto });
        avisar(texto, { tipo: "sucesso" });
      } else {
        const r = await aprendizadoDesfazerRodada(p.rodada);
        const texto = `Rodada desfeita: ${r.length} mutação(ões) revertida(s).`;
        setRetorno({ tipo: "sucesso", texto });
        avisar(texto, { tipo: "sucesso" });
      }
      await carregar();
      setEscolhida(null);
    } catch (e) {
      const texto = mensagemDeErro(e);
      setRetorno({ tipo: "erro", texto });
      avisar(texto, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  if (erro) return <p className="erro" role="alert">{erro}</p>;
  if (lista === null) return <p className="apr-carregando">Carregando o Registro de mutações…</p>;
  const entradaEscolhida = lista.find((e) => e.id === escolhida) ?? null;
  const daRodada = entradaEscolhida?.rodada
    ? lista.filter((e) => e.rodada === entradaEscolhida.rodada && e.acao !== "rollback" && !desfeitos.has(e.id)).length
    : 0;
  return (
    <div className="apr-historico">
      <section className="cartao apr-secao" aria-labelledby="apr-jornada-titulo">
        <h3 id="apr-jornada-titulo" className="apr-secao-titulo">
          <History {...ICONE} /> Jornada dos aprendizados
        </h3>
        <Jornada lista={lista} aoEscolher={setEscolhida} />
      </section>

      <section className="cartao apr-secao" aria-labelledby="apr-registro-titulo">
        <h3 id="apr-registro-titulo" className="apr-secao-titulo">Registro de mutações</h3>
        <div className="apr-filtros filtros" role="search">
          <label className="grupo-campo">
            <span className="rotulo">Tipo</span>
            <select
              className="campo"
              value={filtro.tipo}
              onChange={(e) => setFiltro({ ...filtro, tipo: e.target.value as FiltroMutacoes["tipo"] })}
            >
              <option value="todos">Todos</option>
              <option value="memoria">Memória curada</option>
              <option value="skill">Skills aprendidas</option>
            </select>
          </label>
          <label className="grupo-campo">
            <span className="rotulo">Origem</span>
            <select className="campo" value={filtro.origem} onChange={(e) => setFiltro({ ...filtro, origem: e.target.value })}>
              <option value="">Todas</option>
              {origens.map((o) => (
                <option key={o} value={o}>
                  {rotuloOrigem(o)}
                </option>
              ))}
            </select>
          </label>
          <label className="grupo-campo apr-filtro-texto">
            <span className="rotulo">Buscar</span>
            <input
              className="campo"
              type="search"
              value={filtro.texto}
              placeholder="Resumo ou arquivo"
              onChange={(e) => setFiltro({ ...filtro, texto: e.target.value })}
            />
          </label>
          <label className="apr-filtro-opcao">
            <input
              type="checkbox"
              checked={filtro.ocultarDesfazer}
              onChange={(e) => setFiltro({ ...filtro, ocultarDesfazer: e.target.checked })}
            />
            Ocultar os desfazer
          </label>
        </div>
        {retorno ? (
          <p className={retorno.tipo === "erro" ? "erro" : "texto-sucesso"} role="status">
            {retorno.texto}
          </p>
        ) : null}
        {filtradas.length === 0 ? (
          <p className="apr-vazio">{lista.length === 0 ? "O Registro de mutações está vazio." : "Nenhuma mutação com esse filtro."}</p>
        ) : (
          <ul className="apr-mutacoes">
            {filtradas.map((e) => {
              const desfeita = desfeitos.has(e.id);
              const ehRollback = e.acao === "rollback";
              return (
                <li key={e.id} className={escolhida === e.id ? "apr-mutacao apr-mutacao-escolhida" : "apr-mutacao"}>
                  <button
                    type="button"
                    className="apr-mutacao-resumo"
                    aria-expanded={escolhida === e.id}
                    onClick={() => setEscolhida(escolhida === e.id ? null : e.id)}
                  >
                    <span className="apr-mutacao-linha">
                      <span className="selo-situacao">{ehAlvoSkill(e.tipo_alvo) ? "skill" : "memória"}</span>
                      <span className="selo-situacao">{e.acao}</span>
                      <span className="apr-mutacao-texto">{e.resumo}</span>
                    </span>
                    <span className="apr-entrada-meta">
                      {formatarMomento(e.momento)} · {rotuloOrigem(e.origem)}
                      {desfeita ? " · desfeita" : ""}
                    </span>
                  </button>
                  {!ehRollback && !desfeita ? (
                    <button
                      type="button"
                      className="botao"
                      disabled={ocupado}
                      aria-label={`Desfazer: ${e.resumo}`}
                      onClick={() => setPedido({ tipo: "entrada", entrada: e })}
                    >
                      <Undo2 {...ICONE} /> Desfazer
                    </button>
                  ) : null}
                </li>
              );
            })}
          </ul>
        )}
        {entradaEscolhida && detalhe && detalhe.entrada.id === entradaEscolhida.id ? (
          <div className="apr-detalhe">
            <p className="apr-entrada-meta mono">{entradaEscolhida.alvo}</p>
            <AntesDepois detalhe={detalhe} />
            {entradaEscolhida.rodada && daRodada > 1 ? (
              <div className="linha-botoes">
                <button
                  type="button"
                  className="botao"
                  disabled={ocupado}
                  onClick={() => setPedido({ tipo: "rodada", rodada: entradaEscolhida.rodada as string, total: daRodada })}
                >
                  <Undo2 {...ICONE} /> Desfazer a rodada inteira ({daRodada})
                </button>
              </div>
            ) : null}
          </div>
        ) : null}
      </section>

      {pedido ? (
        <ModalConfirmacao
          titulo={pedido.tipo === "entrada" ? "Desfazer esta mutação?" : "Desfazer a rodada inteira?"}
          texto={
            pedido.tipo === "entrada"
              ? `"${pedido.entrada.resumo}" volta ao estado anterior. O desfazer também fica no Registro de mutações.`
              : `${pedido.total} mutação(ões) desta rodada voltam ao estado anterior, da mais nova para a mais antiga.`
          }
          rotuloConfirmar="Desfazer"
          aoCancelar={() => setPedido(null)}
          aoConfirmar={() => void confirmarDesfazer(pedido)}
        />
      ) : null}
    </div>
  );
}
