import { useCallback, useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { lerConfigKanban, lerEstadoKanban, mensagemDeErro, salvarConfigKanban, type EstadoKanban } from "../../api";
import { Campo } from "../../componentes/Campo";
import { mensagemAtualizado } from "../../componentes/estadoFormulario";
import { FormularioConfig } from "../../componentes/FormularioConfig";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { useFormularioConfig } from "../../componentes/useFormularioConfig";
import { validarConfigKanban } from "../../validacao";
import {
  CAMPOS_PROMPT_KANBAN,
  ORDEM_CAMPOS_KANBAN,
  VALORES_KANBAN_INICIAIS,
  configDeKanban,
  previaPastaDosCards,
  validarCamposKanban,
  valoresDeKanban,
  type ValoresKanban,
} from "../valoresConfig";
import { Carregando, useAoMudarEstado } from "./comum";
import { EditorPromptAgente } from "./EditorPromptAgente";

const ROTULOS_PROMPT = {
  ticket: {
    rotulo: "Ticket",
    ajuda: 'Texto enviado ao agente pelo botão "Agents" dentro de um ticket.',
  },
  coluna: {
    rotulo: "Coluna",
    ajuda: 'Texto enviado pelo botão "Agents" no cabeçalho de uma coluna.',
  },
  board: {
    rotulo: "Board",
    ajuda: 'Texto enviado pelo botão "Agents" no cabeçalho do board.',
  },
} as const;

export function SecaoKanban({ revisaoRota = 0 }: { revisaoRota?: number }) {
  const [estado, setEstado] = useState<EstadoKanban | null>(null);
  const [atualizando, setAtualizando] = useState(false);
  const retornoEstado = useRetorno();
  const { mostrarErro } = retornoEstado;

  const formulario = useFormularioConfig<ValoresKanban>({
    valoresIniciais: VALORES_KANBAN_INICIAIS,
    ordemCampos: ORDEM_CAMPOS_KANBAN,
    validar: validarCamposKanban,
    salvar: async (valores) => {
      const config = configDeKanban(valores);
      const problema = validarConfigKanban(config);
      if (problema) throw new Error(problema);
      return valoresDeKanban(await salvarConfigKanban(config));
    },
  });
  const { carregar: aplicarValores, valores: v, definir, campo } = formulario;

  const carregarEstado = useCallback(async () => {
    try {
      setEstado(await lerEstadoKanban());
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    }
  }, [mostrarErro]);

  useEffect(() => {
    let ativo = true;
    Promise.all([lerEstadoKanban(), lerConfigKanban()])
      .then(([est, cfg]) => {
        if (!ativo) return;
        setEstado(est);
        aplicarValores(valoresDeKanban(cfg));
      })
      .catch((e: unknown) => {
        if (ativo) mostrarErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, [aplicarValores, mostrarErro]);

  useAoMudarEstado(() => void carregarEstado());

  useEffect(() => {
    if (revisaoRota > 0) void carregarEstado();
  }, [revisaoRota, carregarEstado]);

  async function atualizar() {
    setAtualizando(true);
    retornoEstado.limpar();
    try {
      setEstado(await lerEstadoKanban());
      retornoEstado.mostrarSucesso(mensagemAtualizado(new Date()));
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setAtualizando(false);
    }
  }

  const previa = previaPastaDosCards(v.pastaDosCards);

  return (
    <section className="secao-config" id="cfg-kanban">
      <div className="cartao cartao-agente">
        <h3>Estado</h3>
        {estado ? (
          <>
            <p>
              {estado.quadros} quadro{estado.quadros === 1 ? "" : "s"} encontrado{estado.quadros === 1 ? "" : "s"}.{" "}
              {estado.tools} tool{estado.tools === 1 ? "" : "s"} oferecida{estado.tools === 1 ? "" : "s"} aos agentes.
            </p>
            <p className="legenda">O app grava e lê os quadros deste computador.</p>
            {estado.ultimo_erro && (
              <p className="erro" role="alert">
                {estado.ultimo_erro}
              </p>
            )}
            <div className="linha-botoes">
              <button className="botao" type="button" disabled={atualizando} onClick={() => void atualizar()}>
                <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
                Atualizar
              </button>
            </div>
            <Retorno retorno={retornoEstado} />
          </>
        ) : (
          <Carregando />
        )}
      </div>

      <FormularioConfig formulario={formulario}>
        <div className="cartao cartao-agente">
          <h3>Configuração</h3>
          <div className="formulario-campos">
            <Campo
              rotulo="Pasta dos cards (opcional)"
              ajuda={
                <>
                  Pasta do cofre onde ficam os cards. {"{{boardName}}"} é trocado pelo nome de cada quadro. Vazio usa o
                  padrão do app.
                </>
              }
              {...campo("pastaDosCards")}
            >
              {(p) => (
                <input
                  className="campo mono"
                  type="text"
                  placeholder="Padrão do app"
                  {...p}
                  value={v.pastaDosCards}
                  onChange={(e) => definir("pastaDosCards", e.target.value)}
                />
              )}
            </Campo>
            <Campo
              rotulo="Usuário ativo (opcional)"
              ajuda="Usuário que o app considera ser você nos quadros. Vazio usa o padrão do app."
              {...campo("usuarioAtivo")}
            >
              {(p) => (
                <input
                  className="campo"
                  type="text"
                  placeholder="Padrão do app"
                  {...p}
                  value={v.usuarioAtivo}
                  onChange={(e) => definir("usuarioAtivo", e.target.value)}
                />
              )}
            </Campo>
          </div>
          {previa && (
            <p className="legenda">
              Exemplo: no quadro "Projetos", os cards ficam em <span className="mono">{previa}</span>.
            </p>
          )}
        </div>

        <div className="cartao cartao-agente">
          <h3>Texto enviado aos agentes</h3>
          <p className="legenda">
            É o que o Claude Code recebe quando você aperta "Agents". As variáveis entre chaves são trocadas na hora do
            envio. Vale para todos os quadros. Para voltar ao texto original de um deles, use Restaurar padrão.
          </p>
          <div className="editores-prompt">
            {CAMPOS_PROMPT_KANBAN.map(({ campo: nome, alvo }) => (
              <EditorPromptAgente
                key={nome}
                alvo={alvo}
                rotulo={ROTULOS_PROMPT[alvo].rotulo}
                ajuda={ROTULOS_PROMPT[alvo].ajuda}
                valor={v[nome]}
                aoMudar={(novo) => definir(nome, novo)}
                ligacao={campo(nome)}
              />
            ))}
          </div>
          <p className="legenda">
            O app continua acrescentando no início a linha com o modelo e o esforço escolhidos no botão. Cards antigos,
            sem nota própria, usam sempre o texto original, que não é editável.
          </p>
        </div>
      </FormularioConfig>
    </section>
  );
}
