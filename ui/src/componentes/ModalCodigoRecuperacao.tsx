import { useCallback, useRef, useState } from "react";
import { KeyRound } from "lucide-react";
import { BlocoCodigoRecuperacao } from "./BlocoCodigoRecuperacao";
import { Modal } from "./Modal";
import { podeConfirmarCodigoGuardado } from "../telas/entrada";

interface Props {
  codigo: string;
  /** Chamado quando o usuário confirma explicitamente que guardou o código. */
  aoFechar: () => void;
  idTitulo: string;
}

/**
 * Modal do código de recuperação.
 * Foco inicial em "Copiar". Exige confirmação explícita de que o código foi guardado
 * antes de concluir (inclusive ao pressionar Esc).
 */
export function ModalCodigoRecuperacao({ codigo, aoFechar, idTitulo }: Props) {
  const [confirmado, setConfirmado] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const botaoCopiar = useRef<HTMLButtonElement>(null);
  const checkboxConfirmar = useRef<HTMLInputElement>(null);

  const tentarConcluir = useCallback(() => {
    if (!podeConfirmarCodigoGuardado(codigo, confirmado)) {
      setErro("Marque a confirmação de que você guardou o código antes de fechar.");
      checkboxConfirmar.current?.focus();
      return;
    }
    setErro(null);
    aoFechar();
  }, [codigo, confirmado, aoFechar]);

  const aoEsc = useCallback(() => {
    if (podeConfirmarCodigoGuardado(codigo, confirmado)) {
      aoFechar();
    } else {
      setErro("Marque a confirmação de que você guardou o código antes de fechar.");
      (checkboxConfirmar.current ?? botaoCopiar.current)?.focus();
    }
  }, [codigo, confirmado, aoFechar]);

  return (
    <Modal idTitulo={idTitulo} aoFechar={tentarConcluir} aoEsc={aoEsc}>
      <div className="grupo-titulo">
        <span className="selo-icone">
          <KeyRound className="icone-lg" strokeWidth={1.75} aria-hidden />
        </span>
        <h2 id={idTitulo}>Código de recuperação</h2>
        <p className="aviso">
          Guarde este código em local seguro. Ele não será exibido novamente após fechar esta janela.
        </p>
      </div>
      <BlocoCodigoRecuperacao
        codigo={codigo}
        confirmado={confirmado}
        aoMudarConfirmado={setConfirmado}
        refBotaoCopiar={botaoCopiar}
        refCheckbox={checkboxConfirmar}
        aoErro={setErro}
        aoConfirmarPorTeclado={tentarConcluir}
      />
      <div className="linha-erro" aria-live="polite">
        {erro && (
          <p className="erro" role="alert">
            {erro}
          </p>
        )}
      </div>
      <div className="linha-botoes linha-botoes-fim">
        <button
          className="botao botao-primario"
          type="button"
          disabled={!podeConfirmarCodigoGuardado(codigo, confirmado)}
          onClick={tentarConcluir}
        >
          Já guardei
        </button>
      </div>
    </Modal>
  );
}
