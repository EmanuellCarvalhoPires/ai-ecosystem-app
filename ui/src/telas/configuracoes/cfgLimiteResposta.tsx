import { useEffect, useId, useState, type FormEvent } from "react";
import { RotateCcw, Save } from "lucide-react";
import { lerLimiteResposta, mensagemDeErro, salvarLimiteResposta, type LimiteResposta } from "../../api";
import { Campo } from "../../componentes/Campo";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { formatarInteiro } from "../../formatos";
import { Carregando } from "./comum";
import { equivalenteEmTokens, validarLimiteResposta } from "./limiteResposta";

/**
 * Limite de resposta das tools (AIE-44): acima dele o app pagina a resposta e o agente pede o
 * resto com `_pagina`. Salvar vale na hora, sem reiniciar o serviço.
 */
export function SecaoLimiteResposta() {
  const id = useId();
  const retorno = useRetorno();
  const { mostrarErro, mostrarSucesso, limpar } = retorno;
  const [atual, setAtual] = useState<LimiteResposta | null>(null);
  const [texto, setTexto] = useState("");
  const [erroCampo, setErroCampo] = useState<string | undefined>(undefined);
  const [salvando, setSalvando] = useState(false);

  useEffect(() => {
    let ativo = true;
    lerLimiteResposta()
      .then((l) => {
        if (!ativo) return;
        setAtual(l);
        setTexto(String(l.limite));
      })
      .catch((e: unknown) => {
        if (ativo) mostrarErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, [mostrarErro]);

  const minimo = atual?.minimo ?? 1000;
  const validacao = validarLimiteResposta(texto, minimo);
  const alterado = atual !== null && validacao.ok && validacao.valor !== atual.limite;

  async function salvar(e: FormEvent) {
    e.preventDefault();
    limpar();
    if (!validacao.ok) {
      setErroCampo(validacao.erro);
      return;
    }
    setErroCampo(undefined);
    setSalvando(true);
    try {
      const gravado = await salvarLimiteResposta(validacao.valor);
      setAtual(gravado);
      setTexto(String(gravado.limite));
      mostrarSucesso(`Limite salvo: ${formatarInteiro(gravado.limite)} caracteres. Já vale nas próximas chamadas.`);
    } catch (erro: unknown) {
      mostrarErro(mensagemDeErro(erro));
    } finally {
      setSalvando(false);
    }
  }

  return (
    <div className="secao" id="cfg-limite-resposta">
      <h3>Limite de resposta das tools</h3>
      <p className="legenda">
        Respostas maiores que este limite são divididas em páginas; o agente pede a próxima com o parâmetro _pagina.
        Um limite menor economiza tokens por chamada, mas exige mais páginas.
      </p>
      {atual === null && retorno.erro === null && <Carregando />}
      {atual !== null && (
        <form className="formulario-campos" onSubmit={(e) => void salvar(e)} noValidate>
          <Campo
            id={`${id}-limite`}
            rotulo="Limite, em caracteres"
            ajuda={
              validacao.ok
                ? `${equivalenteEmTokens(validacao.valor)} Mínimo ${formatarInteiro(minimo)}; padrão ${formatarInteiro(atual.padrao)}.`
                : `Mínimo ${formatarInteiro(minimo)}; padrão ${formatarInteiro(atual.padrao)}.`
            }
            erro={erroCampo}
            aoSair={() => setErroCampo(validacao.ok ? undefined : validacao.erro)}
          >
            {(p) => (
              <input
                {...p}
                className="campo mono"
                type="text"
                inputMode="numeric"
                value={texto}
                onChange={(e) => {
                  setTexto(e.target.value);
                  if (erroCampo) setErroCampo(undefined);
                }}
              />
            )}
          </Campo>
          <div className="linha-botoes">
            <button className="botao botao-primario" type="submit" disabled={salvando || !alterado}>
              <Save className="icone-sm" strokeWidth={1.75} aria-hidden />
              Salvar
            </button>
            <button
              className="botao"
              type="button"
              disabled={salvando || texto === String(atual.padrao)}
              onClick={() => {
                setTexto(String(atual.padrao));
                setErroCampo(undefined);
              }}
            >
              <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Usar o padrão
            </button>
          </div>
        </form>
      )}
      <Retorno retorno={retorno} />
    </div>
  );
}
