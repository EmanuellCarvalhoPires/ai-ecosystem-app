import { useEffect, useState, type FormEvent } from "react";
import { KeyRound } from "lucide-react";
import {
  aoPedirSegredo,
  pedidosSegredoPendentes,
  responderPedidoSegredo,
  type AprovacaoSegredo,
  type NovoSegredo,
  type PedidoSegredo,
  type TipoSegredo,
} from "../api";
import { Modal } from "../componentes/Modal";
import { validarHostPermitido, validarNomeSegredo } from "../validacao";

const TIPOS_SEGREDO: TipoSegredo[] = ["token", "basic", "bearer", "header", "env"];
const ACOES_APROVACAO: { valor: AprovacaoSegredo; rotulo: string }[] = [
  { valor: "never", rotulo: "Nunca" },
  { valor: "writes", rotulo: "Em gravações" },
  { valor: "always", rotulo: "Sempre" },
];

function parseHosts(texto: string): string[] {
  return texto
    .split(/[,\n]/)
    .map((h) => h.trim())
    .filter((h) => h.length > 0);
}

interface FormularioProps {
  pedido: PedidoSegredo;
  aoResponder: (id: string, resposta: NovoSegredo | null) => Promise<void>;
  enviando: boolean;
}

function FormularioPedidoSegredo({ pedido, aoResponder, enviando }: FormularioProps) {
  const [nome, setNome] = useState(pedido.nome_sugerido ?? "");
  const [tipo, setTipo] = useState<TipoSegredo>(
    TIPOS_SEGREDO.includes(pedido.tipo_sugerido as TipoSegredo)
      ? (pedido.tipo_sugerido as TipoSegredo)
      : "token",
  );
  const [usuario, setUsuario] = useState("");
  const [valor, setValor] = useState("");
  const [descricao, setDescricao] = useState(pedido.descricao ?? "");
  const [hosts, setHosts] = useState((pedido.dominios_sugeridos ?? []).join(", "));
  const [qualquerHost, setQualquerHost] = useState(false);
  const [acessoTotal, setAcessoTotal] = useState(false);
  const [httpLocalhost, setHttpLocalhost] = useState(false);
  const [posicaoUrl, setPosicaoUrl] = useState(false);
  const [posicaoCorpo, setPosicaoCorpo] = useState(false);
  const [aprovacao, setAprovacao] = useState<AprovacaoSegredo>("never");
  const [erro, setErro] = useState<string | null>(null);

  // Se o pedido mudar, reseta os campos
  useEffect(() => {
    setNome(pedido.nome_sugerido ?? "");
    setTipo(
      TIPOS_SEGREDO.includes(pedido.tipo_sugerido as TipoSegredo)
        ? (pedido.tipo_sugerido as TipoSegredo)
        : "token",
    );
    setUsuario("");
    setValor("");
    setDescricao(pedido.descricao ?? "");
    setHosts((pedido.dominios_sugeridos ?? []).join(", "));
    setQualquerHost(false);
    setAcessoTotal(false);
    setHttpLocalhost(false);
    setPosicaoUrl(false);
    setPosicaoCorpo(false);
    setAprovacao("never");
    setErro(null);
  }, [pedido]);

  async function aoSubmeter(evento: FormEvent) {
    evento.preventDefault();
    setErro(null);

    const nomeErro = validarNomeSegredo(nome.trim());
    if (nomeErro) {
      setErro(nomeErro);
      return;
    }

    if (valor.trim() === "") {
      setErro("O valor do segredo é obrigatório.");
      return;
    }

    const listaHosts = parseHosts(hosts);
    for (const h of listaHosts) {
      const err = validarHostPermitido(h);
      if (err) {
        setErro(`Host inválido "${h}": ${err}`);
        return;
      }
    }

    const novo: NovoSegredo = {
      nome: nome.trim(),
      tipo,
      usuario: tipo === "basic" ? usuario.trim() || null : null,
      valor,
      descricao: descricao.trim(),
      hosts_permitidos: listaHosts,
      qualquer_host: qualquerHost,
      acesso_total: acessoTotal,
      http_localhost: httpLocalhost,
      posicao_url: posicaoUrl,
      posicao_corpo: posicaoCorpo,
      aprovacao,
    };

    setValor("");
    await aoResponder(pedido.id, novo);
  }

  async function aoCancelar() {
    setValor("");
    await aoResponder(pedido.id, null);
  }

  return (
    <form className="grupo-campo" onSubmit={(e) => void aoSubmeter(e)}>
      {erro && (
        <p className="erro" role="alert">
          {erro}
        </p>
      )}

      <label className="grupo-campo">
        <span className="rotulo">Nome do segredo</span>
        <input
          className="campo"
          type="text"
          value={nome}
          onChange={(e) => setNome(e.target.value)}
        />
      </label>

      <label className="grupo-campo">
        <span className="rotulo">Tipo</span>
        <select
          className="campo"
          value={tipo}
          onChange={(e) => setTipo(e.target.value as TipoSegredo)}
        >
          {TIPOS_SEGREDO.map((t) => (
            <option key={t} value={t}>
              {t}
            </option>
          ))}
        </select>
      </label>

      {tipo === "basic" && (
        <label className="grupo-campo">
          <span className="rotulo">Usuário</span>
          <input
            className="campo"
            type="text"
            value={usuario}
            onChange={(e) => setUsuario(e.target.value)}
          />
        </label>
      )}

      <label className="grupo-campo">
        <span className="rotulo">Valor do segredo</span>
        <input
          className="campo"
          type="password"
          placeholder="Digite o segredo com segurança"
          autoFocus
          value={valor}
          onChange={(e) => setValor(e.target.value)}
        />
      </label>

      <label className="grupo-campo">
        <span className="rotulo">Descrição</span>
        <input
          className="campo"
          type="text"
          value={descricao}
          onChange={(e) => setDescricao(e.target.value)}
        />
      </label>

      <label className="grupo-campo">
        <span className="rotulo">Hosts permitidos (separados por vírgula)</span>
        <input
          className="campo"
          type="text"
          value={hosts}
          onChange={(e) => setHosts(e.target.value)}
        />
      </label>

      <label className="grupo-campo">
        <span className="rotulo">Aprovação</span>
        <select
          className="campo"
          value={aprovacao}
          onChange={(e) => setAprovacao(e.target.value as AprovacaoSegredo)}
        >
          {ACOES_APROVACAO.map((a) => (
            <option key={a.valor} value={a.valor}>
              {a.rotulo}
            </option>
          ))}
        </select>
      </label>

      <div style={{ display: "flex", flexWrap: "wrap", gap: "var(--space-3)", margin: "var(--space-2) 0" }}>
        <label className="opcao">
          <input
            type="checkbox"
            checked={qualquerHost}
            onChange={(e) => setQualquerHost(e.target.checked)}
          />
          <span>Qualquer host</span>
        </label>
        <label className="opcao">
          <input
            type="checkbox"
            checked={acessoTotal}
            onChange={(e) => setAcessoTotal(e.target.checked)}
          />
          <span>Acesso total</span>
        </label>
        <label className="opcao">
          <input
            type="checkbox"
            checked={httpLocalhost}
            onChange={(e) => setHttpLocalhost(e.target.checked)}
          />
          <span>Permitir localhost</span>
        </label>
        <label className="opcao">
          <input
            type="checkbox"
            checked={posicaoUrl}
            onChange={(e) => setPosicaoUrl(e.target.checked)}
          />
          <span>Permitir na URL</span>
        </label>
        <label className="opcao">
          <input
            type="checkbox"
            checked={posicaoCorpo}
            onChange={(e) => setPosicaoCorpo(e.target.checked)}
          />
          <span>Permitir no corpo</span>
        </label>
      </div>

      <div className="linha-botoes">
        <button
          className="botao"
          type="button"
          disabled={enviando}
          onClick={() => void aoCancelar()}
        >
          Cancelar
        </button>
        <button
          className="botao botao-primario"
          type="submit"
          disabled={enviando}
        >
          {enviando ? "Salvando..." : "Criar segredo"}
        </button>
      </div>
    </form>
  );
}

export function ModalPedidoSegredo() {
  const [pedidos, setPedidos] = useState<PedidoSegredo[]>([]);
  const [enviando, setEnviando] = useState(false);

  useEffect(() => {
    let ativo = true;
    let parar: (() => void) | null = null;

    pedidosSegredoPendentes()
      .then((lista) => {
        if (!ativo) return;
        setPedidos((atual) => [...lista, ...atual.filter((p) => !lista.some((l) => l.id === p.id))]);
      })
      .catch(() => undefined);

    aoPedirSegredo((pedido) => {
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

  const pedido = pedidos[0];
  if (!pedido) return null;

  async function aoResponder(id: string, resposta: NovoSegredo | null) {
    setEnviando(true);
    try {
      await responderPedidoSegredo(id, resposta);
    } catch {
      // Ignora erro se já expirado ou cancelado
    } finally {
      setPedidos((atual) => atual.filter((p) => p.id !== id));
      setEnviando(false);
    }
  }

  const id = pedido.id;

  return (
    <Modal idTitulo="titulo-pedido-segredo" aoFechar={() => void aoResponder(id, null)}>
      <div className="grupo-titulo">
        <span className="selo-icone">
          <KeyRound className="icone-lg" strokeWidth={1.75} aria-hidden />
        </span>
        <h2 id="titulo-pedido-segredo">{pedido.agente} pediu a criação de um segredo</h2>
        {pedido.descricao && <p className="descricao">{pedido.descricao}</p>}
        <p className="legenda">Esc cancela o pedido.</p>
      </div>
      <FormularioPedidoSegredo key={pedido.id} pedido={pedido} aoResponder={aoResponder} enviando={enviando} />
    </Modal>
  );
}
