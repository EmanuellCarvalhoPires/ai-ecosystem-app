import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { ArrowDown, CircleAlert, Globe, HardDrive, LoaderCircle, Maximize2, MessageSquare, MessageSquarePlus, Minimize2, Power, TriangleAlert, X } from "lucide-react";
import "../../estilos/busca.css";
import { mensagemDeErro } from "../../api";
import { SELETOR_FOCAVEL, atalhoGlobalBloqueado, destinoDoTab } from "../../componentes/modalFoco";
import { ouvirAcoesInterface } from "../../interfaceIa/apiInterface";
import { abrirLinkExternoComAviso } from "../../links/apiLinksExternos";
import { avisar } from "../comum/avisos";
import {
  buscaAbrirArquivo,
  buscaCancelarPergunta,
  buscaConfigDefinir,
  buscaEstado,
  buscaIndicePcIniciar,
  buscaMotorIniciar,
  buscaPerguntar,
  ouvirEtapas,
  ouvirIndicePc,
  ouvirPassos,
  type Escopo,
  type EstadoBusca,
  type Fonte,
  type MensagemHistorico,
  type Motor,
} from "./apiBusca";
import { AprovacaoTool } from "./AprovacaoTool";
import { DesbloqueioCofre } from "./DesbloqueioCofre";
import { Compositor } from "./Compositor";
import { assinarConversa, lerConversa, mudarConversa, mudarTurno, novaConversa } from "./conversaBusca";
import {
  avisosDoEscopo,
  cortarHistorico,
  disponibilidadeMotor,
  estadoDoMotor,
  modeloPronto,
  novoIdConversa,
  pertoDoFim,
  sugestoesDoEscopo,
} from "./estadoBusca";
import { IconeBuscaIa } from "./IconeBuscaIa";
import { InstalacaoBusca } from "./InstalacaoBusca";
import { faseDaBusca, MensagensBusca, type Turno } from "./MensagensBusca";
import { aplicarPasso, encerrarPassos } from "./passosBusca";

/** Mensagens anteriores da conversa, no formato que vai para o backend. */
function historicoDe(turnos: readonly Turno[]): MensagemHistorico[] {
  const mensagens: MensagemHistorico[] = [];
  for (const t of turnos) {
    if (t.resposta === null) continue;
    mensagens.push({ papel: "usuario", texto: t.pergunta }, { papel: "assistente", texto: t.resposta.texto });
  }
  return cortarHistorico(mensagens);
}

function movimentoReduzido(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * Chat da busca com IA (AIE-61): janela central sobre o app, no mesmo padrão do ticket do Kanban.
 * A IA local (ou a CLI escolhida) procura nas fontes do escopo e responde citando cada uma, com as
 * tools que usou num dropdown; as ações que ela propõe só rodam com a aprovação de cada uma.
 */
export function ChatBusca({ aoFechar, aoAbrirNota }: { aoFechar: () => void; aoAbrirNota: (caminho: string) => void }) {
  const idTitulo = useId();
  const conversa = useSyncExternalStore(assinarConversa, lerConversa);
  const [estado, setEstado] = useState<EstadoBusca | null>(null);
  const [erroEstado, setErroEstado] = useState<string | null>(null);
  const [ligandoMotor, setLigandoMotor] = useState(false);
  const [noFim, setNoFim] = useState(true);
  // AIE-72: quando a IA mostra algo no app, o chat recua para o canto e deixa o app à vista.
  const [recuado, setRecuado] = useState(false);
  const recuadoRef = useRef(false);
  recuadoRef.current = recuado;
  const dialogoRef = useRef<HTMLDivElement>(null);
  const campoRef = useRef<HTMLTextAreaElement>(null);
  const corpoRef = useRef<HTMLDivElement>(null);
  const fundoPressionado = useRef(false);
  /** A conversa acompanha as mensagens novas enquanto a pessoa não rola para cima. */
  const acompanhando = useRef(true);
  const aoFecharRef = useRef(aoFechar);
  useEffect(() => {
    aoFecharRef.current = aoFechar;
  }, [aoFechar]);

  const motor: Motor = conversa.motor ?? estado?.config.motor_padrao ?? "local";
  const escopo: Escopo = conversa.escopo ?? estado?.config.escopo_padrao ?? "app";
  const enviando = conversa.turnos.some((t) => t.carregando);

  const carregarEstado = useCallback(() => {
    buscaEstado()
      .then((e) => {
        setEstado(e);
        setErroEstado(null);
      })
      .catch((e: unknown) => setErroEstado(mensagemDeErro(e)));
  }, []);

  useEffect(() => {
    carregarEstado();
  }, [carregarEstado]);

  // Etapas da busca em andamento ("Consultando o cofre", "Escrevendo a resposta"...).
  useEffect(() => {
    let ativo = true;
    let soltar: (() => void) | null = null;
    void ouvirEtapas((etapa) => {
      const c = lerConversa();
      if (etapa.id_conversa !== c.id) return;
      const carregando = c.turnos.find((t) => t.carregando);
      if (carregando) mudarTurno(carregando.id, (t) => ({ ...t, etapas: [...t.etapas, etapa.texto] }));
    }).then((f) => {
      if (ativo) soltar = f;
      else f();
    });
    return () => {
      ativo = false;
      soltar?.();
    };
  }, []);

  // Passos do agente (tools chamadas): chegam quando começam e quando terminam.
  useEffect(() => {
    let ativo = true;
    let soltar: (() => void) | null = null;
    void ouvirPassos(({ id_conversa, passo }) => {
      const c = lerConversa();
      if (id_conversa !== c.id) return;
      const carregando = c.turnos.find((t) => t.carregando);
      if (carregando) mudarTurno(carregando.id, (t) => ({ ...t, passos: aplicarPasso(t.passos, passo) }));
    }).then((f) => {
      if (ativo) soltar = f;
      else f();
    });
    return () => {
      ativo = false;
      soltar?.();
    };
  }, []);

  useEffect(() => {
    let ativo = true;
    let soltar: (() => void) | null = null;
    void ouvirIndicePc((indice) => {
      if (ativo) setEstado((e) => (e === null ? e : { ...e, indice_pc: indice }));
    }).then((f) => {
      if (ativo) soltar = f;
      else f();
    });
    return () => {
      ativo = false;
      soltar?.();
    };
  }, []);

  // AIE-72: a IA mostrou algo na tela (árvore, arquivo, Kanban, tela, busca): recua para o canto.
  useEffect(() => {
    let ativo = true;
    let soltar: (() => void) | null = null;
    void ouvirAcoesInterface(() => {
      if (ativo) setRecuado(true);
    }).then((f) => {
      if (ativo) soltar = f;
      else f();
    });
    return () => {
      ativo = false;
      soltar?.();
    };
  }, []);

  // Foco: entra no campo e volta para quem abriu o chat ao fechar.
  useEffect(() => {
    const anterior = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    (campoRef.current ?? dialogoRef.current)?.focus({ preventScroll: true });
    return () => anterior?.focus({ preventScroll: true });
  }, []);

  // O campo nasce desabilitado até o estado chegar: quando chega, o foco vai para ele.
  const pronto = estado !== null;
  useEffect(() => {
    if (!pronto) return;
    const ativo = document.activeElement;
    if (ativo === document.body || ativo === dialogoRef.current) campoRef.current?.focus({ preventScroll: true });
  }, [pronto]);

  function rolarParaFim(suave: boolean) {
    const corpo = corpoRef.current;
    if (corpo) corpo.scrollTo({ top: corpo.scrollHeight, behavior: suave && !movimentoReduzido() ? "smooth" : "auto" });
  }

  // A conversa rola para a última mensagem quando muda, a menos que a pessoa tenha subido.
  useLayoutEffect(() => {
    if (acompanhando.current) rolarParaFim(false);
  }, [conversa.turnos]);

  function aoRolar() {
    const corpo = corpoRef.current;
    if (corpo === null) return;
    const perto = pertoDoFim(corpo.scrollHeight, corpo.scrollTop, corpo.clientHeight);
    acompanhando.current = perto;
    setNoFim(perto);
  }

  function irParaOFim() {
    acompanhando.current = true;
    setNoFim(true);
    rolarParaFim(true);
    campoRef.current?.focus({ preventScroll: true });
  }

  // Tab preso no diálogo, atalhos da casca bloqueados por trás e Esc para fechar.
  useEffect(() => {
    function aoTeclarCaptura(e: globalThis.KeyboardEvent) {
      // Recuado, o chat deixa de ser modal: o teclado volta a servir ao app que está à vista.
      if (recuadoRef.current) return;
      if (atalhoGlobalBloqueado(e, false)) {
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      if (e.key !== "Tab" || e.ctrlKey || e.altKey || e.metaKey || !dialogoRef.current) return;
      if (document.querySelector(".fundo-modal, .menu-suspenso")) return;
      const focaveis = Array.from(dialogoRef.current.querySelectorAll<HTMLElement>(SELETOR_FOCAVEL)).filter(
        // Fora da ordem de foco: escondidos, dentro de um dropdown fechado (visibility) ou com tabindex -1.
        (el) => !el.hasAttribute("hidden") && el.tabIndex >= 0 && el.checkVisibility({ visibilityProperty: true }),
      );
      const atual = focaveis.indexOf(document.activeElement as HTMLElement);
      const destino = destinoDoTab(focaveis.length, atual, e.shiftKey);
      if (destino !== null) {
        e.preventDefault();
        (focaveis[destino] ?? dialogoRef.current).focus();
      }
    }
    function aoTeclarEsc(e: globalThis.KeyboardEvent) {
      if (e.key !== "Escape" || e.defaultPrevented || e.isComposing) return;
      if (document.querySelector(".fundo-modal, .menu-suspenso")) return;
      aoFecharRef.current();
    }
    document.addEventListener("keydown", aoTeclarCaptura, true);
    window.addEventListener("keydown", aoTeclarEsc);
    return () => {
      document.removeEventListener("keydown", aoTeclarCaptura, true);
      window.removeEventListener("keydown", aoTeclarEsc);
    };
  }, []);

  function mudarMotor(m: Motor) {
    mudarConversa((c) => ({ ...c, motor: m }));
  }

  function mudarEscopo(e: Escopo) {
    mudarConversa((c) => ({ ...c, escopo: e }));
  }

  function mudarRascunho(texto: string) {
    mudarConversa((c) => ({ ...c, rascunho: texto }));
  }

  async function ligarMotor(): Promise<boolean> {
    setLigandoMotor(true);
    try {
      setEstado(await buscaMotorIniciar());
      return true;
    } catch (e: unknown) {
      avisar(`Não foi possível ligar a IA local: ${mensagemDeErro(e)}`, { tipo: "erro" });
      return false;
    } finally {
      setLigandoMotor(false);
    }
  }

  async function perguntar(pergunta: string) {
    const texto = pergunta.trim();
    if (texto === "" || enviando || estado === null) return;
    const c = lerConversa();
    const turno: Turno = {
      id: novoIdConversa(),
      pergunta: texto,
      motor,
      momento: new Date(),
      etapas: [],
      passos: [],
      carregando: true,
      resposta: null,
      erro: null,
      parada: false,
    };
    const historico = historicoDe(c.turnos);
    acompanhando.current = true;
    setNoFim(true);
    mudarConversa((atual) => ({ ...atual, turnos: [...atual.turnos, turno], rascunho: "" }));
    try {
      if (motor === "local" && !estado.motor.rodando) {
        mudarTurno(turno.id, (t) => ({ ...t, etapas: [...t.etapas, "Ligando a IA local..."] }));
        const novo = await buscaMotorIniciar();
        setEstado(novo);
      }
      const resposta = await buscaPerguntar({ id_conversa: c.id, pergunta: texto, escopo, motor, historico });
      mudarTurno(turno.id, (t) => ({
        ...t,
        carregando: false,
        resposta,
        momento: new Date(),
        // A lista da resposta é a final; sem ela (busca guiada), ficam os passos que chegaram ao vivo.
        passos: resposta.passos.length > 0 ? resposta.passos : encerrarPassos(t.passos, "Interrompido antes de terminar."),
      }));
    } catch (e: unknown) {
      const mensagem = mensagemDeErro(e);
      const parada = mensagem === "Busca cancelada.";
      const erro = parada ? null : `Não foi possível responder: ${mensagem}`;
      mudarTurno(turno.id, (t) => ({
        ...t,
        carregando: false,
        erro,
        parada,
        passos: encerrarPassos(t.passos, parada ? "Busca parada antes de terminar." : "A busca terminou com erro."),
      }));
    }
  }

  /** Botão "Parar": pede ao agente que encerre no próximo passo. */
  function parar() {
    mudarTurno(conversa.turnos.find((t) => t.carregando)?.id ?? "", (t) => ({ ...t, etapas: [...t.etapas, "Parando a busca..."] }));
    buscaCancelarPergunta(conversa.id).catch((e: unknown) =>
      avisar(`Não foi possível parar a busca: ${mensagemDeErro(e)}`, { tipo: "erro" }),
    );
  }

  function tentarDeNovo(turno: Turno) {
    mudarConversa((c) => ({ ...c, turnos: c.turnos.filter((t) => t.id !== turno.id) }));
    void perguntar(turno.pergunta);
  }

  const abrirFonte = useCallback(
    (f: Fonte) => {
      if (f.link.tipo === "nota") {
        aoAbrirNota(f.link.alvo);
        aoFecharRef.current();
      } else if (f.link.tipo === "arquivo") {
        buscaAbrirArquivo(f.link.alvo).catch((e: unknown) =>
          avisar(`Não foi possível abrir o arquivo: ${mensagemDeErro(e)}`, { tipo: "erro" }),
        );
      } else {
        abrirLinkExternoComAviso(f.link.alvo);
      }
    },
    [aoAbrirNota],
  );

  async function ativarIndice() {
    try {
      setEstado(await buscaIndicePcIniciar());
      avisar("Índice do computador ativado. Ele roda em segundo plano.", { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível ativar o índice: ${mensagemDeErro(e)}`, { tipo: "erro" });
    }
  }

  async function ligarInternet() {
    try {
      setEstado(await buscaConfigDefinir({ internet: { ligada: true } }));
      avisar("Busca na internet ligada.", { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível ligar a internet: ${mensagemDeErro(e)}`, { tipo: "erro" });
    }
  }

  const disp = estado === null ? null : disponibilidadeMotor(motor, estado);
  const precisaInstalar = estado !== null && motor === "local" && modeloPronto(estado) === null;
  const avisosEscopo = estado === null ? null : avisosDoEscopo(escopo, estado);
  const podeEnviar = estado !== null && !enviando && !precisaInstalar && (disp?.disponivel ?? false) && conversa.rascunho.trim() !== "";
  const situacaoMotor = estado === null ? null : estadoDoMotor(motor, estado, ligandoMotor);
  const turnoAtivo = conversa.turnos.find((t) => t.carregando);
  const mostrarLigar = estado !== null && motor === "local" && modeloPronto(estado) !== null && !estado.motor.rodando && !estado.motor.carregando;

  let corpo;
  if (erroEstado !== null) {
    corpo = (
      <div className="busca-estado-tela" role="alert">
        <CircleAlert className="icone-lg" aria-hidden />
        <p className="erro">Não foi possível abrir a busca: {erroEstado}</p>
        <p className="legenda">Feche e abra de novo. Se continuar, reinicie o app.</p>
        <button type="button" className="botao" onClick={carregarEstado}>
          Tentar de novo
        </button>
      </div>
    );
  } else if (estado === null) {
    corpo = (
      <div className="busca-estado-tela" role="status">
        <LoaderCircle className="icone-lg busca-girando" aria-hidden />
        <p className="legenda">Abrindo a busca...</p>
      </div>
    );
  } else if (precisaInstalar) {
    corpo = (
      <div className="busca-corpo-leitura">
        <InstalacaoBusca estado={estado} aoAtualizar={setEstado} />
        {(estado.claude.instalado || estado.antigravity.instalado) && (
          <p className="legenda">Enquanto isso, dá para perguntar pelo Claude Code ou pelo Antigravity, no compositor abaixo.</p>
        )}
      </div>
    );
  } else if (conversa.turnos.length === 0) {
    corpo = (
      <div className="busca-vazio">
        <span className="selo-icone" aria-hidden>
          <IconeBuscaIa />
        </span>
        <h3 className="busca-vazio-titulo">O que você quer encontrar?</h3>
        <p className="busca-vazio-texto">
          A IA procura onde você escolher, abaixo do campo, e cita a fonte de cada informação. Nada é alterado sem a sua
          aprovação, uma ação por vez.
        </p>
        <ul className="busca-sugestoes" aria-label="Sugestões de pergunta">
          {sugestoesDoEscopo(escopo).map((s) => (
            <li key={s}>
              <button
                type="button"
                className="busca-sugestao"
                onClick={() => {
                  mudarRascunho(s);
                  campoRef.current?.focus();
                }}
              >
                <MessageSquare className="icone-sm" aria-hidden />
                <span>{s}</span>
              </button>
            </li>
          ))}
        </ul>
        <p className="legenda">Clique numa sugestão para usá-la no campo e edite do seu jeito.</p>
      </div>
    );
  } else {
    corpo = (
      <div className="busca-corpo-leitura">
        <MensagensBusca turnos={conversa.turnos} bloqueado={enviando} aoAbrirFonte={abrirFonte} aoTentarDeNovo={tentarDeNovo} />
      </div>
    );
  }

  return (
    <div
      className={recuado ? "busca-fundo is-recuado" : "busca-fundo"}
      onMouseDown={(e) => {
        fundoPressionado.current = e.target === e.currentTarget;
      }}
      onClick={(e) => {
        // Clique no fundo fecha só quando é seguro: sem rascunho digitado.
        if (fundoPressionado.current && e.target === e.currentTarget && conversa.rascunho.trim() === "") aoFechar();
        fundoPressionado.current = false;
      }}
    >
      <div ref={dialogoRef} className="busca-dialogo" role="dialog" aria-modal={!recuado} aria-labelledby={idTitulo} tabIndex={-1}>
        <header className="busca-topo">
          <div className="busca-topo-titulo">
            <IconeBuscaIa className="icone-lg busca-topo-icone" aria-hidden />
            <h2 id={idTitulo}>Busca com IA</h2>
          </div>
          <div className="busca-topo-estado">
            {situacaoMotor !== null && (
              <div className="busca-motor-estado" role="status">
                <span className={`busca-ponto is-${situacaoMotor.tom}`} aria-hidden />
                <span>{situacaoMotor.texto}</span>
              </div>
            )}
            {mostrarLigar && (
              <button type="button" className="botao busca-botao-pequeno" disabled={ligandoMotor} onClick={() => void ligarMotor()}>
                <Power className="icone-sm" aria-hidden />
                Ligar
              </button>
            )}
          </div>
          <div className="busca-topo-acoes">
            <button
              type="button"
              className="busca-botao-icone"
              aria-label="Nova conversa"
              title="Nova conversa"
              disabled={enviando || conversa.turnos.length === 0}
              onClick={() => {
                acompanhando.current = true;
                setNoFim(true);
                novaConversa();
                campoRef.current?.focus();
              }}
            >
              <MessageSquarePlus className="icone-md" aria-hidden />
            </button>
            <button
              type="button"
              className="busca-botao-icone busca-botao-recuar"
              aria-label={recuado ? "Voltar o chat ao centro" : "Deixar o app à vista"}
              title={recuado ? "Voltar o chat ao centro" : "Deixar o app à vista"}
              aria-pressed={recuado}
              onClick={() => setRecuado((r) => !r)}
            >
              {recuado ? <Maximize2 className="icone-md" aria-hidden /> : <Minimize2 className="icone-md" aria-hidden />}
            </button>
            <button type="button" className="busca-botao-icone" aria-label="Fechar a busca (Esc)" title="Fechar (Esc)" onClick={aoFechar}>
              <X className="icone-md" aria-hidden />
            </button>
          </div>
        </header>

        <div className="busca-corpo-area">
          <div className="busca-corpo" ref={corpoRef} onScroll={aoRolar}>
            {corpo}
          </div>
          {!noFim && conversa.turnos.length > 0 && (
            <button type="button" className="busca-ir-fim" onClick={irParaOFim}>
              <ArrowDown className="icone-sm" aria-hidden />
              Ir para o fim
            </button>
          )}
        </div>

        {/* Avisa o leitor de tela da fase da busca sem repetir a conversa inteira. */}
        <div className="so-leitor" role="status">
          {turnoAtivo ? faseDaBusca(turnoAtivo.etapas) : ""}
        </div>

        <footer className="busca-rodape">
          {estado !== null && (
            <div className="busca-avisos-rodape" aria-live="polite">
              {disp?.motivo && motor !== "local" && (
                <p className="busca-alerta">
                  <TriangleAlert className="icone-sm" aria-hidden />
                  <span>{disp.motivo}</span>
                </p>
              )}
              {disp?.aviso && (
                <p className="busca-alerta">
                  <TriangleAlert className="icone-sm" aria-hidden />
                  <span>{disp.aviso}</span>
                </p>
              )}
              {motor === "local" && estado.motor.erro && (
                <p className="busca-alerta">
                  <CircleAlert className="icone-sm" aria-hidden />
                  <span>A IA local parou: {estado.motor.erro}</span>
                </p>
              )}
              {avisosEscopo?.indiceDesligado && (
                <p className="busca-alerta busca-alerta-acao">
                  <HardDrive className="icone-sm" aria-hidden />
                  <span>O índice do computador está desligado: a busca fica só no cofre e nas pastas indexadas.</span>
                  <button type="button" className="botao busca-botao-pequeno" onClick={() => void ativarIndice()}>
                    Ativar o índice
                  </button>
                </p>
              )}
              {avisosEscopo?.internetDesligada && (
                <p className="busca-alerta busca-alerta-acao">
                  <Globe className="icone-sm" aria-hidden />
                  <span>A busca na internet está desligada.</span>
                  <button type="button" className="botao busca-botao-pequeno" onClick={() => void ligarInternet()}>
                    Ligar a internet
                  </button>
                </p>
              )}
            </div>
          )}
          <DesbloqueioCofre idConversa={conversa.id} ativa={enviando} />
          <AprovacaoTool idConversa={conversa.id} ativa={enviando} />
          <Compositor
            campoRef={campoRef}
            valor={conversa.rascunho}
            aoMudarValor={mudarRascunho}
            aoEnviar={() => void perguntar(conversa.rascunho)}
            aoParar={parar}
            enviando={enviando}
            podeEnviar={podeEnviar}
            semEstado={estado === null}
            escopo={escopo}
            aoMudarEscopo={mudarEscopo}
            motor={motor}
            estado={estado}
            aoMudarMotor={mudarMotor}
          />
        </footer>
      </div>
    </div>
  );
}
