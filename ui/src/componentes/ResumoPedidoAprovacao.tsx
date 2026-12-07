import {
  AlertCircle,
  ChevronRight,
  CircleHelp,
  Eye,
  Globe,
  Pencil,
  Send,
  Trash2,
  type LucideIcon,
} from "lucide-react";
import type { PedidoAprovacao } from "../api";
import { formatarMomento, resumirSessao } from "../formatos";
import { BarraPrazo, TextoPrazo } from "./PrazoAprovacao";
import {
  descreverEfeitoHumano,
  descreverPedido,
  extrairContextoArgumentos,
  formatarArgumentos,
  type Risco,
} from "./pedidoAprovacao";

const ICONES_RISCO: Record<Risco, LucideIcon> = {
  leitura: Eye,
  gravacao: Pencil,
  externo: Send,
  destrutivo: Trash2,
  indefinido: CircleHelp,
};

/** Resumo legível de um pedido: risco, efeito humano, metadados estruturados, prazo GPU-only e detalhes técnicos recolhidos. */
export function ResumoPedidoAprovacao({
  pedido,
  idTitulo,
  Titulo = "h2",
  restante,
}: {
  pedido: PedidoAprovacao;
  idTitulo: string;
  Titulo?: "h2" | "h3";
  /** Quando informado, exibe contador regressivo no topo e barra de prazo integrada ao resumo. */
  restante?: number;
}) {
  const descricao = descreverPedido(pedido.tool);
  const contexto = extrairContextoArgumentos(pedido.resumo_args);
  const efeitoHumano = descreverEfeitoHumano(pedido.tool, pedido.resumo_args);
  const Icone = ICONES_RISCO[descricao.risco];

  const destinoRotulo = contexto.host ? "Host autorizado" : "Destino / Escopo";
  const destinoValor = contexto.host ?? contexto.destino ?? pedido.projeto ?? "Cofre";
  const destinoEhMono = Boolean(contexto.host || contexto.destino);

  return (
    <div className={`pedido pedido-risco-${descricao.risco}`}>
      <div className="pedido-topo">
        <div className="pedido-selos">
          <span className={`selo-risco selo-risco-${descricao.risco}`}>
            <Icone className="icone-sm" strokeWidth={1.75} aria-hidden />
            {descricao.rotuloCartao}
          </span>
          {descricao.irreversivel && (
            <span className="selo-complementar">
              <AlertCircle className="icone-sm" strokeWidth={1.75} aria-hidden />
              Não dá para desfazer
            </span>
          )}
          {contexto.host && (
            <span className="selo-host">
              <Globe className="icone-sm" strokeWidth={1.75} aria-hidden />
              <span className="mono">{contexto.host}</span>
            </span>
          )}
        </div>
        {restante !== undefined && <TextoPrazo restante={restante} />}
      </div>

      <div className="pedido-cabecalho">
        <Titulo id={idTitulo} className="pedido-titulo">
          {pedido.agente} quer {descricao.acao}
        </Titulo>
        <p className="pedido-efeito">{efeitoHumano}</p>
      </div>

      {restante !== undefined && (
        <BarraPrazo restante={restante} destrutivo={descricao.risco === "destrutivo"} />
      )}

      <dl className="pedido-grade-meta">
        <div className="pedido-meta-celula">
          <dt>Agente</dt>
          <dd>{pedido.agente}</dd>
        </div>
        <div className="pedido-meta-celula">
          <dt>Tool</dt>
          <dd className="mono">{pedido.tool}</dd>
        </div>
        <div className="pedido-meta-celula">
          <dt>{destinoRotulo}</dt>
          <dd className={destinoEhMono ? "mono" : undefined}>{destinoValor}</dd>
        </div>
        <div className="pedido-meta-celula">
          {pedido.projeto && (contexto.host || contexto.destino) ? (
            <>
              <dt>Projeto</dt>
              <dd>{pedido.projeto}</dd>
            </>
          ) : (
            <>
              <dt>Pedido às</dt>
              <dd className="tabular-nums" title={`Sessão ${pedido.sessao}`}>
                {formatarMomento(pedido.criado_em)} · Sessão {resumirSessao(pedido.sessao)}
              </dd>
            </>
          )}
        </div>
      </dl>

      <details className="pedido-detalhes">
        <summary>
          <ChevronRight className="icone-sm pedido-detalhes-seta" strokeWidth={1.75} aria-hidden />
          {descricao.rotuloDetalhes}
        </summary>
        <pre className="bloco-args mono">{formatarArgumentos(pedido.resumo_args)}</pre>
      </details>
    </div>
  );
}
