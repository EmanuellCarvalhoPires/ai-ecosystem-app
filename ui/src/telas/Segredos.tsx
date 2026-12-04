import { useCallback, useEffect, useId, useMemo, useRef, useState, type FormEvent } from "react";
import {
  Blocks,
  Copy,
  KeyRound,
  Layers,
  Lock,
  Pencil,
  Plus,
  RotateCcw,
  Send,
  Server,
  ShieldCheck,
  SlidersHorizontal,
  Trash2,
} from "lucide-react";
import "../estilos/segredos.css";
import {
  aoMudarEstado,
  criarSegredo,
  criarValor,
  destravarSegredos,
  editarSegredo,
  editarValor,
  estadoSegredos,
  listarSegredos,
  listarValores,
  mensagemDeErro,
  removerSegredo,
  removerValor,
  travarSegredos,
  type AlteracaoValor,
  type AprovacaoSegredo,
  type EstadoSegredos,
  type NovoValor,
  type SegredoResumo,
  type TipoSegredo,
  type TipoValor,
  type ValorResumo,
} from "../api";
import { SECOES_SEGREDOS } from "../casca/modulos";
import { definirSecao, useSecaoAtiva } from "../casca/secoesTela";
import { formatarMomento } from "../formatos";
import { validarHostPermitido, validarNomeSegredo } from "../validacao";
import { confirmar } from "../componentes/DialogoConfirmacao";
import { ModalDestravarSegredos } from "../componentes/ModalDestravarSegredos";
import { ScreenHeader } from "../componentes/ScreenHeader";
import { CatalogoApi, casa } from "./CatalogoApi";
import { ModalCodigoRecuperacao } from "../componentes/ModalCodigoRecuperacao";
import { confirmarCodigoPendente, lerCodigoPendente } from "../componentes/codigoPendente";
import {
  GRUPOS_ENVIRONMENT_KEYS,
  tituloCabecalhoEnvironmentKeys,
} from "./segredos/MenuEnvironmentKeys";
import { PainelImportarPlugin } from "./segredos/PainelImportarPlugin";
import { SecaoAgrupamentos } from "./segredos/SecaoAgrupamentos";
import { SecaoGerarDocumento } from "./segredos/SecaoGerarDocumento";
import { cacheCatalogo, useCatalogoApi } from "./segredos/catalogoCache";
import {
  cancelarTrocaUsuario,
  iniciarTrocaUsuario,
  montarAlteracaoSegredo,
  montarNovoSegredo,
  parseHosts,
  rascunhoParaEdicaoSegredo,
  rascunhoSegredoVazio,
  usuarioAtualMantido,
  validarFormularioSegredo,
  type RascunhoSegredo,
} from "./segredos/credenciais";
import { EsqueletoCartoes, EsqueletoLinhas, IntroValues } from "./segredos/PecasEnvironmentKeys";

const IDS_SECOES_SEGREDOS = SECOES_SEGREDOS.map((s) => s.id);

const TIPOS_SEGREDO: TipoSegredo[] = ["token", "basic", "bearer", "header", "env"];
const TIPOS_VALOR: TipoValor[] = ["texto", "numero", "url", "email", "json", "senha"];
const ACOES_APROVACAO: { valor: AprovacaoSegredo; rotulo: string }[] = [
  { valor: "never", rotulo: "Nunca" },
  { valor: "writes", rotulo: "Em gravações" },
  { valor: "always", rotulo: "Sempre" },
];

function Erro({ texto }: { texto: string | null }) {
  if (!texto) return null;
  return (
    <p className="erro" role="alert">
      {texto}
    </p>
  );
}

function Sucesso({ texto }: { texto: string | null }) {
  // Região sempre presente: o leitor de tela anuncia o texto quando ele aparece.
  return (
    <p className="texto-sucesso texto-sucesso-linha" role="status">
      {texto}
    </p>
  );
}

function placeholderDoSegredo(s: SegredoResumo): string {
  if (s.tipo === "basic") return `{{basic:${s.nome}}}`;
  if (s.tipo === "bearer") return `{{bearer:${s.nome}}}`;
  return `{{secret:${s.nome}}}`;
}

export function Segredos() {
  const [estado, setEstado] = useState<EstadoSegredos | null>(null);
  const [segredos, setSegredos] = useState<SegredoResumo[]>([]);
  const [valores, setValores] = useState<ValorResumo[]>([]);
  const [carregando, setCarregando] = useState(true);
  const [erroGlobal, setErroGlobal] = useState<string | null>(null);
  const [sucesso, setSucesso] = useState<string | null>(null);

  // Busca e filtros nas tabelas
  const [buscaSegredo, setBuscaSegredo] = useState("");
  const [filtroTipoSegredo, setFiltroTipoSegredo] = useState<"" | TipoSegredo>("");
  const [buscaValor, setBuscaValor] = useState("");
  const [filtroTipoValor, setFiltroTipoValor] = useState<"" | TipoValor>("");

  // Código de recuperação (modal) e desbloqueio local dos segredos
  const [codigoModal, setCodigoModal] = useState<string | null>(null);
  const [senhaDesbloqueio, setSenhaDesbloqueio] = useState("");
  const [desbloqueando, setDesbloqueando] = useState(false);
  const [erroDesbloqueio, setErroDesbloqueio] = useState<string | null>(null);
  const [modalRecuperarAberto, setModalRecuperarAberto] = useState(false);
  const [travando, setTravando] = useState(false);

  // Formulário de Segredo
  const [mostrandoFormSegredo, setMostrandoFormSegredo] = useState(false);
  const [segredoEditando, setSegredoEditando] = useState<SegredoResumo | null>(null);
  const [rascunhoSegredo, setRascunhoSegredo] = useState<RascunhoSegredo>(rascunhoSegredoVazio);
  const [erroSegredo, setErroSegredo] = useState<string | null>(null);
  const [salvandoSegredo, setSalvandoSegredo] = useState(false);

  // Formulário de Valor
  const [mostrandoFormValor, setMostrandoFormValor] = useState(false);
  const [valorEditando, setValorEditando] = useState<string | null>(null);
  const [valNome, setValNome] = useState("");
  const [valTipo, setValTipo] = useState<TipoValor>("texto");
  const [valValor, setValValor] = useState("");
  const [valDescricao, setValDescricao] = useState("");
  const [valHosts, setValHosts] = useState("");
  const [erroValor, setErroValor] = useState<string | null>(null);
  const [salvandoValor, setSalvandoValor] = useState(false);

  const secao = useSecaoAtiva("segredos", IDS_SECOES_SEGREDOS);
  const catalogo = useCatalogoApi(estado?.aberto === true);
  const totalRequests = catalogo.dados ? catalogo.dados.requests.length : null;
  const idRotuloUsuario = useId();
  const idInputUsuario = useId();

  // Os formulários abrem no alto da seção: o foco vai para o primeiro campo e a janela rola até ele.
  const cartaoSegredo = useRef<HTMLDivElement>(null);
  const cartaoValor = useRef<HTMLDivElement>(null);
  const botaoNovoSegredo = useRef<HTMLButtonElement>(null);
  const botaoNovoValor = useRef<HTMLButtonElement>(null);
  const inputUsuarioRef = useRef<HTMLInputElement>(null);
  const botaoTrocarUsuarioRef = useRef<HTMLButtonElement>(null);
  const segredoAbertoAntes = useRef(false);
  const valorAbertoAntes = useRef(false);

  useEffect(() => {
    if (mostrandoFormSegredo) {
      cartaoSegredo.current?.scrollIntoView({ block: "nearest" });
      cartaoSegredo.current?.querySelector<HTMLElement>("input:not([disabled]), select")?.focus();
    } else if (segredoAbertoAntes.current) {
      botaoNovoSegredo.current?.focus();
    }
    segredoAbertoAntes.current = mostrandoFormSegredo;
  }, [mostrandoFormSegredo, segredoEditando]);

  useEffect(() => {
    if (mostrandoFormValor) {
      cartaoValor.current?.scrollIntoView({ block: "nearest" });
      cartaoValor.current?.querySelector<HTMLElement>("input:not([disabled]), select")?.focus();
    } else if (valorAbertoAntes.current) {
      botaoNovoValor.current?.focus();
    }
    valorAbertoAntes.current = mostrandoFormValor;
  }, [mostrandoFormValor, valorEditando]);

  // Trocar de seção apaga a confirmação da anterior.
  useEffect(() => {
    setSucesso(null);
  }, [secao]);

  // O catálogo de API não segura mais a tela (AIE-52): credenciais e Values aparecem na hora e o
  // catálogo carrega à parte, pelo cache compartilhado com Instâncias, Tools e Requests.
  const carregar = useCallback(async () => {
    try {
      const [est, segs, vals] = await Promise.all([
        estadoSegredos(),
        listarSegredos().catch(() => []),
        listarValores().catch(() => []),
      ]);
      setEstado(est);
      setSegredos(segs);
      setValores(vals);
      if (!est.aberto) cacheCatalogo.limpar();
      else cacheCatalogo.invalidar();
      setErroGlobal(null);
    } catch (e) {
      setErroGlobal(mensagemDeErro(e));
    } finally {
      setCarregando(false);
    }
  }, []);

  useEffect(() => {
    void carregar();
    let ativo = true;
    let parar: (() => void) | null = null;
    aoMudarEstado(() => {
      if (ativo) void carregar();
    })
      .then((p) => {
        if (ativo) parar = p;
        else p();
      })
      .catch(() => undefined);

    // Confere código de recuperação pendente ao abrir
    void lerCodigoPendente().then((cod) => {
      if (ativo && cod) {
        setCodigoModal(cod);
      }
    });

    return () => {
      ativo = false;
      parar?.();
    };
  }, [carregar]);

  const fecharCodigo = useCallback(() => {
    void confirmarCodigoPendente().catch(() => undefined);
    setCodigoModal(null);
  }, []);

  // Limpeza de formulário de segredo
  function atualizarRascunhoSegredo(patch: Partial<RascunhoSegredo>) {
    setRascunhoSegredo((atual) => ({ ...atual, ...patch }));
  }

  function fecharFormSegredo() {
    setMostrandoFormSegredo(false);
    setSegredoEditando(null);
    setRascunhoSegredo(rascunhoSegredoVazio());
    setErroSegredo(null);
  }

  function abrirEdicaoSegredo(s: SegredoResumo) {
    setSegredoEditando(s);
    setRascunhoSegredo(rascunhoParaEdicaoSegredo(s));
    setErroSegredo(null);
    setMostrandoFormSegredo(true);
  }

  function acionarTrocaUsuario() {
    setRascunhoSegredo((atual) => iniciarTrocaUsuario(atual));
    setErroSegredo(null);
    requestAnimationFrame(() => inputUsuarioRef.current?.focus());
  }

  function manterUsuarioAtual() {
    setRascunhoSegredo((atual) => cancelarTrocaUsuario(atual));
    setErroSegredo(null);
    requestAnimationFrame(() => botaoTrocarUsuarioRef.current?.focus());
  }

  async function salvarSegredo(evento: FormEvent) {
    evento.preventDefault();
    setErroSegredo(null);

    const erroValidacao = validarFormularioSegredo(rascunhoSegredo, segredoEditando);
    if (erroValidacao) {
      setErroSegredo(erroValidacao);
      return;
    }

    if (segredoEditando) {
      const alteracao = montarAlteracaoSegredo(rascunhoSegredo, segredoEditando);
      if (alteracao === null) {
        const nomeSalvo = segredoEditando.nome;
        fecharFormSegredo();
        setSucesso(`Nenhuma alteração feita em "${nomeSalvo}".`);
        return;
      }

      setSalvandoSegredo(true);
      try {
        await editarSegredo(segredoEditando.nome, alteracao);
        const nomeSalvo = segredoEditando.nome;
        fecharFormSegredo();
        await carregar();
        setSucesso(`Segredo "${nomeSalvo}" atualizado.`);
      } catch (e) {
        setErroSegredo(mensagemDeErro(e));
      } finally {
        setSalvandoSegredo(false);
      }
      return;
    }

    setSalvandoSegredo(true);
    try {
      const novo = montarNovoSegredo(rascunhoSegredo);
      await criarSegredo(novo);
      fecharFormSegredo();
      await carregar();
      setSucesso(`Segredo "${novo.nome}" criado.`);
    } catch (e) {
      setErroSegredo(mensagemDeErro(e));
    } finally {
      setSalvandoSegredo(false);
    }
  }

  async function excluirSegredo(nome: string) {
    const confirmado = await confirmar({
      titulo: "Remover segredo",
      mensagem: `Remover o segredo "${nome}"? Esta ação não pode ser desfeita e quem usa o placeholder deixa de funcionar.`,
      rotuloConfirmar: "Remover segredo",
      perigosa: true,
    });
    if (!confirmado) return;
    try {
      await removerSegredo(nome);
      await carregar();
      setSucesso(`Segredo "${nome}" removido.`);
    } catch (e) {
      setErroGlobal(mensagemDeErro(e));
    }
  }

  // Limpeza de formulário de valor
  function fecharFormValor() {
    setMostrandoFormValor(false);
    setValorEditando(null);
    setValNome("");
    setValTipo("texto");
    setValValor("");
    setValDescricao("");
    setValHosts("");
    setErroValor(null);
  }

  function abrirEdicaoValor(v: ValorResumo) {
    setValorEditando(v.nome);
    setValNome(v.nome);
    setValTipo(v.tipo);
    setValValor("");
    setValDescricao(v.descricao);
    setValHosts(v.hosts_permitidos.join(", "));
    setErroValor(null);
    setMostrandoFormValor(true);
  }

  async function salvarValor(evento: FormEvent) {
    evento.preventDefault();
    setErroValor(null);

    const nomeErro = validarNomeSegredo(valNome.trim());
    if (nomeErro) {
      setErroValor(nomeErro);
      return;
    }

    const hosts = parseHosts(valHosts);
    for (const h of hosts) {
      const err = validarHostPermitido(h);
      if (err) {
        setErroValor(`Host inválido "${h}": ${err}`);
        return;
      }
    }

    setSalvandoValor(true);
    try {
      if (valorEditando) {
        const alteracao: AlteracaoValor = {
          tipo: valTipo,
          descricao: valDescricao.trim(),
          hosts_permitidos: hosts,
        };
        if (valValor.trim().length > 0) {
          alteracao.valor = valValor;
        }
        await editarValor(valorEditando, alteracao);
      } else {
        if (valValor.trim().length === 0) {
          setErroValor("O conteúdo do valor é obrigatório.");
          setSalvandoValor(false);
          return;
        }
        const novo: NovoValor = {
          nome: valNome.trim(),
          tipo: valTipo,
          valor: valValor,
          descricao: valDescricao.trim(),
          hosts_permitidos: hosts,
        };
        await criarValor(novo);
      }
      const editou = valorEditando !== null;
      const nomeSalvo = valorEditando ?? valNome.trim();
      fecharFormValor();
      await carregar();
      setSucesso(editou ? `Valor "${nomeSalvo}" atualizado.` : `Valor "${nomeSalvo}" criado.`);
    } catch (e) {
      setErroValor(mensagemDeErro(e));
    } finally {
      setSalvandoValor(false);
    }
  }

  async function excluirValor(nome: string) {
    const confirmado = await confirmar({
      titulo: "Remover valor",
      mensagem: `Remover o valor "${nome}"? Esta ação não pode ser desfeita.`,
      rotuloConfirmar: "Remover valor",
      perigosa: true,
    });
    if (!confirmado) return;
    try {
      await removerValor(nome);
      await carregar();
      setSucesso(`Valor "${nome}" removido.`);
    } catch (e) {
      setErroGlobal(mensagemDeErro(e));
    }
  }

  async function copiarPlaceholder(texto: string) {
    try {
      await navigator.clipboard.writeText(texto);
      setSucesso(`Placeholder ${texto} copiado.`);
    } catch {
      // Sem permissão de área de transferência no ambiente de teste.
    }
  }

  const segredosFiltrados = useMemo(
    () =>
      segredos.filter((s) => {
        if (filtroTipoSegredo && s.tipo !== filtroTipoSegredo) return false;
        return casa(buscaSegredo, s.nome, s.descricao, s.tipo, s.hosts_permitidos.join(" "));
      }),
    [segredos, buscaSegredo, filtroTipoSegredo],
  );

  const valoresFiltrados = useMemo(
    () =>
      valores.filter((v) => {
        if (filtroTipoValor && v.tipo !== filtroTipoValor) return false;
        return casa(buscaValor, v.nome, v.descricao, v.tipo, v.hosts_permitidos.join(" "));
      }),
    [valores, buscaValor, filtroTipoValor],
  );

  const hostsDigitadosSegredo = parseHosts(rascunhoSegredo.hosts);

  async function enviarDesbloqueio(evento: FormEvent) {
    evento.preventDefault();
    if (!senhaDesbloqueio) return;
    setErroDesbloqueio(null);
    setDesbloqueando(true);
    try {
      await destravarSegredos(senhaDesbloqueio);
      setSenhaDesbloqueio("");
      await carregar();
    } catch (e) {
      setErroDesbloqueio(mensagemDeErro(e));
    } finally {
      setDesbloqueando(false);
    }
  }

  async function travarCofreSegredos() {
    setTravando(true);
    setErroGlobal(null);
    try {
      await travarSegredos();
      await carregar();
    } catch (e) {
      setErroGlobal(mensagemDeErro(e));
    } finally {
      setTravando(false);
    }
  }

  if (!carregando && estado && !estado.aberto) {
    return (
      <div className="tela-estrutura-fixa">
        <ScreenHeader
          titulo="Environment Keys"
          meta="Cofre do Environment Keys travado"
        />
        <div className="tela-estrutura-corpo-leitura env-corpo">
          <form className="cartao segredos-travado-cartao" onSubmit={(e) => void enviarDesbloqueio(e)}>
            <div className="modal-segredos-topo">
              <span className="selo-icone">
                <ShieldCheck size={20} strokeWidth={1.75} aria-hidden />
              </span>
              <div>
                <h2>Cofre travado</h2>
                <p className="legenda">
                  Informe a senha para liberar as credenciais, Values e agrupamentos do Environment Keys.
                </p>
              </div>
            </div>
            <label className="grupo-campo">
              <span className="rotulo">Senha do cofre</span>
              <input
                type="password"
                className="campo"
                autoComplete="current-password"
                autoFocus
                placeholder="Digite sua senha"
                value={senhaDesbloqueio}
                disabled={desbloqueando}
                onChange={(e) => setSenhaDesbloqueio(e.target.value)}
              />
            </label>
            {erroDesbloqueio && (
              <p className="erro" role="alert">
                {erroDesbloqueio}
              </p>
            )}
            <div className="modal-segredos-acoes">
              <button
                type="button"
                className="botao-texto-discreto"
                onClick={() => setModalRecuperarAberto(true)}
              >
                Esqueci a senha
              </button>
              <button
                type="submit"
                className="botao botao-primario"
                disabled={desbloqueando || senhaDesbloqueio.length === 0}
              >
                {desbloqueando ? "Liberando..." : "Liberar Environment Keys"}
              </button>
            </div>
          </form>
        </div>
        {modalRecuperarAberto && (
          <ModalDestravarSegredos
            aoDestravar={() => void carregar()}
            aoFechar={() => setModalRecuperarAberto(false)}
          />
        )}
      </div>
    );
  }

  return (
    <div className="tela-estrutura-fixa">
      <ScreenHeader
        titulo={tituloCabecalhoEnvironmentKeys(secao)}
        meta={
          estado?.aberto
            ? `${estado.segredos} ${estado.segredos === 1 ? "credencial" : "credenciais"} · ${estado.valores} values · ${estado.agrupamentos} agrupamentos · ${estado.tools_api} tools de API`
            : "Gerenciamento de credenciais, values e catálogo de APIs"
        }
        acoes={
          <>
            <label className="seletor-secao">
              <span className="rotulo">Seção</span>
              <select
                className="campo"
                value={secao}
                onChange={(e) => definirSecao("segredos", e.target.value)}
              >
                {GRUPOS_ENVIRONMENT_KEYS.map((grupo) => (
                  <optgroup key={grupo.id} label={grupo.rotulo}>
                    {grupo.itens.map((item) => (
                      <option key={item.id} value={item.id}>
                        {item.rotulo}
                      </option>
                    ))}
                  </optgroup>
                ))}
              </select>
            </label>
            {estado?.aberto && (
              <button
                type="button"
                className="botao"
                disabled={travando}
                onClick={() => void travarCofreSegredos()}
              >
                <Lock className="icone-sm" strokeWidth={1.75} aria-hidden />
                {travando ? "Travando..." : "Travar cofre"}
              </button>
            )}
          </>
        }
      />

      <div className="tela-estrutura-corpo-leitura env-corpo">
      <Erro texto={erroGlobal} />

      {/* 1. Visão geral */}
      {secao === "seg-estado" && (
      <section className="secao" id="seg-estado">
        {carregando && !estado && <EsqueletoCartoes />}
        {estado && !estado.aberto && (
          <div className="cartao cartao-agente">
            <p className="aviso">O cofre do Environment Keys não está aberto.</p>
            {estado.erro && <p className="erro">{estado.erro}</p>}
          </div>
        )}
        {estado && estado.aberto && (
          <>
            <div className="env-resumo-grade" role="list" aria-label="Resumo do Environment Keys">
              <button
                type="button"
                className="env-resumo-cartao"
                onClick={() => definirSecao("segredos", "seg-segredos")}
              >
                <div className="env-resumo-topo">
                  <span className="env-resumo-icone" aria-hidden>
                    <KeyRound className="icone-md" strokeWidth={1.75} />
                  </span>
                  <strong className="env-resumo-numero">{estado.segredos}</strong>
                </div>
                <div className="env-resumo-titulo">Credenciais</div>
                <p className="env-resumo-desc">Tokens, chaves e autenticações protegidas por host.</p>
              </button>

              <button
                type="button"
                className="env-resumo-cartao"
                onClick={() => definirSecao("segredos", "seg-valores")}
              >
                <div className="env-resumo-topo">
                  <span className="env-resumo-icone" aria-hidden>
                    <SlidersHorizontal className="icone-md" strokeWidth={1.75} />
                  </span>
                  <strong className="env-resumo-numero">{estado.valores}</strong>
                </div>
                <div className="env-resumo-titulo">Values</div>
                <p className="env-resumo-desc">Variáveis de texto, URL, e-mail e JSON reutilizáveis.</p>
              </button>

              <button
                type="button"
                className="env-resumo-cartao"
                onClick={() => definirSecao("segredos", "seg-agrupamentos")}
              >
                <div className="env-resumo-topo">
                  <span className="env-resumo-icone" aria-hidden>
                    <Layers className="icone-md" strokeWidth={1.75} />
                  </span>
                  <strong className="env-resumo-numero">{estado.agrupamentos}</strong>
                </div>
                <div className="env-resumo-titulo">Agrupamentos</div>
                <p className="env-resumo-desc">Conjuntos tipados de credenciais e dados relacionados.</p>
              </button>

              <button
                type="button"
                className="env-resumo-cartao"
                onClick={() => definirSecao("segredos", "seg-instancias")}
              >
                <div className="env-resumo-topo">
                  <span className="env-resumo-icone" aria-hidden>
                    <Server className="icone-md" strokeWidth={1.75} />
                  </span>
                  <strong className="env-resumo-numero">{estado.instancias}</strong>
                </div>
                <div className="env-resumo-titulo">Instâncias</div>
                <p className="env-resumo-desc">Contas e serviços mapeados nas notas do cofre.</p>
              </button>

              <button
                type="button"
                className="env-resumo-cartao"
                onClick={() => definirSecao("segredos", "seg-tools")}
              >
                <div className="env-resumo-topo">
                  <span className="env-resumo-icone" aria-hidden>
                    <Blocks className="icone-md" strokeWidth={1.75} />
                  </span>
                  <strong className="env-resumo-numero">{estado.tools_api}</strong>
                </div>
                <div className="env-resumo-titulo">Pacotes e Tools de API</div>
                <p className="env-resumo-desc">
                  {estado.pacotes} {estado.pacotes === 1 ? "pacote carregado" : "pacotes carregados"} para agentes.
                </p>
              </button>

              <button
                type="button"
                className="env-resumo-cartao"
                onClick={() => definirSecao("segredos", "seg-requests")}
              >
                <div className="env-resumo-topo">
                  <span className="env-resumo-icone" aria-hidden>
                    <Send className="icone-md" strokeWidth={1.75} />
                  </span>
                  <strong className="env-resumo-numero">
                    {totalRequests !== null ? totalRequests : "—"}
                  </strong>
                </div>
                <div className="env-resumo-titulo">Requests</div>
                <p className="env-resumo-desc">Endpoints e modelos HTTP dos pacotes instalados.</p>
              </button>
            </div>
          </>
        )}
      </section>
      )}

      {secao === "seg-importar" && estado?.aberto && (
        <section className="secao" id="seg-importar">
          <Sucesso texto={sucesso} />
          <PainelImportarPlugin
            encontrado={estado.plugin_tem_cofre}
            onImportado={(texto) => {
              setSucesso(texto);
              void carregar();
            }}
          />
        </section>
      )}

      {/* Credenciais */}
      {secao === "seg-segredos" && (
      <section className="secao" id="seg-segredos">
        <div className="env-secao-topo">
          <div className="env-secao-titulo">
            <h2>Credenciais</h2>
            <p className="legenda">
              Tokens, senhas e chaves de API que autenticam as chamadas. Os agentes usam só o
              placeholder (<code className="env-referencia">{"{{secret:NOME}}"}</code>,{" "}
              <code className="env-referencia">{"{{bearer:NOME}}"}</code> ou{" "}
              <code className="env-referencia">{"{{basic:NOME}}"}</code>); o valor nunca sai do
              cofre para eles.
            </p>
          </div>
          {!mostrandoFormSegredo && (
            <button
              ref={botaoNovoSegredo}
              className="botao botao-primario env-secao-acao"
              type="button"
              onClick={() => {
                setSucesso(null);
                setSegredoEditando(null);
                setRascunhoSegredo(rascunhoSegredoVazio());
                setErroSegredo(null);
                setMostrandoFormSegredo(true);
              }}
            >
              <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
              Nova credencial
            </button>
          )}
        </div>
        <Sucesso texto={sucesso} />

        {mostrandoFormSegredo && (
          <div
            ref={cartaoSegredo}
            className="cartao cartao-agente formulario-destaque"
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.stopPropagation();
                fecharFormSegredo();
              }
            }}
          >
            <div className="env-form-cabecalho">
              <h3>{segredoEditando ? `Editar credencial ${segredoEditando.nome}` : "Nova credencial"}</h3>
              <p className="legenda">
                O valor fica cifrado no cofre. Os campos abaixo definem para onde ele pode ser
                enviado.
              </p>
            </div>
            <form className="formulario env-form" onSubmit={(e) => void salvarSegredo(e)}>
              <label className="grupo-campo">
                <span className="rotulo">Nome</span>
                <input
                  className="campo"
                  type="text"
                  placeholder="Ex.: JIRA_TOKEN"
                  disabled={segredoEditando !== null}
                  value={rascunhoSegredo.nome}
                  onChange={(e) => atualizarRascunhoSegredo({ nome: e.target.value })}
                />
              </label>

              <label className="grupo-campo">
                <span className="rotulo">Tipo</span>
                <select
                  className="campo"
                  value={rascunhoSegredo.tipo}
                  onChange={(e) =>
                    atualizarRascunhoSegredo({ tipo: e.target.value as TipoSegredo })
                  }
                >
                  {TIPOS_SEGREDO.map((t) => (
                    <option key={t} value={t}>
                      {t}
                    </option>
                  ))}
                </select>
              </label>

              {rascunhoSegredo.tipo === "basic" &&
                (usuarioAtualMantido(rascunhoSegredo, segredoEditando) ? (
                  <div className="grupo-campo segredos-campo-largura-total">
                    <span className="rotulo" id={idRotuloUsuario}>
                      Usuário
                    </span>
                    <div className="env-usuario-preservado" aria-labelledby={idRotuloUsuario}>
                      <span className="env-usuario-preservado-texto">
                        <Lock
                          className="icone-sm env-usuario-preservado-icone"
                          strokeWidth={1.75}
                          aria-hidden
                        />
                        <span>Usuário atual mantido</span>
                      </span>
                      <button
                        ref={botaoTrocarUsuarioRef}
                        type="button"
                        className="botao env-botao-discreto-inline"
                        disabled={salvandoSegredo}
                        onClick={acionarTrocaUsuario}
                      >
                        <Pencil className="icone-sm" strokeWidth={1.75} aria-hidden />
                        Trocar usuário
                      </button>
                    </div>
                    <span className="legenda">
                      Por segurança, o usuário guardado não é exibido. Alterar outros campos preserva
                      o usuário atual.
                    </span>
                  </div>
                ) : segredoEditando && segredoEditando.tem_usuario ? (
                  <div className="grupo-campo segredos-campo-largura-total">
                    <label className="rotulo" htmlFor={idInputUsuario}>
                      Novo usuário
                    </label>
                    <div className="env-usuario-troca-linha">
                      <input
                        id={idInputUsuario}
                        ref={inputUsuarioRef}
                        className="campo"
                        type="text"
                        autoComplete="off"
                        placeholder="Digite o novo usuário"
                        disabled={salvandoSegredo}
                        value={rascunhoSegredo.usuario}
                        onChange={(e) => atualizarRascunhoSegredo({ usuario: e.target.value })}
                      />
                      <button
                        type="button"
                        className="botao env-botao-discreto-inline"
                        disabled={salvandoSegredo}
                        onClick={manterUsuarioAtual}
                      >
                        <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
                        Manter atual
                      </button>
                    </div>
                    <span className="legenda">
                      Informe o novo usuário ou clique em &quot;Manter atual&quot; para preservar o
                      usuário guardado.
                    </span>
                  </div>
                ) : (
                  <label className="grupo-campo">
                    <span className="rotulo">Usuário</span>
                    <input
                      className="campo"
                      type="text"
                      autoComplete="off"
                      placeholder="Usuário para autenticação Basic"
                      disabled={salvandoSegredo}
                      value={rascunhoSegredo.usuario}
                      onChange={(e) => atualizarRascunhoSegredo({ usuario: e.target.value })}
                    />
                  </label>
                ))}

              <label className="grupo-campo">
                <span className="rotulo">Valor {segredoEditando ? "(em branco = mantém)" : ""}</span>
                <input
                  className="campo"
                  type="password"
                  autoComplete="off"
                  placeholder={segredoEditando ? "Deixe em branco para manter" : "Valor do segredo"}
                  value={rascunhoSegredo.valor}
                  onChange={(e) => atualizarRascunhoSegredo({ valor: e.target.value })}
                />
              </label>

              <label className="grupo-campo">
                <span className="rotulo">Descrição</span>
                <input
                  className="campo"
                  type="text"
                  placeholder="Finalidade ou detalhes deste segredo"
                  value={rascunhoSegredo.descricao}
                  onChange={(e) => atualizarRascunhoSegredo({ descricao: e.target.value })}
                />
              </label>

              <label className="grupo-campo">
                <span className="rotulo">Hosts permitidos (separados por vírgula)</span>
                <input
                  className="campo"
                  type="text"
                  placeholder="api.exemplo.com, *.atlassian.net"
                  value={rascunhoSegredo.hosts}
                  onChange={(e) => atualizarRascunhoSegredo({ hosts: e.target.value })}
                />
              </label>

              <label className="grupo-campo">
                <span className="rotulo">Aprovação</span>
                <select
                  className="campo"
                  value={rascunhoSegredo.aprovacao}
                  onChange={(e) =>
                    atualizarRascunhoSegredo({ aprovacao: e.target.value as AprovacaoSegredo })
                  }
                >
                  {ACOES_APROVACAO.map((a) => (
                    <option key={a.valor} value={a.valor}>
                      {a.rotulo}
                    </option>
                  ))}
                </select>
              </label>

              <fieldset className="grupo-campo segredos-campo-largura-total env-opcoes">
                <legend className="rotulo">Permissões de envio</legend>
                <p className="legenda env-opcoes-ajuda">
                  Por padrão a credencial só vai no cabeçalho, por HTTPS, para os hosts da lista.
                  Marque apenas o que a API exigir.
                </p>
                <div className="env-opcoes-grade">
                <div className="campo-opcao">
                  <label className="opcao">
                    <input
                      type="checkbox"
                      checked={rascunhoSegredo.qualquer_host}
                      onChange={(e) =>
                        atualizarRascunhoSegredo({ qualquer_host: e.target.checked })
                      }
                    />
                    <span>Permitir qualquer host</span>
                  </label>
                  <span className="legenda">Libera o envio para qualquer domínio HTTPS.</span>
                </div>
                <div className="campo-opcao">
                  <label className="opcao">
                    <input
                      type="checkbox"
                      checked={rascunhoSegredo.acesso_total}
                      onChange={(e) =>
                        atualizarRascunhoSegredo({ acesso_total: e.target.checked })
                      }
                    />
                    <span>Acesso total</span>
                  </label>
                  <span className="legenda">
                    Libera qualquer host e qualquer posição (cabeçalho, URL e corpo). Use apenas quando indispensável.
                  </span>
                </div>
                <div className="campo-opcao">
                  <label className="opcao">
                    <input
                      type="checkbox"
                      checked={rascunhoSegredo.http_localhost}
                      onChange={(e) =>
                        atualizarRascunhoSegredo({ http_localhost: e.target.checked })
                      }
                    />
                    <span>Permitir HTTP em localhost</span>
                  </label>
                  <span className="legenda">Autoriza conexões locais sem TLS (localhost / 127.0.0.1).</span>
                </div>
                <div className="campo-opcao">
                  <label className="opcao">
                    <input
                      type="checkbox"
                      checked={rascunhoSegredo.posicao_url}
                      onChange={(e) =>
                        atualizarRascunhoSegredo({ posicao_url: e.target.checked })
                      }
                    />
                    <span>Permitir na URL</span>
                  </label>
                  <span className="legenda">Autoriza incluir o segredo na query string ou no caminho da URL.</span>
                </div>
                <div className="campo-opcao">
                  <label className="opcao">
                    <input
                      type="checkbox"
                      checked={rascunhoSegredo.posicao_corpo}
                      onChange={(e) =>
                        atualizarRascunhoSegredo({ posicao_corpo: e.target.checked })
                      }
                    />
                    <span>Permitir no corpo</span>
                  </label>
                  <span className="legenda">Autoriza incluir o segredo no payload da requisição.</span>
                </div>
                </div>
                {rascunhoSegredo.acesso_total && (
                  <p className="aviso" role="status">
                    Atenção: &quot;Acesso total&quot; desativa as restrições de host e posição para este segredo.
                  </p>
                )}
                {rascunhoSegredo.qualquer_host && hostsDigitadosSegredo.length > 0 && (
                  <p className="aviso" role="status">
                    &quot;Permitir qualquer host&quot; está marcado: a lista de hosts específicos acima será ignorada.
                  </p>
                )}
              </fieldset>

              <Erro texto={erroSegredo} />
              <div className="linha-botoes">
                <button className="botao botao-primario" type="submit" disabled={salvandoSegredo}>
                  {salvandoSegredo ? "Salvando..." : "Salvar credencial"}
                </button>
                <button className="botao" type="button" onClick={fecharFormSegredo}>
                  Cancelar
                </button>
              </div>
            </form>
          </div>
        )}

        {carregando && segredos.length === 0 && <EsqueletoLinhas />}

        {segredos.length === 0 && !carregando && !mostrandoFormSegredo && (
          <div className="env-vazio">
            <KeyRound className="icone-lg" strokeWidth={1.75} aria-hidden />
            <strong>Nenhuma credencial no cofre</strong>
            <p className="legenda">
              Cadastre o token da sua API e copie o placeholder para usar nas tools e no
              http_request.
            </p>
          </div>
        )}

        {segredos.length > 0 && (
          <>
            <div className="filtros">
              <label className="grupo-campo">
                <span className="rotulo">Buscar credencial</span>
                <input
                  className="campo"
                  type="search"
                  placeholder="Filtrar por nome, descrição ou host"
                  value={buscaSegredo}
                  onChange={(e) => setBuscaSegredo(e.target.value)}
                  autoComplete="off"
                />
              </label>
              <label className="grupo-campo">
                <span className="rotulo">Tipo</span>
                <select
                  className="campo"
                  value={filtroTipoSegredo}
                  onChange={(e) => setFiltroTipoSegredo(e.target.value as "" | TipoSegredo)}
                >
                  <option value="">Todos</option>
                  {TIPOS_SEGREDO.map((t) => (
                    <option key={t} value={t}>
                      {t}
                    </option>
                  ))}
                </select>
              </label>
            </div>

            {segredosFiltrados.length === 0 && (
              <p className="legenda">Nenhuma credencial corresponde ao filtro.</p>
            )}

            {segredosFiltrados.length > 0 && (
              <div className="tabela-rolagem">
                <table className="tabela tabela-quebra env-tabela">
                  <caption className="so-leitor">Credenciais cadastradas</caption>
                  <thead>
                    <tr>
                      <th scope="col">Nome</th>
                      <th scope="col">Tipo</th>
                      <th scope="col">Hosts permitidos</th>
                      <th scope="col">Aprovação</th>
                      <th scope="col">Último uso</th>
                      <th scope="col">Ações</th>
                    </tr>
                  </thead>
                  <tbody>
                    {segredosFiltrados.map((s) => (
                      <tr key={s.nome}>
                        <td>
                          <div className="mono">{s.nome}</div>
                          {s.descricao && <div className="legenda">{s.descricao}</div>}
                        </td>
                        <td>
                          <span className="tag">{s.tipo}</span>
                        </td>
                        <td>
                          {s.qualquer_host
                            ? "Qualquer host"
                            : s.hosts_permitidos.length > 0
                              ? s.hosts_permitidos.join(", ")
                              : "Nenhum"}
                        </td>
                        <td className="env-celula-curta">
                          {s.aprovacao === "never" ? "Nunca" : s.aprovacao === "writes" ? "Em gravações" : "Sempre"}
                        </td>
                        <td className="env-celula-data">
                          {s.usado_em ? formatarMomento(s.usado_em) : "Nunca usado"}
                        </td>
                        <td>
                          <div className="env-acoes-linha">
                            <button
                              className="botao env-botao-icone"
                              type="button"
                              title={`Copiar ${placeholderDoSegredo(s)}`}
                              aria-label={`Copiar placeholder de ${s.nome}`}
                              onClick={() => void copiarPlaceholder(placeholderDoSegredo(s))}
                            >
                              <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                            </button>
                            <button
                              className="botao env-botao-icone"
                              type="button"
                              title="Editar"
                              aria-label={`Editar a credencial ${s.nome}`}
                              onClick={() => abrirEdicaoSegredo(s)}
                            >
                              <Pencil className="icone-sm" strokeWidth={1.75} aria-hidden />
                            </button>
                            <button
                              className="botao env-botao-icone env-botao-perigo"
                              type="button"
                              title="Remover"
                              aria-label={`Remover a credencial ${s.nome}`}
                              onClick={() => void excluirSegredo(s.nome)}
                            >
                              <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                            </button>
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </>
        )}
      </section>
      )}

      {secao === "seg-agrupamentos" && <SecaoAgrupamentos aoMudar={carregar} />}
      {secao === "seg-gerar-documento" && <SecaoGerarDocumento />}
      {secao === "seg-instancias" && <CatalogoApi tipo="instancias" />}
      {secao === "seg-tools" && <CatalogoApi tipo="tools" />}
      {secao === "seg-requests" && <CatalogoApi tipo="requests" />}

      {/* 4. Values */}
      {secao === "seg-valores" && (
      <section className="secao" id="seg-valores">
        <div className="env-secao-topo">
          <div className="env-secao-titulo">
            <h2>Values</h2>
            <p className="legenda">
              Dados de configuração reutilizáveis (URLs, e-mails, IDs, JSON) que agentes e notas
              usam pelo placeholder <code className="env-referencia">{"{{value:NOME}}"}</code>, sem
              ver nem repetir o conteúdo.
            </p>
          </div>
          {!mostrandoFormValor && (
            <button
              ref={botaoNovoValor}
              className="botao botao-primario env-secao-acao"
              type="button"
              onClick={() => {
                setSucesso(null);
                setMostrandoFormValor(true);
              }}
            >
              <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
              Novo value
            </button>
          )}
        </div>
        <Sucesso texto={sucesso} />

        {mostrandoFormValor && (
          <div
            ref={cartaoValor}
            className="cartao cartao-agente formulario-destaque"
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.stopPropagation();
                fecharFormValor();
              }
            }}
          >
            <div className="env-form-cabecalho">
              <h3>{valorEditando ? `Editar value ${valorEditando}` : "Novo value"}</h3>
              <p className="legenda">
                Depois de salvar, use <code className="env-referencia">{`{{value:${valNome.trim() || "NOME"}}}`}</code>{" "}
                nas requisições. Enviar para um host fora da lista pede sua aprovação antes.
              </p>
            </div>
            <form className="formulario env-form" onSubmit={(e) => void salvarValor(e)}>
              <label className="grupo-campo">
                <span className="rotulo">Nome</span>
                <input
                  className="campo"
                  type="text"
                  placeholder="EX: URL_BASE"
                  disabled={valorEditando !== null}
                  value={valNome}
                  onChange={(e) => setValNome(e.target.value)}
                />
              </label>

              <label className="grupo-campo">
                <span className="rotulo">Tipo</span>
                <select
                  className="campo"
                  value={valTipo}
                  onChange={(e) => setValTipo(e.target.value as TipoValor)}
                >
                  {TIPOS_VALOR.map((t) => (
                    <option key={t} value={t}>
                      {t}
                    </option>
                  ))}
                </select>
              </label>

              <label className="grupo-campo">
                <span className="rotulo">Valor {valorEditando ? "(em branco = mantém)" : ""}</span>
                <input
                  className="campo"
                  type={valTipo === "senha" ? "password" : "text"}
                  autoComplete="off"
                  placeholder={valorEditando ? "Deixe em branco para manter" : "Conteúdo do valor"}
                  value={valValor}
                  onChange={(e) => setValValor(e.target.value)}
                />
              </label>

              <label className="grupo-campo">
                <span className="rotulo">Descrição</span>
                <input
                  className="campo"
                  type="text"
                  placeholder="Finalidade ou detalhes deste valor"
                  value={valDescricao}
                  onChange={(e) => setValDescricao(e.target.value)}
                />
              </label>

              <label className="grupo-campo segredos-campo-largura-total">
                <span className="rotulo">Hosts permitidos (separados por vírgula)</span>
                <input
                  className="campo"
                  type="text"
                  placeholder="api.exemplo.com, *.servidor.net"
                  value={valHosts}
                  onChange={(e) => setValHosts(e.target.value)}
                />
              </label>

              <Erro texto={erroValor} />
              <div className="linha-botoes">
                <button className="botao botao-primario" type="submit" disabled={salvandoValor}>
                  {salvandoValor ? "Salvando..." : "Salvar value"}
                </button>
                <button className="botao" type="button" onClick={fecharFormValor}>
                  Cancelar
                </button>
              </div>
            </form>
          </div>
        )}

        {carregando && valores.length === 0 && <EsqueletoLinhas />}

        {!carregando && <IntroValues recolhida={valores.length > 0} />}

        {valores.length === 0 && !carregando && !mostrandoFormValor && (
          <div className="env-vazio">
            <SlidersHorizontal className="icone-lg" strokeWidth={1.75} aria-hidden />
            <strong>Nenhum value no cofre ainda</strong>
            <p className="legenda">
              Comece pela URL base da API que você mais usa, por exemplo{" "}
              <code className="env-referencia">JIRA_URL</code>.
            </p>
            <button
              type="button"
              className="botao"
              onClick={() => {
                setSucesso(null);
                setMostrandoFormValor(true);
              }}
            >
              <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
              Criar o primeiro value
            </button>
          </div>
        )}

        {valores.length > 0 && (
          <>
            <div className="filtros">
              <label className="grupo-campo">
                <span className="rotulo">Buscar value</span>
                <input
                  className="campo"
                  type="search"
                  placeholder="Filtrar por nome, descrição ou host"
                  value={buscaValor}
                  onChange={(e) => setBuscaValor(e.target.value)}
                  autoComplete="off"
                />
              </label>
              <label className="grupo-campo">
                <span className="rotulo">Tipo</span>
                <select
                  className="campo"
                  value={filtroTipoValor}
                  onChange={(e) => setFiltroTipoValor(e.target.value as "" | TipoValor)}
                >
                  <option value="">Todos</option>
                  {TIPOS_VALOR.map((t) => (
                    <option key={t} value={t}>
                      {t}
                    </option>
                  ))}
                </select>
              </label>
            </div>

            {valoresFiltrados.length === 0 && (
              <p className="legenda">Nenhum value corresponde ao filtro.</p>
            )}

            {valoresFiltrados.length > 0 && (
              <div className="tabela-rolagem">
                <table className="tabela tabela-quebra env-tabela">
                  <caption className="so-leitor">Values cadastrados</caption>
                  <thead>
                    <tr>
                      <th scope="col">Nome</th>
                      <th scope="col">Tipo</th>
                      <th scope="col">Hosts permitidos</th>
                      <th scope="col">Último uso</th>
                      <th scope="col">Ações</th>
                    </tr>
                  </thead>
                  <tbody>
                    {valoresFiltrados.map((v) => (
                      <tr key={v.nome}>
                        <td>
                          <div className="mono">{v.nome}</div>
                          {v.descricao && <div className="legenda">{v.descricao}</div>}
                        </td>
                        <td>
                          <span className="tag">{v.tipo}</span>
                        </td>
                        <td>
                          {v.hosts_permitidos.length > 0
                            ? v.hosts_permitidos.join(", ")
                            : "Nenhum (pede aprovação)"}
                        </td>
                        <td className="env-celula-data">
                          {v.usado_em ? formatarMomento(v.usado_em) : "Nunca usado"}
                        </td>
                        <td>
                          <div className="env-acoes-linha">
                            <button
                              className="botao env-botao-icone"
                              type="button"
                              title={`Copiar {{value:${v.nome}}}`}
                              aria-label={`Copiar placeholder de ${v.nome}`}
                              onClick={() => void copiarPlaceholder(`{{value:${v.nome}}}`)}
                            >
                              <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                            </button>
                            <button
                              className="botao env-botao-icone"
                              type="button"
                              title="Editar"
                              aria-label={`Editar o value ${v.nome}`}
                              onClick={() => abrirEdicaoValor(v)}
                            >
                              <Pencil className="icone-sm" strokeWidth={1.75} aria-hidden />
                            </button>
                            <button
                              className="botao env-botao-icone env-botao-perigo"
                              type="button"
                              title="Remover"
                              aria-label={`Remover o value ${v.nome}`}
                              onClick={() => void excluirValor(v.nome)}
                            >
                              <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                            </button>
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </>
        )}
      </section>
      )}

      {/* Modal de Código de Recuperação Pendente */}
      {codigoModal && (
        <ModalCodigoRecuperacao
          codigo={codigoModal}
          idTitulo="titulo-codigo-recuperacao"
          aoFechar={fecharCodigo}
        />
      )}
      </div>
    </div>
  );
}
