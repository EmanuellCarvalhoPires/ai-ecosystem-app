import { useEffect, useMemo, useState } from "react";
import { Copy, CornerDownRight, Database, FileJson, FileText, FolderOpen, Info, ScrollText, Trash2 } from "lucide-react";
import { mensagemDeErro } from "../../api";
import { avisar } from "../comum/avisos";
import { confirmar } from "../comum/Modal";
import {
  iaLocalLogApagar,
  sessaoAbrirPasta,
  sessaoCaminho,
  sessaoNotaLog,
  sessaoResumoExtra,
  type ExtraResumoSessao,
} from "./apiSessoes";
import { carregarListaSessoes, chaveDaSessao, escolherSessao, useEstadoSessoes } from "./estadoSessoes";
import {
  duracaoDosEventos,
  formatarTamanho,
  resumoDaIaLocal,
  resumoExterno,
  type ResumoExecucao,
  type TipoGuardado,
} from "./iaLocal";
import { pastaDoProjeto, rotuloTipoFilha } from "./sessoes";
import "./iaLocal.css";
import "./sessoes.css";

const ICONE_GUARDADO: Record<TipoGuardado, typeof FileText> = {
  nota: FileText,
  jsonl: FileJson,
  banco: Database,
  arquivo: ScrollText,
};

/**
 * Painel direito "Resumo da execução" dos Logs de Sessão, para as três origens (IA local, Claude
 * Code e Antigravity). Raciocínio configurado e valores protegidos só existem na IA local; nas
 * outras duas o app só lê o log e o painel troca "Apagar log" por "Abrir pasta do log" e "Copiar
 * caminho", porque o arquivo pertence a outra ferramenta.
 */
export function PainelResumoExecucao({ aoAbrirNota }: { aoAbrirNota: (caminho: string) => void }) {
  const { lista, escolhida, detalhe } = useEstadoSessoes();
  const sessao = useMemo(() => (lista ?? []).find((s) => chaveDaSessao(s) === escolhida) ?? null, [lista, escolhida]);
  const [extra, setExtra] = useState<{ chave: string; dados: ExtraResumoSessao } | null>(null);
  const [nota, setNota] = useState<{ chave: string; caminho: string | null } | null>(null);
  const [ocupado, setOcupado] = useState(false);

  const chave = sessao === null ? null : chaveDaSessao(sessao);
  const agente = sessao?.agente ?? null;
  const id = sessao?.id ?? null;
  const externo = agente === "claude" || agente === "antigravity" || agente === "grok";

  // Modelo, tamanho e caminho do log das origens que o app só lê.
  useEffect(() => {
    if (chave === null || agente === null || id === null || !externo) return;
    let ativo = true;
    sessaoResumoExtra(agente, id)
      .then((dados) => {
        if (ativo) setExtra({ chave, dados });
      })
      .catch(() => {
        if (ativo) setExtra(null);
      });
    sessaoNotaLog(id)
      .then((caminho) => {
        if (ativo) setNota({ chave, caminho });
      })
      .catch(() => {
        if (ativo) setNota({ chave, caminho: null });
      });
    return () => {
      ativo = false;
    };
  }, [chave, agente, id, externo]);

  const derivadas = useMemo(
    () =>
      sessao === null
        ? []
        : (lista ?? []).filter((s) => s.agente === sessao.agente && s.pai_id === sessao.id),
    [lista, sessao],
  );

  const resumo = useMemo<ResumoExecucao | null>(() => {
    if (sessao === null || detalhe === null || detalhe.chave !== chaveDaSessao(sessao)) return null;
    if (sessao.agente === "ia-local") {
      if (detalhe.ia === null) return null;
      const justificativas = detalhe.ia.linhas.filter(
        (l) => l.tipo === "chamada_modelo" && l.justificativa !== null && l.justificativa.trim() !== "",
      ).length;
      return resumoDaIaLocal(detalhe.ia.meta, justificativas);
    }
    if (
      (sessao.agente !== "claude" && sessao.agente !== "antigravity" && sessao.agente !== "grok") ||
      detalhe.sessao === null
    )
      return null;
    const eventos = detalhe.sessao.eventos;
    const doExtra = extra !== null && extra.chave === chaveDaSessao(sessao) ? extra.dados : null;
    const temNota = nota !== null && nota.chave === chaveDaSessao(sessao) && nota.caminho !== null;
    return resumoExterno({
      agente: sessao.agente,
      modelo: doExtra?.modelo ?? null,
      pasta: pastaDoProjeto(sessao.cwd),
      turnos: detalhe.sessao.turnos,
      derivadas: derivadas.length,
      comandos: eventos.filter((e) => e.tipo === "comando").length,
      arquivos: eventos.filter((e) => e.tipo === "arquivo").length,
      duracaoMs: duracaoDosEventos(eventos.map((e) => e.momento)),
      formato: doExtra === null ? null : doExtra.caminho.toLowerCase().endsWith(".db") ? "db" : "jsonl",
      tamanhoBytes: doExtra?.tamanho ?? null,
      temNota,
    });
  }, [sessao, detalhe, extra, nota, derivadas]);

  const caminhoNotaIa =
    sessao?.agente === "ia-local" && detalhe?.ia != null && detalhe.chave === chave ? detalhe.ia.meta.caminho_nota : null;

  async function copiarCaminho() {
    if (sessao === null) return;
    try {
      await navigator.clipboard.writeText(await sessaoCaminho(sessao.agente, sessao.id));
      avisar("Caminho do log copiado.", { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível copiar o caminho: ${mensagemDeErro(e)}`, { tipo: "erro" });
    }
  }

  async function abrirPasta() {
    if (sessao === null) return;
    try {
      await sessaoAbrirPasta(sessao.agente, sessao.id);
    } catch (e: unknown) {
      avisar(`Não foi possível abrir a pasta: ${mensagemDeErro(e)}`, { tipo: "erro" });
    }
  }

  async function apagar() {
    if (sessao === null || sessao.agente !== "ia-local") return;
    const tamanho = formatarTamanho(sessao.tamanho);
    const ok = await confirmar({
      titulo: "Apagar o log da IA local?",
      texto: `Manda a nota do cofre para a lixeira do cofre e apaga o arquivo JSONL com todo o detalhe (${tamanho}): mensagens, ferramentas, arquivos gerados e raciocínio. O arquivo JSONL não dá para recuperar.`,
      rotuloConfirmar: "Apagar log",
      perigo: true,
    });
    if (!ok) return;
    setOcupado(true);
    try {
      await iaLocalLogApagar(sessao.id);
      escolherSessao(null);
      carregarListaSessoes();
      avisar("Log apagado.", { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível apagar o log: ${mensagemDeErro(e)}`, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  return (
    <div className="painel-direito-conteudo resumo-exec">
      <div className="painel-direito-corpo">
        <div className="resumo-exec-cabecalho">
          <span className="rotulo-painel">Resumo da execução</span>
          {resumo?.aoVivo === true && (
            <span className="resumo-exec-vivo">
              <span className="sessao-ponto-vivo" aria-hidden="true" />
              Ao vivo
            </span>
          )}
        </div>

        {sessao === null ? (
          <p className="legenda">Escolha um log na lista para ver o resumo da execução.</p>
        ) : resumo === null ? (
          <p className="legenda" role="status">
            Carregando o resumo...
          </p>
        ) : (
          <>
            <section className="resumo-exec-cartao" aria-label="Metadados da execução">
              <dl className="resumo-exec-campos">
                {resumo.linhas.map((l) => (
                  <div key={l.rotulo} className="resumo-exec-linha">
                    <dt>{l.rotulo}</dt>
                    <dd>{l.valor}</dd>
                  </div>
                ))}
              </dl>
            </section>

            {resumo.aviso !== null && (
              <p className="resumo-exec-aviso">
                <Info size={14} strokeWidth={1.75} aria-hidden />
                <span>{resumo.aviso}</span>
              </p>
            )}

            <section className="resumo-exec-cartao resumo-exec-secao" aria-label="Onde está guardado">
              <span className="resumo-exec-cartao-titulo">Onde está guardado</span>
              <ul className="resumo-exec-guardado">
                {resumo.guardado.map((g) => {
                  const Icone = ICONE_GUARDADO[g.tipo];
                  const nota_ = g.tipo === "nota" ? (resumo.origem === "ia-local" ? caminhoNotaIa : (nota?.caminho ?? null)) : null;
                  return (
                    <li key={g.texto}>
                      {nota_ !== null && nota_ !== "" ? (
                        <button type="button" className="resumo-exec-item resumo-exec-item-botao" onClick={() => aoAbrirNota(nota_)}>
                          <Icone size={14} strokeWidth={1.75} aria-hidden />
                          <span>{g.texto}</span>
                        </button>
                      ) : (
                        <span className="resumo-exec-item">
                          <Icone size={14} strokeWidth={1.75} aria-hidden />
                          <span>{g.texto}</span>
                        </span>
                      )}
                    </li>
                  );
                })}
              </ul>

              {derivadas.length > 0 && (
                <div className="resumo-exec-derivadas">
                  <span className="resumo-exec-cartao-titulo">Subagentes e derivadas</span>
                  <ul className="resumo-exec-guardado">
                    {derivadas.map((filha) => {
                      const chaveFilha = chaveDaSessao(filha);
                      return (
                        <li key={chaveFilha}>
                          <button
                            type="button"
                            className="resumo-exec-item resumo-exec-item-botao resumo-exec-derivada-botao"
                            title={filha.titulo}
                            onClick={() => escolherSessao(chaveFilha)}
                          >
                            <CornerDownRight size={14} strokeWidth={1.75} aria-hidden />
                            <span className="resumo-exec-derivada-titulo">{filha.titulo}</span>
                            <span className="sessao-selo-tipo">{rotuloTipoFilha(filha.tipo_filha)}</span>
                          </button>
                        </li>
                      );
                    })}
                  </ul>
                </div>
              )}
            </section>

            <div className="resumo-exec-acoes">
              {resumo.podeApagar ? (
                <button
                  type="button"
                  className="botao botao-perigo"
                  disabled={resumo.apagarBloqueado || ocupado}
                  title={resumo.apagarBloqueado ? "Disponível quando a pergunta terminar" : undefined}
                  onClick={() => void apagar()}
                >
                  <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden /> Apagar log
                </button>
              ) : (
                <>
                  <button type="button" className="botao" onClick={() => void abrirPasta()}>
                    <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden /> Abrir pasta do log
                  </button>
                  <button type="button" className="botao" onClick={() => void copiarCaminho()}>
                    <Copy className="icone-sm" strokeWidth={1.75} aria-hidden /> Copiar caminho
                  </button>
                </>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
