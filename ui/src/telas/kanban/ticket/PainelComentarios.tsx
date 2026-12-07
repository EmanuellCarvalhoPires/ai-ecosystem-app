import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { History, MessageSquare, Sparkles } from "lucide-react";
import type { DestinoNota } from "../../../editor/registroEditores";
import { mensagemDeErro } from "../../../api";
import { AgentBadge } from "../../../componentes/AgentBadge";
import { useSugestoesReferencia } from "../../../editor/SugestoesReferencia";
import { avisar } from "../../comum/avisos";
import { confirmar } from "../../comum/Modal";
import {
  kanbanComentar,
  kanbanEditarComentario,
  kanbanExcluirComentario,
  type Ticket,
} from "../apiKanban";
import { DURACAO_COMENTARIO_NOVO_MS, chavesNovas } from "../atividadeIa";
import { useKanban } from "../ContextoKanban";
import { corCssDoAgente, ehAutorAgente, nomeExibicaoAgente } from "../identidadeAgente";
import {
  BarraChatLateral,
  ConversaAtivaChatLateral,
  ListaConversasEncerradas,
  useChatLateralTicket,
} from "./PainelChatLateral";
import {
  comentariosMaisNovosPrimeiro,
  corDoAvatar,
  filtrarEOrdenarAtividade,
  formatarTimestampCompleto,
  iniciaisDoNome,
  interpretarTimestamp,
  tempoRelativo,
} from "./ticketModal";
import { MarkdownComentario } from "./MarkdownComentario";
import { ComDitado } from "../../../ditado/BotaoDitado";

export interface PropsPainelComentarios {
  ticket: Ticket;
  abaAtiva: "comments" | "activity";
  aoMudarAba: (aba: "comments" | "activity") => void;
  aoAdotarTicket: (ticket: Ticket) => void;
  /** Navegação customizada para wikilinks (ex.: descarregar descrição e fechar o modal do ticket). */
  aoAbrirNota?: (caminhoNota: string, destino?: DestinoNota) => void;
}

function isoDoTimestamp(bruto: string | undefined): string | undefined {
  const data = interpretarTimestamp(bruto);
  return data ? data.toISOString() : undefined;
}

/** Coluna direita do modal do ticket: abas Comentários e Atividade. */
export function PainelComentarios({
  ticket,
  abaAtiva,
  aoMudarAba,
  aoAdotarTicket,
  aoAbrirNota,
}: PropsPainelComentarios) {
  const { config, editavel, recarregar, quadro, cardsAgenteAtivo, animacoesKanbanAtivas } = useKanban();
  const animacoesAtivas = animacoesKanbanAtivas !== false;

  const estadoAgenteTicket = useMemo(() => {
    if (!cardsAgenteAtivo || cardsAgenteAtivo.size === 0) return null;
    for (const col of quadro.columns) {
      for (const card of col.cards) {
        if (
          card.ticketData?.filePath === ticket.filePath ||
          card.notePath === ticket.fileTitle
        ) {
          return cardsAgenteAtivo.get(card.id) ?? null;
        }
      }
    }
    return null;
  }, [cardsAgenteAtivo, quadro.columns, ticket.filePath, ticket.fileTitle]);

  const [rascunhoComentario, setRascunhoComentario] = useState("");
  const [compositorFocado, setCompositorFocado] = useState(false);
  const [enviando, setEnviando] = useState(false);
  const [editandoIndice, setEditandoIndice] = useState<number | null>(null);
  const [rascunhoEdicao, setRascunhoEdicao] = useState("");
  const chat = useChatLateralTicket(ticket.filePath);

  const tabCommentsRef = useRef<HTMLButtonElement>(null);
  const tabActivityRef = useRef<HTMLButtonElement>(null);
  const composerInputRef = useRef<HTMLTextAreaElement>(null);
  const editTextareaRef = useRef<HTMLTextAreaElement>(null);
  const menuComentario = useSugestoesReferencia({
    campoRef: composerInputRef,
    valor: rascunhoComentario,
    aoMudar: setRascunhoComentario,
  });
  const menuEdicao = useSugestoesReferencia({
    campoRef: editTextareaRef,
    valor: rascunhoEdicao,
    aoMudar: setRascunhoEdicao,
  });

  // Reinicia estados transitórios ao navegar entre tickets na pilha.
  useEffect(() => {
    setRascunhoComentario("");
    setCompositorFocado(false);
    setEditandoIndice(null);
    setRascunhoEdicao("");
  }, [ticket.filePath]);

  useEffect(() => {
    if (editandoIndice === null) return;
    const id = window.requestAnimationFrame(() => {
      const el = editTextareaRef.current;
      if (!el) return;
      el.focus();
      el.setSelectionRange(el.value.length, el.value.length);
    });
    return () => window.cancelAnimationFrame(id);
  }, [editandoIndice]);

  const comentariosOrdenados = useMemo(
    () => comentariosMaisNovosPrimeiro(ticket.comments ?? []),
    [ticket.comments],
  );
  const atividadeFiltrada = useMemo(
    () => filtrarEOrdenarAtividade(ticket.activity ?? []),
    [ticket.activity],
  );

  // AIE-48: comentário que chega com o painel aberto (da IA) entra com destaque.
  const chavesVistasRef = useRef<Set<string> | null>(null);
  const filePathVistoRef = useRef(ticket.filePath);
  const [comentariosNovos, setComentariosNovos] = useState<ReadonlySet<string>>(() => new Set());
  const chavesComentarios = useMemo(
    () => (ticket.comments ?? []).map((c, i) => c.id || `${i}-${c.timestamp}`),
    [ticket.comments],
  );
  useEffect(() => {
    if (filePathVistoRef.current !== ticket.filePath) {
      filePathVistoRef.current = ticket.filePath;
      chavesVistasRef.current = null;
    }
    const novas = chavesNovas(chavesVistasRef.current, chavesComentarios);
    chavesVistasRef.current = new Set(chavesComentarios);
    if (!animacoesAtivas) {
      setComentariosNovos((atual) => (atual.size > 0 ? new Set() : atual));
      return;
    }
    if (novas.length === 0) return;
    setComentariosNovos((atual) => new Set([...atual, ...novas]));
    // Sem cleanup de propósito: cada lote de chaves novas sai pelo seu próprio relógio.
    window.setTimeout(() => {
      setComentariosNovos((atual) => {
        const proximo = new Set(atual);
        for (const k of novas) proximo.delete(k);
        return proximo;
      });
    }, DURACAO_COMENTARIO_NOVO_MS);
  }, [chavesComentarios, ticket.filePath, animacoesAtivas]);

  const qtdComentarios = (ticket.comments ?? []).length;
  const qtdAtividade = atividadeFiltrada.length;
  const compositorExpandido = compositorFocado || rascunhoComentario.trim().length > 0;

  function alternarAbaPeloTeclado(atual: "comments" | "activity") {
    const proxima = atual === "comments" ? "activity" : "comments";
    aoMudarAba(proxima);
    window.requestAnimationFrame(() => {
      if (proxima === "comments") tabCommentsRef.current?.focus();
      else tabActivityRef.current?.focus();
    });
  }

  async function enviarComentario() {
    const texto = rascunhoComentario.trim();
    if (!texto) return;

    if (chat.ativo) {
      if (chat.perguntando) return;
      setRascunhoComentario("");
      const ok = await chat.perguntar(texto);
      if (!ok) {
        setRascunhoComentario(texto);
      }
      return;
    }

    if (!editavel || enviando) return;
    setEnviando(true);
    try {
      const atualizado = await kanbanComentar(ticket.filePath, texto);
      setRascunhoComentario("");
      aoAdotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    } finally {
      setEnviando(false);
    }
  }

  async function salvarEdicaoComentario(indice: number, textoOriginal: string) {
    if (!editavel) return;
    const texto = rascunhoEdicao.trim();
    if (!texto) return;
    setEditandoIndice(null);
    setRascunhoEdicao("");
    if (texto === textoOriginal.trim()) return;
    try {
      const atualizado = await kanbanEditarComentario(ticket.filePath, indice, texto);
      aoAdotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function excluirComentario(indice: number) {
    if (!editavel) return;
    const ok = await confirmar({
      titulo: "Confirmar exclusão",
      texto: "Excluir este comentário?",
      rotuloConfirmar: "Excluir",
      perigo: true,
    });
    if (!ok) return;

    if (editandoIndice !== null) {
      setEditandoIndice(null);
      setRascunhoEdicao("");
    }
    try {
      const atualizado = await kanbanExcluirComentario(ticket.filePath, indice);
      aoAdotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  return (
    <>
      <div className="ai-kanban-right-tabs" role="tablist">
        <button
          ref={tabCommentsRef}
          type="button"
          role="tab"
          aria-selected={abaAtiva === "comments"}
          className={`ai-kanban-right-tab${abaAtiva === "comments" ? " is-active" : ""}`}
          onClick={() => aoMudarAba("comments")}
          onKeyDown={(e) => {
            if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
              e.preventDefault();
              alternarAbaPeloTeclado("comments");
            }
          }}
        >
          <span className="ai-kanban-right-tab-icon" aria-hidden>
            <MessageSquare size={15} strokeWidth={1.75} />
          </span>
          <span>Comentários</span>
          <span className="ai-kanban-right-tab-count">{qtdComentarios}</span>
        </button>

        <button
          ref={tabActivityRef}
          type="button"
          role="tab"
          aria-selected={abaAtiva === "activity"}
          className={`ai-kanban-right-tab${abaAtiva === "activity" ? " is-active" : ""}`}
          onClick={() => aoMudarAba("activity")}
          onKeyDown={(e) => {
            if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
              e.preventDefault();
              alternarAbaPeloTeclado("activity");
            }
          }}
        >
          <span className="ai-kanban-right-tab-icon" aria-hidden>
            <History size={15} strokeWidth={1.75} />
          </span>
          <span>Atividade</span>
          <span className="ai-kanban-right-tab-count">{qtdAtividade}</span>
        </button>
      </div>

      <div className={`ai-kanban-right-panel${!animacoesAtivas ? " is-sem-animacoes" : ""}`} role="tabpanel">
        {estadoAgenteTicket?.modo === "comentando" && (
          <div
            className="ai-kanban-agent-typing"
            style={{ "--kanban-agente-cor": corCssDoAgente(estadoAgenteTicket.agente) } as CSSProperties}
            role="status"
            aria-live="polite"
          >
            <AgentBadge agente={estadoAgenteTicket.agente} tamanho={24} decorativo />
            <span>
              <strong>{nomeExibicaoAgente(estadoAgenteTicket.agente)}</strong> está escrevendo um
              comentário…
            </span>
          </div>
        )}
        {abaAtiva === "activity" ? (
          <div className="ai-kanban-activity-feed is-history">
            {atividadeFiltrada.length === 0 ? (
              <div className="ai-kanban-empty-hint">Nenhuma mudança registrada ainda.</div>
            ) : (
              atividadeFiltrada.map((a, idx) => {
                const autor = a.author || config.usuarioAtivo || "Usuário";
                const ehAgente = ehAutorAgente(autor, ticket.assignee);
                const dtIso = isoDoTimestamp(a.timestamp);
                return (
                  <div key={a.id || `${idx}-${a.timestamp}`} className="ai-kanban-feed-item is-activity">
                    {ehAgente ? (
                      <AgentBadge agente={autor} tamanho={32} decorativo />
                    ) : (
                      <div
                        className="ai-kanban-feed-avatar"
                        style={{ "--kanban-dyn-color": corDoAvatar(autor) } as CSSProperties}
                      >
                        {iniciaisDoNome(autor)}
                      </div>
                    )}
                    <div className="ai-kanban-feed-content">
                      <div className="ai-kanban-feed-inline-text">
                        <span className="ai-kanban-feed-author">{autor}</span>{" "}
                        <span className="ai-kanban-feed-action-desc">{a.action}</span>
                      </div>
                      {a.timestamp && (
                        <time
                          className="ai-kanban-feed-time"
                          title={formatarTimestampCompleto(a.timestamp)}
                          dateTime={dtIso}
                        >
                          {tempoRelativo(a.timestamp)}
                        </time>
                      )}
                    </div>
                  </div>
                );
              })
            )}
          </div>
        ) : (
          <>
            <BarraChatLateral
              ativo={chat.ativo}
              motorEfetivo={chat.motorEfetivo}
              modeloEfetivo={chat.modeloEfetivo}
              esforcoEfetivo={chat.esforcoEfetivo}
              motorAutomatico={chat.motorAutomatico}
              qtdMensagensAtivas={chat.conversaAtiva?.mensagens.length ?? 0}
              encerrando={chat.encerrando}
              perguntando={chat.perguntando}
              aoAlternarAtivo={() => void chat.alternarAtivo()}
              aoAlterarMotor={(m, mod, esf) => void chat.alterarMotor(m, mod, esf)}
              animacoesAtivas={animacoesAtivas}
              aoEncerrar={() => void chat.encerrarConversa()}
            />

            {(editavel || chat.ativo) && (
              <div
                className={`ai-kanban-comment-composer${compositorExpandido || chat.ativo ? " is-expanded" : ""}${
                  chat.ativo ? " is-chat-ia" : ""
                }`}
              >
                <ComDitado>
                  <textarea
                    ref={composerInputRef}
                    className="ai-kanban-comment-input"
                    placeholder={
                      chat.ativo
                        ? "Pergunte sobre a demanda ou peça para avisar o agente…"
                        : "Escreva um comentário…"
                    }
                    aria-label={
                      chat.ativo
                        ? "Pergunte sobre a demanda ou peça para avisar o agente…"
                        : "Escreva um comentário…"
                    }
                    rows={1}
                    value={rascunhoComentario}
                    disabled={chat.ativo && chat.perguntando}
                    onFocus={() => setCompositorFocado(true)}
                    onBlur={() => setCompositorFocado(false)}
                    onChange={(e) => setRascunhoComentario(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.altKey && (e.key === "i" || e.key === "I")) {
                        e.preventDefault();
                        void chat.alternarAtivo();
                        return;
                      }
                      if (!chat.ativo && menuComentario.aoTeclar(e)) return;
                      if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                        e.preventDefault();
                        void enviarComentario();
                      } else if (e.key === "Escape") {
                        e.stopPropagation();
                        e.currentTarget.blur();
                      }
                    }}
                  />
                </ComDitado>
                {!chat.ativo && menuComentario.menu}
                <div className="ai-kanban-comment-actions">
                  <button
                    type="button"
                    className={`ai-kanban-btn-primary${chat.ativo ? " is-chat-ia" : ""}`}
                    disabled={
                      (chat.ativo ? chat.perguntando : enviando) ||
                      rascunhoComentario.trim().length === 0
                    }
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => void enviarComentario()}
                  >
                    {chat.ativo ? (
                      <>
                        <Sparkles size={13} strokeWidth={1.75} />
                        <span>Perguntar</span>
                      </>
                    ) : (
                      "Salvar"
                    )}
                  </button>
                  <span className="ai-kanban-hint">
                    {chat.ativo
                      ? "Ctrl+Enter para perguntar · somente-leitura"
                      : "Ctrl+Enter para salvar"}
                  </span>
                </div>
              </div>
            )}

            {chat.ativo && (
              <ConversaAtivaChatLateral
                caminhoTicket={ticket.filePath}
                mensagens={chat.conversaAtiva?.mensagens ?? []}
                motorEfetivo={chat.motorEfetivo}
                perguntando={chat.perguntando}
                perguntaPendente={chat.perguntaPendente}
                confirmandoId={chat.confirmandoId}
                aoConfirmarSugestao={(id) => void chat.confirmarSugestao(id)}
                aoDescartarSugestao={(id) => void chat.descartarSugestao(id)}
                animacoesAtivas={animacoesAtivas}
                aoAbrirNota={aoAbrirNota}
                aoCancelar={() => void chat.cancelar()}
              />
            )}

            <ListaConversasEncerradas
              caminhoTicket={ticket.filePath}
              conversas={chat.conversasEncerradas}
              cardsAbertos={chat.cardsAbertos}
              cardRecemCriado={chat.cardRecemCriado}
              animacoesAtivas={animacoesAtivas}
              aoAbrirNota={aoAbrirNota}
              aoAlternarCard={chat.alternarCardEncerrado}
            />

            <div className="ai-kanban-activity-feed">
              {comentariosOrdenados.length === 0 && chat.conversasEncerradas.length === 0 && !chat.ativo ? (
                <div className="ai-kanban-empty-hint">
                  Nenhum comentário ainda. Escreva o primeiro acima.
                </div>
              ) : (
                comentariosOrdenados.map(({ comentario: c, indiceOriginal: cIdx }) => {
                  const autor = c.author || config.usuarioAtivo || "Usuário";
                  const ehAgente = ehAutorAgente(autor, ticket.assignee);
                  const dtIso = isoDoTimestamp(c.timestamp);
                  const editando = editandoIndice === cIdx && editavel;

                  return (
                    <div
                      key={c.id || `${cIdx}-${c.timestamp}`}
                      className={`ai-kanban-feed-item is-comment${
                        comentariosNovos.has(c.id || `${cIdx}-${c.timestamp}`) ? " is-novo" : ""
                      }`}
                    >
                      {ehAgente ? (
                        <AgentBadge agente={autor} tamanho={32} decorativo />
                      ) : (
                        <div
                          className="ai-kanban-feed-avatar"
                          style={{ "--kanban-dyn-color": corDoAvatar(autor) } as CSSProperties}
                        >
                          {iniciaisDoNome(autor)}
                        </div>
                      )}
                      <div className="ai-kanban-feed-content">
                        <div className="ai-kanban-feed-header">
                          <span className="ai-kanban-feed-author">{autor}</span>
                          {c.timestamp && (
                            <time
                              className="ai-kanban-feed-time"
                              title={formatarTimestampCompleto(c.timestamp)}
                              dateTime={dtIso}
                            >
                              {tempoRelativo(c.timestamp)}
                            </time>
                          )}
                        </div>

                        {editando ? (
                          <>
                            <ComDitado>
                              <textarea
                                ref={editTextareaRef}
                                className="ai-kanban-comment-edit"
                                rows={3}
                                aria-label="Editar"
                                value={rascunhoEdicao}
                                onChange={(e) => setRascunhoEdicao(e.target.value)}
                                onKeyDown={(e) => {
                                  if (menuEdicao.aoTeclar(e)) return;
                                  if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                                    e.preventDefault();
                                    void salvarEdicaoComentario(cIdx, c.content);
                                  } else if (e.key === "Escape") {
                                    e.stopPropagation();
                                    setEditandoIndice(null);
                                    setRascunhoEdicao("");
                                  }
                                }}
                              />
                            </ComDitado>
                            {menuEdicao.menu}
                            <div className="ai-kanban-desc-actions">
                              <button
                                type="button"
                                className="ai-kanban-btn-primary"
                                onClick={() => void salvarEdicaoComentario(cIdx, c.content)}
                              >
                                Salvar
                              </button>
                              <button
                                type="button"
                                className="ai-kanban-btn-secondary"
                                onClick={() => {
                                  setEditandoIndice(null);
                                  setRascunhoEdicao("");
                                }}
                              >
                                Cancelar
                              </button>
                              <span className="ai-kanban-hint">Ctrl+Enter para salvar</span>
                            </div>
                          </>
                        ) : (
                          <>
                            <div className="ai-kanban-feed-bubble markdown-rendered">
                              <MarkdownComentario texto={c.content} caminhoTicket={ticket.filePath} aoAbrirNota={aoAbrirNota} />
                            </div>
                            {editavel && (
                              <div className="ai-kanban-feed-comment-actions">
                                <button
                                  type="button"
                                  className="ai-kanban-feed-action-link"
                                  onClick={() => {
                                    setEditandoIndice(cIdx);
                                    setRascunhoEdicao(c.content);
                                  }}
                                >
                                  Editar
                                </button>
                                <button
                                  type="button"
                                  className="ai-kanban-feed-action-link is-danger"
                                  onClick={() => void excluirComentario(cIdx)}
                                >
                                  Excluir
                                </button>
                              </div>
                            )}
                          </>
                        )}
                      </div>
                    </div>
                  );
                })
              )}
            </div>
          </>
        )}
      </div>
    </>
  );
}
