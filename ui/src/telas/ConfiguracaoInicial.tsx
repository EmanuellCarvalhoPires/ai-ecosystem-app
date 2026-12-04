import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { Check, Folder } from "lucide-react";
import {
  apontarAgente,
  configurar,
  escolherPasta,
  inspecionarPasta,
  instalarHook,
  listarAgentes,
  mensagemDeErro,
  type Agente,
  type EstadoServico,
  type TipoAgente,
  type ValidacaoPasta,
} from "../api";
import { BarraTituloJanela } from "../componentes/BarraTituloJanela";
import { BlocoCodigoRecuperacao } from "../componentes/BlocoCodigoRecuperacao";
import { BotaoMostrarSenha } from "../componentes/BotaoMostrarSenha";
import { confirmarCodigoPendente, lerCodigoPendente } from "../componentes/codigoPendente";
import { PORTA_PADRAO, validarPastaCofre, validarPorta } from "../validacao";
import {
  conectarAgentesSelecionados,
  dicaSenha,
  nomeDaPasta,
  passoInicialDoAssistente,
  podeConfirmarCodigoGuardado,
  selecaoInicialAgentes,
  tipoDoAgente,
  validarSenhasComCampo,
  type PassoAssistente,
  type ResultadoConexaoAgentes,
} from "./entrada";

const TITULOS: Record<PassoAssistente, string> = {
  1: "Pasta do cofre",
  2: "Senha de abertura",
  3: "Agentes e porta",
  4: "Código de recuperação",
};

const PASSOS: PassoAssistente[] = [1, 2, 3, 4];

export function ConfiguracaoInicial({
  estadoInicial,
  aoConcluir,
}: {
  estadoInicial?: EstadoServico;
  aoConcluir: (estado: EstadoServico) => void;
}) {
  const [passo, setPasso] = useState<PassoAssistente>(() => passoInicialDoAssistente(estadoInicial));
  const [pasta, setPasta] = useState(() => estadoInicial?.pasta_cofre ?? "");
  const [validacao, setValidacao] = useState<ValidacaoPasta | null>(null);
  const [senha, setSenha] = useState("");
  const [confirmacao, setConfirmacao] = useState("");
  const [mostrarSenha, setMostrarSenha] = useState(false);
  const [porta, setPorta] = useState(() =>
    estadoInicial?.porta ? String(estadoInicial.porta) : String(PORTA_PADRAO),
  );
  const [agentes, setAgentes] = useState<Agente[]>([]);
  const [agentesSelecionados, setAgentesSelecionados] = useState<Record<TipoAgente, boolean>>({
    "claude-code": false,
    antigravity: false,
    "grok-build": false,
  });
  const [resultadoConexao, setResultadoConexao] = useState<ResultadoConexaoAgentes | null>(null);
  const [codigoRecuperacao, setCodigoRecuperacao] = useState<string | null>(null);
  const [carregandoCodigo, setCarregandoCodigo] = useState(false);
  const [codigoGuardado, setCodigoGuardado] = useState(false);
  const [estadoCriado, setEstadoCriado] = useState<EstadoServico | null>(estadoInicial ?? null);
  const [erro, setErro] = useState<string | null>(null);
  const [campoInvalido, setCampoInvalido] = useState<"senha" | "confirmacao" | "porta" | null>(null);
  const [enviando, setEnviando] = useState(false);

  const botaoPasta = useRef<HTMLButtonElement>(null);
  const botaoContinuar = useRef<HTMLButtonElement>(null);
  const campoSenha = useRef<HTMLInputElement>(null);
  const campoConfirmacao = useRef<HTMLInputElement>(null);
  const campoPorta = useRef<HTMLInputElement>(null);
  const botaoCopiarCodigo = useRef<HTMLButtonElement>(null);
  const checkboxCodigo = useRef<HTMLInputElement>(null);

  useEffect(() => {
    listarAgentes()
      .then((lista) => {
        setAgentes(lista);
        setAgentesSelecionados(selecaoInicialAgentes(lista));
      })
      .catch(() => setAgentes([]));
  }, []);

  const carregarCodigoPendente = useCallback(async () => {
    setCarregandoCodigo(true);
    try {
      const codigo = await lerCodigoPendente();
      if (codigo) {
        setCodigoRecuperacao(codigo);
        setErro(null);
      } else {
        setErro("Não encontrei o código de recuperação pendente. Tente recarregar.");
      }
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setCarregandoCodigo(false);
    }
  }, []);

  // Se o assistente abrir ou reabrir já no passo 4 (antes de confirmar), busca o código sem descartá-lo.
  useEffect(() => {
    if (passo !== 4 || codigoRecuperacao !== null) return;
    let ativo = true;
    setCarregandoCodigo(true);
    void lerCodigoPendente()
      .then((codigo) => {
        if (!ativo) return;
        if (codigo) {
          setCodigoRecuperacao(codigo);
          setErro(null);
        } else {
          setErro("Não encontrei o código de recuperação pendente. Tente recarregar.");
        }
      })
      .catch((e: unknown) => {
        if (ativo) setErro(mensagemDeErro(e));
      })
      .finally(() => {
        if (ativo) setCarregandoCodigo(false);
      });
    return () => {
      ativo = false;
    };
  }, [passo, codigoRecuperacao]);

  // Cada passo começa com o foco no primeiro controle útil.
  useEffect(() => {
    if (passo === 1) botaoPasta.current?.focus();
    if (passo === 2) campoSenha.current?.focus();
    if (passo === 3) campoPorta.current?.focus();
    if (passo === 4 && codigoRecuperacao) botaoCopiarCodigo.current?.focus();
  }, [passo, codigoRecuperacao]);

  async function aoEscolherPasta() {
    setErro(null);
    setCampoInvalido(null);
    try {
      const escolhida = await escolherPasta();
      if (escolhida === null) return;
      setPasta(escolhida);
      const inspecao = await inspecionarPasta(escolhida);
      setValidacao(inspecao);
      if (inspecao.existe) {
        requestAnimationFrame(() => botaoContinuar.current?.focus());
      }
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }

  function avancarDoPasso1() {
    const problema = validarPastaCofre(pasta, validacao);
    if (problema) {
      setErro(problema);
      botaoPasta.current?.focus();
      return;
    }
    setErro(null);
    setCampoInvalido(null);
    setPasso(2);
  }

  function avancarDoPasso2() {
    const problema = validarSenhasComCampo(senha, confirmacao);
    if (problema) {
      setErro(problema.erro);
      setCampoInvalido(problema.campo);
      if (problema.campo === "senha") campoSenha.current?.focus();
      else campoConfirmacao.current?.focus();
      return;
    }
    setErro(null);
    setCampoInvalido(null);
    setPasso(3);
  }

  function voltar() {
    if (passo >= 4) return;
    setErro(null);
    setCampoInvalido(null);
    setPasso((passo - 1) as PassoAssistente);
  }

  async function criarCofreEIrParaCodigo() {
    const problema = validarPorta(porta);
    if (problema) {
      setErro(problema);
      setCampoInvalido("porta");
      campoPorta.current?.focus();
      return;
    }
    setErro(null);
    setCampoInvalido(null);
    setEnviando(true);
    try {
      const novoEstado = await configurar(pasta, Number(porta.trim()), senha);
      setEstadoCriado(novoEstado);
      setSenha("");
      setConfirmacao("");
      const conexao = await conectarAgentesSelecionados(agentes, agentesSelecionados, {
        conectarMcp: apontarAgente,
        instalarHook,
        formatarErro: mensagemDeErro,
      });
      setResultadoConexao(conexao);
      const codigo = await lerCodigoPendente();
      setCodigoRecuperacao(codigo);
      setPasso(4);
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setEnviando(false);
    }
  }

  async function concluirPasso4() {
    if (!podeConfirmarCodigoGuardado(codigoRecuperacao, codigoGuardado, enviando)) {
      setErro("Marque a confirmação de que você guardou o código antes de continuar.");
      checkboxCodigo.current?.focus();
      return;
    }
    setErro(null);
    setEnviando(true);
    try {
      const estadoConfirmado = await confirmarCodigoPendente();
      aoConcluir(estadoConfirmado ?? estadoCriado!);
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setEnviando(false);
    }
  }

  // Enter avança o passo (ou conclui, no último).
  function aoEnviar(evento: FormEvent<HTMLFormElement>) {
    evento.preventDefault();
    if (enviando) return;
    if (passo === 1) avancarDoPasso1();
    else if (passo === 2) avancarDoPasso2();
    else if (passo === 3) void criarCofreEIrParaCodigo();
    else void concluirPasso4();
  }

  function subtitulo(n: PassoAssistente) {
    if (n === 1) {
      return pasta ? (
        <span className="mono nome-pasta" title={pasta}>
          {nomeDaPasta(pasta)}
        </span>
      ) : (
        <span>Ainda não escolhida</span>
      );
    }
    if (n === 2) {
      return <span>{passo > 2 ? "Cadastrada" : "Destrava o app ao abrir"}</span>;
    }
    if (n === 3) {
      return <span>{passo > 3 ? "Configurados" : "Conectar em 1 clique"}</span>;
    }
    return <span>Guarde antes de entrar</span>;
  }

  const cofreEncontrado = validacao !== null && validacao.existe && validacao.tem_obsidian;
  const agentesEncontrados = agentes.filter((a) => a.encontrado);
  const dica = dicaSenha(senha);
  const tipoSenha = mostrarSenha ? "text" : "password";

  return (
    <div className="tela">
      <BarraTituloJanela>
        <span data-tauri-drag-region>Configuração inicial</span>
      </BarraTituloJanela>
      <div className="assistente">
        <aside className="passos" aria-label="Passos da configuração">
          <span className="passos-rotulo">Passo {passo} de 4</span>
          {PASSOS.map((n) => (
            <div
              key={n}
              className={n < passo ? "passo passo-feito" : n === passo ? "passo passo-atual" : "passo"}
              aria-current={n === passo ? "step" : undefined}
            >
              <span className="passo-numero">
                {n < passo ? <Check size={14} strokeWidth={1.75} aria-hidden /> : n}
              </span>
              <div>
                <strong>{TITULOS[n]}</strong>
                {subtitulo(n)}
              </div>
            </div>
          ))}
        </aside>
        <main className="conteudo">
          <form className="assistente-formulario" onSubmit={aoEnviar} noValidate>
            {passo === 1 && (
              <>
                <div className="grupo-titulo">
                  <h1>Onde ficam suas notas?</h1>
                  <p className="descricao">
                    Escolha uma pasta existente ou crie uma pasta nova para o seu cofre de notas. O app guarda nela suas
                    notas, quadros e registros.
                  </p>
                </div>
                <div className="grupo-campo">
                  <button
                    ref={botaoPasta}
                    className="botao"
                    type="button"
                    onClick={() => void aoEscolherPasta()}
                    autoFocus
                  >
                    <Folder size={16} strokeWidth={1.75} aria-hidden />
                    {pasta ? "Escolher outra pasta" : "Escolher pasta"}
                  </button>
                  {pasta && <span className="mono">{pasta}</span>}
                  {cofreEncontrado && (
                    <p className="texto-sucesso" role="status">
                      Cofre compatível detectado.
                    </p>
                  )}
                </div>
              </>
            )}
            {passo === 2 && (
              <>
                <div className="grupo-titulo">
                  <h1>Crie a senha de abertura</h1>
                  <p className="descricao">
                    Essa senha destrava o app sempre que ele abrir e protege seus segredos. Se você esquecer, o código
                    de recuperação — exibido no último passo antes de entrar — permite criar outra.
                  </p>
                </div>
                <div className="grupo-campo">
                  <label className="rotulo" htmlFor="senha">
                    Senha
                  </label>
                  <div className="campo-com-botao">
                    <input
                      id="senha"
                      ref={campoSenha}
                      className="campo"
                      type={tipoSenha}
                      autoComplete="new-password"
                      aria-describedby="dica-senha"
                      aria-invalid={campoInvalido === "senha" ? true : undefined}
                      value={senha}
                      onChange={(e) => setSenha(e.target.value)}
                    />
                    <BotaoMostrarSenha
                      visivel={mostrarSenha}
                      aoAlternar={() => setMostrarSenha((v) => !v)}
                      rotuloMostrar="Mostrar as senhas"
                      rotuloOcultar="Ocultar as senhas"
                    />
                  </div>
                </div>
                <div className="grupo-campo">
                  <label className="rotulo" htmlFor="confirmacao">
                    Confirme a senha
                  </label>
                  <input
                    id="confirmacao"
                    ref={campoConfirmacao}
                    className="campo"
                    type={tipoSenha}
                    autoComplete="new-password"
                    aria-invalid={campoInvalido === "confirmacao" ? true : undefined}
                    value={confirmacao}
                    onChange={(e) => setConfirmacao(e.target.value)}
                  />
                </div>
                <p id="dica-senha" className="legenda">
                  {dica ? `Pelo menos 8 caracteres. ${dica}` : "Pelo menos 8 caracteres. Tamanho bom."}
                </p>
              </>
            )}
            {passo === 3 && (
              <>
                <div className="grupo-titulo">
                  <h1>Agentes de IA e porta</h1>
                  <p className="descricao">
                    Conecte os agentes encontrados nesta máquina ao AI Ecosystem (MCP e hooks) em um clique. Você pode
                    alterar isso depois em Configurações &gt; Agentes.
                  </p>
                </div>
                <div className="cartao">
                  {agentesEncontrados.length === 0 ? (
                    <p className="legenda">
                      Nenhum agente de IA foi detectado nesta máquina. O app já funciona normalmente como editor de
                      notas, Kanban e cofre de segredos; quando instalar o Claude Code, o Antigravity ou o Grok Build,
                      conecte-os em Configurações &gt; Agentes.
                    </p>
                  ) : (
                    agentes.map((a) => {
                      const tipo = tipoDoAgente(a.nome);
                      const marcado = tipo !== null && agentesSelecionados[tipo];
                      return (
                        <div className="item-lista" key={a.nome}>
                          <span className={a.encontrado ? "ponto ponto-ok" : "ponto ponto-neutro"} />
                          <div>
                            <strong>{a.nome}</strong>
                            {a.encontrado && tipo !== null ? (
                              <>
                                <label className="checkbox-linha">
                                  <input
                                    type="checkbox"
                                    checked={marcado}
                                    disabled={enviando}
                                    onChange={(e) =>
                                      setAgentesSelecionados((atual) => ({
                                        ...atual,
                                        [tipo]: e.target.checked,
                                      }))
                                    }
                                  />
                                  <span>Conectar ao AI Ecosystem (MCP + hooks)</span>
                                </label>
                                <p className="legenda">Encontrado em {a.caminho}</p>
                              </>
                            ) : (
                              <p className="legenda">Não encontrado nesta máquina</p>
                            )}
                          </div>
                        </div>
                      );
                    })
                  )}
                </div>
                <div className="grupo-campo">
                  <label className="rotulo" htmlFor="porta">
                    Porta do serviço
                  </label>
                  <input
                    id="porta"
                    ref={campoPorta}
                    className="campo campo-curto"
                    inputMode="numeric"
                    aria-describedby="dica-porta"
                    aria-invalid={campoInvalido === "porta" ? true : undefined}
                    value={porta}
                    onChange={(e) => setPorta(e.target.value)}
                  />
                  <p id="dica-porta" className="legenda">
                    O serviço só atende neste computador. Os agentes descobrem a porta sozinhos; mude só se outra
                    coisa já usar esta.
                  </p>
                </div>
              </>
            )}
            {passo === 4 && (
              <>
                <div className="grupo-titulo">
                  <h1>Guarde o código de recuperação</h1>
                  <p className="descricao">
                    Use este código na tela de destravar se você esquecer a senha. Ele aparece apenas agora; sem ele,
                    não é possível recuperar os segredos guardados.
                  </p>
                </div>
                {resultadoConexao && resultadoConexao.conectados.length > 0 && (
                  <p className="texto-sucesso" role="status">
                    Agentes conectados: {resultadoConexao.conectados.join(", ")}.
                  </p>
                )}
                {resultadoConexao && resultadoConexao.falhas.length > 0 && (
                  <div className="aviso" role="status">
                    {resultadoConexao.falhas.map((f) => (
                      <p key={f.nome}>
                        Não foi possível conectar {f.nome} agora ({f.erro}). Você pode tentar novamente em Configurações
                        &gt; Agentes.
                      </p>
                    ))}
                  </div>
                )}
                {codigoRecuperacao ? (
                  <BlocoCodigoRecuperacao
                    codigo={codigoRecuperacao}
                    confirmado={codigoGuardado}
                    aoMudarConfirmado={setCodigoGuardado}
                    desabilitado={enviando}
                    refBotaoCopiar={botaoCopiarCodigo}
                    refCheckbox={checkboxCodigo}
                    aoErro={setErro}
                    aoConfirmarPorTeclado={() => void concluirPasso4()}
                  />
                ) : (
                  <div className="grupo-campo">
                    <p className="legenda">
                      {carregandoCodigo ? "Gerando código de recuperação..." : "Código indisponível no momento."}
                    </p>
                    {!carregandoCodigo && (
                      <div className="linha-botoes">
                        <button className="botao" type="button" onClick={() => void carregarCodigoPendente()}>
                          Tentar novamente
                        </button>
                      </div>
                    )}
                  </div>
                )}
              </>
            )}
            <div className="linha-erro" aria-live="polite">
              {erro && (
                <p className="erro" role="alert">
                  {erro}
                </p>
              )}
            </div>
            <div className="linha-botoes linha-botoes-assistente">
              {passo > 1 && passo < 4 && (
                <button className="botao" type="button" disabled={enviando} onClick={voltar}>
                  Voltar
                </button>
              )}
              {passo === 1 && (
                <button
                  ref={botaoContinuar}
                  className="botao botao-primario"
                  type="submit"
                  disabled={pasta === ""}
                >
                  Continuar
                </button>
              )}
              {passo === 2 && (
                <button className="botao botao-primario" type="submit">
                  Continuar
                </button>
              )}
              {passo === 3 && (
                <button className="botao botao-primario" type="submit" disabled={enviando}>
                  {enviando ? "Criando cofre..." : "Criar cofre e ver código"}
                </button>
              )}
              {passo === 4 && (
                <button
                  className="botao botao-primario"
                  type="submit"
                  disabled={!podeConfirmarCodigoGuardado(codigoRecuperacao, codigoGuardado, enviando)}
                >
                  {enviando ? "Abrindo..." : "Concluir e entrar"}
                </button>
              )}
            </div>
          </form>
        </main>
      </div>
    </div>
  );
}
