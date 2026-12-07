import { useMemo, useRef, useState } from "react";
import {
  ArrowLeft,
  Check,
  ChevronDown,
  Copy,
  FileText,
  Image,
  MoreHorizontal,
  Trash2,
  X,
} from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { Menu, type ItemMenu } from "../../comum/Menu";
import { confirmar } from "../../comum/Modal";
import { atualizarTicketComHistorico } from "../acoesKanban";
import {
  kanbanExcluirCard,
  type Card,
  kanbanModelosPromptAgente,
  type Ticket,
} from "../apiKanban";
import {
  ESFORCOS_AGENTE,
  MODELOS_AGENTE,
  montarPromptTicket,
  type IdEsforcoAgente,
  type IdModeloAgente,
} from "../agentesKanban";
import { BotaoAgents } from "../BotaoAgents";
import { useKanban } from "../ContextoKanban";

/** Uma vista na pilha de navegação do modal (ticket principal ou ticket vinculado). */
export interface VistaTicket {
  ticket: Ticket | null;
  caminhoQuadro: string;
  tituloQuadro?: string;
  ehPrincipal: boolean;
  cardId?: string;
  cardTitle?: string;
  cardKey?: string;
  cardLegado?: { card: Card; coluna: string };
}

export interface PropsCabecalhoTicket {
  vista: VistaTicket;
  colunas: readonly string[];
  podeVoltar: boolean;
  salvoRecente?: boolean;
  aoVoltar: () => void;
  aoFechar: () => void;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoAbrirNota: (caminhoNota: string) => Promise<void>;
  aoAposExcluirDoQuadro: () => Promise<void>;
}

/** Barra superior do modal do ticket: voltar, lista/status, chave, capa, menu "..." e fechar. */
export function CabecalhoTicket({
  vista,
  colunas,
  podeVoltar,
  salvoRecente = false,
  aoVoltar,
  aoFechar,
  aoAdotarTicket,
  aoAbrirNota,
  aoAposExcluirDoQuadro,
}: PropsCabecalhoTicket) {
  const { quadro, editavel, caminho, aplicarQuadro, recarregar, abrirCampo } = useKanban();

  const [menuStatusAberto, setMenuStatusAberto] = useState(false);
  const [menuMaisAberto, setMenuMaisAberto] = useState(false);

  const statusBtnRef = useRef<HTMLButtonElement>(null);
  const moreBtnRef = useRef<HTMLButtonElement>(null);

  const ticket = vista.ticket;
  const status = ticket ? ticket.status || colunas[0] || "" : "";
  const mesmoQuadro = vista.caminhoQuadro === caminho;
  const podeMover = editavel && mesmoQuadro;
  const chaveExibida = vista.ehPrincipal ? vista.cardKey || ticket?.key : ticket?.key;
  const tituloExibido = ticket?.title || vista.cardTitle || ticket?.fileTitle || "";

  async function moverParaColuna(col: string) {
    if (!ticket || !podeMover || col === status) return;
    try {
      const atualizado = await atualizarTicketComHistorico(ticket, vista.caminhoQuadro, {
        status: col,
      });
      aoAdotarTicket(atualizado);
      avisar(`Movido para "${col}".`, { tipo: "sucesso" });
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function excluirTicketDoQuadro() {
    if (!ticket || !editavel) return;
    const titulo = ticket.title || vista.cardTitle || ticket.fileTitle;
    const ok = await confirmar({
      titulo: "Confirmar exclusão",
      texto: `Excluir o ticket "${titulo}" do quadro?`,
      rotuloConfirmar: "Excluir",
      perigo: true,
    });
    if (!ok) return;

    try {
      const idOuTitulo = vista.ehPrincipal
        ? vista.cardId || ticket.fileTitle
        : ticket.fileTitle;
      const quadroAtualizado = await kanbanExcluirCard(
        vista.caminhoQuadro,
        ticket.status,
        idOuTitulo,
      );
      if (vista.caminhoQuadro === caminho) {
        aplicarQuadro(quadroAtualizado);
      }
      avisar(`Ticket "${titulo}" removido do quadro.`, { tipo: "info" });
      await aoAposExcluirDoQuadro();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  function copiarLink() {
    if (!ticket) return;
    const texto = `[[${ticket.fileTitle}|${tituloExibido}]]`;
    navigator.clipboard
      .writeText(texto)
      .then(() => avisar("Link copiado.", { tipo: "sucesso" }))
      .catch((err: unknown) =>
        avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" }),
      );
  }

  const itensStatus = useMemo<ItemMenu[]>(
    () =>
      colunas.map((col) => ({
        id: `col-${col}`,
        rotulo: col,
        marcado: col === status,
        aoClicar: () => {
          void moverParaColuna(col);
        },
      })),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [colunas, status, ticket?.filePath, vista.caminhoQuadro, podeMover],
  );

  const itensMais = useMemo<ItemMenu[]>(() => {
    if (!ticket) return [];
    return [
      {
        id: "capa",
        rotulo: "Capa",
        icone: Image,
        desabilitado: !editavel,
        aoClicar: () => abrirCampo("capa"),
      },
      {
        id: "abrir-nota",
        rotulo: "Abrir nota do ticket em Markdown",
        icone: FileText,
        aoClicar: () => {
          void aoAbrirNota(ticket.filePath);
        },
      },
      {
        id: "copiar-link",
        rotulo: "Copiar link do ticket",
        icone: Copy,
        aoClicar: copiarLink,
      },
      { tipo: "separador", id: "sep-excluir-ticket" },
      {
        id: "excluir-ticket",
        rotulo: "Excluir ticket do quadro",
        icone: Trash2,
        perigo: true,
        desabilitado: !editavel,
        aoClicar: () => {
          void excluirTicketDoQuadro();
        },
      },
    ];
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ticket?.filePath, ticket?.fileTitle, ticket?.status, tituloExibido, editavel]);

  return (
    <div className="ai-kanban-modal-topbar">
      <div className="ai-kanban-modal-topbar-left">
        {podeVoltar && (
          <button
            type="button"
            className="ai-kanban-modal-back-btn"
            aria-label="Voltar ao ticket anterior"
            title="Voltar ao ticket anterior"
            onClick={aoVoltar}
          >
            <span className="ai-kanban-modal-back-icon" aria-hidden>
              <ArrowLeft size={15} strokeWidth={1.75} />
            </span>
            <span>Voltar</span>
          </button>
        )}

        {ticket && (
          <button
            ref={statusBtnRef}
            type="button"
            className={`ai-kanban-modal-status-btn${podeMover ? "" : " is-disabled"}`}
            aria-haspopup="menu"
            aria-expanded={menuStatusAberto}
            aria-disabled={!podeMover}
            title={
              !mesmoQuadro
                ? "Este ticket está em outro quadro. Abra esse quadro para mudar a lista."
                : editavel
                  ? "Mover para a lista"
                  : "Somente leitura"
            }
            onClick={() => {
              if (!mesmoQuadro) {
                avisar(
                  "Este ticket está em outro quadro. Abra esse quadro para mudar a lista.",
                  { tipo: "info" },
                );
                return;
              }
              if (!editavel) return;
              setMenuStatusAberto((aberto) => !aberto);
            }}
          >
            <span className="ai-kanban-modal-status-prefix">na lista</span>
            <span className="ai-kanban-modal-status-name">{status}</span>
            {podeMover && (
              <span className="ai-kanban-modal-status-chevron" aria-hidden>
                <ChevronDown size={14} strokeWidth={1.75} />
              </span>
            )}
          </button>
        )}

        {(ticket || vista.cardLegado) && (
          <BotaoAgents
            variante="ticket"
            modeloInicial={
              MODELOS_AGENTE.find((m) => m.id === ticket?.agentModel)?.id as
                | IdModeloAgente
                | undefined
            }
            esforcoInicial={
              ESFORCOS_AGENTE.find((e) => e.id === ticket?.agentEffort)?.id as
                | IdEsforcoAgente
                | undefined
            }
            obterPrompt={async () =>
              montarPromptTicket(
                {
                  chave: chaveExibida,
                  titulo:
                    tituloExibido ||
                    vista.cardLegado?.card.rawText ||
                    vista.cardLegado?.card.title ||
                    "",
                  caminhoTicket: ticket?.filePath ?? null,
                  caminhoQuadro: vista.caminhoQuadro,
                  tituloQuadro: vista.tituloQuadro || quadro.title,
                },
                await kanbanModelosPromptAgente(),
              )
            }
          />
        )}

        {chaveExibida && (
          <span
            className="ai-kanban-modal-key-badge"
            title={`Chave do ticket: ${chaveExibida}`}
          >
            {chaveExibida}
          </span>
        )}

        {ticket?.jira && (
          <>
            <span className="ai-kanban-modal-jira-chip" title="Status no Jira">
              {ticket.jira.status ? `Jira: ${ticket.jira.status}` : "Jira"}
            </span>
            {ticket.jira.type && (
              <span className="ai-kanban-modal-jira-type" title="Tipo no Jira">
                {ticket.jira.type}
              </span>
            )}
          </>
        )}

        {!vista.ehPrincipal && vista.tituloQuadro && (
          <span className="ai-kanban-modal-board-name">
            {`Quadro: ${vista.tituloQuadro}`}
          </span>
        )}
      </div>

      <div className="ai-kanban-modal-topbar-actions">
        {salvoRecente && (
          <span className="ai-kanban-modal-saved-badge" role="status" aria-live="polite">
            <Check size={12} strokeWidth={1.75} aria-hidden />
            <span>Salvo</span>
          </span>
        )}
        {ticket && (
          <>
            <button
              type="button"
              className="ai-kanban-modal-icon-btn"
              aria-label="Capa do ticket"
              title="Capa do ticket"
              disabled={!editavel}
              onClick={() => abrirCampo("capa")}
            >
              <Image size={17} strokeWidth={1.75} aria-hidden />
            </button>

            <button
              ref={moreBtnRef}
              type="button"
              className="ai-kanban-modal-icon-btn"
              aria-label="Mais ações"
              title="Mais ações"
              aria-haspopup="menu"
              aria-expanded={menuMaisAberto}
              onClick={() => setMenuMaisAberto((aberto) => !aberto)}
            >
              <MoreHorizontal size={17} strokeWidth={1.75} aria-hidden />
            </button>
          </>
        )}

        <button
          type="button"
          className="ai-kanban-modal-icon-btn"
          aria-label="Fechar (Esc)"
          title="Fechar (Esc)"
          onClick={aoFechar}
        >
          <X size={17} strokeWidth={1.75} aria-hidden />
        </button>
      </div>

      {ticket && (
        <>
          <Menu
            aberto={menuStatusAberto}
            ancora={statusBtnRef.current}
            itens={itensStatus}
            rotuloAcessivel="Mover para a lista"
            aoFechar={() => setMenuStatusAberto(false)}
          />
          <Menu
            aberto={menuMaisAberto}
            ancora={moreBtnRef.current}
            itens={itensMais}
            rotuloAcessivel="Mais ações"
            aoFechar={() => setMenuMaisAberto(false)}
          />
        </>
      )}
    </div>
  );
}
