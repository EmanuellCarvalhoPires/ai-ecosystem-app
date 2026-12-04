import { useEffect } from "react";
import { lerConfigAnimacoes, mensagemDeErro, salvarConfigAnimacoes } from "../../api";
import { CampoOpcao } from "../../componentes/Campo";
import { FormularioConfig } from "../../componentes/FormularioConfig";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { useFormularioConfig } from "../../componentes/useFormularioConfig";
import {
  ORDEM_CAMPOS_ANIMACOES,
  VALORES_ANIMACOES_INICIAIS,
  configDeAnimacoes,
  valoresDeAnimacoes,
  type ValoresAnimacoes,
} from "../valoresConfig";

const GRUPOS_TOOLS_PILULA = [
  {
    campo: "busca",
    rotulo: "Busca no cofre",
    ajuda: "Pílula ao rodar search, find e get_section (inclusive busca de tools, tags, notas recentes, listagens e planilhas).",
  },
  {
    campo: "notas",
    rotulo: "Notas e moldes",
    ajuda: "Pílula ao propor edições em notas ou gerar notas a partir de moldes.",
  },
  {
    campo: "toolKanban",
    rotulo: "Tools do Kanban",
    ajuda: "Pílula quando o agente chama qualquer tool kanban_* via MCP.",
  },
  {
    campo: "api",
    rotulo: "API e cofre de segredos",
    ajuda: "Pílula ao executar http_request ou tools de API do Environment Keys.",
  },
  {
    campo: "scripts",
    rotulo: "Scripts do cofre",
    ajuda: "Pílula ao rodar scripts Python/Node/PowerShell ou sincronizar skills.",
  },
  {
    campo: "outrasTools",
    rotulo: "Demais tools MCP",
    ajuda: "Pílula para outras chamadas MCP (consultas, grafo e módulos auxiliares).",
  },
] as const satisfies readonly {
  campo: Exclude<keyof ValoresAnimacoes, "global" | "kanban">;
  rotulo: string;
  ajuda: string;
}[];

/** Seção Animações das Configurações: controle global, Kanban e por categoria de tool MCP. */
export function SecaoAnimacoes() {
  const retorno = useRetorno();
  const { mostrarErro } = retorno;

  const formulario = useFormularioConfig<ValoresAnimacoes>({
    valoresIniciais: VALORES_ANIMACOES_INICIAIS,
    ordemCampos: ORDEM_CAMPOS_ANIMACOES,
    validar: () => ({}),
    salvar: async (valores) => {
      const salva = await salvarConfigAnimacoes(configDeAnimacoes(valores));
      return valoresDeAnimacoes(salva);
    },
  });

  const { carregar: aplicarValores, valores: v, definir, campo } = formulario;

  useEffect(() => {
    let ativo = true;
    lerConfigAnimacoes()
      .then((cfg) => {
        if (ativo) aplicarValores(valoresDeAnimacoes(cfg));
      })
      .catch((e: unknown) => {
        if (ativo) mostrarErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, [aplicarValores, mostrarErro]);

  function definirTodasToolsPilula(ativo: boolean) {
    for (const item of GRUPOS_TOOLS_PILULA) {
      definir(item.campo, ativo);
    }
  }

  return (
    <section className="secao-config" id="cfg-animacoes">
      <Retorno retorno={retorno} />
      <FormularioConfig formulario={formulario}>
        <div className="cartao cartao-agente">
          <h3>Controle geral</h3>
          <CampoOpcao
            id={campo("global").id}
            rotulo="Ativar animações de agentes"
            ajuda="Desligar oculta imediatamente a pílula flutuante e todas as animações visuais no Kanban, mantendo os seus ajustes individuais guardados."
            marcado={v.global}
            aoMudar={(m) => definir("global", m)}
          />
        </div>

        <div className="cartao cartao-agente">
          <h3>Quadro Kanban</h3>
          <CampoOpcao
            id={campo("kanban").id}
            rotulo="Animações em tempo real no Kanban"
            ajuda="Mostra transição de card entre colunas, borda na coluna em execução e destaque ao comentar ou editar, apenas quando o quadro alterado estiver aberto na tela."
            marcado={v.kanban}
            desabilitado={!v.global}
            aoMudar={(m) => definir("kanban", m)}
          />
        </div>

        <div className="cartao cartao-agente">
          <h3>Pílula flutuante das tools MCP</h3>
          <p className="legenda">
            Exibe no canto inferior direito (acima da barra de status, sem bloquear cliques) qual tool o agente está executando no cofre.
          </p>
          <div className="linha-botoes">
            <button
              type="button"
              className="botao"
              disabled={!v.global}
              onClick={() => definirTodasToolsPilula(true)}
            >
              Ativar todas
            </button>
            <button
              type="button"
              className="botao"
              disabled={!v.global}
              onClick={() => definirTodasToolsPilula(false)}
            >
              Desativar todas
            </button>
          </div>
          {GRUPOS_TOOLS_PILULA.map((item) => (
            <CampoOpcao
              key={item.campo}
              id={campo(item.campo).id}
              rotulo={item.rotulo}
              ajuda={item.ajuda}
              marcado={v[item.campo]}
              desabilitado={!v.global}
              aoMudar={(m) => definir(item.campo, m)}
            />
          ))}
        </div>
      </FormularioConfig>
    </section>
  );
}
