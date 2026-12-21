import { useCallback, useEffect, useState } from "react";
import { ArrowDown, ArrowUp, Inbox, ListOrdered, Play, Plus, Save, Stethoscope, Trash2, Workflow } from "lucide-react";
import {
  aprendizadoConfigRevisor,
  aprendizadoContasDisponiveis,
  aprendizadoDefinirConfigRevisor,
  aprendizadoEstadoRevisor,
  aprendizadoRevisarAgora,
  aprendizadoTestarConta,
  mensagemDeErro,
  type ConfigRevisor,
  type ContaCli,
  type ContasDisponiveis,
  type EstadoRevisor,
  type TesteConta,
} from "../../api";
import { avisar } from "../comum/avisos";
import { formatarMomento, moverConta, novaConta, resumoItemFila, rotuloResultadoConta } from "./logicaAprendizado";

const ICONE = { className: "icone-sm", strokeWidth: 1.75, "aria-hidden": true } as const;

type Retorno = { tipo: "sucesso" | "erro"; texto: string } | null;

/** Campo numérico de um limiar do Revisor. */
function CampoNumero({
  rotulo,
  valor,
  minimo,
  aoMudar,
  dica,
}: {
  rotulo: string;
  valor: number;
  minimo: number;
  aoMudar: (n: number) => void;
  dica?: string;
}) {
  return (
    <label className="grupo-campo">
      <span className="rotulo">{rotulo}</span>
      <input
        className="campo"
        type="number"
        min={minimo}
        value={valor}
        onChange={(e) => {
          const n = Number(e.target.value);
          if (Number.isFinite(n)) aoMudar(Math.max(minimo, Math.round(n)));
        }}
      />
      {dica ? <span className="apr-entrada-meta">{dica}</span> : null}
    </label>
  );
}

/** Aba Worker & Contas: limiares do Revisor, fila de contas, spool e Revisar agora. */
export function AbaWorker() {
  const [config, setConfig] = useState<ConfigRevisor | null>(null);
  const [contas, setContas] = useState<ContaCli[]>([]);
  const [estado, setEstado] = useState<EstadoRevisor | null>(null);
  const [disponiveis, setDisponiveis] = useState<ContasDisponiveis | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const [alterado, setAlterado] = useState(false);
  const [retorno, setRetorno] = useState<Retorno>(null);
  const [testes, setTestes] = useState<Record<string, TesteConta | "testando">>({});

  const carregar = useCallback(async () => {
    try {
      const [c, e, d] = await Promise.all([aprendizadoConfigRevisor(), aprendizadoEstadoRevisor(), aprendizadoContasDisponiveis()]);
      setConfig(c);
      setContas(c.contas.length > 0 ? c.contas : e.contas);
      setEstado(e);
      setDisponiveis(d);
      setAlterado(false);
      setErro(null);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }, []);

  useEffect(() => {
    void carregar();
  }, [carregar]);

  function mudarConfig(parcial: Partial<ConfigRevisor>) {
    setConfig((atual) => (atual ? { ...atual, ...parcial } : atual));
    setAlterado(true);
  }

  function mudarContas(novas: ContaCli[]) {
    setContas(novas);
    setAlterado(true);
  }

  function mudarConta(indice: number, parcial: Partial<ContaCli>) {
    mudarContas(contas.map((c, i) => (i === indice ? { ...c, ...parcial } : c)));
  }

  async function salvar() {
    if (!config) return;
    setOcupado(true);
    try {
      const gravada = await aprendizadoDefinirConfigRevisor({ ...config, contas });
      setConfig(gravada);
      setContas(gravada.contas.length > 0 ? gravada.contas : contas);
      setAlterado(false);
      setRetorno({ tipo: "sucesso", texto: "Configuração do Revisor gravada." });
      avisar("Configuração do Revisor gravada.", { tipo: "sucesso" });
      setEstado(await aprendizadoEstadoRevisor());
    } catch (e) {
      const texto = mensagemDeErro(e);
      setRetorno({ tipo: "erro", texto });
      avisar(texto, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  async function testar(conta: ContaCli) {
    setTestes((t) => ({ ...t, [conta.id]: "testando" }));
    try {
      const r = await aprendizadoTestarConta(conta);
      setTestes((t) => ({ ...t, [conta.id]: r }));
    } catch (e) {
      setTestes((t) => ({
        ...t,
        [conta.id]: { conta: conta.id, ok: false, resultado: "erro", detalhe: mensagemDeErro(e), duracao_ms: 0 },
      }));
    }
  }

  async function revisarAgora() {
    setOcupado(true);
    try {
      const r = await aprendizadoRevisarAgora();
      const texto =
        r.rodadas.length > 0
          ? `Revisão feita: ${r.rodadas.length} rodada(s), ${r.rodadas.reduce((s, x) => s + x.aplicadas.length, 0)} mudança(s) aplicada(s).`
          : "Nada a revisar agora: nenhuma sessão na fila.";
      setRetorno({ tipo: "sucesso", texto });
      avisar(texto, { tipo: "sucesso" });
      setEstado(await aprendizadoEstadoRevisor());
    } catch (e) {
      const texto = mensagemDeErro(e);
      setRetorno({ tipo: "erro", texto });
      avisar(texto, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  if (erro) return <p className="erro" role="alert">{erro}</p>;
  if (!config || !estado || !disponiveis) return <p className="apr-carregando">Carregando o Revisor em segundo plano…</p>;
  const pausado = estado.pausado_ate && new Date(estado.pausado_ate).getTime() > Date.now() ? estado.pausado_ate : null;
  return (
    <div className="apr-worker">
      <section className="cartao apr-secao" aria-labelledby="apr-revisor-titulo">
        <h3 id="apr-revisor-titulo" className="apr-secao-titulo">
          <Workflow {...ICONE} /> Revisor em segundo plano
        </h3>
        <div className="apr-ssot-item">
          <span>
            {config.ligado ? "Ligado" : "Desligado"}
            {estado.rodando ? " · revisando agora" : ""}
          </span>
          <button
            type="button"
            className={config.ligado ? "botao" : "botao botao-primario"}
            role="switch"
            aria-checked={config.ligado}
            disabled={ocupado}
            onClick={() => mudarConfig({ ligado: !config.ligado })}
          >
            {config.ligado ? "Desligar" : "Ligar"}
          </button>
        </div>
        <div className="apr-limiares">
          <CampoNumero rotulo="Turnos para revisar" valor={config.limiar_turnos} minimo={1} aoMudar={(n) => mudarConfig({ limiar_turnos: n })} />
          <CampoNumero
            rotulo="Ferramentas para revisar"
            valor={config.limiar_ferramentas}
            minimo={1}
            aoMudar={(n) => mudarConfig({ limiar_ferramentas: n })}
          />
          <CampoNumero
            rotulo="Janela de ociosidade (min)"
            valor={Math.round(config.janela_ociosidade_seg / 60)}
            minimo={1}
            aoMudar={(n) => mudarConfig({ janela_ociosidade_seg: n * 60 })}
            dica="Espera a sessão parar antes de revisar."
          />
          <CampoNumero
            rotulo="Teto de espera (min)"
            valor={Math.round(config.teto_espera_seg / 60)}
            minimo={1}
            aoMudar={(n) => mudarConfig({ teto_espera_seg: n * 60 })}
          />
          <CampoNumero
            rotulo="Turnos mínimos no fim da sessão"
            valor={config.minimo_turnos_fim_sessao}
            minimo={1}
            aoMudar={(n) => mudarConfig({ minimo_turnos_fim_sessao: n })}
          />
        </div>
      </section>

      <section className="cartao apr-secao" aria-labelledby="apr-contas-titulo">
        <h3 id="apr-contas-titulo" className="apr-secao-titulo">
          <ListOrdered {...ICONE} /> Fila de contas
        </h3>
        <p className="apr-secao-meta">
          A primeira conta ativa é usada; se falhar, a próxima assume. Só apelidos aparecem aqui: os tokens ficam no cofre de segredos.
          {disponiveis.cofre_travado ? " O cofre de segredos está travado." : ""}
        </p>
        <ol className="apr-contas" aria-label="Fila de prioridade das contas">
          {contas.map((c, i) => {
            const teste = testes[c.id];
            return (
              <li key={c.id} className={c.ativa ? "apr-conta" : "apr-conta apr-conta-inativa"} data-conta={c.id}>
                <span className="apr-conta-posicao">{i + 1}</span>
                <div className="apr-conta-corpo">
                  <div className="apr-conta-linha">
                    <input
                      className="campo"
                      type="text"
                      value={c.rotulo}
                      aria-label={`Nome da conta ${i + 1}`}
                      onChange={(e) => mudarConta(i, { rotulo: e.target.value })}
                    />
                    <span className="selo-situacao">{c.cli === "claude" ? "Claude Code" : "Antigravity"}</span>
                    {c.cli === "claude" ? (
                      <select
                        className="campo"
                        value={c.apelido ?? ""}
                        aria-label={`Apelido do token da conta ${c.rotulo}`}
                        onChange={(e) => mudarConta(i, { apelido: e.target.value || null })}
                      >
                        <option value="">Conta ativa do Claude Code</option>
                        {disponiveis.tokens_claude.map((t) => (
                          <option key={t} value={t}>
                            {t}
                          </option>
                        ))}
                      </select>
                    ) : (
                      <span className="apr-entrada-meta">Conta ativa do Antigravity</span>
                    )}
                    <label className="apr-filtro-opcao">
                      <input type="checkbox" checked={c.ativa} onChange={(e) => mudarConta(i, { ativa: e.target.checked })} />
                      Ativa
                    </label>
                  </div>
                  {teste ? (
                    <p className={teste !== "testando" && !teste.ok ? "erro" : "apr-entrada-meta"} role="status">
                      {teste === "testando"
                        ? "Testando…"
                        : `${rotuloResultadoConta(teste.resultado)}${teste.duracao_ms ? ` em ${(teste.duracao_ms / 1000).toFixed(1)} s` : ""}${teste.detalhe ? `: ${teste.detalhe}` : ""}`}
                    </p>
                  ) : null}
                </div>
                <div className="apr-skill-acoes">
                  <button
                    type="button"
                    className="botao-icone"
                    disabled={i === 0}
                    aria-label={`Subir ${c.rotulo}`}
                    onClick={() => mudarContas(moverConta(contas, i, -1))}
                  >
                    <ArrowUp {...ICONE} />
                  </button>
                  <button
                    type="button"
                    className="botao-icone"
                    disabled={i === contas.length - 1}
                    aria-label={`Descer ${c.rotulo}`}
                    onClick={() => mudarContas(moverConta(contas, i, 1))}
                  >
                    <ArrowDown {...ICONE} />
                  </button>
                  <button
                    type="button"
                    className="botao"
                    disabled={teste === "testando"}
                    aria-label={`Testar ${c.rotulo}`}
                    onClick={() => void testar(c)}
                  >
                    <Stethoscope {...ICONE} /> Testar
                  </button>
                  <button
                    type="button"
                    className="botao-icone"
                    disabled={contas.length <= 1}
                    aria-label={`Remover ${c.rotulo}`}
                    onClick={() => mudarContas(contas.filter((_, j) => j !== i))}
                  >
                    <Trash2 {...ICONE} />
                  </button>
                </div>
              </li>
            );
          })}
        </ol>
        <div className="linha-botoes">
          <button type="button" className="botao" onClick={() => mudarContas([...contas, novaConta("claude", contas)])}>
            <Plus {...ICONE} /> Conta do Claude Code
          </button>
          <button
            type="button"
            className="botao"
            disabled={contas.some((c) => c.cli === "antigravity")}
            title="O Antigravity só usa a conta ativa"
            onClick={() => mudarContas([...contas, novaConta("antigravity", contas)])}
          >
            <Plus {...ICONE} /> Conta do Antigravity
          </button>
          <button type="button" className="botao botao-primario" disabled={ocupado || !alterado} onClick={() => void salvar()}>
            <Save {...ICONE} /> Salvar
          </button>
        </div>
        {retorno ? (
          <p className={retorno.tipo === "erro" ? "erro" : "texto-sucesso"} role="status">
            {retorno.texto}
          </p>
        ) : null}
      </section>

      <section className="cartao apr-secao" aria-labelledby="apr-spool-titulo">
        <h3 id="apr-spool-titulo" className="apr-secao-titulo">
          <Inbox {...ICONE} /> Spool e fila de revisão
        </h3>
        {pausado ? (
          <p className="erro" role="status">
            Pausado até {formatarMomento(pausado)}: todas as contas falharam na última tentativa.
          </p>
        ) : null}
        <p className="apr-secao-meta">
          {estado.fila.length} sessão(ões) esperando · {estado.pendentes.length} remoção(ões) aguardando em Aprovações
          {estado.ultima_rodada ? ` · última rodada em ${formatarMomento(estado.ultima_rodada.momento)}` : ""}
        </p>
        {estado.fila.length === 0 ? (
          <p className="apr-vazio">Nenhuma sessão no spool.</p>
        ) : (
          <ul className="apr-curador-lista" aria-label="Sessões no spool">
            {estado.fila.map((item) => (
              <li key={`${item.agente}|${item.sessao}`} className="apr-curador-item">
                <span className="selo-situacao">{item.agente}</span> <span className="mono">{item.sessao}</span>
                <span className="apr-entrada-meta">
                  {" "}
                  · {resumoItemFila(item)} · última atividade {formatarMomento(item.ultimo_em)}
                </span>
              </li>
            ))}
          </ul>
        )}
        <div className="linha-botoes">
          <button type="button" className="botao botao-primario" disabled={ocupado || estado.rodando} onClick={() => void revisarAgora()}>
            <Play {...ICONE} /> Revisar agora
          </button>
        </div>
      </section>
    </div>
  );
}
