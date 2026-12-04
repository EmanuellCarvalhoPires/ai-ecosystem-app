import { useCallback, useEffect, useState } from "react";
import { ArrowRightLeft, RefreshCw, Undo2 } from "lucide-react";
import {
  apontarAgente,
  instalarHook,
  mensagemDeErro,
  removerHook,
  saudeAgentes,
  usoPorTool,
  voltarAgente,
  type SaudeAgente,
  type UsoTool,
} from "../../api";
import { confirmar } from "../../componentes/DialogoConfirmacao";
import { mensagemAtualizado } from "../../componentes/estadoFormulario";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { descricaoAlvo, formatarBytes, formatarDuracao, formatarMomento, formatarTokens } from "../../formatos";
import { SecaoLimiteResposta } from "./cfgLimiteResposta";
import { Carregando } from "./comum";

function CartaoAgente({
  agente,
  aoAtualizar,
}: {
  agente: SaudeAgente;
  aoAtualizar: (lista: SaudeAgente[]) => void;
}) {
  const [ocupado, setOcupado] = useState(false);
  const retorno = useRetorno();
  const a = agente;
  const naApp = a.entradas.filter((e) => e.aponta_para === "app").length;
  const noLegado = a.entradas.some((e) => e.aponta_para === "obsidian");
  const conectado = naApp > 0 && !noLegado;
  const nome = a.nome;
  const ehGrok = a.agente === "grok-build";

  async function executar(
    opcoes: { titulo: string; mensagem: string; rotulo: string; sucesso: string },
    acao: () => Promise<SaudeAgente[]>,
  ) {
    const confirmado = await confirmar({
      titulo: opcoes.titulo,
      mensagem: opcoes.mensagem,
      rotuloConfirmar: opcoes.rotulo,
    });
    if (!confirmado) return;
    retorno.limpar();
    setOcupado(true);
    try {
      aoAtualizar(await acao());
      retorno.mostrarSucesso(opcoes.sucesso);
    } catch (e) {
      retorno.mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  const avisoSessoes = `Feche as sessões abertas do ${nome} antes: elas regravam esse arquivo.`;

  return (
    <div className="cartao cartao-agente">
      <h3>{nome}</h3>
      <p className="mono" title={a.config}>
        {a.config}
      </p>
      {!a.config_existe && (
        <p className="aviso">
          Arquivo ainda não existe. Clicar em Conectar ao app cria o arquivo automaticamente com a entrada do AI
          Ecosystem.
        </p>
      )}
      {a.erro && (
        <p className="erro" role="alert">
          Não foi possível ler o arquivo: {a.erro}. Confira se ele é válido (JSON) ou se outro
          programa o está usando.
        </p>
      )}
      {a.entradas.length > 0 && (
        <ul className="lista-simples">
          {a.entradas.map((en) => (
            <li key={en.nome}>
              <strong>{en.nome}</strong> <span className="mono">{en.url}</span>{" "}
              <span className="legenda">{descricaoAlvo(en.aponta_para)}</span>
            </li>
          ))}
        </ul>
      )}
      {a.cliente && (
        <p className="legenda">
          Token do app: {a.cliente.dica}… criado em {formatarMomento(a.cliente.criado_em)}.{" "}
        </p>
      )}
      {ehGrok ? (
        <p className="legenda">
          Conectar ao app acrescenta nesse arquivo o servidor do AI Ecosystem (entrada ai-ecosystem em mcpServers, com
          o endereço do app e um token novo). Remover o registro tira essa entrada. Confira na Janela de Agentes do Grok
          Build, em Settings, MCP: o servidor ai-ecosystem precisa aparecer ligado. Sugestão: libere as tools de leitura
          do ai-ecosystem na lista de permissões do Grok para ele não pedir aprovação a cada busca (decisão sua).
        </p>
      ) : (
        <p className="legenda">
          Conectar ao app grava nesse arquivo a entrada do servidor MCP do AI Ecosystem (criando o arquivo se ainda não
          existir) com um token novo. Remover o registro tira essa entrada.
        </p>
      )}
      <div className="linha-botoes">
        <button
          className="botao botao-primario"
          type="button"
          disabled={ocupado || conectado}
          aria-label={`Conectar o ${nome} ao app`}
          onClick={() =>
            void executar(
              {
                titulo: `Conectar o ${nome} ao app`,
                mensagem: `Isso grava o servidor MCP do AI Ecosystem em ${a.config} (uma cópia de segurança é guardada antes, se o arquivo já existir), com um token novo. Para desfazer, use "Remover registro".\n${avisoSessoes}`,
                rotulo: "Conectar ao app",
                sucesso: `${nome} conectado ao app. Abra uma nova sessão do ${nome} para valer.`,
              },
              () => apontarAgente(a.agente),
            )
          }
        >
          <ArrowRightLeft className="icone-sm" strokeWidth={1.75} aria-hidden />
          Conectar ao app
        </button>
        <button
          className="botao"
          type="button"
          disabled={ocupado || naApp === 0}
          aria-label={`Remover o registro do ${nome}`}
          onClick={() =>
            void executar(
              {
                titulo: `Remover o registro do ${nome}`,
                mensagem: `Isso altera ${a.config} (uma cópia é guardada antes): a entrada do AI Ecosystem é removida.\n${avisoSessoes}`,
                rotulo: "Remover registro",
                sucesso: `Registro do ${nome} removido. Abra uma nova sessão do ${nome} para valer.`,
              },
              () => voltarAgente(a.agente),
            )
          }
        >
          <Undo2 className="icone-sm" strokeWidth={1.75} aria-hidden />
          Remover registro
        </button>
      </div>
      {a.hook && (
        <div className="bloco-hook">
          <p className="rotulo">
            Hook do {nome}:{" "}
            {a.hook.instalado ? "instalado" : "não instalado"}
          </p>
          <p className="legenda">
            Hook é um aviso automático que o {nome} executa antes de usar certas ferramentas. O do app só dá dicas e
            nunca bloqueia nada.
            {a.agente === "claude-code" && " Vale só para este cofre (fica na pasta .claude do cofre)."}
          </p>
          <p className="mono" title={a.hook.settings}>
            {a.hook.settings}
          </p>
          {ehGrok && (
            <p className="legenda">
              Fica em ~/.cursor/hooks.json: dá dica nas buscas (Grep, Glob e Shell), avisa quando uma tool do app falha,
              injeta o perfil no início da sessão, conduz a configuração inicial e avisa o fim de cada resposta para os
              Logs de Sessão. Por ficar na pasta do usuário, vale em qualquer pasta aberta no Grok; os hooks de projeto
              (.claude/settings*.json e .cursor/hooks.json do cofre) só rodam com a pasta do cofre marcada como confiável
              (Workspace Trust). Os hooks do Claude Code que o Grok também executa ficam calados dentro dele.
            </p>
          )}
          {a.agente === "antigravity" && (
            <p className="legenda">
              Dá dica em grep_search e find_by_name e avisa se o app estiver fechado. Comandos de terminal não passam
              pelo hook.
            </p>
          )}
          {a.hook.nucleo_antigo && (
            <p className="aviso">Há hooks antigos no arquivo do agente que podem interferir. Remova-os para evitar avisos duplicados.</p>
          )}
          {!a.hook.exe_existe && (
            <p className="aviso">
              Executável do hook não encontrado. Compile ou reinstale o app antes de instalar o hook.
            </p>
          )}
          <div className="linha-botoes">
            <button
              className="botao"
              type="button"
              disabled={ocupado || a.hook.instalado}
              aria-label={`Instalar o hook do ${nome}`}
              onClick={() =>
                void executar(
                  {
                    titulo: `Instalar o hook do ${nome}`,
                    mensagem: `Isso acrescenta o hook do app em ${a.hook?.settings ?? ""} (uma cópia é guardada antes). Para desfazer, use "Remover hook".\n${avisoSessoes}`,
                    rotulo: "Instalar hook",
                    sucesso: `Hook do ${nome} instalado.`,
                  },
                  () => instalarHook(a.agente),
                )
              }
            >
              Instalar hook
            </button>
            <button
              className="botao"
              type="button"
              disabled={ocupado || !a.hook.instalado}
              aria-label={`Remover o hook do ${nome}`}
              onClick={() =>
                void executar(
                  {
                    titulo: `Remover o hook do ${nome}`,
                    mensagem: `Isso tira o hook do app de ${a.hook?.settings ?? ""} (uma cópia é guardada antes). Para desfazer, use "Instalar hook".\n${avisoSessoes}`,
                    rotulo: "Remover hook",
                    sucesso: `Hook do ${nome} removido.`,
                  },
                  () => removerHook(a.agente),
                )
              }
            >
              Remover hook
            </button>
          </div>
        </div>
      )}
      <Retorno retorno={retorno} />
    </div>
  );
}

/** Percentual de erros com uma casa decimal; "0%" quando não há erros. */
export function percentualDeErros(erros: number, chamadas: number): string {
  if (erros === 0 || chamadas === 0) return "0%";
  return `${((erros / chamadas) * 100).toFixed(1).replace(".", ",")}%`;
}

export function SecaoAgentes() {
  const [agentes, setAgentes] = useState<SaudeAgente[]>([]);
  const [carregando, setCarregando] = useState(true);
  const retorno = useRetorno();
  const { mostrarErro, mostrarSucesso, limpar } = retorno;

  const carregar = useCallback(
    async (manual: boolean) => {
      setCarregando(true);
      try {
        setAgentes(await saudeAgentes());
        if (manual) mostrarSucesso(mensagemAtualizado(new Date()));
        else limpar();
      } catch (e) {
        mostrarErro(mensagemDeErro(e));
      } finally {
        setCarregando(false);
      }
    },
    [mostrarErro, mostrarSucesso, limpar],
  );

  useEffect(() => {
    void carregar(false);
  }, [carregar]);

  return (
    <section className="secao-config" id="cfg-agentes">
      <p className="legenda">
        Tools são as ferramentas que a IA chama no app. Hooks são avisos automáticos que o agente executa antes de
        usá-las.
      </p>
      <div className="linha-botoes">
        <button className="botao" type="button" disabled={carregando} onClick={() => void carregar(true)}>
          <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
          Atualizar
        </button>
      </div>
      <Retorno retorno={retorno} />
      {carregando && agentes.length === 0 && <Carregando />}
      {agentes.map((a) => (
        <CartaoAgente key={a.agente} agente={a} aoAtualizar={setAgentes} />
      ))}
      <SecaoLimiteResposta />
      <SecaoUsoTools />
    </section>
  );
}

function SecaoUsoTools() {
  const [uso, setUso] = useState<UsoTool[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);

  useEffect(() => {
    let ativo = true;
    usoPorTool(30)
      .then((l) => {
        if (ativo) setUso(l);
      })
      .catch((e: unknown) => {
        if (ativo) setErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, []);

  const maior = uso === null ? 0 : Math.max(0, ...uso.map((u) => u.chamadas));

  return (
    <div className="secao">
      <h3>Uso das tools nos últimos 30 dias</h3>
      {erro && (
        <p className="erro" role="alert">
          {erro}
        </p>
      )}
      {uso === null && erro === null && <Carregando />}
      {uso !== null && uso.length === 0 && <p className="legenda">Nenhuma chamada nos últimos 30 dias.</p>}
      {uso !== null && uso.length > 0 && (
        <p className="legenda">
          Tokens são uma estimativa aproximada: tamanho da resposta em bytes dividido por 4. O valor real depende do
          modelo.
        </p>
      )}
      {uso !== null && uso.length > 0 && (
        <div className="tabela-rolagem">
          <table className="tabela">
            <thead>
              <tr>
                <th scope="col">Tool</th>
                <th scope="col">Chamadas</th>
                <th scope="col">Erros</th>
                <th scope="col">Duração média</th>
                <th scope="col">Tamanho médio</th>
                <th scope="col">Tokens por chamada</th>
                <th scope="col" className="coluna-secundaria">
                  Total no período
                </th>
                <th scope="col">
                  <span className="visualmente-oculto">Proporção de chamadas</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {uso.map((u) => (
                <tr key={u.tool}>
                  <td className="mono">{u.tool}</td>
                  <td>{u.chamadas}</td>
                  <td>{percentualDeErros(u.erros, u.chamadas)}</td>
                  <td>{formatarDuracao(Math.round(u.duracao_media_ms))}</td>
                  <td>{formatarBytes(Math.round(u.bytes_media))}</td>
                  <td>{formatarTokens(u.tokens_estimados_media)}</td>
                  <td className="coluna-secundaria" title={formatarTokens(u.tokens_estimados_total)}>
                    {formatarBytes(u.bytes_total)}
                  </td>
                  <td>
                    <div className="barra-uso" style={{ width: `${maior > 0 ? (u.chamadas / maior) * 100 : 0}%` }} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
