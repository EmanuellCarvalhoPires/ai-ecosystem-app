import { useCallback, useId } from "react";
import { createRoot } from "react-dom/client";
import { TriangleAlert } from "lucide-react";
import { Modal } from "./Modal";

/** Opções da confirmação. */
export interface OpcoesConfirmacao {
  /** Título curto da janela (padrão: "Confirmar ação"). */
  titulo?: string;
  /** Texto com o efeito da ação. Quebras de linha são preservadas. */
  mensagem: string;
  /** Rótulo do botão que confirma (padrão: "Confirmar"). */
  rotuloConfirmar?: string;
  /** Rótulo do botão que cancela (padrão: "Cancelar"). */
  rotuloCancelar?: string;
  /** Ação destrutiva ou irreversível: o botão seguro ganha o destaque. */
  perigosa?: boolean;
}

interface PropsDialogo extends OpcoesConfirmacao {
  aoResponder: (confirmado: boolean) => void;
}

function Dialogo({
  titulo = "Confirmar ação",
  mensagem,
  rotuloConfirmar = "Confirmar",
  rotuloCancelar = "Cancelar",
  perigosa = false,
  aoResponder,
}: PropsDialogo) {
  const idTitulo = useId();
  const idTexto = useId();
  const fechar = useCallback(() => aoResponder(false), [aoResponder]);

  // Foco inicial no botão seguro (Cancelar); Esc cancela; o foco volta a quem o tinha (ver Modal).
  return (
    <Modal
      papel="alertdialog"
      nivel="dialogo"
      idTitulo={idTitulo}
      idDescricao={idTexto}
      aoFechar={fechar}
      focoInicial="[data-foco-inicial]"
    >
      <div className="grupo-titulo">
        <span className="selo-icone">
          <TriangleAlert className="icone-lg" strokeWidth={1.75} aria-hidden />
        </span>
        <h2 id={idTitulo}>{titulo}</h2>
        <p id={idTexto} className="aviso texto-quebra-linhas">
          {mensagem}
        </p>
      </div>
      <div className="linha-botoes linha-botoes-fim">
        <button
          data-foco-inicial
          className={perigosa ? "botao botao-primario" : "botao"}
          type="button"
          onClick={() => aoResponder(false)}
        >
          {rotuloCancelar}
        </button>
        <button
          className={perigosa ? "botao" : "botao botao-primario"}
          type="button"
          onClick={() => aoResponder(true)}
        >
          {rotuloConfirmar}
        </button>
      </div>
    </Modal>
  );
}

/**
 * Pede confirmação ao usuário e resolve com `true` (confirmou) ou `false` (cancelou ou Esc).
 * Substitui `window.confirm`, que no Tauri é assíncrono e nunca bloqueia.
 * Use sempre com `await`: `if (!(await confirmar({ ... }))) return;`
 */
export function confirmar(opcoes: OpcoesConfirmacao): Promise<boolean> {
  return new Promise<boolean>((resolver) => {
    const destino = document.createElement("div");
    document.body.appendChild(destino);
    const raiz = createRoot(destino);
    let respondido = false;

    function responder(confirmado: boolean) {
      if (respondido) return;
      respondido = true;
      raiz.unmount();
      destino.remove();
      resolver(confirmado);
    }

    raiz.render(<Dialogo {...opcoes} aoResponder={responder} />);
  });
}
