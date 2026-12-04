// Pedido de aprovação de uma chamada do tools_run que não é leitura. A busca fica parada até a
// pessoa decidir. Uma aprovação vale para uma chamada; não há "aprovar tudo".
import { useCallback, useEffect, useState } from "react";
import { ShieldAlert, TriangleAlert } from "lucide-react";
import { buscaToolDecidir, buscaToolPendentes, ouvirPedidosTool, type PedidoTool } from "./apiBusca";
import { mensagemDeErro } from "../../api";

export function AprovacaoTool({ idConversa, ativa }: { idConversa: string; ativa: boolean }) {
  const [pedidos, setPedidos] = useState<PedidoTool[]>([]);
  const [erro, setErro] = useState<string | null>(null);

  const juntar = useCallback((novos: PedidoTool[]) => {
    setPedidos((atuais) => [...atuais, ...novos.filter((n) => !atuais.some((a) => a.id === n.id))]);
  }, []);

  useEffect(() => {
    let vivo = true;
    let soltar: (() => void) | null = null;
    if (!ativa) {
      setPedidos([]);
      setErro(null);
      return;
    }
    void ouvirPedidosTool((p) => {
      if (p.id_conversa === idConversa) juntar([p]);
    }).then((f) => {
      if (!vivo) {
        f();
        return;
      }
      soltar = f;
      // O chat pode ter sido fechado quando o pedido saiu: busca o que ficou esperando.
      void buscaToolPendentes(idConversa)
        .then((lista) => {
          if (vivo) juntar(lista);
        })
        .catch((e: unknown) => setErro(mensagemDeErro(e)));
    });
    return () => {
      vivo = false;
      soltar?.();
    };
  }, [idConversa, ativa, juntar]);

  async function decidir(id: string, aprovado: boolean) {
    setErro(null);
    setPedidos((atuais) => atuais.filter((p) => p.id !== id));
    try {
      await buscaToolDecidir(id, aprovado);
    } catch (e: unknown) {
      setErro(mensagemDeErro(e));
    }
  }

  return (
    <div className="busca-aprovacoes" aria-live="assertive">
      {erro && <p className="erro busca-acao-mensagem">{erro}</p>}
      {pedidos.map((p) => (
        <article key={p.id} className="busca-acao busca-acao-pendente" aria-label={`A IA quer executar ${p.tool}`}>
          <header className="busca-acao-cabecalho">
            <ShieldAlert className="icone-md busca-acao-icone" aria-hidden />
            <div className="busca-acao-titulos">
              <span className="busca-acao-titulo">A IA quer executar {p.tool}</span>
              <span className="busca-acao-tipo">{p.operacao}</span>
            </div>
            <span className="busca-acao-situacao is-pendente">Esperando você</span>
          </header>
          {p.alerta && (
            <p className="busca-alerta">
              <TriangleAlert className="icone-sm" aria-hidden />
              <span>{p.alerta}</span>
            </p>
          )}
          <pre className="busca-acao-codigo" tabIndex={0} aria-label="Argumentos exatos da chamada">
            {p.argumentos}
          </pre>
          <div className="busca-acao-rodape">
            <p className="legenda busca-acao-garantia">Nada roda antes da sua aprovação.</p>
            <div className="busca-acao-botoes">
              <button type="button" className="botao busca-botao-acao" onClick={() => void decidir(p.id, false)}>
                Recusar
              </button>
              <button type="button" className="botao botao-primario busca-botao-acao" onClick={() => void decidir(p.id, true)}>
                Aprovar e executar
              </button>
            </div>
          </div>
        </article>
      ))}
    </div>
  );
}
