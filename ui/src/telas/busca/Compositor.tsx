import { useId, useLayoutEffect, type KeyboardEvent, type RefObject } from "react";
import { SendHorizontal, Square } from "lucide-react";
import type { Escopo, EstadoBusca, Motor } from "./apiBusca";
import { SeletorEscopo, SeletorMotor } from "./Seletores";
import { ComDitado } from "../../ditado/BotaoDitado";

/**
 * Compositor da busca (AIE-61): um bloco arredondado com o campo da pergunta, que cresce até um
 * limite, e no rodapé dele o escopo, o motor, a dica de atalhos e o botão que vira "Parar".
 */
export function Compositor({
  campoRef,
  valor,
  aoMudarValor,
  aoEnviar,
  aoParar,
  enviando,
  podeEnviar,
  semEstado,
  escopo,
  aoMudarEscopo,
  motor,
  estado,
  aoMudarMotor,
}: {
  campoRef: RefObject<HTMLTextAreaElement | null>;
  valor: string;
  aoMudarValor: (texto: string) => void;
  aoEnviar: () => void;
  aoParar: () => void;
  enviando: boolean;
  podeEnviar: boolean;
  /** O estado do app ainda não chegou: o campo fica desabilitado. */
  semEstado: boolean;
  escopo: Escopo;
  aoMudarEscopo: (escopo: Escopo) => void;
  motor: Motor;
  estado: EstadoBusca | null;
  aoMudarMotor: (motor: Motor) => void;
}) {
  const idCampo = useId();

  // O campo cresce com o texto até o limite do CSS (max-height) e depois rola por dentro. O CSS faz
  // isso sozinho com `field-sizing: content`; sem ele (WebView antigo), a altura vem da rolagem.
  useLayoutEffect(() => {
    const campo = campoRef.current;
    if (campo === null || CSS.supports("field-sizing", "content")) return;
    campo.style.height = "auto";
    campo.style.height = `${campo.scrollHeight}px`;
  }, [valor, campoRef, semEstado]);

  function aoTeclar(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      if (podeEnviar) aoEnviar();
    }
  }

  return (
    <div className="busca-compositor">
      <label htmlFor={idCampo} className="so-leitor">
        Sua pergunta
      </label>
      <ComDitado>
        <textarea
          id={idCampo}
          ref={campoRef}
          className="busca-campo"
          rows={1}
          placeholder="Pergunte o que quer encontrar"
          value={valor}
          disabled={semEstado}
          onChange={(e) => aoMudarValor(e.target.value)}
          onKeyDown={aoTeclar}
        />
      </ComDitado>
      <div className="busca-compositor-rodape">
        <div className="busca-compositor-controles">
          <SeletorEscopo escopo={escopo} aoMudar={aoMudarEscopo} desabilitado={enviando || semEstado} />
          {estado !== null && <SeletorMotor motor={motor} estado={estado} aoMudar={aoMudarMotor} desabilitado={enviando} />}
        </div>
        <span className="busca-dica-atalhos">
          <kbd>Enter</kbd> envia · <kbd>Shift</kbd>+<kbd>Enter</kbd> quebra a linha
        </span>
        {enviando ? (
          <button type="button" className="botao busca-enviar" onClick={aoParar}>
            <Square className="icone-sm" aria-hidden />
            Parar
          </button>
        ) : (
          <button type="button" className="botao botao-primario busca-enviar" disabled={!podeEnviar} onClick={aoEnviar}>
            <SendHorizontal className="icone-sm" aria-hidden />
            Enviar
          </button>
        )}
      </div>
    </div>
  );
}
