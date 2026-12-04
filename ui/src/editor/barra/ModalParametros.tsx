// Modal genérico de parâmetros das ferramentas de texto: um campo por parâmetro,
// preenchido com o valor padrão; Enter confirma. Usa o `Modal`
// genérico; quem chama devolve o foco ao editor (por isso `devolverFoco={false}`).
import { useId, useState, type FormEvent } from "react";
import { Modal } from "../../componentes/Modal";

/** Definição de um parâmetro pedido no modal. */
export interface ParametroModal {
  nome: string;
  rotulo: string;
  padrao: string;
}

function FormularioParametros({
  titulo,
  parametros,
  aoCancelar,
  aoConfirmar,
}: {
  titulo: string;
  parametros: ParametroModal[];
  aoCancelar: () => void;
  aoConfirmar: (valores: Record<string, string>) => void;
}) {
  const [valores, setValores] = useState<Record<string, string>>(() =>
    Object.fromEntries(parametros.map((p) => [p.nome, p.padrao])),
  );
  const idTitulo = useId();

  function confirmar(evento: FormEvent) {
    evento.preventDefault();
    aoConfirmar(valores);
  }

  return (
    <Modal idTitulo={idTitulo} aoFechar={aoCancelar} fecharNoFundo devolverFoco={false}>
        <h2 id={idTitulo}>{titulo}</h2>
        <form className="modal-formulario" onSubmit={confirmar}>
          {parametros.map((parametro, indice) => (
            <label key={parametro.nome} className="grupo-campo">
              <span className="rotulo">{parametro.rotulo}</span>
              <input
                type="text"
                className="campo"
                autoFocus={indice === 0}
                value={valores[parametro.nome] ?? ""}
                onChange={(e) => setValores((atual) => ({ ...atual, [parametro.nome]: e.target.value }))}
              />
            </label>
          ))}
          <div className="linha-botoes">
            <button type="button" className="botao" onClick={aoCancelar}>
              Cancelar
            </button>
            <button type="submit" className="botao botao-primario">
              Confirmar
            </button>
          </div>
        </form>
    </Modal>
  );
}

/** Modal com um campo de texto por parâmetro. */
export function ModalParametros({
  aberto,
  titulo,
  parametros,
  aoCancelar,
  aoConfirmar,
}: {
  aberto: boolean;
  titulo: string;
  parametros: ParametroModal[];
  aoCancelar: () => void;
  aoConfirmar: (valores: Record<string, string>) => void;
}) {
  if (!aberto) return null;
  return (
    <FormularioParametros
      titulo={titulo}
      parametros={parametros}
      aoCancelar={aoCancelar}
      aoConfirmar={aoConfirmar}
    />
  );
}
