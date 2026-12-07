import { EVENTO_ESTADO } from "../../api";
import { useEventoTauri } from "../../estado/armazem";

/** Texto de "carregando" anunciado aos leitores de tela. */
export function Carregando({ texto = "Carregando..." }: { texto?: string }) {
  return (
    <p className="legenda carregando" role="status">
      {texto}
    </p>
  );
}

/** Roda `aoMudar` toda vez que o núcleo avisa que o estado mudou (a função pode mudar sem reinscrever). */
export function useAoMudarEstado(aoMudar: () => void): void {
  useEventoTauri(EVENTO_ESTADO, aoMudar);
}
