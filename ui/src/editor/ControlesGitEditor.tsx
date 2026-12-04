import { useState } from "react";
import { undo } from "@codemirror/commands";
import type { EditorView } from "@codemirror/view";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  Check,
  CheckCircle2,
  Copy,
  History,
  Plus,
  RotateCcw,
  Undo2,
  X,
} from "lucide-react";
import {
  gitEditorMarcarResolvido,
  gitTrecho,
  type ContextoGitEditor,
  type LinhaBlameEditor,
  type TrechoDiff,
} from "../git/apiGit";
import { Modal } from "../componentes/Modal";
import { avisar } from "../telas/comum/avisos";
import { resolverTodosConflitos } from "./gitConflitos";
import { navegarTrechoGit } from "./gitMarcas";

export function BannerConflitosGitEditor({
  visao,
  contexto,
  qtdConflitos,
  tinhaConflito,
  aoSalvarAntes,
  aoMarcarResolvido,
}: {
  visao: EditorView | null;
  contexto: ContextoGitEditor | null;
  qtdConflitos: number;
  tinhaConflito: boolean;
  aoSalvarAntes: () => Promise<boolean>;
  aoMarcarResolvido: () => void;
}) {
  const [marcando, setMarcando] = useState(false);

  if (qtdConflitos === 0 && !tinhaConflito) return null;

  async function marcarResolvido() {
    if (!contexto?.repositorio_id || !contexto.caminho_relativo) return;
    setMarcando(true);
    try {
      await aoSalvarAntes();
      await gitEditorMarcarResolvido(contexto.repositorio_id, contexto.caminho_relativo);
      avisar("Arquivo marcado como resolvido (preparado para commit).", { tipo: "sucesso" });
      aoMarcarResolvido();
    } catch (e) {
      avisar(typeof e === "string" ? e : "Não foi possível marcar o arquivo como resolvido.", {
        tipo: "erro",
      });
    } finally {
      setMarcando(false);
    }
  }

  return (
    <div
      className={`banner-editor${qtdConflitos > 0 ? " banner-editor-alerta" : ""}`}
      role="region"
      aria-label="Resolução de conflitos Git"
    >
      {qtdConflitos > 0 ? (
        <>
          <AlertTriangle aria-hidden />
          <span>
            <strong>{qtdConflitos}</strong> bloco(s) de conflito pendente(s) neste arquivo.
          </span>
          <button
            type="button"
            className="botao"
            disabled={!visao}
            onClick={() => visao && resolverTodosConflitos(visao, "meu")}
          >
            Manter todos os meus
          </button>
          <button
            type="button"
            className="botao"
            disabled={!visao}
            onClick={() => visao && resolverTodosConflitos(visao, "recebido")}
          >
            Manter todos os recebidos
          </button>
          <button
            type="button"
            className="botao"
            disabled={!visao}
            title="Coloca o meu trecho primeiro e o recebido logo abaixo em todos os blocos"
            onClick={() => visao && resolverTodosConflitos(visao, "ambos")}
          >
            Manter todos os dois
          </button>
          <button
            type="button"
            className="botao"
            disabled={!visao}
            title="Desfazer última resolução (Ctrl+Z)"
            onClick={() => visao && undo(visao)}
          >
            <Undo2 size={13} strokeWidth={1.75} aria-hidden /> Desfazer
          </button>
        </>
      ) : (
        <>
          <CheckCircle2 aria-hidden />
          <span>Todos os blocos de conflito foram resolvidos.</span>
          <button
            type="button"
            className="botao"
            disabled={!visao}
            title="Desfazer última resolução (Ctrl+Z)"
            onClick={() => visao && undo(visao)}
          >
            <Undo2 size={13} strokeWidth={1.75} aria-hidden /> Desfazer
          </button>
          {contexto?.em_repositorio && (
            <button
              type="button"
              className="botao botao-primario"
              disabled={marcando}
              onClick={() => void marcarResolvido()}
            >
              {marcando ? "Marcando..." : "Marcar como resolvido"}
            </button>
          )}
        </>
      )}
    </div>
  );
}

export function PopoverTrechoEditor({
  trecho,
  x,
  y,
  visao,
  contexto,
  aoFechar,
  aoAtualizar,
}: {
  trecho: TrechoDiff;
  x: number;
  y: number;
  visao: EditorView | null;
  contexto: ContextoGitEditor;
  aoFechar: () => void;
  aoAtualizar: () => void;
}) {
  const [ocupado, setOcupado] = useState(false);
  const [confirmandoDesfazer, setConfirmandoDesfazer] = useState(false);

  async function executar(acao: "preparar" | "desfazer") {
    if (!contexto.repositorio_id) return;
    setOcupado(true);
    try {
      await gitTrecho(contexto.repositorio_id, trecho.patch, acao);
      avisar(
        acao === "preparar" ? "Trecho preparado (stage)." : "Trecho desfeito no arquivo.",
        { tipo: "sucesso" },
      );
      setConfirmandoDesfazer(false);
      aoFechar();
      aoAtualizar();
    } catch (e) {
      avisar(typeof e === "string" ? e : "Falha ao executar ação no trecho.", { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  const left = Math.min(Math.max(12, x + 12), window.innerWidth - 440);
  const top = Math.min(Math.max(12, y + 8), window.innerHeight - 280);

  return (
    <>
      <div
        className="git-editor-popover"
        style={{ left, top }}
        role="dialog"
        aria-label="Prévia do trecho alterado"
      >
        <div className="git-editor-popover-cab">
          <span className="git-mono">{trecho.cabecalho}</span>
          <div className="git-grupo-botoes">
            <button
              type="button"
              className="git-btn-icone"
              title="Trecho anterior"
              onClick={() => visao && navegarTrechoGit(visao, -1)}
            >
              <ArrowUp size={13} strokeWidth={1.75} aria-hidden />
            </button>
            <button
              type="button"
              className="git-btn-icone"
              title="Próximo trecho"
              onClick={() => visao && navegarTrechoGit(visao, 1)}
            >
              <ArrowDown size={13} strokeWidth={1.75} aria-hidden />
            </button>
            <button
              type="button"
              className="git-btn-icone"
              aria-label="Fechar"
              onClick={aoFechar}
            >
              <X size={13} strokeWidth={1.75} aria-hidden />
            </button>
          </div>
        </div>
        <pre className="git-editor-popover-diff">
          {trecho.linhas.map((l, i) => (
            <div
              key={i}
              className={
                l.tipo === "adicionada"
                  ? "git-diff-add"
                  : l.tipo === "removida"
                    ? "git-diff-del"
                    : undefined
              }
            >
              {l.tipo === "adicionada" ? "+" : l.tipo === "removida" ? "−" : " "}
              {l.texto}
            </div>
          ))}
        </pre>
        <div className="git-editor-popover-acoes">
          <button
            type="button"
            className="botao botao-primario"
            disabled={ocupado}
            onClick={() => void executar("preparar")}
          >
            <Plus size={13} strokeWidth={1.75} aria-hidden /> Preparar trecho
          </button>
          <button
            type="button"
            className="botao botao-perigo"
            disabled={ocupado}
            onClick={() => setConfirmandoDesfazer(true)}
          >
            <RotateCcw size={13} strokeWidth={1.75} aria-hidden /> Desfazer trecho
          </button>
        </div>
      </div>

      {confirmandoDesfazer && (
        <Modal
          papel="alertdialog"
          rotulo="Desfazer trecho"
          aoFechar={() => {
            if (!ocupado) setConfirmandoDesfazer(false);
          }}
        >
          <p className="descricao">
            Desfazer apenas este trecho? A alteração local nestas linhas será revertida.
          </p>
          <div className="linha-botoes">
            <button
              type="button"
              className="botao"
              disabled={ocupado}
              onClick={() => setConfirmandoDesfazer(false)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-perigo"
              disabled={ocupado}
              onClick={() => void executar("desfazer")}
            >
              {ocupado ? "Desfazendo..." : "Desfazer trecho"}
            </button>
          </div>
        </Modal>
      )}
    </>
  );
}

export function PopoverBlameEditor({
  info,
  x,
  y,
  aoFechar,
}: {
  info: LinhaBlameEditor;
  x: number;
  y: number;
  aoFechar: () => void;
}) {
  const [copiado, setCopiado] = useState(false);

  const left = Math.min(Math.max(12, x + 12), window.innerWidth - 360);
  const top = Math.min(Math.max(12, y + 8), window.innerHeight - 220);

  async function copiarHash() {
    try {
      await navigator.clipboard.writeText(info.hash);
      setCopiado(true);
      avisar(`Hash ${info.hash_curto} copiado.`, { tipo: "info" });
      window.setTimeout(() => setCopiado(false), 1500);
    } catch {
      avisar("Não foi possível copiar o hash.", { tipo: "erro" });
    }
  }

  function verNoHistorico() {
    window.dispatchEvent(
      new CustomEvent("aie:git-abrir-commit", { detail: { hash: info.hash } }),
    );
    aoFechar();
  }

  const dataFormatada = info.nao_commitada
    ? "Ainda não commitada"
    : (() => {
        const d = new Date(info.data_iso);
        return Number.isNaN(d.getTime()) ? info.data_curta : d.toLocaleString("pt-BR");
      })();

  return (
    <div
      className="git-editor-popover"
      style={{ left, top }}
      role="dialog"
      aria-label="Detalhes de autoria (Blame)"
    >
      <div className="git-editor-popover-cab">
        <strong>{info.autor}</strong>
        <button type="button" className="git-btn-icone" aria-label="Fechar" onClick={aoFechar}>
          <X size={13} strokeWidth={1.75} aria-hidden />
        </button>
      </div>
      <div className="git-editor-popover-corpo">
        <div className="git-campo-ajuda">{dataFormatada}</div>
        <p style={{ margin: "var(--space-1) 0" }}>{info.resumo}</p>
        {!info.nao_commitada && (
          <div className="git-mono" style={{ fontSize: "12px", color: "var(--text-muted)" }}>
            {info.hash_curto}
          </div>
        )}
      </div>
      {!info.nao_commitada && (
        <div className="git-editor-popover-acoes">
          <button type="button" className="botao" onClick={() => void copiarHash()}>
            {copiado ? (
              <Check size={13} strokeWidth={1.75} aria-hidden />
            ) : (
              <Copy size={13} strokeWidth={1.75} aria-hidden />
            )}
            {copiado ? "Copiado" : "Copiar hash"}
          </button>
          <button type="button" className="botao" onClick={verNoHistorico}>
            <History size={13} strokeWidth={1.75} aria-hidden /> Ver no histórico
          </button>
        </div>
      )}
    </div>
  );
}
