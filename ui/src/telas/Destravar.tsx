import { useEffect, useRef, useState, type FormEvent } from "react";
import { Folder, Info, KeyRound, Lock, TriangleAlert } from "lucide-react";
import { destravar, lerEstado, mensagemDeErro, recuperarSenha, type EstadoServico } from "../api";
import { BarraTituloJanela } from "../componentes/BarraTituloJanela";
import { BotaoMostrarSenha } from "../componentes/BotaoMostrarSenha";
import { IndicadorForcaSenha } from "../componentes/IndicadorForcaSenha";
import {
  AVISO_TOKENS_PLUGIN_ANTES,
  aplicarErroRecuperacao,
  avisoTokensDescartadosDepois,
  nomeDaPasta,
  validarFormularioRecuperacao,
  type CampoRecuperacao,
} from "./entrada";

export function Destravar({
  aoDestravar,
  pastaCofre,
}: {
  aoDestravar: (estado: EstadoServico) => void;
  pastaCofre?: string | null;
}) {
  const [modo, setModo] = useState<"destravar" | "recuperar">("destravar");
  const [caminhoCofre, setCaminhoCofre] = useState<string | null>(pastaCofre ?? null);
  const [senha, setSenha] = useState("");
  const [mostrarSenhaDestravar, setMostrarSenhaDestravar] = useState(false);
  const [codigo, setCodigo] = useState("");
  const [novaSenha, setNovaSenha] = useState("");
  const [confirmacao, setConfirmacao] = useState("");
  const [mostrarNovaSenha, setMostrarNovaSenha] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [campoInvalido, setCampoInvalido] = useState<CampoRecuperacao | null>(null);
  const [aviso, setAviso] = useState<string | null>(null);
  const [senhaPendente, setSenhaPendente] = useState<string | null>(null);
  const [enviando, setEnviando] = useState(false);

  const campoSenhaDestravar = useRef<HTMLInputElement>(null);
  const campoCodigo = useRef<HTMLInputElement>(null);
  const campoNovaSenha = useRef<HTMLInputElement>(null);
  const campoConfirmacao = useRef<HTMLInputElement>(null);
  const botaoContinuarAviso = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (pastaCofre !== undefined) {
      setCaminhoCofre(pastaCofre);
      return;
    }
    let ativo = true;
    void lerEstado()
      .then((estado) => {
        if (ativo && estado.pasta_cofre) setCaminhoCofre(estado.pasta_cofre);
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
    };
  }, [pastaCofre]);

  useEffect(() => {
    if (aviso) {
      botaoContinuarAviso.current?.focus();
    } else if (modo === "destravar") {
      campoSenhaDestravar.current?.focus();
    } else {
      campoCodigo.current?.focus();
    }
  }, [modo, aviso]);

  function focarCampoRecuperacao(campo: CampoRecuperacao | null) {
    if (campo === "codigo") campoCodigo.current?.focus();
    else if (campo === "novaSenha") campoNovaSenha.current?.focus();
    else if (campo === "confirmacao") campoConfirmacao.current?.focus();
  }

  async function aoEnviarDestravar(evento: FormEvent<HTMLFormElement>) {
    evento.preventDefault();
    if (enviando) return;
    setErro(null);
    setEnviando(true);
    try {
      const novoEstado = await destravar(senha);
      setSenha("");
      aoDestravar(novoEstado);
    } catch (e) {
      setErro(mensagemDeErro(e));
      setSenha("");
      requestAnimationFrame(() => campoSenhaDestravar.current?.focus());
    } finally {
      setEnviando(false);
    }
  }

  async function aoEnviarRecuperar(evento: FormEvent<HTMLFormElement>) {
    evento.preventDefault();
    if (enviando) return;
    setErro(null);
    setCampoInvalido(null);

    const erroValidacao = validarFormularioRecuperacao(codigo, novaSenha, confirmacao);
    if (erroValidacao) {
      setErro(erroValidacao.erro);
      setCampoInvalido(erroValidacao.campo);
      focarCampoRecuperacao(erroValidacao.campo);
      return;
    }

    setEnviando(true);
    const codigoAtual = codigo.trim();
    const senhaAtual = novaSenha;
    // Só as senhas são limpas; o código (longo) fica, para o usuário conferir e tentar de novo.
    setNovaSenha("");
    setConfirmacao("");
    try {
      const descartados = await recuperarSenha(codigoAtual, senhaAtual);
      setCodigo("");
      if (descartados > 0) {
        setSenhaPendente(senhaAtual);
        setAviso(avisoTokensDescartadosDepois(descartados));
      } else {
        try {
          const novoEstado = await destravar(senhaAtual);
          aoDestravar(novoEstado);
        } catch (e) {
          setModo("destravar");
          setErro(mensagemDeErro(e));
        }
      }
    } catch (e) {
      const proximo = aplicarErroRecuperacao({ codigo }, mensagemDeErro(e));
      setErro(proximo.erro);
      setCampoInvalido(proximo.campoFoco);
      requestAnimationFrame(() => focarCampoRecuperacao(proximo.campoFoco));
    } finally {
      setEnviando(false);
    }
  }

  async function aoContinuar() {
    if (enviando || senhaPendente === null) return;
    const senhaParaUsar = senhaPendente;
    setSenhaPendente(null);
    setErro(null);
    setEnviando(true);
    try {
      const novoEstado = await destravar(senhaParaUsar);
      setAviso(null);
      aoDestravar(novoEstado);
    } catch (e) {
      setAviso(null);
      setModo("destravar");
      setErro(mensagemDeErro(e));
    } finally {
      setEnviando(false);
    }
  }

  function alternarModo(novoModo: "destravar" | "recuperar") {
    setModo(novoModo);
    setErro(null);
    setCampoInvalido(null);
    setAviso(null);
    setSenhaPendente(null);
    setSenha("");
    setMostrarSenhaDestravar(false);
    setCodigo("");
    setNovaSenha("");
    setConfirmacao("");
    setMostrarNovaSenha(false);
  }

  const tipoNovaSenha = mostrarNovaSenha ? "text" : "password";
  const nomeCofre = caminhoCofre ? nomeDaPasta(caminhoCofre) || "Cofre" : "Cofre";

  return (
    <div className="tela">
      <BarraTituloJanela>
        <span data-tauri-drag-region>
          {aviso ? "Senha redefinida" : modo === "recuperar" ? "Recuperar senha" : "Travado"}
        </span>
      </BarraTituloJanela>
      <main className="centro">
        <section className="cartao-destravar" aria-label={modo === "recuperar" ? "Recuperar senha" : "Destravar cofre"}>
          <div className="destravar-topo">
            <span className="destravar-selo" aria-hidden="true">
              {modo === "recuperar" && !aviso ? (
                <KeyRound size={20} strokeWidth={1.75} aria-hidden />
              ) : (
                <Lock size={20} strokeWidth={1.75} aria-hidden />
              )}
            </span>
            <span className="pilula-cofre" title={caminhoCofre ?? undefined}>
              <Folder size={13} strokeWidth={1.75} aria-hidden />
              <span>{nomeCofre}</span>
            </span>
          </div>
          {aviso ? (
            <>
              <div className="destravar-cabecalho">
                <h1>Senha redefinida</h1>
                <p className="aviso" role="alert">
                  {aviso}
                </p>
              </div>
              <button
                ref={botaoContinuarAviso}
                className="botao botao-primario botao-destravar"
                type="button"
                autoFocus
                disabled={enviando}
                onClick={() => void aoContinuar()}
              >
                {enviando ? "Destravando..." : "Continuar"}
              </button>
            </>
          ) : modo === "destravar" ? (
            <>
              <div className="destravar-cabecalho">
                <h1>Destravar cofre</h1>
                <p className="descricao">
                  Digite a senha cadastrada para abrir o cofre e as tools dos agentes.
                </p>
              </div>
              <form className="destravar-formulario" onSubmit={aoEnviarDestravar}>
                <div className="grupo-campo">
                  <label className="rotulo" htmlFor="senha">
                    Senha
                  </label>
                  <div className="campo-senha">
                    <input
                      id="senha"
                      ref={campoSenhaDestravar}
                      className="campo"
                      type={mostrarSenhaDestravar ? "text" : "password"}
                      autoComplete="current-password"
                      autoFocus
                      aria-invalid={erro ? true : undefined}
                      value={senha}
                      onChange={(e) => setSenha(e.target.value)}
                    />
                    <BotaoMostrarSenha
                      visivel={mostrarSenhaDestravar}
                      aoAlternar={() => setMostrarSenhaDestravar((v) => !v)}
                    />
                  </div>
                </div>
                <div className="linha-erro" aria-live="polite">
                  {erro && (
                    <p className="erro" role="alert">
                      {erro}
                    </p>
                  )}
                </div>
                <button
                  className="botao botao-primario botao-destravar"
                  type="submit"
                  disabled={enviando || senha === ""}
                >
                  {enviando ? "Destravando..." : "Destravar cofre"}
                </button>
              </form>
              <button
                className="botao-link destravar-link"
                type="button"
                onClick={() => alternarModo("recuperar")}
              >
                Esqueci a senha
              </button>
              <footer className="destravar-rodape">
                <Info size={13} strokeWidth={1.75} aria-hidden />
                <span>Ao fechar a janela, o app continua na bandeja.</span>
              </footer>
            </>
          ) : (
            <>
              <div className="destravar-cabecalho">
                <h1>Recuperar senha</h1>
                <p className="descricao">
                  Use o código de recuperação salvo na configuração inicial para criar uma senha nova.
                </p>
              </div>
              <div className="aviso-entrada destravar-aviso" role="note">
                <TriangleAlert className="aviso-entrada-icone" size={16} strokeWidth={1.75} aria-hidden />
                <p className="legenda">{AVISO_TOKENS_PLUGIN_ANTES}</p>
              </div>
              <form className="destravar-formulario" onSubmit={aoEnviarRecuperar} noValidate>
                <div className="grupo-campo">
                  <label className="rotulo" htmlFor="codigo">
                    Código de recuperação
                  </label>
                  <input
                    id="codigo"
                    ref={campoCodigo}
                    className="campo mono"
                    type="text"
                    autoComplete="off"
                    autoCapitalize="off"
                    spellCheck={false}
                    autoFocus
                    aria-invalid={campoInvalido === "codigo" ? true : undefined}
                    value={codigo}
                    onChange={(e) => setCodigo(e.target.value)}
                  />
                </div>
                <div className="grupo-campo">
                  <label className="rotulo" htmlFor="nova-senha">
                    Nova senha
                  </label>
                  <div className="campo-senha">
                    <input
                      id="nova-senha"
                      ref={campoNovaSenha}
                      className="campo"
                      type={tipoNovaSenha}
                      autoComplete="new-password"
                      aria-describedby="dica-nova-senha"
                      aria-invalid={campoInvalido === "novaSenha" ? true : undefined}
                      value={novaSenha}
                      onChange={(e) => setNovaSenha(e.target.value)}
                    />
                    <BotaoMostrarSenha
                      visivel={mostrarNovaSenha}
                      aoAlternar={() => setMostrarNovaSenha((v) => !v)}
                      rotuloMostrar="Mostrar as novas senhas"
                      rotuloOcultar="Ocultar as novas senhas"
                    />
                  </div>
                </div>
                <div className="grupo-campo">
                  <label className="rotulo" htmlFor="confirmacao">
                    Confirmação da nova senha
                  </label>
                  <input
                    id="confirmacao"
                    ref={campoConfirmacao}
                    className="campo"
                    type={tipoNovaSenha}
                    autoComplete="new-password"
                    aria-invalid={campoInvalido === "confirmacao" ? true : undefined}
                    value={confirmacao}
                    onChange={(e) => setConfirmacao(e.target.value)}
                  />
                </div>
                <IndicadorForcaSenha senha={novaSenha} idTexto="dica-nova-senha" />
                <div className="linha-erro" aria-live="polite">
                  {erro && (
                    <p className="erro" role="alert">
                      {erro}
                    </p>
                  )}
                </div>
                <button
                  className="botao botao-primario botao-destravar"
                  type="submit"
                  disabled={enviando || codigo.trim() === "" || novaSenha === ""}
                >
                  {enviando ? "Recuperando..." : "Redefinir e destravar"}
                </button>
              </form>
              <button
                className="botao-link destravar-link"
                type="button"
                onClick={() => alternarModo("destravar")}
              >
                Voltar para destravar
              </button>
            </>
          )}
        </section>
      </main>
    </div>
  );
}
