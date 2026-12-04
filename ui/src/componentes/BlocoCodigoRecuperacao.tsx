import { useState, type KeyboardEvent, type RefObject } from "react";
import { Check, Copy, Download } from "lucide-react";
import { mensagemDeErro, salvarCodigoRecuperacao } from "../api";
import { ROTULO_CONFIRMACAO_CODIGO } from "../telas/entrada";

interface Props {
  codigo: string;
  confirmado: boolean;
  aoMudarConfirmado: (confirmado: boolean) => void;
  desabilitado?: boolean;
  refBotaoCopiar?: RefObject<HTMLButtonElement | null>;
  refCheckbox?: RefObject<HTMLInputElement | null>;
  aoErro?: (mensagem: string | null) => void;
  aoConfirmarPorTeclado?: () => void;
}

/**
 * Bloco reutilizável que exibe o código de recuperação com as ações "Copiar",
 * "Salvar em arquivo" e a caixa de confirmação explícita antes de prosseguir.
 */
export function BlocoCodigoRecuperacao({
  codigo,
  confirmado,
  aoMudarConfirmado,
  desabilitado = false,
  refBotaoCopiar,
  refCheckbox,
  aoErro,
  aoConfirmarPorTeclado,
}: Props) {
  const [copiado, setCopiado] = useState(false);
  const [salvoEmArquivo, setSalvoEmArquivo] = useState(false);
  const [salvando, setSalvando] = useState(false);
  const [avisoCopia, setAvisoCopia] = useState<string | null>(null);
  const [statusLeitor, setStatusLeitor] = useState("");

  async function copiar() {
    setAvisoCopia(null);
    aoErro?.(null);
    try {
      await navigator.clipboard.writeText(codigo);
      setCopiado(true);
      setStatusLeitor("Código de recuperação copiado para a área de transferência.");
    } catch {
      setAvisoCopia("Não consegui copiar automaticamente. Selecione o código acima e use Ctrl+C, ou salve em arquivo.");
    }
  }

  async function salvarEmArquivo() {
    if (salvando || desabilitado) return;
    setAvisoCopia(null);
    aoErro?.(null);
    setSalvando(true);
    try {
      const salvou = await salvarCodigoRecuperacao(codigo);
      if (salvou) {
        setSalvoEmArquivo(true);
        setStatusLeitor("Código de recuperação salvo em arquivo.");
      }
    } catch (e) {
      const msg = mensagemDeErro(e);
      setAvisoCopia(msg);
      aoErro?.(msg);
    } finally {
      setSalvando(false);
    }
  }

  function aoTeclarCheckbox(evento: KeyboardEvent<HTMLInputElement>) {
    if (evento.key !== "Enter") return;
    evento.preventDefault();
    if (confirmado) {
      aoConfirmarPorTeclado?.();
    } else {
      aoErro?.("Marque a confirmação de que você guardou o código antes de continuar.");
    }
  }

  return (
    <div className="bloco-codigo-recuperacao">
      <pre className="codigo-recuperacao-valor mono" aria-label="Código de recuperação">
        {codigo}
      </pre>
      <div className="linha-botoes">
        <button
          ref={refBotaoCopiar}
          data-foco-inicial
          className="botao"
          type="button"
          disabled={desabilitado}
          onClick={() => void copiar()}
        >
          {copiado ? (
            <Check size={16} strokeWidth={1.75} aria-hidden />
          ) : (
            <Copy size={16} strokeWidth={1.75} aria-hidden />
          )}
          {copiado ? "Copiado!" : "Copiar"}
        </button>
        <button
          className="botao"
          type="button"
          disabled={desabilitado || salvando}
          onClick={() => void salvarEmArquivo()}
        >
          {salvoEmArquivo ? (
            <Check size={16} strokeWidth={1.75} aria-hidden />
          ) : (
            <Download size={16} strokeWidth={1.75} aria-hidden />
          )}
          {salvando ? "Salvando..." : salvoEmArquivo ? "Salvo em arquivo" : "Salvar em arquivo"}
        </button>
      </div>
      {avisoCopia && (
        <p className="erro" role="alert">
          {avisoCopia}
        </p>
      )}
      <label className="opcao-confirmacao-codigo">
        <input
          ref={refCheckbox}
          type="checkbox"
          checked={confirmado}
          disabled={desabilitado}
          onChange={(e) => {
            aoErro?.(null);
            aoMudarConfirmado(e.target.checked);
          }}
          onKeyDown={aoTeclarCheckbox}
        />
        <span>{ROTULO_CONFIRMACAO_CODIGO}</span>
      </label>
      <span className="visualmente-oculto" role="status">
        {statusLeitor}
      </span>
    </div>
  );
}
