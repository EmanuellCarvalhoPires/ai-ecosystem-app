import { Eye, EyeOff } from "lucide-react";

interface Props {
  visivel: boolean;
  aoAlternar: () => void;
  rotuloMostrar?: string;
  rotuloOcultar?: string;
}

/** Botão acessível por teclado para alternar a visibilidade de um campo de senha. */
export function BotaoMostrarSenha({
  visivel,
  aoAlternar,
  rotuloMostrar = "Mostrar senha",
  rotuloOcultar = "Ocultar senha",
}: Props) {
  const rotulo = visivel ? rotuloOcultar : rotuloMostrar;
  return (
    <button
      className="botao-mostrar-senha"
      type="button"
      aria-label={rotulo}
      aria-pressed={visivel}
      title={rotulo}
      onClick={aoAlternar}
    >
      {visivel ? (
        <EyeOff size={16} strokeWidth={1.75} aria-hidden />
      ) : (
        <Eye size={16} strokeWidth={1.75} aria-hidden />
      )}
    </button>
  );
}
