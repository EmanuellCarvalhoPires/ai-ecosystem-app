import { useRef } from "react";
import { RotateCcw } from "lucide-react";
import { Campo } from "../../componentes/Campo";
import type { LigacaoCampo } from "../../componentes/useFormularioConfig";
import {
  LIMITE_PROMPT_AGENTE,
  PROMPTS_PADRAO,
  VARIAVEIS_PROMPT,
  renderizarPrompt,
  valoresDeExemplo,
  type AlvoAgente,
} from "../kanban/agentesKanban";
import { ComDitado } from "../../ditado/BotaoDitado";

/**
 * Editor do texto que o botão "Agents" envia ao agente: campo de texto, variáveis que entram no
 * cursor com um clique, "Restaurar padrão" e uma prévia com valores de exemplo.
 */
export function EditorPromptAgente({
  alvo,
  rotulo,
  ajuda,
  valor,
  aoMudar,
  ligacao,
}: {
  alvo: AlvoAgente;
  rotulo: string;
  ajuda: string;
  valor: string;
  aoMudar: (novo: string) => void;
  ligacao: LigacaoCampo;
}) {
  const areaRef = useRef<HTMLTextAreaElement>(null);
  const padrao = PROMPTS_PADRAO[alvo];
  const ehPadrao = valor.trim() === padrao;
  const idPrevia = `${ligacao.id}-previa`;

  function inserirVariavel(nome: string) {
    const area = areaRef.current;
    const marcador = `{${nome}}`;
    const inicio = area?.selectionStart ?? valor.length;
    const fim = area?.selectionEnd ?? valor.length;
    aoMudar(valor.slice(0, inicio) + marcador + valor.slice(fim));
    const cursor = inicio + marcador.length;
    // O React ainda não aplicou o novo texto: devolve o foco e o cursor depois da atualização.
    requestAnimationFrame(() => {
      area?.focus();
      area?.setSelectionRange(cursor, cursor);
    });
  }

  return (
    <div className="editor-prompt">
      <Campo rotulo={rotulo} ajuda={ajuda} {...ligacao}>
        {(p) => (
          <ComDitado>
            <textarea
              className="campo campo-prompt mono"
              ref={areaRef}
              rows={4}
              spellCheck={false}
              maxLength={LIMITE_PROMPT_AGENTE}
              {...p}
              value={valor}
              onChange={(e) => aoMudar(e.target.value)}
            />
          </ComDitado>
        )}
      </Campo>

      <div className="editor-prompt-ferramentas">
        <div className="editor-prompt-variaveis" role="group" aria-label={`Variáveis do prompt de ${alvo}`}>
          <span className="legenda">Inserir variável:</span>
          {VARIAVEIS_PROMPT[alvo].map((v) => (
            <button
              key={v.nome}
              className="botao botao-variavel mono"
              type="button"
              title={v.descricao}
              aria-label={`Inserir {${v.nome}}: ${v.descricao}`}
              onClick={() => inserirVariavel(v.nome)}
            >
              {`{${v.nome}}`}
            </button>
          ))}
        </div>
        <button
          className="botao"
          type="button"
          disabled={ehPadrao}
          onClick={() => aoMudar(padrao)}
          title={ehPadrao ? "Já está no texto padrão" : "Voltar ao texto padrão do app"}
        >
          <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
          Restaurar padrão
        </button>
      </div>

      <div className="editor-prompt-previa">
        <span className="legenda">Prévia com valores de exemplo</span>
        <p className="previa-prompt mono" id={idPrevia}>
          {renderizarPrompt(valor, valoresDeExemplo(alvo))}
        </p>
      </div>
    </div>
  );
}
