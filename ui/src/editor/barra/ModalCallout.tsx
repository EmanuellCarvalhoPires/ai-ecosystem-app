// Modal de inserção de callout (`> [!tipo]` + título e conteúdo). Usa o `Modal`
// genérico; quem chama devolve o foco ao editor (por isso `devolverFoco={false}`).
import { useId, useState, type FormEvent } from "react";
import { Modal } from "../../componentes/Modal";
import { TIPOS_CALLOUT_MODAL } from "./tiposCallout";
import { ComDitado } from "../../ditado/BotaoDitado";

/** Colapso do callout: sem marca, `+` (aberto) ou `-` (fechado). */
export type ColapsoCallout = "nenhum" | "aberto" | "fechado";

/** Valores confirmados no modal de callout. */
export interface ValoresCallout {
  tipo: string;
  colapso: ColapsoCallout;
  titulo: string;
  conteudo: string;
}

const OPCOES_COLAPSO: { valor: ColapsoCallout; rotulo: string }[] = [
  { valor: "nenhum", rotulo: "Nenhum" },
  { valor: "aberto", rotulo: "Aberto (+)" },
  { valor: "fechado", rotulo: "Fechado (-)" },
];

function FormularioCallout({
  textoInicial,
  aoCancelar,
  aoConfirmar,
}: {
  textoInicial: string;
  aoCancelar: () => void;
  aoConfirmar: (valores: ValoresCallout) => void;
}) {
  const [tipo, setTipo] = useState(TIPOS_CALLOUT_MODAL[0]);
  const [colapso, setColapso] = useState<ColapsoCallout>("nenhum");
  const [titulo, setTitulo] = useState("");
  const [conteudo, setConteudo] = useState(textoInicial);
  const idTitulo = useId();

  function confirmar(evento: FormEvent) {
    evento.preventDefault();
    aoConfirmar({ tipo, colapso, titulo, conteudo });
  }

  return (
    <Modal idTitulo={idTitulo} aoFechar={aoCancelar} fecharNoFundo devolverFoco={false}>
        <h2 id={idTitulo}>Inserir callout</h2>
        <form className="modal-formulario" onSubmit={confirmar}>
          <label className="grupo-campo">
            <span className="rotulo">Tipo</span>
            <select className="campo" autoFocus value={tipo} onChange={(e) => setTipo(e.target.value)}>
              {TIPOS_CALLOUT_MODAL.map((nome) => (
                <option key={nome} value={nome}>
                  {nome}
                </option>
              ))}
            </select>
          </label>
          <label className="grupo-campo">
            <span className="rotulo">Colapso</span>
            <select
              className="campo"
              value={colapso}
              onChange={(e) => setColapso(e.target.value as ColapsoCallout)}
            >
              {OPCOES_COLAPSO.map((opcao) => (
                <option key={opcao.valor} value={opcao.valor}>
                  {opcao.rotulo}
                </option>
              ))}
            </select>
          </label>
          <label className="grupo-campo">
            <span className="rotulo">Título</span>
            <input type="text" className="campo" value={titulo} onChange={(e) => setTitulo(e.target.value)} />
          </label>
          <label className="grupo-campo">
            <span className="rotulo">Conteúdo</span>
            <ComDitado>
              <textarea
                className="campo campo-area"
                rows={4}
                value={conteudo}
                onChange={(e) => setConteudo(e.target.value)}
              />
            </ComDitado>
          </label>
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

/** Modal com tipo, colapso, título e conteúdo do callout. */
export function ModalCallout({
  aberto,
  textoInicial,
  aoCancelar,
  aoConfirmar,
}: {
  aberto: boolean;
  textoInicial: string;
  aoCancelar: () => void;
  aoConfirmar: (valores: ValoresCallout) => void;
}) {
  if (!aberto) return null;
  return <FormularioCallout textoInicial={textoInicial} aoCancelar={aoCancelar} aoConfirmar={aoConfirmar} />;
}
