// Modal de inserção de link: gera `[texto](url "título")`. Usa o `Modal`
// genérico; quem chama devolve o foco ao editor (por isso `devolverFoco={false}`).
import { useId, useState, type FormEvent } from "react";
import { Modal } from "../../componentes/Modal";

/** Valores confirmados no modal de link. */
export interface ValoresLink {
  texto: string;
  url: string;
  titulo: string;
}

function FormularioLink({
  textoInicial,
  aoCancelar,
  aoConfirmar,
}: {
  textoInicial: string;
  aoCancelar: () => void;
  aoConfirmar: (valores: ValoresLink) => void;
}) {
  const [texto, setTexto] = useState(textoInicial);
  const [url, setUrl] = useState("");
  const [titulo, setTitulo] = useState("");
  const idTitulo = useId();
  const urlVazia = url.trim() === "";

  function confirmar(evento: FormEvent) {
    evento.preventDefault();
    if (urlVazia) return;
    aoConfirmar({ texto, url: url.trim(), titulo });
  }

  return (
    <Modal idTitulo={idTitulo} aoFechar={aoCancelar} fecharNoFundo devolverFoco={false}>
        <h2 id={idTitulo}>Inserir link</h2>
        <form className="modal-formulario" onSubmit={confirmar}>
          <label className="grupo-campo">
            <span className="rotulo">Texto</span>
            <input
              type="text"
              className="campo"
              autoFocus={textoInicial === ""}
              value={texto}
              onChange={(e) => setTexto(e.target.value)}
            />
          </label>
          <label className="grupo-campo">
            <span className="rotulo">URL</span>
            <input
              type="text"
              className="campo"
              placeholder="https://"
              required
              autoFocus={textoInicial !== ""}
              spellCheck={false}
              value={url}
              onChange={(e) => setUrl(e.target.value)}
            />
          </label>
          <label className="grupo-campo">
            <span className="rotulo">Título (opcional)</span>
            <input type="text" className="campo" value={titulo} onChange={(e) => setTitulo(e.target.value)} />
          </label>
          <div className="linha-botoes">
            <button type="button" className="botao" onClick={aoCancelar}>
              Cancelar
            </button>
            <button type="submit" className="botao botao-primario" disabled={urlVazia}>
              Confirmar
            </button>
          </div>
        </form>
    </Modal>
  );
}

/** Modal com os campos Texto, URL (obrigatória) e Título (opcional). */
export function ModalLink({
  aberto,
  textoInicial,
  aoCancelar,
  aoConfirmar,
}: {
  aberto: boolean;
  textoInicial: string;
  aoCancelar: () => void;
  aoConfirmar: (valores: ValoresLink) => void;
}) {
  if (!aberto) return null;
  return <FormularioLink textoInicial={textoInicial} aoCancelar={aoCancelar} aoConfirmar={aoConfirmar} />;
}
