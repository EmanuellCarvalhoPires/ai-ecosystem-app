import { useCallback, useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  instalarHookInicio,
  lerConfigScripts,
  lerEstadoScripts,
  listarScriptsPermitidos,
  mensagemDeErro,
  removerHookInicio,
  salvarConfigScripts,
  sincronizarSkillsAgora,
  type AgenteHookInicio,
  type EstadoScripts,
  type RelatorioSkills,
  type ScriptListado,
  type SituacoesHooksInicio,
} from "../../api";
import { Campo, CampoOpcao, ListaEditavel } from "../../componentes/Campo";
import { confirmar } from "../../componentes/DialogoConfirmacao";
import { COMPLEMENTO_PROXIMO_DESTRAVAR, mensagemAtualizado } from "../../componentes/estadoFormulario";
import { FormularioConfig } from "../../componentes/FormularioConfig";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { useFormularioConfig } from "../../componentes/useFormularioConfig";
import { formatarMomento } from "../../formatos";
import { validarConfigScripts } from "../../validacao";
import {
  CAMPO_INTERPRETADOR,
  LINGUAGENS_INTERPRETADOR,
  ORDEM_CAMPOS_SCRIPTS,
  VALORES_SCRIPTS_INICIAIS,
  configDeScripts,
  validarCamposScripts,
  validarPastaRelativa,
  valoresDeScripts,
  type ValoresScripts,
} from "../valoresConfig";
import { Carregando, useAoMudarEstado } from "./comum";

const ROTULOS_LINGUAGEM: Record<string, string> = {
  python: "Python",
  node: "Node",
  bash: "Bash",
  powershell: "PowerShell",
};

const AGENTES_HOOK_INICIO: { id: AgenteHookInicio; nome: string }[] = [
  { id: "claude", nome: "Claude Code" },
  { id: "antigravity", nome: "Antigravity" },
];

export function SecaoScripts({ revisaoRota = 0 }: { revisaoRota?: number }) {
  const [estado, setEstado] = useState<EstadoScripts | null>(null);
  const [scriptsPermitidos, setScriptsPermitidos] = useState<ScriptListado[]>([]);
  const [configSalva, setConfigSalva] = useState(false);
  const [relatorioSkills, setRelatorioSkills] = useState<RelatorioSkills | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const retornoEstado = useRetorno();
  const { mostrarErro } = retornoEstado;

  const formulario = useFormularioConfig<ValoresScripts>({
    valoresIniciais: VALORES_SCRIPTS_INICIAIS,
    ordemCampos: ORDEM_CAMPOS_SCRIPTS,
    validar: validarCamposScripts,
    salvar: async (valores) => {
      const config = configDeScripts(valores);
      const problema = validarConfigScripts(config);
      if (problema) throw new Error(problema);
      const salva = await salvarConfigScripts(config);
      setConfigSalva(true);
      return valoresDeScripts(salva);
    },
    complementoSucesso: COMPLEMENTO_PROXIMO_DESTRAVAR,
  });
  const { carregar: aplicarValores, valores: v, definir, campo } = formulario;

  const carregarEstado = useCallback(async () => {
    try {
      const [est, lista] = await Promise.all([lerEstadoScripts(), listarScriptsPermitidos()]);
      setEstado(est);
      setScriptsPermitidos(lista);
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    }
  }, [mostrarErro]);

  useEffect(() => {
    let ativo = true;
    Promise.all([lerEstadoScripts(), lerConfigScripts(), listarScriptsPermitidos()])
      .then(([est, cfg, lista]) => {
        if (!ativo) return;
        setEstado(est);
        setScriptsPermitidos(lista);
        setConfigSalva(cfg.importou_do_plugin);
        aplicarValores(valoresDeScripts(cfg));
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
    setOcupado(true);
    retornoEstado.limpar();
    try {
      await carregarEstado();
      retornoEstado.mostrarSucesso(mensagemAtualizado(new Date()));
    } finally {
      setOcupado(false);
    }
  }

  async function sincronizarAgora() {
    retornoEstado.limpar();
    setOcupado(true);
    try {
      const resultado = await sincronizarSkillsAgora();
      setRelatorioSkills(resultado);
      const [est, lista] = await Promise.all([lerEstadoScripts(), listarScriptsPermitidos()]);
      setEstado(est);
      setScriptsPermitidos(lista);
      retornoEstado.mostrarSucesso(
        resultado.mudancas.length === 0
          ? `Skills já estavam em dia (${resultado.ativas} ativas).`
          : `Skills sincronizadas: ${resultado.mudancas.length} mudança(s), ${resultado.ativas} ativas.`,
      );
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  async function acaoHookInicio(
    opcoes: { titulo: string; mensagem: string; rotulo: string; sucesso: string },
    acao: () => Promise<SituacoesHooksInicio>,
  ) {
    const confirmado = await confirmar({ titulo: opcoes.titulo, mensagem: opcoes.mensagem, rotuloConfirmar: opcoes.rotulo });
    if (!confirmado) return;
    retornoEstado.limpar();
    setOcupado(true);
    try {
      const hooks = await acao();
      setEstado((atual) => (atual ? { ...atual, hooks } : atual));
      retornoEstado.mostrarSucesso(opcoes.sucesso);
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  return (
    <section className="secao-config" id="cfg-scripts">
      {!formulario.carregado && <Carregando texto="Carregando a configuração de scripts..." />}
      {estado && (
        <div className="cartao cartao-agente">
          <h3>Estado</h3>
          <p>O app executa os scripts e sincroniza as skills.</p>
          <p className="legenda">
            {estado.observando ? "Observando arquivos" : "Observador desligado"} · Scripts listados: {estado.scripts} ·
            Skills ativas: {estado.skills_ativas}
          </p>
          <p className="legenda">
            Última sincronização de skills:{" "}
            {estado.ultima_sincronizacao ? formatarMomento(estado.ultima_sincronizacao) : "ainda não houve"}
          </p>
          {Object.keys(estado.interpretadores).length > 0 && (
            <div>
              <p className="rotulo">Interpretadores encontrados</p>
              <ul className="lista-simples">
                {LINGUAGENS_INTERPRETADOR.map((id) => {
                  const encontrado = estado.interpretadores[id];
                  return (
                    <li key={id}>
                      <strong>{ROTULOS_LINGUAGEM[id]}:</strong>{" "}
                      {encontrado ? (
                        <span className="mono" title={encontrado}>
                          {encontrado}
                        </span>
                      ) : (
                        <span className="legenda">não encontrado</span>
                      )}
                    </li>
                  );
                })}
              </ul>
            </div>
          )}
          {estado.ultimo_erro && (
            <p className="erro" role="alert">
              {estado.ultimo_erro}
            </p>
          )}
          {estado.importado_do_plugin && !configSalva && (
            <p className="aviso">Estas opções foram importadas de uma configuração anterior. Salve abaixo para fixá-las no app.</p>
          )}
          <div className="linha-botoes linha-botoes-centro">
            <button className="botao" type="button" disabled={ocupado || !estado.ativo} onClick={() => void sincronizarAgora()}>
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Sincronizar skills agora
            </button>
            <button className="botao" type="button" disabled={ocupado} onClick={() => void atualizar()}>
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Atualizar
            </button>
            {!estado.ativo && <span className="legenda">Destrave o app para sincronizar as skills.</span>}
          </div>
          <p className="legenda">
            Skills são atalhos que o Claude Code oferece, criados a partir dos fluxos do cofre marcados com skill: true.
            Sincronizar grava as skills ativas na pasta de skills dos agentes. Atualizar só relê o estado acima.
          </p>
          <Retorno retorno={retornoEstado} />
          {relatorioSkills && (
            <div className="bloco-hook">
              <p className="texto-sucesso">
                Skills ativas: {relatorioSkills.ativas} · Mudanças: {relatorioSkills.mudancas.length}
              </p>
              {relatorioSkills.mudancas.length > 0 && (
                <ul className="lista-simples">
                  {relatorioSkills.mudancas.map((item, indice) => (
                    <li key={`${indice}-${item}`} className="mono">
                      {item}
                    </li>
                  ))}
                </ul>
              )}
              {relatorioSkills.erros.map((item, indice) => (
                <p className="erro" key={`${indice}-${item}`}>
                  {item}
                </p>
              ))}
            </div>
          )}
          <div className="bloco-hook">
            <h3>Hooks de início de sessão</h3>
            <p className="legenda">
              Hook é um aviso automático do agente. O de início de sessão roda quando você abre uma conversa: ele
              sincroniza as skills e envia o seu perfil (Sobre mim). Instalar troca os comandos antigos
              (sincronizar_skills.py e hook_perfil_sobre_mim.py) pelo do app.
            </p>
            {AGENTES_HOOK_INICIO.map(({ id, nome }) => {
              const hook = estado.hooks[id];
              const arquivo = hook.settings || "o arquivo de hooks";
              return (
                <div className="bloco-hook" key={id}>
                  <p className="rotulo">
                    {nome}: {hook.instalado ? "instalado" : "não instalado"}
                  </p>
                  {hook.settings && (
                    <p className="mono" title={hook.settings}>
                      {hook.settings}
                    </p>
                  )}
                  <p className="legenda">
                    Executável: <span className="mono">{hook.exe}</span> (
                    {hook.exe_existe ? "encontrado" : "não encontrado"})
                  </p>
                  {!hook.exe_existe && (
                    <p className="aviso">Executável do hook não encontrado. Compile ou reinstale o app antes de instalar.</p>
                  )}
                  {hook.scripts_antigos && (
                    <p className="aviso">Os scripts Python antigos ainda estão no hook de início. Instalar os substitui.</p>
                  )}
                  <div className="linha-botoes">
                    <button
                      className="botao"
                      type="button"
                      disabled={ocupado || hook.instalado}
                      aria-label={`Instalar o hook de início de sessão do ${nome}`}
                      onClick={() =>
                        void acaoHookInicio(
                          {
                            titulo: `Instalar o hook de início do ${nome}`,
                            mensagem: `Isso altera ${arquivo} (uma cópia é guardada antes). Para desfazer, use Remover. Feche as sessões abertas do ${nome} antes: elas regravam esse arquivo.`,
                            rotulo: "Instalar hook",
                            sucesso: `Hook de início do ${nome} instalado.`,
                          },
                          () => instalarHookInicio(id),
                        )
                      }
                    >
                      Instalar
                    </button>
                    <button
                      className="botao"
                      type="button"
                      disabled={ocupado || !hook.instalado}
                      aria-label={`Remover o hook de início de sessão do ${nome}`}
                      onClick={() =>
                        void acaoHookInicio(
                          {
                            titulo: `Remover o hook de início do ${nome}`,
                            mensagem: `Isso tira o hook de ${arquivo} (uma cópia é guardada antes). Para desfazer, use Instalar. Feche as sessões abertas do ${nome} antes.`,
                            rotulo: "Remover hook",
                            sucesso: `Hook de início do ${nome} removido.`,
                          },
                          () => removerHookInicio(id),
                        )
                      }
                    >
                      Remover
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
          <div className="bloco-hook">
            <h3>Scripts permitidos ({scriptsPermitidos.length})</h3>
            {scriptsPermitidos.length === 0 ? (
              <p className="legenda">Nenhum script permitido listado.</p>
            ) : (
              <ul className="lista-simples">
                {scriptsPermitidos.map((s) => (
                  <li key={s.caminho}>
                    <span className="mono">{s.caminho}</span> <span className="legenda">({s.linguagem})</span>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      )}

      <FormularioConfig formulario={formulario}>
        <div className="cartao cartao-agente">
          <h3>Execução de scripts</h3>
          <CampoOpcao
            id={campo("restricoesLigadas").id}
            rotulo="Restrições do executor de scripts"
            ajuda={
              v.restricoesLigadas
                ? "Só rodam scripts das pastas permitidas abaixo."
                : "Atenção: com as restrições desligadas, qualquer script do computador pode rodar."
            }
            marcado={v.restricoesLigadas}
            aoMudar={(m) => definir("restricoesLigadas", m)}
          />
          <ListaEditavel
            id={campo("pastasPermitidas").id}
            erro={campo("pastasPermitidas").erro}
            rotulo="Pastas permitidas (relativas ao cofre)"
            ajuda="Scripts dentro dessas pastas do cofre podem ser executados pela IA."
            itens={v.pastasPermitidas}
            aoMudar={(itens) => definir("pastasPermitidas", itens)}
            vazio="Nenhuma pasta permitida cadastrada."
            placeholder="Ex.: scripts ou Knowledge/Scripts"
            rotuloAdicionar="Adicionar pasta"
            monoespaco
            validarItem={validarPastaRelativa}
          />
          <div className="formulario-campos">
            <Campo
              rotulo="Tempo máximo de um script (segundos, 1 a 3600)"
              ajuda="Depois desse tempo o script é interrompido."
              {...campo("timeout")}
            >
              {(p) => (
                <input
                  className="campo campo-curto"
                  type="text"
                  inputMode="numeric"
                  {...p}
                  value={v.timeout}
                  onChange={(e) => definir("timeout", e.target.value)}
                />
              )}
            </Campo>
            <Campo
              rotulo="Tempo de espera (segundos, 0 a 300)"
              ajuda="Quanto o app espera depois de uma mudança nos arquivos antes de sincronizar, para juntar várias seguidas."
              {...campo("debounce")}
            >
              {(p) => (
                <input
                  className="campo campo-curto"
                  type="text"
                  inputMode="numeric"
                  {...p}
                  value={v.debounce}
                  onChange={(e) => definir("debounce", e.target.value)}
                />
              )}
            </Campo>
          </div>
        </div>

        <div className="cartao cartao-agente">
          <h3>Interpretadores</h3>
          <p className="legenda">
            Programa que executa cada tipo de script. Deixe vazio para o app procurar sozinho (no PATH ou no ambiente
            virtual, o venv, do projeto).
          </p>
          <div className="formulario-campos">
            {LINGUAGENS_INTERPRETADOR.map((linguagem) => {
              const chave = CAMPO_INTERPRETADOR[linguagem];
              return (
                <Campo key={linguagem} rotulo={`Interpretador ${ROTULOS_LINGUAGEM[linguagem]} (opcional)`} {...campo(chave)}>
                  {(p) => (
                    <input
                      className="campo mono"
                      type="text"
                      placeholder="Automático (PATH / venv)"
                      {...p}
                      value={v[chave]}
                      onChange={(e) => definir(chave, e.target.value)}
                    />
                  )}
                </Campo>
              );
            })}
          </div>
        </div>

        <div className="cartao cartao-agente">
          <h3>Skills e perfil Sobre mim</h3>
          <CampoOpcao
            id={campo("skillsAutomaticas").id}
            rotulo="Skills automáticas"
            ajuda="Cria skills do Claude Code sozinho a partir dos fluxos do cofre marcados com skill: true."
            marcado={v.skillsAutomaticas}
            aoMudar={(m) => definir("skillsAutomaticas", m)}
          />
          <CampoOpcao
            id={campo("perfilAtivo").id}
            rotulo="Perfil Sobre mim ativo"
            ajuda="No início de cada sessão, envia à IA um resumo das notas de perfil, para ela conhecer você e seus projetos."
            marcado={v.perfilAtivo}
            aoMudar={(m) => definir("perfilAtivo", m)}
          />
          <div className="formulario-campos">
            <Campo rotulo="Pasta do perfil" ajuda="Pasta do cofre com as notas do perfil." {...campo("perfilPasta")}>
              {(p) => (
                <input
                  className="campo"
                  type="text"
                  {...p}
                  value={v.perfilPasta}
                  onChange={(e) => definir("perfilPasta", e.target.value)}
                />
              )}
            </Campo>
            <Campo rotulo="Nota-índice do perfil (MOC)" ajuda="Nota que lista as notas do perfil." {...campo("perfilMoc")}>
              {(p) => (
                <input
                  className="campo"
                  type="text"
                  {...p}
                  value={v.perfilMoc}
                  onChange={(e) => definir("perfilMoc", e.target.value)}
                />
              )}
            </Campo>
            <Campo
              rotulo="Limite do perfil (caracteres, 1000 a 200000)"
              ajuda="O resumo enviado à IA é cortado nesse tamanho."
              {...campo("limite")}
            >
              {(p) => (
                <input
                  className="campo campo-curto"
                  type="text"
                  inputMode="numeric"
                  {...p}
                  value={v.limite}
                  onChange={(e) => definir("limite", e.target.value)}
                />
              )}
            </Campo>
          </div>
          <ListaEditavel
            id={campo("perfilExcluir").id}
            erro={campo("perfilExcluir").erro}
            rotulo="Notas excluídas do perfil"
            ajuda="Notas que nunca entram no resumo enviado à IA, como as com senhas ou dados pessoais."
            itens={v.perfilExcluir}
            aoMudar={(itens) => definir("perfilExcluir", itens)}
            vazio="Nenhuma nota excluída do perfil."
            placeholder="Nome da nota a excluir"
            rotuloAdicionar="Adicionar nota"
          />
        </div>
      </FormularioConfig>
    </section>
  );
}
