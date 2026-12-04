import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { mensagemDeErro } from "../../../api";
import { avisar } from "../../comum/avisos";
import { Modal } from "../../comum/Modal";
import { kanbanDefinirChave } from "../apiKanban";
import { TAMANHO_MAXIMO_CHAVE, validarFormatoChave } from "../chaveQuadro";
import { useKanban } from "../ContextoKanban";

export interface PropsModalChaveQuadro {
  aoFechar: () => void;
}

/** Diálogo para definir a chave (prefixo dos tickets) deste quadro Kanban. */
export function ModalChaveQuadro({ aoFechar }: PropsModalChaveQuadro) {
  const { quadro, caminho, aplicarQuadro } = useKanban();
  const chaveAtual = (quadro.key ?? "").trim().toUpperCase();
  const [valor, setValor] = useState(chaveAtual);
  const [salvando, setSalvando] = useState(false);
  const [erroServidor, setErroServidor] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const idCampo = useId();

  useEffect(() => {
    const t = window.setTimeout(() => {
      inputRef.current?.focus();
      inputRef.current?.select();
    }, 0);
    return () => window.clearTimeout(t);
  }, []);

  const validacao = validarFormatoChave(valor);
  const exemplo = validarFormatoChave(chaveAtual).ok ? chaveAtual : "PROJ";

  let mensagemStatus: string;
  let statusErro = false;
  if (erroServidor) {
    mensagemStatus = erroServidor;
    statusErro = true;
  } else if (!validacao.ok) {
    mensagemStatus = validacao.mensagem;
    statusErro = true;
  } else if (validacao.chave === chaveAtual) {
    mensagemStatus = "Esta já é a chave do quadro.";
  } else {
    mensagemStatus = `A chave "${validacao.chave}" pode ser usada.`;
  }

  async function aoSalvar(e?: FormEvent) {
    e?.preventDefault();
    if (salvando || !validacao.ok) return;
    setSalvando(true);
    setErroServidor(null);
    try {
      const atualizado = await kanbanDefinirChave(caminho, validacao.chave);
      aplicarQuadro(atualizado);
      avisar(`Chave do quadro definida como "${validacao.chave}".`, { tipo: "sucesso" });
      aoFechar();
    } catch (err) {
      const msg = mensagemDeErro(err);
      setErroServidor(msg);
      avisar(msg, { tipo: "erro" });
    } finally {
      setSalvando(false);
    }
  }

  return (
    <Modal
      titulo="Chave do quadro"
      largura={440}
      classeModal="ai-kanban-dialog ai-kanban-dialog-sm ai-kanban-key-modal"
      aoFechar={aoFechar}
      rodape={
        <>
          <button
            type="button"
            className="ai-kanban-btn-secondary"
            onClick={aoFechar}
            disabled={salvando}
          >
            Cancelar
          </button>
          <button
            type="button"
            className="ai-kanban-btn-primary"
            disabled={!validacao.ok || salvando}
            onClick={() => void aoSalvar()}
          >
            {salvando ? "Salvando..." : "Salvar"}
          </button>
        </>
      }
    >
      <form onSubmit={(e) => void aoSalvar(e)}>
        <p>
          A chave é o prefixo dos tickets deste quadro (por exemplo, {exemplo}-1). Cada quadro
          precisa de uma chave própria, de 1 a {TAMANHO_MAXIMO_CHAVE} letras.
        </p>
        <p className="ai-kanban-key-note">
          Os tickets que já existem mantêm a chave atual. A nova chave vale apenas para os próximos
          tickets criados.
        </p>

        <div className="ai-kanban-key-field">
          <label htmlFor={idCampo}>Chave</label>
          <input
            ref={inputRef}
            id={idCampo}
            type="text"
            className="ai-kanban-key-input"
            maxLength={TAMANHO_MAXIMO_CHAVE}
            placeholder="Ex.: PROJ"
            autoComplete="off"
            spellCheck={false}
            value={valor}
            onChange={(e) => {
              setErroServidor(null);
              setValor(e.target.value);
            }}
          />
        </div>

        <div
          className={`ai-kanban-key-status ${statusErro ? "is-error" : "is-ok"}`}
          aria-live="polite"
        >
          {mensagemStatus}
        </div>
      </form>
    </Modal>
  );
}
