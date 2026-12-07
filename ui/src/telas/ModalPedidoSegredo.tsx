import { useEffect, useState, type FormEvent } from "react";
import { AlertCircle, KeyRound, ShieldCheck } from "lucide-react";
import {
  EVENTO_SEGREDO_PEDIDO,
  mensagemDeErro,
  pedidosSegredoPendentes,
  responderPedidoSegredo,
  type AprovacaoSegredo,
  type NovoSegredo,
  type PedidoSegredo,
  type TipoSegredo,
} from "../api";
import { useEventoTauri } from "../estado/armazem";
import { Modal } from "../componentes/Modal";
import { validarHostPermitido, validarNomeSegredo } from "../validacao";
import "../estilos/aprovacoes.css";

const TIPOS_SEGREDO: TipoSegredo[] = ["token", "basic", "bearer", "header", "env"];
const ACOES_APROVACAO: { valor: AprovacaoSegredo; rotulo: string }[] = [
  { valor: "never", rotulo: "Nunca" },
  { valor: "writes", rotulo: "Em gravações" },
  { valor: "always", rotulo: "Sempre" },
];

type CampoInvalido = "nome" | "valor" | "hosts" | null;

function analisarHosts(texto: string): string[] {
  return texto
    .split(/[,\n]/)
    .map((h) => h.trim())
    .filter((h) => h.length > 0);
}

interface FormularioProps {
  pedido: PedidoSegredo;
  aoResponder: (id: string, resposta: NovoSegredo | null) => Promise<boolean>;
  enviando: boolean;
  erroEnvio: string | null;
}

function FormularioPedidoSegredo({ pedido, aoResponder, enviando, erroEnvio }: FormularioProps) {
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
  const [campoInvalido, setCampoInvalido] = useState<CampoInvalido>(null);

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
    setCampoInvalido(null);
  }, [pedido]);

  async function aoSubmeter(evento: FormEvent) {
    evento.preventDefault();
    setErro(null);
    setCampoInvalido(null);

    const nomeErro = validarNomeSegredo(nome.trim());
    if (nomeErro) {
      setErro(nomeErro);
      setCampoInvalido("nome");
      return;
    }

    if (valor.trim() === "") {
      setErro("O valor do segredo é obrigatório.");
      setCampoInvalido("valor");
      return;
    }

    const listaHosts = analisarHosts(hosts);
    for (const h of listaHosts) {
      const err = validarHostPermitido(h);
      if (err) {
        setErro(`Host inválido "${h}": ${err}`);
        setCampoInvalido("hosts");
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

    const salvou = await aoResponder(pedido.id, novo);
    if (salvou) {
      setValor("");
    }
  }

  async function aoCancelar() {
    setValor("");
    await aoResponder(pedido.id, null);
  }

  const mensagemErroVisivel = erro ?? erroEnvio;

  return (
    <form className="grupo-campo" onSubmit={(e) => void aoSubmeter(e)} noValidate>
      {mensagemErroVisivel && (
        <div className="aprovacoes-banner-erro" role="alert">
          <span className="aprovacoes-banner-erro-texto">
            <AlertCircle className="icone-sm" strokeWidth={1.75} aria-hidden />
            {mensagemErroVisivel}
          </span>
        </div>
      )}

      <div className="modal-segredo-grade">
        <label className="grupo-campo">
          <span className="rotulo">Nome do segredo</span>
          <input
            className="campo mono"
            type="text"
            aria-invalid={campoInvalido === "nome"}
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
      </div>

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
          data-foco-inicial
          className="campo mono"
          type="password"
          autoComplete="new-password"
          spellCheck={false}
          placeholder="Digite o segredo com segurança"
          aria-invalid={campoInvalido === "valor"}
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

      <div className="modal-segredo-grade">
        <label className="grupo-campo">
          <span className="rotulo">Hosts permitidos (vírgula)</span>
          <input
            className="campo mono"
            type="text"
            aria-invalid={campoInvalido === "hosts"}
            value={hosts}
            onChange={(e) => setHosts(e.target.value)}
          />
        </label>

        <label className="grupo-campo">
          <span className="rotulo">Aprovação ao usar</span>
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
      </div>

      <div className="modal-segredo-opcoes">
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

      <div className="linha-botoes linha-botoes-fim">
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
  const [erroEnvio, setErroEnvio] = useState<string | null>(null);

  useEffect(() => {
    let ativo = true;

    pedidosSegredoPendentes()
      .then((lista) => {
        if (!ativo) return;
        setPedidos((atual) => [...lista, ...atual.filter((p) => !lista.some((l) => l.id === p.id))]);
      })
      .catch(() => undefined);

    return () => {
      ativo = false;
    };
  }, []);

  useEventoTauri<PedidoSegredo>(EVENTO_SEGREDO_PEDIDO, (pedido) => {
    setPedidos((atual) => (atual.some((p) => p.id === pedido.id) ? atual : [...atual, pedido]));
  });

  const pedido = pedidos[0];
  if (!pedido) return null;

  async function aoResponder(id: string, resposta: NovoSegredo | null): Promise<boolean> {
    setEnviando(true);
    setErroEnvio(null);
    try {
      await responderPedidoSegredo(id, resposta);
      setPedidos((atual) => atual.filter((p) => p.id !== id));
      return true;
    } catch (e) {
      if (resposta === null) {
        // Ao cancelar, fecha o modal mesmo se o pedido já tiver expirado no backend.
        setPedidos((atual) => atual.filter((p) => p.id !== id));
        return false;
      }
      // Ao salvar, preserva o pedido aberto para o usuário corrigir ou tentar de novo.
      setErroEnvio(`Não consegui salvar o segredo: ${mensagemDeErro(e)}`);
      return false;
    } finally {
      setEnviando(false);
    }
  }

  const id = pedido.id;

  return (
    <Modal
      papel="dialog"
      idTitulo="titulo-pedido-segredo"
      aoFechar={() => {
        if (enviando) return;
        void aoResponder(id, null);
      }}
      classeModal="modal-segredo"
    >
      <div className="grupo-titulo">
        <div className="modal-aprovacao-cabecalho">
          <span className="selo-icone">
            <KeyRound className="icone-lg" strokeWidth={1.75} aria-hidden />
          </span>
          {pedidos.length > 1 && (
            <span className="modal-aprovacao-fila">1 de {pedidos.length} pedidos</span>
          )}
        </div>
        <h2 id="titulo-pedido-segredo">{pedido.agente} pediu a criação de um segredo</h2>
        {pedido.descricao && <p className="descricao">{pedido.descricao}</p>}
        <div className="modal-segredo-aviso">
          <ShieldCheck className="icone-sm" strokeWidth={1.75} aria-hidden />
          <span>O valor digitado vai direto para o cofre criptografado e nunca é exposto ao agente. Esc cancela.</span>
        </div>
      </div>
      <FormularioPedidoSegredo
        key={pedido.id}
        pedido={pedido}
        aoResponder={aoResponder}
        enviando={enviando}
        erroEnvio={erroEnvio}
      />
    </Modal>
  );
}
