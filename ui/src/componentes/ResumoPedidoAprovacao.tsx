import { CircleHelp, Eye, Pencil, Send, Trash2, type LucideIcon } from "lucide-react";
import type { PedidoAprovacao } from "../api";
import { formatarMomento, resumirSessao } from "../formatos";
import { descreverPedido, formatarArgumentos, type Risco } from "./pedidoAprovacao";

const ICONES_RISCO: Record<Risco, LucideIcon> = {
  leitura: Eye,
  gravacao: Pencil,
  externo: Send,
  destrutivo: Trash2,
  indefinido: CircleHelp,
};

/** Resumo legível de um pedido: o que o agente quer fazer, o efeito, o risco e os detalhes técnicos recolhidos. */
export function ResumoPedidoAprovacao({
  pedido,
  idTitulo,
  Titulo = "h2",
}: {
  pedido: PedidoAprovacao;
  idTitulo: string;
  Titulo?: "h2" | "h3";
}) {
  const descricao = descreverPedido(pedido.tool);
  const Icone = ICONES_RISCO[descricao.risco];
  return (
    <div className={`pedido pedido-risco-${descricao.risco}`}>
      <div className="pedido-cabecalho">
        <span className={`selo-risco selo-risco-${descricao.risco}`}>
          <Icone className="icone-sm" strokeWidth={1.75} aria-hidden />
          {descricao.rotuloRisco}
        </span>
        <Titulo id={idTitulo} className="pedido-titulo">
          {pedido.agente} quer {descricao.acao}
        </Titulo>
      </div>
      <p className="pedido-efeito">{descricao.efeito}</p>
      <dl className="pedido-meta">
        <div>
          <dt>Tool</dt>
          <dd className="mono">{pedido.tool}</dd>
        </div>
        {pedido.projeto && (
          <div>
            <dt>Projeto</dt>
            <dd className="mono">{pedido.projeto}</dd>
          </div>
        )}
        <div>
          <dt>Sessão</dt>
          <dd className="mono" title={pedido.sessao}>
            {resumirSessao(pedido.sessao)}
          </dd>
        </div>
        <div>
          <dt>Pedido às</dt>
          <dd>{formatarMomento(pedido.criado_em)}</dd>
        </div>
      </dl>
      <details className="pedido-detalhes">
        <summary>Detalhes técnicos</summary>
        <pre className="bloco-args mono">{formatarArgumentos(pedido.resumo_args)}</pre>
      </details>
    </div>
  );
}
