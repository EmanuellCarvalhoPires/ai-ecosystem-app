import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { KeyRound, ShieldCheck, TriangleAlert } from "lucide-react";
import {
  destravarSegredos,
  mensagemDeErro,
  recuperarSenha,
  type EstadoServico,
} from "../api";
import { BotaoMostrarSenha } from "./BotaoMostrarSenha";
import { IndicadorForcaSenha } from "./IndicadorForcaSenha";
import { Modal } from "./Modal";
import {
  AVISO_TOKENS_PLUGIN_ANTES,
  aplicarErroRecuperacao,
  avisoTokensDescartadosDepois,
  validarFormularioRecuperacao,
  type CampoRecuperacao,
} from "../telas/entrada";

/** Modal focado para liberar os segredos do Environment Keys com a senha (ou código de recuperação). */
export function ModalDestravarSegredos({
  aoDestravar,
  aoFechar,
}: {
  aoDestravar: (estado: EstadoServico) => void;
  aoFechar: () => void;
}) {
  const idTitulo = useId();
  const [modoRecuperacao, setModoRecuperacao] = useState(false);
  const [senha, setSenha] = useState("");
  const [mostrarSenha, setMostrarSenha] = useState(false);
  const [codigo, setCodigo] = useState("");
  const [novaSenha, setNovaSenha] = useState("");
  const [confirmacao, setConfirmacao] = useState("");
  const [mostrarNovaSenha, setMostrarNovaSenha] = useState(false);
  const [enviando, setEnviando] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [campoInvalido, setCampoInvalido] = useState<CampoRecuperacao | null>(null);
  const [avisoFinal, setAvisoFinal] = useState<string | null>(null);
  const [estadoLiberado, setEstadoLiberado] = useState<EstadoServico | null>(null);

  const campoSenha = useRef<HTMLInputElement>(null);
  const campoCodigo = useRef<HTMLInputElement>(null);
  const campoNovaSenha = useRef<HTMLInputElement>(null);
  const campoConfirmacao = useRef<HTMLInputElement>(null);
  const botaoConcluirAviso = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (avisoFinal) {
      botaoConcluirAviso.current?.focus();
    } else if (modoRecuperacao) {
      campoCodigo.current?.focus();
    } else {
      campoSenha.current?.focus();
    }
  }, [modoRecuperacao, avisoFinal]);

  function focarCampoRecuperacao(campo: CampoRecuperacao | null) {
    if (campo === "codigo") campoCodigo.current?.focus();
    else if (campo === "novaSenha") campoNovaSenha.current?.focus();
    else if (campo === "confirmacao") campoConfirmacao.current?.focus();
  }

  async function enviarDestravar(e: FormEvent) {
    e.preventDefault();
    if (enviando || senha.length === 0) return;
    setErro(null);
    setEnviando(true);
    try {
      const novo = await destravarSegredos(senha);
      setSenha("");
      aoDestravar(novo);
      aoFechar();
    } catch (err) {
      setErro(mensagemDeErro(err));
      setSenha("");
      requestAnimationFrame(() => campoSenha.current?.focus());
    } finally {
      setEnviando(false);
    }
  }

  async function enviarRecuperacao(e: FormEvent) {
    e.preventDefault();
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
    // Só os campos de senha são limpos; o código fica para a pessoa conferir e tentar de novo se errar.
    setNovaSenha("");
    setConfirmacao("");
    try {
      const descartados = await recuperarSenha(codigoAtual, senhaAtual);
      setCodigo("");
      try {
        const novo = await destravarSegredos(senhaAtual);
        if (descartados > 0) {
          setEstadoLiberado(novo);
          setAvisoFinal(avisoTokensDescartadosDepois(descartados));
        } else {
          aoDestravar(novo);
          aoFechar();
        }
      } catch (errDestravar) {
        setModoRecuperacao(false);
        setCampoInvalido(null);
        setSenha("");
        setMostrarSenha(false);
        const detalhe = mensagemDeErro(errDestravar);
        const mensagemBase = `A senha já foi redefinida, mas não foi possível liberar os segredos automaticamente (${detalhe}). Digite a nova senha para liberar.`;
        setErro(
          descartados > 0
            ? `${mensagemBase} ${avisoTokensDescartadosDepois(descartados)}`
            : mensagemBase,
        );
      }
    } catch (err) {
      const proximo = aplicarErroRecuperacao({ codigo }, mensagemDeErro(err));
      setErro(proximo.erro);
      setCampoInvalido(proximo.campoFoco);
      requestAnimationFrame(() => focarCampoRecuperacao(proximo.campoFoco));
    } finally {
      setEnviando(false);
    }
  }

  function alternarModo(recuperar: boolean) {
    setErro(null);
    setCampoInvalido(null);
    setSenha("");
    setMostrarSenha(false);
    setCodigo("");
    setNovaSenha("");
    setConfirmacao("");
    setMostrarNovaSenha(false);
    setModoRecuperacao(recuperar);
  }

  function concluirComAviso() {
    if (estadoLiberado) aoDestravar(estadoLiberado);
    aoFechar();
  }

  const tipoNovaSenha = mostrarNovaSenha ? "text" : "password";

  return (
    <Modal
      idTitulo={idTitulo}
      aoFechar={aoFechar}
      fecharNoFundo={!avisoFinal && !modoRecuperacao}
      classeModal="modal-segredos-destravar"
    >
      {avisoFinal ? (
        <div className="grupo-campo">
          <div className="modal-segredos-topo">
            <span className="selo-icone">
              <ShieldCheck size={20} strokeWidth={1.75} aria-hidden />
            </span>
            <div>
              <h2 id={idTitulo}>Senha redefinida</h2>
              <p className="aviso" role="alert">
                {avisoFinal}
              </p>
            </div>
          </div>
          <div className="linha-botoes linha-botoes-fim">
            <button
              ref={botaoConcluirAviso}
              type="button"
              className="botao botao-primario"
              data-foco-inicial
              onClick={concluirComAviso}
            >
              Concluir
            </button>
          </div>
        </div>
      ) : !modoRecuperacao ? (
        <form className="grupo-campo" onSubmit={(e) => void enviarDestravar(e)} noValidate>
          <div className="modal-segredos-topo">
            <span className="selo-icone">
              <ShieldCheck size={20} strokeWidth={1.75} aria-hidden />
            </span>
            <div>
              <h2 id={idTitulo}>Liberar segredos do Environment Keys</h2>
              <p className="legenda">
                O cofre de notas já está aberto. A senha libera apenas os segredos e credenciais de API.
              </p>
            </div>
          </div>

          <div className="grupo-campo">
            <label className="rotulo" htmlFor="modal-senha-segredos">
              Senha dos segredos
            </label>
            <div className="campo-com-botao">
              <input
                id="modal-senha-segredos"
                ref={campoSenha}
                type={mostrarSenha ? "text" : "password"}
                className="campo"
                autoComplete="current-password"
                autoFocus
                data-foco-inicial
                placeholder="Digite sua senha"
                aria-invalid={erro ? true : undefined}
                value={senha}
                disabled={enviando}
                onChange={(e) => setSenha(e.target.value)}
              />
              <BotaoMostrarSenha visivel={mostrarSenha} aoAlternar={() => setMostrarSenha((v) => !v)} />
            </div>
          </div>

          <div className="linha-erro" aria-live="polite">
            {erro && (
              <p className="erro" role="alert">
                {erro}
              </p>
            )}
          </div>

          <div className="modal-segredos-acoes">
            <button
              type="button"
              className="botao-texto-discreto botao-link-alvo"
              disabled={enviando}
              onClick={() => alternarModo(true)}
            >
              Esqueci a senha
            </button>
            <div className="linha-botoes">
              <button type="button" className="botao" disabled={enviando} onClick={aoFechar}>
                Cancelar
              </button>
              <button
                type="submit"
                className="botao botao-primario"
                disabled={enviando || senha.length === 0}
              >
                {enviando ? "Liberando..." : "Liberar segredos"}
              </button>
            </div>
          </div>
        </form>
      ) : (
        <form className="grupo-campo" onSubmit={(e) => void enviarRecuperacao(e)} noValidate>
          <div className="modal-segredos-topo">
            <span className="selo-icone">
              <KeyRound size={20} strokeWidth={1.75} aria-hidden />
            </span>
            <div>
              <h2 id={idTitulo}>Recuperar senha dos segredos</h2>
              <p className="legenda">
                Use o código de recuperação salvo na criação do cofre para definir uma nova senha.
              </p>
            </div>
          </div>

          <div className="aviso-entrada" role="note">
            <TriangleAlert className="aviso-entrada-icone" size={16} strokeWidth={1.75} aria-hidden />
            <p className="legenda">{AVISO_TOKENS_PLUGIN_ANTES}</p>
          </div>

          <div className="grupo-campo">
            <label className="rotulo" htmlFor="modal-codigo-recuperacao">
              Código de recuperação
            </label>
            <input
              id="modal-codigo-recuperacao"
              ref={campoCodigo}
              type="text"
              className="campo mono"
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              autoFocus
              data-foco-inicial
              placeholder="XXXX-XXXX-..."
              aria-invalid={campoInvalido === "codigo" ? true : undefined}
              value={codigo}
              disabled={enviando}
              onChange={(e) => setCodigo(e.target.value)}
            />
          </div>
          <div className="grupo-campo">
            <label className="rotulo" htmlFor="modal-nova-senha">
              Nova senha
            </label>
            <div className="campo-com-botao">
              <input
                id="modal-nova-senha"
                ref={campoNovaSenha}
                type={tipoNovaSenha}
                className="campo"
                autoComplete="new-password"
                aria-describedby="modal-dica-nova-senha"
                aria-invalid={campoInvalido === "novaSenha" ? true : undefined}
                value={novaSenha}
                disabled={enviando}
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
            <label className="rotulo" htmlFor="modal-confirmacao-senha">
              Confirmar nova senha
            </label>
            <input
              id="modal-confirmacao-senha"
              ref={campoConfirmacao}
              type={tipoNovaSenha}
              className="campo"
              autoComplete="new-password"
              aria-invalid={campoInvalido === "confirmacao" ? true : undefined}
              value={confirmacao}
              disabled={enviando}
              onChange={(e) => setConfirmacao(e.target.value)}
            />
          </div>
          <IndicadorForcaSenha senha={novaSenha} idTexto="modal-dica-nova-senha" />

          <div className="linha-erro" aria-live="polite">
            {erro && (
              <p className="erro" role="alert">
                {erro}
              </p>
            )}
          </div>

          <div className="modal-segredos-acoes">
            <button
              type="button"
              className="botao-texto-discreto botao-link-alvo"
              disabled={enviando}
              onClick={() => alternarModo(false)}
            >
              Voltar para senha
            </button>
            <div className="linha-botoes">
              <button type="button" className="botao" disabled={enviando} onClick={aoFechar}>
                Cancelar
              </button>
              <button
                type="submit"
                className="botao botao-primario"
                disabled={enviando || codigo.trim() === "" || novaSenha === ""}
              >
                {enviando ? "Redefinindo..." : "Redefinir e liberar"}
              </button>
            </div>
          </div>
        </form>
      )}
    </Modal>
  );
}
