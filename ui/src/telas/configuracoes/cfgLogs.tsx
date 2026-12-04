import { useCallback, useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  escolherPasta,
  instalarHooksLogs,
  lerConfigLogs,
  lerEstadoLogs,
  mensagemDeErro,
  reconciliarLogs,
  removerHooksLogs,
  salvarConfigLogs,
  type EstadoLogs,
  type ModoLogs,
  type RelatorioReconciliacao,
} from "../../api";
import { Campo, CampoOpcao, ListaEditavel } from "../../componentes/Campo";
import { confirmar } from "../../componentes/DialogoConfirmacao";
import { COMPLEMENTO_PROXIMO_DESTRAVAR, mensagemAtualizado } from "../../componentes/estadoFormulario";
import { FormularioConfig } from "../../componentes/FormularioConfig";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { useFormularioConfig } from "../../componentes/useFormularioConfig";
import { formatarMomento } from "../../formatos";
import { validarConfigLogs } from "../../validacao";
import {
  ORDEM_CAMPOS_LOGS,
  VALORES_LOGS_INICIAIS,
  configDeLogs,
  validarCamposLogs,
  valoresDeLogs,
  type ValoresLogs,
} from "../valoresConfig";
import { Carregando, useAoMudarEstado } from "./comum";

export function SecaoLogs({ revisaoRota = 0 }: { revisaoRota?: number }) {
  const [estado, setEstado] = useState<EstadoLogs | null>(null);
  const [relatorio, setRelatorio] = useState<RelatorioReconciliacao | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const retornoEstado = useRetorno();

  const formulario = useFormularioConfig<ValoresLogs>({
    valoresIniciais: VALORES_LOGS_INICIAIS,
    ordemCampos: ORDEM_CAMPOS_LOGS,
    validar: validarCamposLogs,
    salvar: async (valores) => {
      const config = configDeLogs(valores);
      const problema = validarConfigLogs(config);
      if (problema) throw new Error(problema);
      return valoresDeLogs(await salvarConfigLogs(config));
    },
    complementoSucesso: COMPLEMENTO_PROXIMO_DESTRAVAR,
  });
  const { carregar: aplicarValores, valores: v, definir } = formulario;
  const { mostrarErro } = retornoEstado;

  const carregarEstado = useCallback(async () => {
    try {
      setEstado(await lerEstadoLogs());
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    }
  }, [mostrarErro]);

  useEffect(() => {
    let ativo = true;
    Promise.all([lerEstadoLogs(), lerConfigLogs()])
      .then(([est, cfg]) => {
        if (!ativo) return;
        setEstado(est);
        aplicarValores(valoresDeLogs(cfg));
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
      setEstado(await lerEstadoLogs());
      retornoEstado.mostrarSucesso(mensagemAtualizado(new Date()));
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  async function acaoHooks(
    opcoes: { titulo: string; mensagem: string; rotulo: string; sucesso: string },
    acao: () => Promise<EstadoLogs["hooks"]>,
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

  async function reconciliar() {
    retornoEstado.limpar();
    setOcupado(true);
    try {
      const resultado = await reconciliarLogs(false);
      setRelatorio(resultado);
      setEstado(await lerEstadoLogs());
      retornoEstado.mostrarSucesso("Reconciliação concluída.");
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  const rotuloModoEstado = estado?.modo === "ativo" ? "Ativo" : estado?.modo === "observar" ? "Observar" : "—";
  const campo = formulario.campo;

  return (
    <section className="secao-config" id="cfg-logs">
      {!formulario.carregado && <Carregando texto="Carregando a configuração de logs..." />}
      {estado && (
        <div className="cartao cartao-agente">
          <h3>Estado</h3>
          <p>O app registra as conversas no cofre.</p>
          <p className="legenda">
            Modo: {rotuloModoEstado} ·{" "}
            {estado.observando ? "Observando arquivos" : "Observador desligado"} · Sessões rastreadas:{" "}
            {estado.rastreadas} · Ignoradas: {estado.ignoradas}
          </p>
          <p className="legenda">
            Última reconciliação:{" "}
            {estado.ultima_reconciliacao ? formatarMomento(estado.ultima_reconciliacao) : "ainda não houve"}
          </p>
          {estado.pasta_saida && (
            <p className="legenda">
              Pasta de saída: <span className="mono">{estado.pasta_saida}</span>
            </p>
          )}
          {estado.ultimo_erro && (
            <p className="erro" role="alert">
              {estado.ultimo_erro}
            </p>
          )}
          <div className="linha-botoes linha-botoes-centro">
            <button className="botao" type="button" disabled={ocupado || !estado.ativo} onClick={() => void reconciliar()}>
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Reconciliar agora
            </button>
            <button className="botao" type="button" disabled={ocupado} onClick={() => void atualizar()}>
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Atualizar
            </button>
            {!estado.ativo && <span className="legenda">Destrave o app para reconciliar as conversas.</span>}
          </div>
          <p className="legenda">
            Reconciliar confere as conversas recentes e cria ou atualiza as notas que estiverem faltando. Atualizar só
            relê o estado acima.
          </p>
          <Retorno retorno={retornoEstado} />
          {relatorio && (
            <div className="bloco-hook">
              <p className="texto-sucesso">
                Verificadas: {relatorio.verificadas} · Criadas: {relatorio.criadas} · Atualizadas:{" "}
                {relatorio.atualizadas} · Ignoradas: {relatorio.ignoradas} · Entradas adicionadas:{" "}
                {relatorio.entradas_adicionadas}
              </p>
              {relatorio.erros.map((item, indice) => (
                <p className="erro" key={`${indice}-${item}`}>
                  {item}
                </p>
              ))}
            </div>
          )}
          <div className="bloco-hook">
            <h3>Hooks do Claude Code</h3>
            <p className="legenda">
              Hook é um aviso automático do Claude Code. Os hooks de log avisam o app quando uma conversa termina,
              para ele registrar o log.
            </p>
            <p className="rotulo">Hooks de log: {estado.hooks.instalado ? "instalado" : "não instalado"}</p>
            <p className="mono" title={estado.hooks.settings}>
              {estado.hooks.settings}
            </p>
            <p className="legenda">
              Executável: <span className="mono">{estado.hooks.exe}</span> (
              {estado.hooks.exe_existe ? "encontrado" : "não encontrado"})
            </p>
            {!estado.hooks.exe_existe && (
              <p className="aviso">Executável do hook não encontrado. Compile ou reinstale o app antes de instalar.</p>
            )}
            {estado.hooks.plugin_antigo && (
              <p className="aviso">Há hooks antigos no arquivo do agente. Remova-os antes de instalar os novos.</p>
            )}
            <div className="linha-botoes">
              <button
                className="botao"
                type="button"
                disabled={ocupado || estado.hooks.instalado}
                aria-label="Instalar os hooks de log do Claude Code"
                onClick={() =>
                  void acaoHooks(
                    {
                      titulo: "Instalar os hooks de log",
                      mensagem: `Isso altera ${estado.hooks.settings} (uma cópia é guardada antes). Para desfazer, use Remover. Feche as sessões abertas do Claude Code antes: elas regravam esse arquivo.`,
                      rotulo: "Instalar hooks",
                      sucesso: "Hooks de log instalados.",
                    },
                    instalarHooksLogs,
                  )
                }
              >
                Instalar
              </button>
              <button
                className="botao"
                type="button"
                disabled={ocupado || !estado.hooks.instalado}
                aria-label="Remover os hooks de log do Claude Code"
                onClick={() =>
                  void acaoHooks(
                    {
                      titulo: "Remover os hooks de log",
                      mensagem: `Isso tira os hooks de log de ${estado.hooks.settings} (uma cópia é guardada antes). Para desfazer, use Instalar. Feche as sessões abertas do Claude Code antes.`,
                      rotulo: "Remover hooks",
                      sucesso: "Hooks de log removidos.",
                    },
                    removerHooksLogs,
                  )
                }
              >
                Remover
              </button>
            </div>
          </div>
        </div>
      )}

      <FormularioConfig formulario={formulario}>
        <div className="cartao cartao-agente">
          <h3>Quando registrar</h3>
          <div className="formulario-campos">
            <Campo
              rotulo="Modo"
              ajuda="Ativo cria e atualiza as notas de log. Observar só acompanha as conversas, sem escrever notas."
              {...campo("modo")}
            >
              {(p) => (
                <select
                  className="campo"
                  {...p}
                  value={v.modo}
                  onChange={(e) => definir("modo", e.target.value as ModoLogs)}
                >
                  <option value="ativo">Ativo</option>
                  <option value="observar">Observar</option>
                </select>
              )}
            </Campo>
            <Campo
              rotulo="Tempo de espera (segundos, 0 a 300)"
              ajuda="Quanto o app espera depois de uma mudança antes de gravar, para juntar várias seguidas."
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
            <Campo
              rotulo="Dias a reconciliar (1 a 365)"
              ajuda="Até quantos dias para trás a reconciliação confere as conversas."
              {...campo("dias")}
            >
              {(p) => (
                <input
                  className="campo campo-curto"
                  type="text"
                  inputMode="numeric"
                  {...p}
                  value={v.dias}
                  onChange={(e) => definir("dias", e.target.value)}
                />
              )}
            </Campo>
          </div>
          <CampoOpcao
            id={campo("observarArquivos").id}
            rotulo="Observar arquivos"
            ajuda="Acompanha as pastas de conversas e registra sozinho quando algo muda."
            marcado={v.observarArquivos}
            aoMudar={(m) => definir("observarArquivos", m)}
          />
        </div>

        <div className="cartao cartao-agente">
          <h3>Onde gravar</h3>
          <div className="formulario-campos">
            <Campo
              rotulo="Raiz de projetos no cofre"
              ajuda="Pasta do cofre onde ficam as pastas dos projetos."
              {...campo("raizProjetos")}
            >
              {(p) => (
                <input
                  className="campo"
                  type="text"
                  {...p}
                  value={v.raizProjetos}
                  onChange={(e) => definir("raizProjetos", e.target.value)}
                />
              )}
            </Campo>
            <Campo
              rotulo="Pasta de logs do projeto"
              ajuda="Subpasta de cada projeto que recebe os logs das conversas."
              {...campo("pastaLogsProjeto")}
            >
              {(p) => (
                <input
                  className="campo"
                  type="text"
                  {...p}
                  value={v.pastaLogsProjeto}
                  onChange={(e) => definir("pastaLogsProjeto", e.target.value)}
                />
              )}
            </Campo>
          </div>
          <Campo
            rotulo="Pasta do Claude (opcional)"
            ajuda="Deixe vazio para usar a pasta padrão do Claude Code no seu usuário."
            {...campo("pastaClaude")}
          >
            {(p) => (
              <div className="filtros">
                <input
                  className="campo mono"
                  type="text"
                  placeholder="Padrão (~/.claude)"
                  {...p}
                  value={v.pastaClaude}
                  onChange={(e) => definir("pastaClaude", e.target.value)}
                />
                <button
                  className="botao"
                  type="button"
                  onClick={() =>
                    void escolherPasta("Escolha a pasta do Claude")
                      .then((escolha) => {
                        if (escolha) definir("pastaClaude", escolha);
                      })
                      .catch((e: unknown) => retornoEstado.mostrarErro(mensagemDeErro(e)))
                  }
                >
                  Escolher pasta
                </button>
              </div>
            )}
          </Campo>
          <ListaEditavel
            id={campo("pastasAcompanhadas").id}
            erro={campo("pastasAcompanhadas").erro}
            rotulo="Pastas acompanhadas"
            ajuda="Pastas extras com conversas para acompanhar, além da pasta do Claude."
            itens={v.pastasAcompanhadas}
            aoMudar={(itens) => definir("pastasAcompanhadas", itens)}
            vazio="Nenhuma pasta adicional acompanhada."
            placeholder="Ex.: D:\Conversas"
            rotuloAdicionar="Acrescentar pasta"
            monoespaco
            aoEscolher={() => escolherPasta("Escolha a pasta acompanhada")}
          />
        </div>
      </FormularioConfig>
    </section>
  );
}
