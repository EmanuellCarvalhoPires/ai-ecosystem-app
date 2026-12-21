import { useCallback, useEffect, useMemo, useState } from "react";
import { Archive, ArchiveRestore, Combine, Eye, Lock, LockOpen, Pin, PinOff, RefreshCw, Scissors, UserPlus } from "lucide-react";
import {
  aprendizadoAdotarSkill,
  aprendizadoArquivarSkill,
  aprendizadoCuradorAplicar,
  aprendizadoCuradorFase1,
  aprendizadoCuradorPrevia,
  aprendizadoDefinirConfigCurador,
  aprendizadoEstadoCurador,
  aprendizadoEstadoSkills,
  aprendizadoMarcarSkill,
  aprendizadoRestaurarSkill,
  mensagemDeErro,
  type EstadoCurador,
  type PlanoConsolidacao,
  type RelatorioFase1,
  type StatusSkill,
} from "../../api";
import { ModalConfirmacao } from "../comum/Modal";
import { avisar } from "../comum/avisos";
import {
  chaveSkill,
  contarSkills,
  estadoSkill,
  FILTRO_SKILLS_INICIAL,
  filtrarSkills,
  formatarMomento,
  provenienciaSkill,
  rotuloEstado,
  rotuloProveniencia,
  type FiltroSkills,
} from "./logicaAprendizado";

const ICONE = { className: "icone-sm", strokeWidth: 1.75, "aria-hidden": true } as const;

type Retorno = { tipo: "sucesso" | "erro"; texto: string } | null;
type Pedido =
  | { tipo: "arquivar"; skill: StatusSkill }
  | { tipo: "fase1" }
  | { tipo: "consolidar"; plano: PlanoConsolidacao };

/** Repositório de uma linha (só nas skills de Repositório). */
function repoDa(s: StatusSkill): string | undefined {
  return s.scope === "repo" ? s.repo : undefined;
}

/** Ações rápidas de uma linha da tabela. */
function AcoesSkill({
  skill,
  ocupado,
  aoAgir,
}: {
  skill: StatusSkill;
  ocupado: boolean;
  aoAgir: (acao: "fixar" | "travar" | "adotar" | "arquivar" | "restaurar", s: StatusSkill) => void;
}) {
  const t = skill.telemetry;
  if (skill.manual) {
    return (
      <button type="button" className="botao" disabled={ocupado} aria-label={`Adotar ${skill.name}`} onClick={() => aoAgir("adotar", skill)}>
        <UserPlus {...ICONE} /> Adotar
      </button>
    );
  }
  if (skill.archived) {
    return (
      <button type="button" className="botao" disabled={ocupado} aria-label={`Restaurar ${skill.name}`} onClick={() => aoAgir("restaurar", skill)}>
        <ArchiveRestore {...ICONE} /> Restaurar
      </button>
    );
  }
  return (
    <div className="apr-skill-acoes">
      <button
        type="button"
        className="botao-icone"
        disabled={ocupado}
        aria-pressed={t.pinned}
        aria-label={t.pinned ? `Desafixar ${skill.name}` : `Fixar ${skill.name}`}
        title={t.pinned ? "Desafixar" : "Fixar (o Curador não poda)"}
        onClick={() => aoAgir("fixar", skill)}
      >
        {t.pinned ? <PinOff {...ICONE} /> : <Pin {...ICONE} />}
      </button>
      <button
        type="button"
        className="botao-icone"
        disabled={ocupado}
        aria-pressed={t.locked}
        aria-label={t.locked ? `Destravar ${skill.name}` : `Travar ${skill.name}`}
        title={t.locked ? "Destravar" : "Travar (agentes não alteram)"}
        onClick={() => aoAgir("travar", skill)}
      >
        {t.locked ? <LockOpen {...ICONE} /> : <Lock {...ICONE} />}
      </button>
      {!skill.curated ? (
        <button
          type="button"
          className="botao-icone"
          disabled={ocupado}
          aria-label={`Adotar ${skill.name}`}
          title="Adotar para a curadoria"
          onClick={() => aoAgir("adotar", skill)}
        >
          <UserPlus {...ICONE} />
        </button>
      ) : null}
      <button
        type="button"
        className="botao-icone"
        disabled={ocupado || t.locked}
        aria-label={`Arquivar ${skill.name}`}
        title={t.locked ? "Destrave para arquivar" : "Arquivar em .archive/"}
        onClick={() => aoAgir("arquivar", skill)}
      >
        <Archive {...ICONE} />
      </button>
    </div>
  );
}

/** Relatório da Fase 1 (prévia ou rodada aplicada). */
function RelatorioPoda({ rel }: { rel: RelatorioFase1 }) {
  return (
    <div className="apr-relatorio" aria-label={rel.aplicado ? "Rodada da poda" : "Prévia da poda"}>
      <p className="apr-entrada-meta">
        {rel.aplicado ? "Rodada aplicada" : "Prévia (nada mudou)"} em {formatarMomento(rel.momento)} · {rel.analisadas} skill(s) analisada(s)
      </p>
      {rel.transicoes.length === 0 ? (
        <p className="apr-vazio">Nenhuma skill muda de estado.</p>
      ) : (
        <ul className="apr-curador-lista">
          {rel.transicoes.map((t) => (
            <li key={`${t.scope}|${t.repo ?? ""}|${t.skill}`} className="apr-curador-item">
              <span className="mono">{t.skill}</span>: {rotuloEstado(t.de)} para {rotuloEstado(t.para)} ({t.dias_sem_atividade} dia(s) sem atividade)
              {t.erro ? <span className="erro"> · {t.erro}</span> : null}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Prévia (dry-run) da consolidação da Fase 2. */
function PreviaConsolidacao({ plano }: { plano: PlanoConsolidacao }) {
  return (
    <div className="apr-relatorio" aria-label="Prévia da consolidação">
      <p className="apr-entrada-meta">
        Prévia de {formatarMomento(plano.criado_em)} · {plano.candidatas} skill(s) sob a curadoria
        {plano.conta ? ` · conta ${plano.conta}` : ""}
        {plano.aplicado_em ? ` · aplicada em ${formatarMomento(plano.aplicado_em)}` : ""}
      </p>
      {plano.resumo ? <p className="apr-secao-meta">{plano.resumo}</p> : null}
      {plano.grupos.length === 0 ? (
        <p className="apr-vazio">Nenhum grupo para consolidar.</p>
      ) : (
        <ul className="apr-consolidacao-grupos">
          {plano.grupos.map((g) => (
            <li key={g.guarda_chuva} className="apr-consolidacao-grupo">
              <p className="apr-consolidacao-titulo">
                <Combine {...ICONE} /> <span className="mono">{g.guarda_chuva}</span>
                <span className="selo-situacao">{g.existente ? "guarda-chuva existente" : "guarda-chuva nova"}</span>
              </p>
              <p className="apr-secao-meta">{g.descricao}</p>
              <p className="apr-entrada-meta">
                Absorve: {g.absorvidas.map((a) => a.name).join(", ")} · {g.copias.length} arquivo(s) copiado(s) para dentro da guarda-chuva
              </p>
              {g.motivo ? <p className="apr-entrada-meta">{g.motivo}</p> : null}
            </li>
          ))}
        </ul>
      )}
      {plano.recusadas.length > 0 ? (
        <details className="apr-recusadas">
          <summary>{plano.recusadas.length} item(ns) recusado(s) pela validação</summary>
          <ul className="apr-curador-lista">
            {plano.recusadas.map((r, i) => (
              <li key={`${r.item}-${i}`} className="apr-curador-item">
                {r.item}: {r.motivo}
              </li>
            ))}
          </ul>
        </details>
      ) : null}
    </div>
  );
}

/** Aba Skills & Curador: tabela das Skills aprendidas com filtros, ações e o Curador. */
export function AbaSkills() {
  const [repo, setRepo] = useState("");
  const [repoCarregado, setRepoCarregado] = useState<string | undefined>(undefined);
  const [lista, setLista] = useState<StatusSkill[] | null>(null);
  const [curador, setCurador] = useState<EstadoCurador | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [filtro, setFiltro] = useState<FiltroSkills>(FILTRO_SKILLS_INICIAL);
  const [ocupado, setOcupado] = useState(false);
  const [retorno, setRetorno] = useState<Retorno>(null);
  const [pedido, setPedido] = useState<Pedido | null>(null);
  const [poda, setPoda] = useState<RelatorioFase1 | null>(null);
  const [plano, setPlano] = useState<PlanoConsolidacao | null>(null);

  const carregar = useCallback(async (r?: string) => {
    try {
      const [skills, estado] = await Promise.all([aprendizadoEstadoSkills(r, true, true), aprendizadoEstadoCurador()]);
      setLista(skills);
      setCurador(estado);
      setPlano((atual) => atual ?? estado.plano ?? null);
      setErro(null);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }, []);

  useEffect(() => {
    void carregar(undefined);
  }, [carregar]);

  const filtradas = useMemo(() => filtrarSkills(lista ?? [], filtro), [lista, filtro]);
  const contagem = useMemo(() => contarSkills(lista ?? []), [lista]);

  async function executar(acao: () => Promise<string>) {
    setOcupado(true);
    try {
      const texto = await acao();
      setRetorno({ tipo: "sucesso", texto });
      avisar(texto, { tipo: "sucesso" });
      await carregar(repoCarregado);
    } catch (e) {
      const texto = mensagemDeErro(e);
      setRetorno({ tipo: "erro", texto });
      avisar(texto, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  function agir(acao: "fixar" | "travar" | "adotar" | "arquivar" | "restaurar", s: StatusSkill) {
    const r = repoDa(s);
    switch (acao) {
      case "fixar":
        void executar(async () => {
          await aprendizadoMarcarSkill(s.name, { repo: r, fixada: !s.telemetry.pinned });
          return s.telemetry.pinned ? `Skill ${s.name} desafixada.` : `Skill ${s.name} fixada: o Curador não a poda.`;
        });
        return;
      case "travar":
        void executar(async () => {
          await aprendizadoMarcarSkill(s.name, { repo: r, travada: !s.telemetry.locked });
          return s.telemetry.locked ? `Skill ${s.name} destravada.` : `Skill ${s.name} travada: agentes não a alteram.`;
        });
        return;
      case "adotar":
        void executar(async () => {
          await aprendizadoAdotarSkill(s.name, r);
          return `Skill ${s.name} adotada para a curadoria.`;
        });
        return;
      case "restaurar":
        void executar(async () => {
          await aprendizadoRestaurarSkill(s.folder ?? s.name, r);
          return `Skill ${s.name} restaurada.`;
        });
        return;
      case "arquivar":
        setPedido({ tipo: "arquivar", skill: s });
    }
  }

  async function confirmar(p: Pedido) {
    setPedido(null);
    if (p.tipo === "arquivar") {
      await executar(async () => {
        await aprendizadoArquivarSkill(p.skill.name, repoDa(p.skill));
        return `Skill ${p.skill.name} arquivada em .archive/ (recuperável).`;
      });
    } else if (p.tipo === "fase1") {
      await executar(async () => {
        const rel = await aprendizadoCuradorFase1(true, repoCarregado);
        setPoda(rel);
        return `Poda aplicada: ${rel.transicoes.filter((t) => !t.erro).length} skill(s) mudaram de estado.`;
      });
    } else {
      await executar(async () => {
        const rel = await aprendizadoCuradorAplicar(p.plano.id);
        setPlano(null);
        if (rel.aplicados.length === 0) {
          throw new Error(rel.recusadas.map((r) => `${r.item}: ${r.motivo}`).join("; ") || "Nada foi consolidado.");
        }
        return `Consolidação aplicada: ${rel.aplicados.join(", ")}. Desfaça em Histórico & Rollback.`;
      });
    }
  }

  async function previaPoda() {
    setOcupado(true);
    try {
      setPoda(await aprendizadoCuradorFase1(false, repoCarregado));
      setRetorno(null);
    } catch (e) {
      setRetorno({ tipo: "erro", texto: mensagemDeErro(e) });
    } finally {
      setOcupado(false);
    }
  }

  async function previaConsolidacao() {
    setOcupado(true);
    setRetorno({ tipo: "sucesso", texto: "Gerando a prévia da consolidação pela fila de contas…" });
    try {
      const novo = await aprendizadoCuradorPrevia(repoCarregado);
      setPlano(novo);
      setRetorno(null);
    } catch (e) {
      const texto = mensagemDeErro(e);
      setRetorno({ tipo: "erro", texto });
      avisar(texto, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  async function alternarAutomatico() {
    if (!curador) return;
    await executar(async () => {
      const config = await aprendizadoDefinirConfigCurador({ ...curador.config, automatico: !curador.config.automatico });
      return config.automatico ? "Poda automática semanal ligada." : "Poda automática semanal desligada.";
    });
  }

  if (erro) return <p className="erro" role="alert">{erro}</p>;
  if (lista === null || curador === null) return <p className="apr-carregando">Carregando as Skills aprendidas…</p>;
  const cfg = curador.config;
  const planoPendente = plano && !plano.aplicado_em && plano.grupos.length > 0 ? plano : null;
  return (
    <div className="apr-skills">
      <section className="cartao apr-secao" aria-labelledby="apr-skills-titulo">
        <h3 id="apr-skills-titulo" className="apr-secao-titulo">Skills aprendidas</h3>
        <p className="apr-secao-meta">
          {contagem.ativas} ativa(s) · {contagem.obsoletas} obsoleta(s) · {contagem.arquivadas} arquivada(s) · {contagem.manuais} manual(is) que podem ser adotadas
        </p>
        <form
          className="apr-filtros"
          onSubmit={(e) => {
            e.preventDefault();
            const r = repo.trim() || undefined;
            setRepoCarregado(r);
            void carregar(r);
          }}
        >
          <label className="grupo-campo apr-filtro-texto">
            <span className="rotulo">Repositório (opcional)</span>
            <input
              className="campo mono"
              type="text"
              value={repo}
              placeholder="Caminho absoluto do Repositório"
              onChange={(e) => setRepo(e.target.value)}
            />
          </label>
          <button type="submit" className="botao" disabled={ocupado}>
            <RefreshCw {...ICONE} /> Carregar
          </button>
        </form>
        <div className="apr-filtros filtros" role="search">
          <label className="grupo-campo">
            <span className="rotulo">Escopo</span>
            <select className="campo" value={filtro.escopo} onChange={(e) => setFiltro({ ...filtro, escopo: e.target.value as FiltroSkills["escopo"] })}>
              <option value="todos">Todos</option>
              <option value="global">Globais</option>
              <option value="repo">Do Repositório</option>
            </select>
          </label>
          <label className="grupo-campo">
            <span className="rotulo">Proveniência</span>
            <select
              className="campo"
              value={filtro.proveniencia}
              onChange={(e) => setFiltro({ ...filtro, proveniencia: e.target.value as FiltroSkills["proveniencia"] })}
            >
              <option value="todas">Todas</option>
              <option value="agent">Agente</option>
              <option value="learn">/learn</option>
              <option value="manual">Manual</option>
            </select>
          </label>
          <label className="grupo-campo">
            <span className="rotulo">Estado</span>
            <select className="campo" value={filtro.estado} onChange={(e) => setFiltro({ ...filtro, estado: e.target.value as FiltroSkills["estado"] })}>
              <option value="todos">Todos</option>
              <option value="ativa">Ativa</option>
              <option value="obsoleta">Obsoleta</option>
              <option value="arquivada">Arquivada</option>
            </select>
          </label>
          <label className="grupo-campo apr-filtro-texto">
            <span className="rotulo">Buscar</span>
            <input
              className="campo"
              type="search"
              value={filtro.texto}
              placeholder="Nome ou descrição"
              onChange={(e) => setFiltro({ ...filtro, texto: e.target.value })}
            />
          </label>
        </div>
        {retorno ? (
          <p className={retorno.tipo === "erro" ? "erro" : "texto-sucesso"} role="status">
            {retorno.texto}
          </p>
        ) : null}
        {filtradas.length === 0 ? (
          <p className="apr-vazio">{lista.length === 0 ? "Nenhuma Skill aprendida ainda." : "Nenhuma skill com esse filtro."}</p>
        ) : (
          <div className="tabela-rolagem">
            <table className="tabela apr-tabela-skills">
              <thead>
                <tr>
                  <th scope="col">Skill</th>
                  <th scope="col">Escopo</th>
                  <th scope="col">Proveniência</th>
                  <th scope="col">Uso</th>
                  <th scope="col">Último uso</th>
                  <th scope="col">Estado</th>
                  <th scope="col">Ações</th>
                </tr>
              </thead>
              <tbody>
                {filtradas.map((s) => {
                  const estado = estadoSkill(s);
                  return (
                    <tr key={chaveSkill(s)} data-skill={s.name}>
                      <td>
                        <span className="apr-skill-nome mono">{s.name}</span>
                        {s.description ? <span className="apr-entrada-meta apr-skill-descricao">{s.description}</span> : null}
                      </td>
                      <td>{s.scope === "repo" ? "Repositório" : "Global"}</td>
                      <td>
                        <span className="selo-situacao">{rotuloProveniencia(provenienciaSkill(s))}</span>
                        {s.manual && s.origin_agent ? <span className="apr-entrada-meta"> {s.origin_agent}</span> : null}
                      </td>
                      <td>{s.manual ? "—" : s.telemetry.use_count}</td>
                      <td>{s.telemetry.last_activity_at ? formatarMomento(s.telemetry.last_activity_at) : "—"}</td>
                      <td>
                        {s.manual ? (
                          <span className="apr-entrada-meta">Fora da curadoria</span>
                        ) : (
                          <span className={`selo-situacao apr-estado-${estado}`}>{rotuloEstado(estado)}</span>
                        )}
                        {s.telemetry.pinned ? <span className="selo-situacao">fixada</span> : null}
                        {s.telemetry.locked ? <span className="selo-situacao">travada</span> : null}
                        {s.telemetry.absorbed_into ? <span className="apr-entrada-meta"> em {s.telemetry.absorbed_into}</span> : null}
                      </td>
                      <td>
                        <AcoesSkill skill={s} ocupado={ocupado} aoAgir={agir} />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="cartao apr-secao" aria-labelledby="apr-curador-titulo">
        <h3 id="apr-curador-titulo" className="apr-secao-titulo">
          <Scissors {...ICONE} /> Curador
        </h3>
        <p className="apr-secao-meta">
          Só cuida das skills criadas pelo agente ou adotadas: obsoleta após {cfg.dias_obsoleta} dias sem atividade e arquivada em .archive/ após{" "}
          {cfg.dias_arquivar}. Fixadas, travadas, do /learn e manuais ficam de fora.
        </p>
        <div className="apr-ssot-item">
          <span>
            Poda automática semanal{curador.ultima_fase1_em ? ` · última em ${formatarMomento(curador.ultima_fase1_em)}` : ""}
            {cfg.automatico && curador.proxima_fase1_em ? ` · próxima a partir de ${formatarMomento(curador.proxima_fase1_em)}` : ""}
          </span>
          <button
            type="button"
            className={cfg.automatico ? "botao" : "botao botao-primario"}
            role="switch"
            aria-checked={cfg.automatico}
            disabled={ocupado}
            onClick={() => void alternarAutomatico()}
          >
            {cfg.automatico ? "Desligar" : "Ligar"}
          </button>
        </div>
        <div className="linha-botoes">
          <button type="button" className="botao" disabled={ocupado} onClick={() => void previaPoda()}>
            <Eye {...ICONE} /> Prévia da poda
          </button>
          <button type="button" className="botao" disabled={ocupado} onClick={() => setPedido({ tipo: "fase1" })}>
            <Scissors {...ICONE} /> Podar agora
          </button>
          <button type="button" className="botao botao-primario" disabled={ocupado || curador.rodando_fase2} onClick={() => void previaConsolidacao()}>
            <Combine {...ICONE} /> Consolidar
          </button>
        </div>
        {curador.erro_fase2 && !plano ? <p className="erro">{curador.erro_fase2}</p> : null}
        {poda ? <RelatorioPoda rel={poda} /> : null}
        {plano ? <PreviaConsolidacao plano={plano} /> : null}
        {planoPendente ? (
          <div className="linha-botoes">
            <button type="button" className="botao botao-primario" disabled={ocupado} onClick={() => setPedido({ tipo: "consolidar", plano: planoPendente })}>
              <Combine {...ICONE} /> Aplicar a consolidação
            </button>
            <button type="button" className="botao" disabled={ocupado} onClick={() => setPlano(null)}>
              Descartar a prévia
            </button>
          </div>
        ) : null}
      </section>

      {pedido ? (
        <ModalConfirmacao
          titulo={
            pedido.tipo === "arquivar" ? "Arquivar esta skill?" : pedido.tipo === "fase1" ? "Podar agora?" : "Aplicar a consolidação?"
          }
          texto={
            pedido.tipo === "arquivar"
              ? `"${pedido.skill.name}" vai para .archive/ e sai das pastas dos agentes. Dá para restaurar ou desfazer.`
              : pedido.tipo === "fase1"
                ? "O Curador marca as skills paradas como obsoletas e arquiva as obsoletas antigas. Tudo vai para o Registro de mutações."
                : `${pedido.plano.grupos.length} guarda-chuva(s) serão gravadas e as skills absorvidas irão para .archive/. A rodada inteira pode ser desfeita.`
          }
          rotuloConfirmar={pedido.tipo === "arquivar" ? "Arquivar" : pedido.tipo === "fase1" ? "Podar" : "Aplicar"}
          aoCancelar={() => setPedido(null)}
          aoConfirmar={() => void confirmar(pedido)}
        />
      ) : null}
    </div>
  );
}
