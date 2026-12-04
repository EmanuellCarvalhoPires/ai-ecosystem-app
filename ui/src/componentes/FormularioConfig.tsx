import type { ReactNode } from "react";
import { Save, Undo2 } from "lucide-react";
import { Retorno } from "./Retorno";
import type { FormularioConfig as EstadoFormulario } from "./useFormularioConfig";

/**
 * `<form>` real de uma seção de Configurações: Enter salva, e a barra de salvar fica
 * fixa no rodapé da seção com o estado "alterações não salvas", Descartar e Salvar.
 */
export function FormularioConfig<T extends object>({
  formulario,
  children,
  rotuloSalvar = "Salvar alterações",
  motivoDesabilitado,
}: {
  formulario: EstadoFormulario<T>;
  children: ReactNode;
  rotuloSalvar?: string;
  /** Texto visível quando o formulário não pode ser salvo por outro motivo (ex.: carregando). */
  motivoDesabilitado?: string;
}) {
  const { sujo, salvando, carregado, retorno } = formulario;
  const situacao = !carregado
    ? "Carregando a configuração..."
    : sujo
      ? "Alterações não salvas."
      : "Nenhuma alteração pendente.";

  return (
    <form className="formulario-config" noValidate onSubmit={(e) => void formulario.enviar(e)}>
      {children}
      <div className="barra-salvar" role="region" aria-label="Salvar alterações">
        <div className="barra-salvar-texto">
          <p className={sujo ? "barra-salvar-situacao barra-salvar-sujo" : "barra-salvar-situacao"}>
            {sujo && <span className="ponto-alteracao" aria-hidden />}
            {situacao}
            {motivoDesabilitado ? ` ${motivoDesabilitado}` : ""}
          </p>
          <Retorno retorno={retorno} />
        </div>
        {sujo && (
          <button className="botao" type="button" disabled={salvando} onClick={formulario.descartar}>
            <Undo2 className="icone-sm" strokeWidth={1.75} aria-hidden />
            Descartar
          </button>
        )}
        <button className="botao botao-primario" type="submit" disabled={!sujo || salvando || !carregado}>
          <Save className="icone-sm" strokeWidth={1.75} aria-hidden />
          {salvando ? "Salvando..." : rotuloSalvar}
        </button>
      </div>
    </form>
  );
}
