import { useCallback, useState } from "react";
import { Eye, EyeOff } from "lucide-react";
import { gerarNovoCodigoRecuperacao, mensagemDeErro, trocarSenha } from "../api";
import { Campo } from "../componentes/Campo";
import { confirmar } from "../componentes/DialogoConfirmacao";
import { FormularioConfig } from "../componentes/FormularioConfig";
import { ModalCodigoRecuperacao } from "../componentes/ModalCodigoRecuperacao";
import { Retorno, useRetorno } from "../componentes/Retorno";
import { useFormularioConfig } from "../componentes/useFormularioConfig";
import {
  MINIMO_CARACTERES_SENHA,
  ORDEM_CAMPOS_SENHA,
  VALORES_SENHA_INICIAIS,
  contarCaracteres,
  validarCamposSenha,
  type ValoresSenha,
} from "./valoresConfig";

/** Campo de senha com botão para mostrar ou esconder o que foi digitado. */
function CampoSenha({
  rotulo,
  ajuda,
  autoComplete,
  valor,
  aoMudar,
  ligacao,
}: {
  rotulo: string;
  ajuda?: string;
  autoComplete: "current-password" | "new-password";
  valor: string;
  aoMudar: (valor: string) => void;
  ligacao: { id: string; erro: string | undefined; aoSair: () => void };
}) {
  const [visivel, setVisivel] = useState(false);
  return (
    <Campo id={ligacao.id} rotulo={rotulo} ajuda={ajuda} erro={ligacao.erro} aoSair={ligacao.aoSair}>
      {(p) => (
        <div className="filtros campo-senha">
          <input
            className="campo"
            type={visivel ? "text" : "password"}
            autoComplete={autoComplete}
            {...p}
            value={valor}
            onChange={(e) => aoMudar(e.target.value)}
          />
          <button
            className="botao botao-icone"
            type="button"
            aria-pressed={visivel}
            aria-label={visivel ? `Esconder ${rotulo.toLowerCase()}` : `Mostrar ${rotulo.toLowerCase()}`}
            title={visivel ? "Esconder" : "Mostrar"}
            onClick={() => setVisivel((v) => !v)}
          >
            {visivel ? (
              <EyeOff className="icone-sm" strokeWidth={1.75} aria-hidden />
            ) : (
              <Eye className="icone-sm" strokeWidth={1.75} aria-hidden />
            )}
          </button>
        </div>
      )}
    </Campo>
  );
}

/** Seção de Configurações com o código de recuperação e a troca de senha. */
export function SegurancaSenha() {
  const retornoCodigo = useRetorno();
  const [codigoModal, setCodigoModal] = useState<string | null>(null);
  const [gerandoCodigo, setGerandoCodigo] = useState(false);
  const fecharCodigo = useCallback(() => setCodigoModal(null), []);

  const formulario = useFormularioConfig<ValoresSenha>({
    valoresIniciais: VALORES_SENHA_INICIAIS,
    ordemCampos: ORDEM_CAMPOS_SENHA,
    validar: validarCamposSenha,
    mensagemSucesso: "Senha alterada. Use a nova senha na próxima vez que liberar os segredos.",
    salvar: async (valores) => {
      const confirmado = await confirmar({
        titulo: "Trocar senha",
        mensagem:
          "A nova senha passa a liberar os segredos do Environment Keys, que são recriptografados. A senha atual deixa de funcionar.",
        rotuloConfirmar: "Trocar senha",
        perigosa: true,
      });
      if (!confirmado) return null;
      await trocarSenha(valores.atual, valores.nova);
      // Os campos voltam vazios: a senha não fica na tela.
      return VALORES_SENHA_INICIAIS;
    },
  });
  const { valores: v, definir, campo } = formulario;
  const { limpar: limparCodigo, mostrarErro: mostrarErroCodigo } = retornoCodigo;

  async function gerarCodigo() {
    const confirmado = await confirmar({
      titulo: "Gerar novo código de recuperação",
      mensagem:
        "Gerar um novo código invalida o código anterior: o que você guardou deixa de funcionar. Certifique-se de salvar o novo código, que aparece uma única vez.",
      rotuloConfirmar: "Gerar novo código",
      perigosa: true,
    });
    if (!confirmado) return;
    limparCodigo();
    setGerandoCodigo(true);
    try {
      setCodigoModal(await gerarNovoCodigoRecuperacao());
    } catch (e) {
      mostrarErroCodigo(mensagemDeErro(e));
    } finally {
      setGerandoCodigo(false);
    }
  }

  const tamanhoNova = contarCaracteres(v.nova);

  return (
    <section className="secao-config" id="cfg-seguranca">
      <div className="cartao cartao-agente">
        <h3>Código de recuperação</h3>
        <p className="legenda">
          O código de recuperação permite redefinir sua senha e recuperar o acesso aos seus segredos caso você a
          esqueça: use-o na tela de destravar. Guarde-o em local seguro. Gerar um novo invalida o anterior.
        </p>
        <div className="linha-botoes">
          <button className="botao" type="button" disabled={gerandoCodigo} onClick={() => void gerarCodigo()}>
            {gerandoCodigo ? "Gerando..." : "Gerar novo código"}
          </button>
        </div>
        <Retorno retorno={retornoCodigo} />
      </div>

      <FormularioConfig formulario={formulario} rotuloSalvar="Trocar senha">
        <div className="cartao cartao-agente">
          <h3>Trocar senha</h3>
          <p className="legenda">
            Altere a senha que libera os segredos do Environment Keys. Mínimo de {MINIMO_CARACTERES_SENHA}{" "}
            caracteres. Para travar os segredos agora, use o botão Travar segredos na tela Status ou na barra de status.
          </p>
          <div className="formulario-campos formulario-coluna">
            <CampoSenha
              rotulo="Senha atual"
              autoComplete="current-password"
              valor={v.atual}
              aoMudar={(x) => definir("atual", x)}
              ligacao={campo("atual")}
            />
            <CampoSenha
              rotulo="Nova senha"
              ajuda={`${tamanhoNova} de ${MINIMO_CARACTERES_SENHA} caracteres no mínimo.`}
              autoComplete="new-password"
              valor={v.nova}
              aoMudar={(x) => definir("nova", x)}
              ligacao={campo("nova")}
            />
            <CampoSenha
              rotulo="Confirmação da nova senha"
              autoComplete="new-password"
              valor={v.confirmacao}
              aoMudar={(x) => definir("confirmacao", x)}
              ligacao={campo("confirmacao")}
            />
          </div>
        </div>
      </FormularioConfig>

      {/* Modal do código de recuperação recém gerado */}
      {codigoModal && (
        <ModalCodigoRecuperacao codigo={codigoModal} idTitulo="titulo-codigo-recuperacao-cfg" aoFechar={fecharCodigo} />
      )}
    </section>
  );
}
