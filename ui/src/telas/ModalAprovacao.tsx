import { useCallback, useEffect, useState } from "react";
import { AlertCircle, Check, Clock, ShieldAlert, X } from "lucide-react";
import {
  aprovacoesPendentes,
  decidirAprovacao,
  EVENTO_APROVACAO,
  mensagemDeErro,
  type PedidoAprovacao,
} from "../api";
import { useEventoTauri } from "../estado/armazem";
import { Modal } from "../componentes/Modal";
import { usePrazoAprovacao } from "../componentes/PrazoAprovacao";
import { ResumoPedidoAprovacao } from "../componentes/ResumoPedidoAprovacao";
import {
  avisarMudancaDeAprovacoes,
  descreverPedido,
} from "../componentes/pedidoAprovacao";
import "../estilos/aprovacoes.css";

const ID_TITULO = "titulo-aprovacao";

/** Janela modal de decisão de um pedido: foco seguro em Recusar, Esc adia sem aprovar, sem JSON cru. */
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
  const descricao = descreverPedido(pedido.tool);
  const esgotado = restante <= 0;
  const aviso = encerrado ?? (esgotado ? "O prazo acabou: a chamada foi recusada automaticamente." : null);
  const rotuloPedido = `${pedido.tool} de ${pedido.agente}`;

  const classeSeloIcone =
    descricao.risco === "destrutivo"
      ? "selo-icone selo-icone-perigo"
      : descricao.risco === "externo" || descricao.risco === "gravacao" || descricao.risco === "indefinido"
        ? "selo-icone selo-icone-aviso"
        : "selo-icone";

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
    <Modal
      key={aviso ? "fim" : "ativo"}
      papel="alertdialog"
      idTitulo={ID_TITULO}
      aoFechar={aoAdiar}
      aoEsc={aviso ? aoRemover : aoAdiar}
      classeModal="modal-aprovacao"
    >
      <div className="modal-aprovacao-cabecalho">
        <span className={classeSeloIcone}>
          <ShieldAlert className="icone-lg" strokeWidth={1.75} aria-hidden />
        </span>
        {total > 1 && (
          <span className="modal-aprovacao-fila">
            1 de {total} pedidos pendentes
          </span>
        )}
      </div>

      <ResumoPedidoAprovacao pedido={pedido} idTitulo={ID_TITULO} Titulo="h2" restante={aviso ? undefined : restante} />

      {aviso ? (
        <>
          <div className="pedido-aviso-expirado" role="status">
            <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />
            {aviso}
          </div>
          <div className="linha-botoes linha-botoes-fim">
            <button data-foco-inicial className="botao botao-primario" type="button" onClick={aoRemover}>
              Fechar
            </button>
          </div>
        </>
      ) : (
        <>
          {erro && (
            <div className="aprovacoes-banner-erro" role="alert">
              <span className="aprovacoes-banner-erro-texto">
                <AlertCircle className="icone-sm" strokeWidth={1.75} aria-hidden />
                {erro}
              </span>
            </div>
          )}

          <div className="pedido-rodape">
            {descricao.risco === "destrutivo" || descricao.risco === "indefinido" ? (
              <>
                <div className="pedido-rodape-esquerda">
                  <button
                    className="botao botao-discreto"
                    type="button"
                    disabled={enviando}
                    onClick={aoAdiar}
                    title="O pedido continua na tela Aprovações até o prazo acabar"
                  >
                    Decidir depois
                  </button>
                </div>
                <div className="pedido-rodape-direita">
                  <button
                    className="botao"
                    type="button"
                    disabled={enviando}
                    aria-label={`Aprovar uma vez ${rotuloPedido}`}
                    onClick={() => void decidir(true)}
                  >
                    <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Aprovar uma vez
                  </button>
                  <button
                    data-foco-inicial
                    className="botao botao-perigo-primario"
                    type="button"
                    disabled={enviando}
                    aria-label={`Recusar ${rotuloPedido}`}
                    onClick={() => void decidir(false)}
                  >
                    <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                    {descricao.risco === "destrutivo" ? "Recusar (Recomendado)" : "Recusar"}
                  </button>
                </div>
              </>
            ) : descricao.risco === "externo" ? (
              <>
                <div className="pedido-rodape-esquerda">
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
                    className="botao botao-recusar-contorno"
                    type="button"
                    disabled={enviando}
                    aria-label={`Recusar ${rotuloPedido}`}
                    onClick={() => void decidir(false)}
                  >
                    <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Recusar
                  </button>
                </div>
                <div className="pedido-rodape-direita">
                  <button
                    className="botao botao-primario"
                    type="button"
                    disabled={enviando}
                    aria-label={`Aprovar ${rotuloPedido}`}
                    onClick={() => void decidir(true)}
                  >
                    <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Aprovar
                  </button>
                </div>
              </>
            ) : (
              <>
                <div className="pedido-rodape-esquerda">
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
                    className="botao"
                    type="button"
                    disabled={enviando}
                    aria-label={`Recusar ${rotuloPedido}`}
                    onClick={() => void decidir(false)}
                  >
                    <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Recusar
                  </button>
                </div>
                <div className="pedido-rodape-direita">
                  <button
                    className="botao botao-primario"
                    type="button"
                    disabled={enviando}
                    aria-label={`Aprovar ${rotuloPedido}`}
                    onClick={() => void decidir(true)}
                  >
                    <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Aprovar
                  </button>
                </div>
              </>
            )}
          </div>
          <p className="legenda">
            Esc ou &quot;Decidir depois&quot; deixa o pedido na fila sem aprovar. Sem resposta em 2 min, a chamada é recusada.
          </p>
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
    aprovacoesPendentes()
      .then((lista) => {
        if (!ativo) return;
        setPedidos((atual) => [...lista, ...atual.filter((p) => !lista.some((l) => l.id === p.id))]);
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
    };
  }, []);

  useEventoTauri<PedidoAprovacao>(EVENTO_APROVACAO, (pedido) => {
    setPedidos((atual) => (atual.some((p) => p.id === pedido.id) ? atual : [...atual, pedido]));
  });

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
