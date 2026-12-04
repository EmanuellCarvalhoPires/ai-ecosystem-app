import { useEffect, useRef, useState, type FormEvent } from "react";
import { KeyRound, Lock, TriangleAlert } from "lucide-react";
import { destravar, mensagemDeErro, recuperarSenha, type EstadoServico } from "../api";
import { BarraTituloJanela } from "../componentes/BarraTituloJanela";
import { BotaoMostrarSenha } from "../componentes/BotaoMostrarSenha";
import {
  AVISO_TOKENS_PLUGIN_ANTES,
  aplicarErroRecuperacao,
  avisoTokensDescartadosDepois,
  dicaSenha,
  validarFormularioRecuperacao,
  type CampoRecuperacao,
} from "./entrada";

export function Destravar({ aoDestravar }: { aoDestravar: (estado: EstadoServico) => void }) {
  const [modo, setModo] = useState<"destravar" | "recuperar">("destravar");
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

  const dica = dicaSenha(novaSenha);
  const tipoNovaSenha = mostrarNovaSenha ? "text" : "password";

  return (
    <div className="tela">
      <BarraTituloJanela>
        <span data-tauri-drag-region>
          {aviso ? "Senha redefinida" : modo === "recuperar" ? "Recuperar senha" : "Travado"}
        </span>
      </BarraTituloJanela>
      <div className="centro">
        <div className="coluna">
          {aviso ? (
            <div className="grupo-titulo">
              <span className="selo-icone">
                <Lock size={22} strokeWidth={1.75} aria-hidden />
              </span>
              <h1>Senha redefinida</h1>
              <p className="aviso" role="alert">
                {aviso}
              </p>
              <div className="linha-botoes">
                <button
                  ref={botaoContinuarAviso}
                  className="botao botao-primario"
                  type="button"
                  autoFocus
                  disabled={enviando}
                  onClick={() => void aoContinuar()}
                >
                  {enviando ? "Destravando..." : "Continuar"}
                </button>
              </div>
            </div>
          ) : modo === "destravar" ? (
            <>
              <div className="grupo-titulo">
                <span className="selo-icone">
                  <Lock size={22} strokeWidth={1.75} aria-hidden />
                </span>
                <h1>Destravar o AI Ecosystem</h1>
                <p className="descricao">
                  Digite a senha cadastrada para abrir o cofre e as tools dos agentes.
                </p>
              </div>
              <form className="grupo-campo" onSubmit={aoEnviarDestravar}>
                <label className="rotulo" htmlFor="senha">
                  Senha
                </label>
                <div className="campo-com-botao">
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
                <div className="linha-erro" aria-live="polite">
                  {erro && (
                    <p className="erro" role="alert">
                      {erro}
                    </p>
                  )}
                </div>
                <button
                  className="botao botao-primario"
                  type="submit"
                  disabled={enviando || senha === ""}
                >
                  {enviando ? "Destravando..." : "Destravar"}
                </button>
              </form>
              <div className="linha-botoes">
                <button
                  className="botao-link botao-link-alvo legenda"
                  type="button"
                  onClick={() => alternarModo("recuperar")}
                >
                  Esqueci a senha
                </button>
              </div>
              <p className="legenda">Ao fechar a janela, o app continua na bandeja.</p>
            </>
          ) : (
            <>
              <div className="grupo-titulo">
                <span className="selo-icone">
                  <KeyRound size={22} strokeWidth={1.75} aria-hidden />
                </span>
                <h1>Recuperar senha</h1>
                <p className="descricao">
                  Use o código de recuperação salvo na configuração inicial para criar uma senha nova.
                </p>
              </div>
              <div className="aviso-entrada" role="note">
                <TriangleAlert className="aviso-entrada-icone" size={16} strokeWidth={1.75} aria-hidden />
                <p className="legenda">{AVISO_TOKENS_PLUGIN_ANTES}</p>
              </div>
              <form className="grupo-campo" onSubmit={aoEnviarRecuperar} noValidate>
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
                <label className="rotulo" htmlFor="nova-senha">
                  Nova senha
                </label>
                <div className="campo-com-botao">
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
                <p id="dica-nova-senha" className="legenda">
                  {dica ? `Pelo menos 8 caracteres. ${dica}` : "Pelo menos 8 caracteres. Tamanho bom."}
                </p>
                <div className="linha-erro" aria-live="polite">
                  {erro && (
                    <p className="erro" role="alert">
                      {erro}
                    </p>
                  )}
                </div>
                <button
                  className="botao botao-primario"
                  type="submit"
                  disabled={enviando || codigo.trim() === "" || novaSenha === ""}
                >
                  {enviando ? "Recuperando..." : "Redefinir e destravar"}
                </button>
              </form>
              <div className="linha-botoes">
                <button
                  className="botao-link botao-link-alvo legenda"
                  type="button"
                  onClick={() => alternarModo("destravar")}
                >
                  Voltar para destravar
                </button>
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
