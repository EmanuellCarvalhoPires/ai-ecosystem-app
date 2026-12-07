import { useCallback, useEffect, useId, useState } from "react";
import { CircleCheck, CircleX, Pause, Play, Power, PowerOff, Trash2 } from "lucide-react";
import "../../estilos/busca.css";
import { mensagemDeErro } from "../../api";
import { CampoOpcao, ListaEditavel } from "../../componentes/Campo";
import { useEventoTauri } from "../../estado/armazem";
import { confirmar } from "../comum/Modal";
import { avisar } from "../comum/avisos";
import {
  buscaChaveClaudeAdicionar,
  buscaChaveClaudeAtivar,
  buscaChaveClaudeRemover,
  buscaConfigDefinir,
  buscaEstado,
  buscaIndicePcIniciar,
  buscaIndicePcLimpar,
  buscaIndicePcPausar,
  buscaIndicePcRetomar,
  buscaMotorIniciar,
  buscaMotorParar,
  EVENTO_INDICE_PC,
  type AlteracaoConfigBusca,
  type Cli,
  type Escopo,
  type EstadoBusca,
  type EstadoIndicePc,
  type Motor,
} from "./apiBusca";
import { CardRaciocinio, ID_CARD_MOTOR_LOCAL } from "./CardRaciocinio";
import { ESCOPOS, MOTORES, TAMANHO_MAX_INDICE_MB, tamanhoIndiceValido, textoMotor, validarApelidoChave, validarToken } from "./estadoBusca";
import { InstalacaoBusca } from "./InstalacaoBusca";

function SituacaoCli({ nome, cli }: { nome: string; cli: Cli }) {
  return (
    <li className="busca-cli">
      {cli.instalado ? (
        <CircleCheck className="icone-sm busca-cli-ok" aria-hidden />
      ) : (
        <CircleX className="icone-sm busca-cli-falta" aria-hidden />
      )}
      <span className="busca-cli-nome">{nome}</span>
      <span className="legenda">
        {cli.instalado ? `Instalada${cli.versao ? `, versão ${cli.versao}` : ""}` : "Não instalada neste computador"}
      </span>
    </li>
  );
}

/** Formulário para guardar um token do `claude setup-token` cifrado no Environment Keys. */
function NovaChaveClaude({
  estado,
  aoAtualizar,
}: {
  estado: EstadoBusca;
  aoAtualizar: (e: EstadoBusca) => void;
}) {
  const id = useId();
  const [apelido, setApelido] = useState("");
  const [token, setToken] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);
  const travado = !estado.segredos_destravados;

  async function salvar() {
    const problema =
      validarApelidoChave(
        apelido,
        estado.chaves_claude.map((c) => c.apelido),
      ) ?? validarToken(token);
    if (problema !== null) {
      setErro(problema);
      return;
    }
    setSalvando(true);
    try {
      const novo = await buscaChaveClaudeAdicionar(apelido.trim(), token.trim());
      // O token sai do estado da tela assim que vai para o cofre.
      setToken("");
      setApelido("");
      setErro(null);
      aoAtualizar(novo);
      avisar("Chave guardada no cofre de segredos.", { tipo: "sucesso" });
    } catch (e: unknown) {
      setToken("");
      setErro(mensagemDeErro(e));
    } finally {
      setSalvando(false);
    }
  }

  return (
    <div className="busca-nova-chave">
      <h4 className="busca-subtitulo">Adicionar chave</h4>
      {travado && (
        <p className="aviso" role="note">
          Destrave os segredos (barra de status, embaixo) para guardar uma chave. Ela fica cifrada no Environment Keys.
        </p>
      )}
      <div className={erro ? "grupo-campo campo-com-erro" : "grupo-campo"}>
        <label className="rotulo" htmlFor={`${id}-apelido`}>
          Apelido
        </label>
        <input
          id={`${id}-apelido`}
          className="campo"
          maxLength={40}
          placeholder="Ex.: Conta pessoal"
          value={apelido}
          disabled={travado || salvando}
          onChange={(e) => {
            setApelido(e.target.value);
            setErro(null);
          }}
        />
      </div>
      <div className={erro ? "grupo-campo campo-com-erro" : "grupo-campo"}>
        <label className="rotulo" htmlFor={`${id}-token`}>
          Token
        </label>
        <p className="legenda" id={`${id}-token-ajuda`}>
          No terminal, rode <span className="mono">claude setup-token</span>, entre na conta e cole aqui a linha do token. O app
          não mostra o token de novo.
        </p>
        <input
          id={`${id}-token`}
          className="campo mono"
          type="password"
          autoComplete="off"
          spellCheck={false}
          value={token}
          disabled={travado || salvando}
          aria-describedby={erro ? `${id}-token-ajuda ${id}-erro` : `${id}-token-ajuda`}
          aria-invalid={erro ? true : undefined}
          onChange={(e) => {
            setToken(e.target.value);
            setErro(null);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") void salvar();
          }}
        />
        {erro && (
          <p className="erro-campo" id={`${id}-erro`}>
            {erro}
          </p>
        )}
      </div>
      <div className="linha-botoes">
        <button type="button" className="botao botao-primario" disabled={travado || salvando} onClick={() => void salvar()}>
          {salvando ? "Guardando..." : "Guardar chave"}
        </button>
      </div>
    </div>
  );
}

/** Seção "Busca com IA" das Configurações (AIE-61). */
export function SecaoConfigBusca() {
  const id = useId();
  const [estado, setEstado] = useState<EstadoBusca | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const [exclusoes, setExclusoes] = useState<string[]>([]);
  const [tamanhoMax, setTamanhoMax] = useState("");
  const [segredoInternet, setSegredoInternet] = useState("");

  const aplicar = useCallback((e: EstadoBusca) => {
    setEstado(e);
    setExclusoes(e.config.indice_computador.exclusoes);
    setTamanhoMax(String(e.config.indice_computador.tamanho_max_mb));
    setSegredoInternet(e.config.internet.segredo_chave ?? "");
  }, []);

  useEffect(() => {
    let ativo = true;
    buscaEstado()
      .then((e) => {
        if (ativo) aplicar(e);
      })
      .catch((e: unknown) => {
        if (ativo) setErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, [aplicar]);

  useEventoTauri<EstadoIndicePc>(EVENTO_INDICE_PC, (indice) => {
    setEstado((e) => (e === null ? e : { ...e, indice_pc: indice }));
  });

  /** Roda uma ação que devolve o estado novo, com aviso de sucesso ou erro. */
  async function executar(acao: () => Promise<EstadoBusca>, sucesso: string, falha: string, manterFormulario = false) {
    setOcupado(true);
    try {
      const novo = await acao();
      if (manterFormulario) setEstado(novo);
      else aplicar(novo);
      avisar(sucesso, { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`${falha}: ${mensagemDeErro(e)}`, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  function definir(alteracao: AlteracaoConfigBusca, sucesso: string) {
    void executar(() => buscaConfigDefinir(alteracao), sucesso, "Não foi possível salvar");
  }

  async function apagarIndice() {
    const ok = await confirmar({
      titulo: "Apagar o índice do computador?",
      texto: "O app desliga o índice e apaga o que já leu dos seus discos. Seus arquivos não são tocados.",
      rotuloConfirmar: "Apagar índice",
      perigo: true,
    });
    if (ok) void executar(buscaIndicePcLimpar, "Índice do computador apagado.", "Não foi possível apagar o índice");
  }

  async function removerChave(nome: string, apelido: string) {
    const ok = await confirmar({
      titulo: `Remover a chave ${apelido}?`,
      texto: "O token sai do cofre de segredos. Para usar essa conta de novo, gere outro com claude setup-token.",
      rotuloConfirmar: "Remover chave",
      perigo: true,
    });
    if (ok) void executar(() => buscaChaveClaudeRemover(nome), "Chave removida.", "Não foi possível remover a chave", true);
  }

  if (erro) {
    return (
      <section className="secao-config" id="cfg-busca">
        <p className="erro" role="alert">
          Não foi possível ler a busca com IA: {erro}
        </p>
      </section>
    );
  }
  if (estado === null) {
    return (
      <section className="secao-config" id="cfg-busca">
        <p className="legenda" role="status">
          Carregando...
        </p>
      </section>
    );
  }

  const indice = estado.indice_pc;
  const cfgIndice = estado.config.indice_computador;
  const tamanhoNumero = Number.parseInt(tamanhoMax, 10);
  const tamanhoValido = tamanhoIndiceValido(tamanhoNumero);
  const indiceMudou =
    exclusoes.join("\n") !== cfgIndice.exclusoes.join("\n") || (tamanhoValido && tamanhoNumero !== cfgIndice.tamanho_max_mb);
  const internet = estado.config.internet;

  return (
    <section className="secao-config" id="cfg-busca">
      <div className="cartao cartao-agente">
        <h3>Modelo da IA local</h3>
        <p className="legenda">
          A IA local é um programa de inteligência artificial que roda inteiro neste computador. Ela lê o que a busca achou e
          escreve a resposta, sem mandar a conversa para nenhuma empresa.
        </p>
        <InstalacaoBusca estado={estado} aoAtualizar={aplicar} compacto permitirRemover />
      </div>

      <div className="cartao cartao-agente" id={ID_CARD_MOTOR_LOCAL} tabIndex={-1}>
        <h3>Motor local</h3>
        <dl className="busca-fatos">
          <dt>Situação</dt>
          <dd>{textoMotor(estado.motor)}</dd>
          <dt>Motor</dt>
          <dd>
            {estado.motor.binario_instalado
              ? `llama.cpp ${estado.motor.versao_binario}, ${estado.motor.variante === "vulkan" ? "usando a placa de vídeo" : "usando o processador"}`
              : "Ainda não instalado; vem junto com o primeiro modelo"}
          </dd>
          {estado.motor.rodando && estado.motor.porta !== null && (
            <>
              <dt>Endereço</dt>
              <dd className="mono">127.0.0.1:{estado.motor.porta}</dd>
            </>
          )}
          {estado.motor.erro && (
            <>
              <dt>Erro</dt>
              <dd className="erro">{estado.motor.erro}</dd>
            </>
          )}
        </dl>
        <div className="linha-botoes">
          {estado.motor.rodando || estado.motor.carregando ? (
            <button
              type="button"
              className="botao"
              disabled={ocupado}
              onClick={() => void executar(buscaMotorParar, "IA local desligada.", "Não foi possível desligar", true)}
            >
              <PowerOff className="icone-sm" aria-hidden />
              Desligar a IA local
            </button>
          ) : (
            <button
              type="button"
              className="botao"
              disabled={ocupado || !estado.catalogo.some((m) => m.ativo && m.instalado)}
              onClick={() => void executar(buscaMotorIniciar, "IA local ligada.", "Não foi possível ligar", true)}
            >
              <Power className="icone-sm" aria-hidden />
              Ligar a IA local
            </button>
          )}
        </div>
        <p className="legenda">Ela liga sozinha na primeira pergunta e usa memória só enquanto está ligada.</p>
      </div>

      <CardRaciocinio estado={estado} aoAtualizar={setEstado} />

      <div className="cartao cartao-agente">
        <h3>Padrões do chat</h3>
        <div className="grupo-campo">
          <label className="rotulo" htmlFor={`${id}-motor`}>
            Quem responde
          </label>
          <select
            id={`${id}-motor`}
            className="campo"
            value={estado.config.motor_padrao}
            disabled={ocupado}
            onChange={(e) => definir({ motor_padrao: e.target.value as Motor }, "Padrão salvo.")}
          >
            {MOTORES.map((m) => (
              <option key={m.id} value={m.id}>
                {m.rotulo}
              </option>
            ))}
          </select>
        </div>
        <div className="grupo-campo">
          <label className="rotulo" htmlFor={`${id}-escopo`}>
            Onde buscar
          </label>
          <select
            id={`${id}-escopo`}
            className="campo"
            value={estado.config.escopo_padrao}
            disabled={ocupado}
            onChange={(e) => definir({ escopo_padrao: e.target.value as Escopo }, "Padrão salvo.")}
          >
            {ESCOPOS.map((e) => (
              <option key={e.id} value={e.id}>
                {e.rotulo}
              </option>
            ))}
          </select>
          <p className="legenda">Dá para trocar a cada pergunta, no próprio chat.</p>
        </div>
      </div>

      <div className="cartao cartao-agente">
        <h3>Claude Code e Antigravity</h3>
        <p className="descricao">
          Uma CLI é um programa sem janela que o app conversa por trás, como se digitasse num terminal por você. Com ela, o
          app pede a resposta para o Claude ou para o Gemini da sua conta, em vez da IA deste computador. A busca nas suas
          pastas continua sendo feita aqui; só a pergunta e os trechos encontrados vão para a empresa da IA escolhida.
        </p>
        <ul className="busca-clis">
          <SituacaoCli nome="Claude Code" cli={estado.claude} />
          <SituacaoCli nome="Antigravity" cli={estado.antigravity} />
        </ul>
        <p className="legenda">O Antigravity usa o login já feito no programa agy; não há chave para guardar.</p>
      </div>

      <div className="cartao cartao-agente">
        <h3>Chaves do Claude Code</h3>
        <p className="legenda">
          Cada chave é uma conta do Claude. A troca é manual: o app usa só a chave marcada, sem trocar sozinho quando uma
          acaba.
        </p>
        <fieldset className="busca-chaves" disabled={ocupado}>
          <legend className="so-leitor">Chave em uso</legend>
          <label className="busca-chave">
            <input
              type="radio"
              name={`${id}-chave`}
              checked={estado.config.chave_claude_ativa === null}
              onChange={() =>
                void executar(() => buscaChaveClaudeAtivar(null), "O Claude Code vai usar o próprio login.", "Não foi possível trocar", true)
              }
            />
            <span className="busca-chave-nome">Login da própria CLI</span>
            <span className="legenda">O que estiver entrado no Claude Code deste computador</span>
          </label>
          {estado.chaves_claude.map((c) => (
            <div key={c.nome} className="busca-chave">
              <label className="busca-chave-rotulo">
                <input
                  type="radio"
                  name={`${id}-chave`}
                  checked={c.ativa}
                  onChange={() =>
                    void executar(() => buscaChaveClaudeAtivar(c.nome), `Usando a chave ${c.apelido}.`, "Não foi possível trocar", true)
                  }
                />
                <span className="busca-chave-nome">{c.apelido}</span>
                <span className="legenda mono">{c.nome}</span>
              </label>
              <button
                type="button"
                className="botao botao-icone"
                aria-label={`Remover a chave ${c.apelido}`}
                title="Remover a chave"
                onClick={() => void removerChave(c.nome, c.apelido)}
              >
                <Trash2 className="icone-sm" aria-hidden />
              </button>
            </div>
          ))}
        </fieldset>
        <NovaChaveClaude estado={estado} aoAtualizar={setEstado} />
      </div>

      <div className="cartao cartao-agente">
        <h3>Índice do computador</h3>
        <p className="descricao">
          Para buscar no computador todo, o app monta um índice próprio dos discos deste computador: o nome de todos os
          arquivos e o texto de documentos e código até o tamanho máximo. Fica de fora: Windows, Arquivos de Programas,
          AppData, node_modules, a lixeira e arquivos de senha e chave (.env, .ssh, chaves e o cofre de segredos). Roda em
          segundo plano e pode ser pausado.
        </p>
        <dl className="busca-fatos">
          <dt>Situação</dt>
          <dd role="status">
            {!cfgIndice.ativo
              ? "Desligado"
              : indice.pausado
                ? "Pausado"
                : indice.rodando
                  ? "Indexando..."
                  : indice.ultima_conclusao
                    ? "Em dia"
                    : "Ligado"}
          </dd>
          <dt>Arquivos no índice</dt>
          <dd className="busca-numero">
            {indice.arquivos.toLocaleString("pt-BR")}, {indice.com_texto.toLocaleString("pt-BR")} com texto
          </dd>
          {indice.pasta_atual && (
            <>
              <dt>Lendo agora</dt>
              <dd className="mono">{indice.pasta_atual}</dd>
            </>
          )}
          {indice.ultima_conclusao && (
            <>
              <dt>Última volta completa</dt>
              <dd>{new Date(indice.ultima_conclusao).toLocaleString("pt-BR")}</dd>
            </>
          )}
          {indice.erro && (
            <>
              <dt>Erro</dt>
              <dd className="erro">{indice.erro}</dd>
            </>
          )}
        </dl>
        <div className="linha-botoes">
          {!cfgIndice.ativo ? (
            <button
              type="button"
              className="botao botao-primario"
              disabled={ocupado}
              onClick={() => void executar(buscaIndicePcIniciar, "Índice do computador ativado.", "Não foi possível ativar")}
            >
              <Play className="icone-sm" aria-hidden />
              Ativar o índice
            </button>
          ) : indice.pausado ? (
            <button
              type="button"
              className="botao"
              disabled={ocupado}
              onClick={() => void executar(buscaIndicePcRetomar, "Índice retomado.", "Não foi possível retomar", true)}
            >
              <Play className="icone-sm" aria-hidden />
              Retomar
            </button>
          ) : (
            <button
              type="button"
              className="botao"
              disabled={ocupado || !indice.rodando}
              onClick={() => void executar(buscaIndicePcPausar, "Índice pausado.", "Não foi possível pausar", true)}
            >
              <Pause className="icone-sm" aria-hidden />
              Pausar
            </button>
          )}
          {(cfgIndice.ativo || indice.arquivos > 0) && (
            <button type="button" className="botao" disabled={ocupado} onClick={() => void apagarIndice()}>
              <Trash2 className="icone-sm" aria-hidden />
              Apagar índice
            </button>
          )}
        </div>
        <ListaEditavel
          rotulo="Pastas e padrões que ficam de fora"
          ajuda="Além das exclusões fixas. Use o caminho da pasta (ex.: D:\Backups) ou um nome (ex.: .cache)."
          itens={exclusoes}
          aoMudar={setExclusoes}
          vazio="Nenhuma exclusão extra."
          placeholder="D:\Backups"
          rotuloAdicionar="Adicionar exclusão"
          monoespaco
          desabilitado={ocupado}
        />
        <div className={tamanhoValido ? "grupo-campo" : "grupo-campo campo-com-erro"}>
          <label className="rotulo" htmlFor={`${id}-tamanho`}>
            Tamanho máximo para ler o texto (MB)
          </label>
          <input
            id={`${id}-tamanho`}
            className="campo campo-curto"
            type="number"
            min={1}
            max={TAMANHO_MAX_INDICE_MB}
            inputMode="numeric"
            value={tamanhoMax}
            disabled={ocupado}
            aria-invalid={tamanhoValido ? undefined : true}
            onChange={(e) => setTamanhoMax(e.target.value)}
          />
          {!tamanhoValido && <p className="erro-campo">Use um número de 1 a {TAMANHO_MAX_INDICE_MB}.</p>}
          <p className="legenda">Arquivos maiores entram só pelo nome.</p>
        </div>
        <div className="linha-botoes">
          <button
            type="button"
            className="botao"
            disabled={ocupado || !indiceMudou || !tamanhoValido}
            onClick={() =>
              definir(
                { indice_computador: { exclusoes, tamanho_max_mb: tamanhoNumero } },
                "Exclusões salvas. Valem na próxima volta do índice.",
              )
            }
          >
            Salvar exclusões e tamanho
          </button>
        </div>
      </div>

      <div className="cartao cartao-agente">
        <h3>Internet</h3>
        <CampoOpcao
          id={`${id}-internet`}
          rotulo="Buscar também na internet"
          ajuda="Só no escopo Computador + Atlassian + internet. A pergunta reescrita vai para o serviço de busca; o chat mostra o que foi enviado."
          marcado={internet.ligada}
          desabilitado={ocupado}
          aoMudar={(ligada) => definir({ internet: { ligada } }, ligada ? "Busca na internet ligada." : "Busca na internet desligada.")}
        />
        <div className="grupo-campo">
          <label className="rotulo" htmlFor={`${id}-servico`}>
            Serviço de busca
          </label>
          <select
            id={`${id}-servico`}
            className="campo"
            value={internet.servico}
            disabled={ocupado}
            onChange={(e) =>
              definir({ internet: { servico: e.target.value as "duckduckgo" | "brave" } }, "Serviço de busca salvo.")
            }
          >
            <option value="duckduckgo">DuckDuckGo (grátis, sem cadastro)</option>
            <option value="brave">Brave Search (precisa de chave)</option>
          </select>
        </div>
        <div className="grupo-campo">
          <label className="rotulo" htmlFor={`${id}-segredo`}>
            Nome do segredo com a chave (opcional)
          </label>
          <p className="legenda" id={`${id}-segredo-ajuda`}>
            Guarde a chave do serviço no Environment Keys e escreva aqui só o nome do segredo. O valor nunca aparece no app.
          </p>
          <div className="filtros">
            <input
              id={`${id}-segredo`}
              className="campo mono"
              placeholder="BRAVE_SEARCH_KEY"
              aria-describedby={`${id}-segredo-ajuda`}
              value={segredoInternet}
              disabled={ocupado}
              onChange={(e) => setSegredoInternet(e.target.value)}
            />
            <button
              type="button"
              className="botao"
              disabled={ocupado || segredoInternet.trim() === (internet.segredo_chave ?? "")}
              onClick={() =>
                definir(
                  { internet: { segredo_chave: segredoInternet.trim() === "" ? null : segredoInternet.trim() } },
                  "Nome do segredo salvo.",
                )
              }
            >
              Salvar
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
