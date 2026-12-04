// Janela "Prévia visual" (AIE-70): escolhe o formato (Markdown na nota ou PDF em memória) e os
// tipos de dado da prévia visual. A prévia vale só nesta tela e nada é gravado na nota nem em disco.
import { useId, useState } from "react";
import { Eye } from "lucide-react";
import { Modal } from "../../componentes/Modal";
import type { AgrupamentoResumo, Sensibilidade } from "../../telas/segredos/apiAgrupamentos";
import { resumirSubstituicao, tiposPadrao, variaveisPorTipo } from "../../editor/variaveisNota";
import { SeletorTiposDado } from "./SeletorTiposDado";

export type FormatoPrevia = "markdown" | "pdf";

const FORMATOS_PREVIA: Array<{ id: FormatoPrevia; rotulo: string }> = [
  { id: "markdown", rotulo: "Markdown" },
  { id: "pdf", rotulo: "PDF" },
];

export function JanelaPrevia({
  texto,
  agrupamentos,
  aoConfirmar,
  aoFechar,
}: {
  texto: string;
  agrupamentos: AgrupamentoResumo[];
  aoConfirmar: (tipos: Sensibilidade[], formato: FormatoPrevia) => void;
  aoFechar: () => void;
}) {
  const idTitulo = useId();
  const nomeRadioFormato = useId();
  const [tipos, setTipos] = useState<Sensibilidade[]>(tiposPadrao);
  const variaveis = variaveisPorTipo(texto, agrupamentos);
  const resumo = resumirSubstituicao(texto, agrupamentos, tipos);
  const total = resumo.trocadas + resumo.mantidas + resumo.semValor.length;
  const [formato, setFormato] = useState<FormatoPrevia>(() => (total === 0 ? "pdf" : "markdown"));

  const podeConfirmar = formato === "pdf" ? total === 0 || tipos.length > 0 : total > 0 && tipos.length > 0;

  return (
    <Modal idTitulo={idTitulo} aoFechar={aoFechar} classeModal="modal-painel-nota">
      <div className="modal-painel-nota-topo">
        <h2 id={idTitulo} className="titulo-com-icone">
          <Eye className="icone-md" strokeWidth={1.75} aria-hidden />
          Prévia visual
        </h2>
        <p className="descricao">
          {formato === "pdf"
            ? "Gera o PDF só em memória para conferência. Nada é gravado na nota nem em disco."
            : "Mostra os valores no lugar dos chips na nota. Nada é gravado na nota."}
        </p>
      </div>
      <fieldset className="campo-formulario">
        <legend className="rotulo">Formato da prévia</legend>
        <div className="modal-painel-nota-segmentos" role="radiogroup" aria-label="Formato da prévia">
          {FORMATOS_PREVIA.map((item) => {
            const desabilitado = item.id === "markdown" && total === 0;
            const marcado = formato === item.id;
            return (
              <label
                key={item.id}
                className="modal-painel-nota-segmento"
                data-marcado={marcado ? "true" : undefined}
                data-desabilitado={desabilitado ? "true" : undefined}
                title={desabilitado ? "A nota não tem variáveis para substituir no Markdown" : undefined}
              >
                <input
                  type="radio"
                  name={nomeRadioFormato}
                  value={item.id}
                  checked={marcado}
                  disabled={desabilitado}
                  onChange={() => setFormato(item.id)}
                />
                <span>{item.rotulo}</span>
              </label>
            );
          })}
        </div>
      </fieldset>
      {total > 0 ? (
        <>
          <SeletorTiposDado escolhidos={tipos} variaveis={variaveis} aoMudar={setTipos} />
          <p className="legenda" role="status">
            {resumo.trocadas} de {total}{" "}
            {total === 1 ? "referência desta nota será trocada" : "referências desta nota serão trocadas"}.
          </p>
        </>
      ) : (
        <p className="legenda" role="status">
          Esta nota ainda não usa variáveis; a prévia em PDF mostra o documento como será exportado.
        </p>
      )}
      <div className="linha-botoes modal-painel-nota-rodape">
        <button type="button" className="botao" onClick={aoFechar}>
          Cancelar
        </button>
        <button
          type="button"
          className="botao botao-primario"
          data-foco-inicial
          disabled={!podeConfirmar}
          onClick={() => aoConfirmar(tipos, formato)}
        >
          {formato === "pdf" ? "Abrir prévia em PDF" : "Mostrar prévia"}
        </button>
      </div>
    </Modal>
  );
}
