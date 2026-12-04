// AIE-81: card do chat que pede a senha quando uma tool precisa do cofre de segredos travado.
// A tool fica pausada; ao liberar, a busca a retoma sozinha. Senha errada mostra o erro no próprio
// card, cancelar encerra a tool e avisa a IA. A senha só vive no campo e é limpa a cada tentativa:
// nunca vai para log, comentário ou histórico da conversa.
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { CircleAlert, KeyRound, LockOpen } from "lucide-react";
import {
  buscaDesbloqueioCancelar,
  buscaDesbloqueioPendentes,
  buscaDesbloqueioSenha,
  ouvirFimDesbloqueio,
  ouvirPedidosDesbloqueio,
  type PedidoDesbloqueio,
} from "./apiBusca";
import { erroDoDesbloqueio, juntarPedidosDesbloqueio, podeDesbloquear, semPedidoDesbloqueio } from "./estadoDesbloqueio";
import { mensagemDeErro } from "../../api";

export function DesbloqueioCofre({ idConversa, ativa }: { idConversa: string; ativa: boolean }) {
  const [pedidos, setPedidos] = useState<PedidoDesbloqueio[]>([]);

  const resolver = useCallback((id: string) => {
    setPedidos((atuais) => semPedidoDesbloqueio(atuais, id));
  }, []);

  useEffect(() => {
    let vivo = true;
    const soltar: Array<() => void> = [];
    if (!ativa) {
      setPedidos([]);
      return;
    }
    const guardar = (f: () => void) => {
      if (vivo) soltar.push(f);
      else f();
    };
    void ouvirFimDesbloqueio(resolver).then(guardar);
    void ouvirPedidosDesbloqueio((p) => {
      if (p.id_conversa === idConversa) setPedidos((atuais) => juntarPedidosDesbloqueio(atuais, [p]));
    }).then((f) => {
      guardar(f);
      // O chat pode ter sido fechado quando o pedido saiu: busca o que ficou esperando.
      void buscaDesbloqueioPendentes(idConversa)
        .then((lista) => {
          if (vivo) setPedidos((atuais) => juntarPedidosDesbloqueio(atuais, lista));
        })
        .catch(() => undefined);
    });
    return () => {
      vivo = false;
      soltar.forEach((f) => f());
    };
  }, [idConversa, ativa, resolver]);

  return (
    <div className="busca-aprovacoes" aria-live="assertive">
      {pedidos.map((p) => (
        <CartaoDesbloqueio key={p.id} pedido={p} aoResolver={resolver} />
      ))}
    </div>
  );
}

function CartaoDesbloqueio({ pedido, aoResolver }: { pedido: PedidoDesbloqueio; aoResolver: (id: string) => void }) {
  const [senha, setSenha] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const [enviando, setEnviando] = useState(false);
  const campoRef = useRef<HTMLInputElement>(null);

  async function desbloquear(evento: FormEvent) {
    evento.preventDefault();
    if (!podeDesbloquear(senha, enviando)) return;
    setErro(null);
    setEnviando(true);
    const digitada = senha;
    // A senha não fica no estado depois de enviada, certa ou errada.
    setSenha("");
    try {
      await buscaDesbloqueioSenha(pedido.id, digitada);
      aoResolver(pedido.id);
    } catch (e: unknown) {
      setErro(erroDoDesbloqueio(mensagemDeErro(e)));
      setEnviando(false);
      campoRef.current?.focus();
    }
  }

  async function cancelar() {
    setSenha("");
    setErro(null);
    setEnviando(true);
    try {
      await buscaDesbloqueioCancelar(pedido.id);
    } catch (e: unknown) {
      setErro(erroDoDesbloqueio(mensagemDeErro(e)));
      setEnviando(false);
      return;
    }
    aoResolver(pedido.id);
  }

  return (
    <form
      className="busca-acao busca-acao-pendente"
      aria-label="O cofre de segredos está travado"
      onSubmit={(e) => void desbloquear(e)}
    >
      <header className="busca-acao-cabecalho">
        <KeyRound className="icone-md busca-acao-icone" aria-hidden />
        <div className="busca-acao-titulos">
          <span className="busca-acao-titulo">A IA precisa do cofre de segredos</span>
          <span className="busca-acao-tipo">A tool {pedido.tool} está pausada porque o cofre está travado.</span>
        </div>
        <span className="busca-acao-situacao is-pendente">Esperando você</span>
      </header>
      <label className="grupo-campo">
        <span className="rotulo">Senha do cofre</span>
        <input
          ref={campoRef}
          type="password"
          className="campo"
          autoComplete="current-password"
          autoFocus
          placeholder="Digite sua senha"
          value={senha}
          disabled={enviando}
          aria-invalid={erro ? true : undefined}
          onChange={(e) => setSenha(e.target.value)}
        />
      </label>
      {erro && (
        <p className="erro busca-acao-mensagem" role="alert">
          <CircleAlert className="icone-sm" aria-hidden />
          <span>{erro}</span>
        </p>
      )}
      <div className="busca-acao-rodape">
        <p className="legenda busca-acao-garantia">Ao liberar, a IA retoma a tool sozinha. A senha não fica guardada.</p>
        <div className="busca-acao-botoes">
          <button type="button" className="botao busca-botao-acao" disabled={enviando} onClick={() => void cancelar()}>
            Cancelar
          </button>
          <button
            type="submit"
            className="botao botao-primario busca-botao-acao"
            disabled={!podeDesbloquear(senha, enviando)}
          >
            <LockOpen className="icone-sm" aria-hidden />
            {enviando ? "Liberando" : "Desbloquear"}
          </button>
        </div>
      </div>
    </form>
  );
}
