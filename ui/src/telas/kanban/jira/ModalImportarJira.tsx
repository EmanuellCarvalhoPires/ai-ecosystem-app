import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  Check,
  CheckCircle2,
  HelpCircle,
  RefreshCw,
  XCircle,
} from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { Modal } from "../../comum/Modal";
import {
  kanbanJiraImportar,
  kanbanJiraResolver,
  type LinhaReferenciaJira,
  type Ticket,
} from "../apiKanban";
import { useKanban } from "../ContextoKanban";
import { idDaLinhaJira, prefixoDaChave, type ResultadoImportacaoJira } from "./jira";

type EstadoLinha = "waiting" | "running" | "created" | "existing" | "failed";

interface MemoriaLinha {
  escolhida?: string;
  estado: EstadoLinha;
  erro?: string;
}

export interface PropsModalImportarJira {
  coluna: string;
  aoImportado: (resultado: ResultadoImportacaoJira) => void | Promise<void>;
  aoFechar: () => void;
}

/** Diálogo para colar URLs ou chaves do Jira, escolher instâncias e importar em uma lista. */
export function ModalImportarJira({
  coluna,
  aoImportado,
  aoFechar,
}: PropsModalImportarJira) {
  const { caminho } = useKanban();

  const [texto, setTexto] = useState("");
  const [linhas, setLinhas] = useState<LinhaReferenciaJira[]>([]);
  const [erroResolucao, setErroResolucao] = useState<string | null>(null);
  const [memoria, setMemoria] = useState<Record<string, MemoriaLinha>>({});
  const [ocupado, setOcupado] = useState(false);

  const montadoRef = useRef(true);
  const pedidoRef = useRef(0);

  useEffect(() => {
    montadoRef.current = true;
    return () => {
      montadoRef.current = false;
    };
  }, []);

  useEffect(() => {
    const pedido = ++pedidoRef.current;
    if (!texto.trim()) {
      setLinhas([]);
      setErroResolucao(null);
      return;
    }

    kanbanJiraResolver(texto)
      .then((resolvidas) => {
        if (!montadoRef.current || pedido !== pedidoRef.current) return;
        setLinhas(resolvidas);
        setErroResolucao(null);
      })
      .catch((err: unknown) => {
        if (!montadoRef.current || pedido !== pedidoRef.current) return;
        setErroResolucao(mensagemDeErro(err));
      });
  }, [texto]);

  function memoriaDe(linha: LinhaReferenciaJira): MemoriaLinha {
    return memoria[idDaLinhaJira(linha)] ?? { estado: "waiting" };
  }

  function instanciaDe(linha: LinhaReferenciaJira): string | null {
    if (linha.status === "resolvida") return linha.instancia;
    if (linha.status === "escolher") {
      const escolhida = memoriaDe(linha).escolhida;
      return escolhida && linha.candidatas.includes(escolhida) ? escolhida : null;
    }
    return null;
  }

  function estaConcluida(linha: LinhaReferenciaJira): boolean {
    const est = memoriaDe(linha).estado;
    return est === "created" || est === "existing";
  }

  const pendentes = useMemo(
    () =>
      linhas.filter((l) => {
        const est = memoria[idDaLinhaJira(l)]?.estado ?? "waiting";
        return est !== "created" && est !== "existing";
      }),
    [linhas, memoria],
  );

  const podeImportar =
    !ocupado &&
    pendentes.length > 0 &&
    pendentes.every((l) => {
      if (l.status === "resolvida") return Boolean(l.instancia);
      if (l.status === "escolher") {
        const escolhida = memoria[idDaLinhaJira(l)]?.escolhida;
        return Boolean(escolhida && l.candidatas.includes(escolhida));
      }
      return false;
    });

  const temFalha = linhas.some((l) => (memoria[idDaLinhaJira(l)]?.estado ?? "waiting") === "failed");
  const rotuloBotao =
    temFalha && pendentes.length > 0
      ? "Tentar de novo"
      : pendentes.length === 1
        ? "Importar 1 ticket"
        : `Importar ${Math.max(pendentes.length, 1)} tickets`;

  function atualizarMemoria(id: string, patch: Partial<MemoriaLinha>) {
    setMemoria((atual) => ({
      ...atual,
      [id]: { ...(atual[id] ?? { estado: "waiting" }), ...patch },
    }));
  }

  async function executarImportacao() {
    if (!podeImportar) return;
    setOcupado(true);
    const alvos = [...pendentes];
    const created: Ticket[] = [];
    const existing: Ticket[] = [];
    let failed = 0;

    for (const linha of alvos) {
      const instancia = instanciaDe(linha);
      const id = idDaLinhaJira(linha);
      if (!instancia || !linha.chave) continue;

      if (montadoRef.current) {
        atualizarMemoria(id, { estado: "running", erro: undefined });
      }

      try {
        const res = await kanbanJiraImportar(caminho, coluna, linha.chave, instancia);
        if (montadoRef.current) {
          atualizarMemoria(id, { estado: res.created ? "created" : "existing" });
        }
        if (res.created) created.push(res.ticket);
        else existing.push(res.ticket);
      } catch (err) {
        const msg = mensagemDeErro(err);
        if (montadoRef.current) {
          atualizarMemoria(id, { estado: "failed", erro: msg });
        }
        failed++;
      }
    }

    if (montadoRef.current) {
      setOcupado(false);
      if (failed === 0) aoFechar();
    }

    await aoImportado({ created, existing, failed, total: alvos.length });
  }

  return (
    <Modal
      titulo="Adicionar ticket do Jira"
      largura={680}
      classeModal="ai-kanban-dialog ai-kanban-dialog-md ai-kanban-jira-dialog"
      aoFechar={aoFechar}
      rodape={
        <>
          <button
            type="button"
            className="ai-kanban-btn-secondary"
            onClick={aoFechar}
          >
            Cancelar
          </button>
          <button
            type="button"
            className="ai-kanban-btn-primary"
            disabled={!podeImportar}
            onClick={() => void executarImportacao()}
          >
            {rotuloBotao}
          </button>
        </>
      }
    >
      <div className="ai-kanban-jira-modal">
        <p className="ai-kanban-jira-intro">
          Cole URLs ou chaves de tickets (como ATL-437), separadas por vírgula, espaço ou linha.
          O ticket é só lido: nada é gravado no Jira.
        </p>
        <p className="ai-kanban-jira-target">{`Lista de destino: ${coluna}`}</p>

        <textarea
          data-foco-inicial
          className="ai-kanban-jira-input"
          rows={4}
          spellCheck={false}
          placeholder={"ATL-437\nhttps://empresa.atlassian.net/browse/ABC-12"}
          aria-label="Adicionar ticket do Jira"
          disabled={ocupado}
          value={texto}
          onChange={(e) => setTexto(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void executarImportacao();
            }
          }}
        />

        <div className="ai-kanban-jira-list" aria-live="polite">
          {erroResolucao && (
            <div className="ai-kanban-jira-row-note is-error" role="alert">
              {erroResolucao}
            </div>
          )}

          {linhas.length === 0 ? (
            <div className="ai-kanban-jira-empty">Nenhum ticket reconhecido ainda.</div>
          ) : (
            linhas.map((linha, idx) => {
              const id = idDaLinhaJira(linha);
              const mem = memoriaDe(linha);
              const concluida = estaConcluida(linha);
              const prefixo = prefixoDaChave(linha.chave);

              let tom = "is-ready";
              let Icone = Check;
              let textoStatus = "Aguardando";
              let nota: { texto: string; erro: boolean } | null = null;

              if (mem.estado === "running") {
                Icone = RefreshCw;
                tom = "is-running";
                textoStatus = "Importando...";
              } else if (mem.estado === "created") {
                Icone = CheckCircle2;
                tom = "is-done";
                textoStatus = "Importado";
              } else if (mem.estado === "existing") {
                Icone = CheckCircle2;
                tom = "is-done";
                textoStatus = "Já está no quadro";
              } else if (linha.status === "erro") {
                Icone = AlertCircle;
                tom = "is-error";
                textoStatus = "";
                nota = { texto: linha.erro ?? "", erro: true };
              } else if (mem.estado === "failed") {
                Icone = XCircle;
                tom = "is-error";
                textoStatus = "Falhou";
                if (mem.erro) nota = { texto: mem.erro, erro: true };
              } else if (linha.status === "escolher" && !concluida && !mem.escolhida) {
                Icone = HelpCircle;
                tom = "is-choose";
                nota = {
                  texto:
                    linha.origem === "ambigua"
                      ? `O prefixo ${prefixo} existe em mais de uma instância.`
                      : `Prefixo ${prefixo} não encontrado: escolha a instância.`,
                  erro: false,
                };
              }

              return (
                <div key={`${id}-${idx}`} className="ai-kanban-jira-row">
                  <span
                    className={`ai-kanban-jira-row-icon ${tom}${mem.estado === "running" ? " is-spinning" : ""}`}
                    aria-hidden
                  >
                    <Icone size={16} strokeWidth={1.75} />
                  </span>

                  <div className="ai-kanban-jira-row-body">
                    <div className="ai-kanban-jira-row-head">
                      <span className="ai-kanban-jira-row-key">{linha.chave}</span>

                      {linha.status === "resolvida" && linha.instancia && (
                        <span
                          className="ai-kanban-jira-row-instance"
                          title={
                            linha.origem === "url"
                              ? "Instância identificada pela URL"
                              : `Instância identificada pelo prefixo ${prefixo}`
                          }
                        >
                          {linha.instancia}
                        </span>
                      )}

                      {linha.status === "escolher" && !concluida && (
                        <select
                          className="ai-kanban-jira-row-select"
                          aria-label={`Instância de ${linha.chave}`}
                          value={mem.escolhida ?? ""}
                          disabled={ocupado}
                          onChange={(e) => {
                            const valor = e.target.value || undefined;
                            atualizarMemoria(id, {
                              escolhida: valor,
                              ...(mem.estado === "failed" ? { estado: "waiting" } : {}),
                            });
                          }}
                        >
                          <option value="">Escolha a instância...</option>
                          {linha.candidatas.map((cand) => (
                            <option key={cand} value={cand}>
                              {cand}
                            </option>
                          ))}
                        </select>
                      )}

                      {linha.status === "escolher" && concluida && mem.escolhida && (
                        <span className="ai-kanban-jira-row-instance">{mem.escolhida}</span>
                      )}
                    </div>

                    {nota && (
                      <div className={`ai-kanban-jira-row-note${nota.erro ? " is-error" : ""}`}>
                        {nota.texto}
                      </div>
                    )}
                  </div>

                  {textoStatus && (
                    <div className="ai-kanban-jira-row-status">{textoStatus}</div>
                  )}
                </div>
              );
            })
          )}
        </div>
      </div>
    </Modal>
  );
}
