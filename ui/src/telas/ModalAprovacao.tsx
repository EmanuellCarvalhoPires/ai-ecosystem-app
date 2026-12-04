import { useCallback, useEffect, useState } from "react";
import { Check, ShieldAlert, X } from "lucide-react";
import { aoPedirAprovacao, aprovacoesPendentes, decidirAprovacao, mensagemDeErro, type PedidoAprovacao } from "../api";
import { Modal } from "../componentes/Modal";
import { PrazoAprovacao, usePrazoAprovacao } from "../componentes/PrazoAprovacao";
import { ResumoPedidoAprovacao } from "../componentes/ResumoPedidoAprovacao";
import { avisarMudancaDeAprovacoes, descreverPedido } from "../componentes/pedidoAprovacao";

const ID_TITULO = "titulo-aprovacao";

/** Janela de decisão de um pedido: prazo, efeito e risco, e botões com o nome do pedido. */
function JanelaPedido({
  pedido,
  total,
  aoDecidir,
  aoAdiar,
  aoRemover,
}: {
  pedido: PedidoAprovacao;
  /** Quantos pedidos esperam no modal, contando este. */
  total: number;
  /** Devolve `true` se o backend ainda esperava a decisão; `false` se o pedido já tinha terminado. */
  aoDecidir: (aprovado: boolean) => Promise<boolean>;
  aoAdiar: () => void;
  aoRemover: () => void;
}) {
  const restante = usePrazoAprovacao(pedido.criado_em);
  const [enviando, setEnviando] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [encerrado, setEncerrado] = useState<string | null>(null);
  const { risco } = descreverPedido(pedido.tool);
  const esgotado = restante <= 0;
  const aviso = encerrado ?? (esgotado ? "O prazo acabou: a chamada foi recusada automaticamente." : null);
  const rotuloPedido = `${pedido.tool} de ${pedido.agente}`;
  // Ação de risco: o botão seguro (Recusar) ganha o destaque, como nas confirmações.
  const cuidado = risco === "destrutivo" || risco === "externo" || risco === "indefinido";

  async function decidir(aprovado: boolean) {
    setEnviando(true);
    setErro(null);
    try {
      const esperava = await aoDecidir(aprovado);
      if (!esperava) setEncerrado("Este pedido já foi decidido em outro lugar ou o prazo acabou. Nada foi enviado.");
    } catch (e) {
      setErro(`Não consegui enviar a decisão: ${mensagemDeErro(e)}`);
    } finally {
      setEnviando(false);
    }
  }

  return (
    <Modal key={aviso ? "fim" : "ativo"} idTitulo={ID_TITULO} aoFechar={aoAdiar} aoEsc={aviso ? aoRemover : aoAdiar} classeModal="modal-aprovacao">
      <div className="grupo-titulo">
        <span className="selo-icone">
          <ShieldAlert className="icone-lg" strokeWidth={1.75} aria-hidden />
        </span>
        {total > 1 && (
          <p className="legenda">
            {total === 2 ? "Mais 1 pedido espera depois deste." : `Mais ${total - 1} pedidos esperam depois deste.`}
          </p>
        )}
      </div>
      <ResumoPedidoAprovacao pedido={pedido} idTitulo={ID_TITULO} />
      {aviso ? (
        <>
          <p className="aviso" role="status">
            {aviso}
          </p>
          <div className="linha-botoes linha-botoes-fim">
            <button data-foco-inicial className="botao botao-primario" type="button" onClick={aoRemover}>
              Fechar
            </button>
          </div>
        </>
      ) : (
        <>
          <PrazoAprovacao restante={restante} />
          {erro && (
            <p className="erro" role="alert">
              {erro}
            </p>
          )}
          <div className="linha-botoes linha-botoes-fim">
            <button
              className="botao botao-discreto"
              type="button"
              disabled={enviando}
              onClick={aoAdiar}
              title="O pedido continua na tela Aprovações até o prazo acabar"
            >
              Decidir depois
            </button>
            <button
              data-foco-inicial
              className={cuidado ? "botao botao-primario" : "botao"}
              type="button"
              disabled={enviando}
              aria-label={`Recusar ${rotuloPedido}`}
              onClick={() => void decidir(false)}
            >
              <X className="icone-sm" strokeWidth={1.75} aria-hidden />
              Recusar
            </button>
            <button
              className={cuidado ? "botao" : "botao botao-primario"}
              type="button"
              disabled={enviando}
              aria-label={`Aprovar ${rotuloPedido}`}
              onClick={() => void decidir(true)}
            >
              <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
              Aprovar
            </button>
          </div>
          <p className="legenda">Esc ou "Decidir depois" deixa o pedido esperando. Sem resposta em 2 minutos, a chamada é recusada.</p>
        </>
      )}
    </Modal>
  );
}

export function ModalAprovacao() {
  const [pedidos, setPedidos] = useState<PedidoAprovacao[]>([]);
  // Pedidos que o usuário deixou para depois: continuam na tela Aprovações, mas não reabrem o modal.
  const [adiados, setAdiados] = useState<string[]>([]);

  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;
    aprovacoesPendentes()
      .then((lista) => {
        if (!ativo) return;
        setPedidos((atual) => [...lista, ...atual.filter((p) => !lista.some((l) => l.id === p.id))]);
      })
      .catch(() => undefined);
    aoPedirAprovacao((pedido) => {
      if (!ativo) return;
      setPedidos((atual) => (atual.some((p) => p.id === pedido.id) ? atual : [...atual, pedido]));
    })
      .then((p) => {
        if (ativo) {
          parar = p;
        } else {
          p();
        }
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
      parar?.();
    };
  }, []);

  const visiveis = pedidos.filter((p) => !adiados.includes(p.id));
  const pedido = visiveis[0];

  const remover = useCallback((id: string) => {
    setPedidos((atual) => atual.filter((p) => p.id !== id));
    avisarMudancaDeAprovacoes();
  }, []);

  if (!pedido) return null;
  const id = pedido.id;

  return (
    <JanelaPedido
      key={id}
      pedido={pedido}
      total={visiveis.length}
      aoDecidir={async (aprovado) => {
        // Se lançar, o modal continua aberto e mostra o erro; o pedido só sai da lista com resposta do backend.
        const esperava = await decidirAprovacao(id, aprovado);
        if (esperava) remover(id);
        return esperava;
      }}
      aoAdiar={() => {
        setAdiados((atual) => [...atual, id]);
        avisarMudancaDeAprovacoes();
      }}
      aoRemover={() => remover(id)}
    />
  );
}
