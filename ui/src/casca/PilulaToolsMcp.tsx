import { useEffect, useRef, useState, type CSSProperties } from "react";
import {
  AlertCircle,
  Check,
  FilePenLine,
  Plug,
  Search,
  Sparkles,
  SquareKanban,
  Terminal,
} from "lucide-react";
import {
  aoMudarConfigAnimacoes,
  aoReceberEventoToolMcp,
  lerConfigAnimacoes,
  type CategoriaToolMcp,
  type ConfigAnimacoes,
  type EventoToolMcp,
} from "../api";
import { AgentBadge } from "../componentes/AgentBadge";
import { corCssDoAgente, nomeExibicaoAgente } from "../telas/kanban/identidadeAgente";

const MAX_PILULAS = 2;
const TEMPO_CONCLUSAO_MS = 1150;
const TEMPO_SAIDA_MS = 240;

const CONFIG_PADRAO: ConfigAnimacoes = {
  global: true,
  kanban: true,
  busca: true,
  notas: true,
  tool_kanban: true,
  api: true,
  scripts: true,
  outras_tools: true,
};

interface EstadoPilula {
  id: string;
  agente: string;
  categoria: CategoriaToolMcp;
  titulo: string;
  detalhe: string;
  estado: "entrando" | "executando" | "concluido" | "erro" | "saindo";
}

/** Indica se a pílula flutuante deve aparecer para a categoria da tool conforme as Configurações. */
export function categoriaPilulaAtiva(
  config: ConfigAnimacoes,
  categoria: CategoriaToolMcp,
): boolean {
  if (!config.global) return false;
  switch (categoria) {
    case "busca":
      return config.busca;
    case "notas":
      return config.notas;
    case "kanban":
      return config.tool_kanban;
    case "api":
      return config.api;
    case "scripts":
      return config.scripts;
    case "outro":
      return config.outras_tools;
  }
}

/** Texto curto exibido na pílula flutuante para uma chamada MCP. */
export function descreverEventoPilula(evento: EventoToolMcp): {
  executando: string;
  concluido: string;
  erro: string;
  detalhe: string;
} {
  const detalhe = evento.resumo?.trim() ? `${evento.tool} · ${evento.resumo.trim()}` : evento.tool;
  switch (evento.categoria) {
    case "busca":
      return {
        executando: "Buscando no cofre",
        concluido: "Busca concluída",
        erro: "Falha na busca",
        detalhe,
      };
    case "notas":
      return {
        executando: "Manipulando nota",
        concluido: "Nota atualizada",
        erro: "Falha na nota",
        detalhe,
      };
    case "kanban":
      return {
        executando: "Atualizando Kanban",
        concluido: "Kanban atualizado",
        erro: "Falha no Kanban",
        detalhe,
      };
    case "api":
      return {
        executando: "Chamando API externa",
        concluido: "Resposta recebida",
        erro: "Erro na API",
        detalhe,
      };
    case "scripts":
      return {
        executando: "Executando script",
        concluido: "Script concluído",
        erro: "Falha no script",
        detalhe,
      };
    case "outro":
      return {
        executando: "Executando tool MCP",
        concluido: "Concluído",
        erro: "Falha na tool",
        detalhe,
      };
  }
}

function IconeCategoria({
  categoria,
  estado,
}: {
  categoria: CategoriaToolMcp;
  estado: EstadoPilula["estado"];
}) {
  if (estado === "concluido" || estado === "saindo") {
    return <Check size={14} strokeWidth={1.75} aria-hidden />;
  }
  if (estado === "erro") {
    return <AlertCircle size={14} strokeWidth={1.75} aria-hidden />;
  }
  switch (categoria) {
    case "busca":
      return <Search size={14} strokeWidth={1.75} aria-hidden />;
    case "notas":
      return <FilePenLine size={14} strokeWidth={1.75} aria-hidden />;
    case "kanban":
      return <SquareKanban size={14} strokeWidth={1.75} aria-hidden />;
    case "api":
      return <Plug size={14} strokeWidth={1.75} aria-hidden />;
    case "scripts":
      return <Terminal size={14} strokeWidth={1.75} aria-hidden />;
    case "outro":
      return <Sparkles size={14} strokeWidth={1.75} aria-hidden />;
  }
}

/**
 * Pílula flutuante discreta no canto inferior direito (acima da barra de status, sem bloquear cliques)
 * exibindo chamadas MCP em tempo real em qualquer tela do app.
 */
export function PilulaToolsMcp() {
  const [config, setConfig] = useState<ConfigAnimacoes>(CONFIG_PADRAO);
  const [pilulas, setPilulas] = useState<EstadoPilula[]>([]);
  const configRef = useRef<ConfigAnimacoes>(CONFIG_PADRAO);
  configRef.current = config;
  const timersRef = useRef<Map<string, number[]>>(new Map());

  useEffect(() => {
    let ativo = true;
    const removers: Array<() => void> = [];
    const timersMap = timersRef.current;

    function limparTimers(id: string) {
      const lista = timersMap.get(id);
      if (!lista) return;
      for (const t of lista) window.clearTimeout(t);
      timersMap.delete(id);
    }

    function agendarSaida(id: string) {
      limparTimers(id);
      const t1 = window.setTimeout(() => {
        setPilulas((atual) =>
          atual.map((p) => (p.id === id ? { ...p, estado: "saindo" } : p)),
        );
        const t2 = window.setTimeout(() => {
          setPilulas((atual) => atual.filter((p) => p.id !== id));
          timersMap.delete(id);
        }, TEMPO_SAIDA_MS);
        timersMap.set(id, [t2]);
      }, TEMPO_CONCLUSAO_MS);
      timersMap.set(id, [t1]);
    }

    lerConfigAnimacoes()
      .then((cfg) => {
        if (ativo) setConfig(cfg);
      })
      .catch(() => undefined);

    aoMudarConfigAnimacoes((nova) => {
      if (!ativo) return;
      setConfig(nova);
      if (!nova.global) {
        setPilulas([]);
      }
    })
      .then((un) => {
        if (ativo) removers.push(un);
        else un();
      })
      .catch(() => undefined);

    aoReceberEventoToolMcp((evento) => {
      if (!ativo) return;
      if (!categoriaPilulaAtiva(configRef.current, evento.categoria)) return;

      const texto = descreverEventoPilula(evento);
      const nomeAgente = nomeExibicaoAgente(evento.agente || evento.agenteId);

      if (evento.fase === "inicio") {
        limparTimers(evento.id);
        setPilulas((atual) => {
          const filtradas = atual.filter((p) => p.id !== evento.id);
          const proxima: EstadoPilula = {
            id: evento.id,
            agente: nomeAgente,
            categoria: evento.categoria,
            titulo: texto.executando,
            detalhe: texto.detalhe,
            estado: "executando",
          };
          return [...filtradas.slice(-(MAX_PILULAS - 1)), proxima];
        });
        return;
      }

      const novoEstado: EstadoPilula["estado"] = evento.sucesso === false ? "erro" : "concluido";
      const novoTitulo = evento.sucesso === false ? texto.erro : texto.concluido;
      setPilulas((atual) => {
        const existe = atual.some((p) => p.id === evento.id);
        if (!existe) {
          const proxima: EstadoPilula = {
            id: evento.id,
            agente: nomeAgente,
            categoria: evento.categoria,
            titulo: novoTitulo,
            detalhe: texto.detalhe,
            estado: novoEstado,
          };
          return [...atual.slice(-(MAX_PILULAS - 1)), proxima];
        }
        return atual.map((p) =>
          p.id === evento.id ? { ...p, titulo: novoTitulo, estado: novoEstado } : p,
        );
      });
      agendarSaida(evento.id);
    })
      .then((un) => {
        if (ativo) removers.push(un);
        else un();
      })
      .catch(() => undefined);

    return () => {
      ativo = false;
      for (const un of removers) un();
      for (const lista of timersMap.values()) {
        for (const t of lista) window.clearTimeout(t);
      }
      timersMap.clear();
    };
  }, []);

  if (!config.global || pilulas.length === 0) {
    return null;
  }

  return (
    <div className="pilula-mcp-doca" aria-live="polite" aria-atomic="false">
      {pilulas.map((p) => {
        const estilo = { "--pilula-agente-cor": corCssDoAgente(p.agente) } as CSSProperties;
        const rotuloEstado =
          p.estado === "concluido" || p.estado === "saindo"
            ? "Concluído"
            : p.estado === "erro"
              ? "Erro"
              : "Executando";
        return (
          <div
            key={p.id}
            className={`pilula-mcp is-${p.estado} anim-${p.categoria}`}
            style={estilo}
          >
            <AgentBadge agente={p.agente} tamanho={24} decorativo />
            <div className="pilula-mcp-icone">
              <IconeCategoria categoria={p.categoria} estado={p.estado} />
            </div>
            <div className="pilula-mcp-corpo">
              <div className="pilula-mcp-topo">
                <span className="pilula-mcp-titulo">{p.titulo}</span>
                <span className="pilula-mcp-agente">{p.agente}</span>
              </div>
              <div className="pilula-mcp-detalhe">{p.detalhe}</div>
            </div>
            <span className="pilula-mcp-estado">{rotuloEstado}</span>
            <div className="pilula-mcp-progresso" aria-hidden />
          </div>
        );
      })}
    </div>
  );
}
