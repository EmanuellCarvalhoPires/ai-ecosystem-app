// Editor de arquivos de texto (txt, csv, json, jsonl, html): CodeMirror 6 com
// salvamento automático seguro, conferência da versão em disco, validação de JSON,
// prévia isolada de HTML e, no csv, a alternância entre grade e texto. As decisões
// de salvamento ficam em editor/salvamento.ts (funções puras); este componente só
// executa as ações pedidas por elas, no mesmo fluxo do EditorNota.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { autocompletion, completionKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { html } from "@codemirror/lang-html";
import { json } from "@codemirror/lang-json";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { Compartment, EditorState, Transaction, type Extension } from "@codemirror/state";
import { EditorView, highlightActiveLine, keymap, lineNumbers, type ViewUpdate } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { FileCode, FileText, Lock, TriangleAlert } from "lucide-react";
import { mensagemDeErro } from "../api";
import { BarraBuscaEditor, EVENTO_ABRIR_BUSCA_ARQUIVO } from "../componentes/BarraBuscaArquivo";
import {
  arquivoTextoCriar,
  arquivoTextoLer,
  arquivoTextoSalvar,
  arquivoTextoVersao,
} from "../consultas/apiConsultas";
import type { FimDeLinha, NotaLida } from "../editor/apiNotas";
import { extensaoBuscaEditor } from "../editor/buscaEditor";
import {
  apiPlaceholdersReal,
  extensaoDestaquePlaceholders,
  fontePlaceholders,
  opcaoIconeReferencia,
} from "../editor/placeholdersAgrupamento";
import { registrarEditor } from "../editor/registroEditores";
import {
  aoVerVersaoDoDisco,
  aposEdicao,
  aposRecarregar,
  aposSalvar,
  estadoInicial,
  iniciarSalvamento,
  podeSalvar,
  resolverMantendoMinha,
  rotuloDeSituacao,
  type EstadoSalvamento,
  type ResultadoDoSalvamento,
  type Situacao,
} from "../editor/salvamento";
import { tabelaCsvTexto, type TabelaCsv } from "./apiArquivos";
import { GradeTabela } from "./GradeTabela";
import { nomeDoArquivo } from "./grade";
import { CHAVE_MODO_HTML, lerModoHtml, type ModoHtml } from "./modoHtml";
import { descricaoDelimitador } from "./VisualizadorCsv";
import { ehCsv, ehJsonl, linguagemDoArquivo, validarJson, validarJsonl, type Linguagem } from "./validacaoTexto";
import type { PropsVisualizador } from "./visualizadores";

/** Atraso do salvamento automático depois da última edição. */
const ATRASO_SALVAR_MS = 1500;
/** Atraso da validação de JSON depois da última edição. */
const ATRASO_VALIDACAO_MS = 400;
/** Atraso da prévia de HTML depois da última edição. */
const ATRASO_PREVIA_MS = 500;
/** Atraso da grade do csv depois da última edição. */
const ATRASO_GRADE_MS = 300;
/** Intervalo da conferência da versão em disco. */
const INTERVALO_DISCO_MS = 2000;
/** Rodadas máximas de salvamento seguidas (o usuário digitou durante o envio). */
const MAXIMO_RODADAS = 3;
/** Tempo que o aviso de erro de uma ação fica no topo. */
const DURACAO_AVISO_MS = 6000;

/** Liga e desliga o somente leitura sem recriar o editor. */
const compartimentoSomenteLeitura = new Compartment();

function extensaoSomenteLeitura(somenteLeitura: boolean): Extension {
  return [EditorState.readOnly.of(somenteLeitura), EditorView.editable.of(!somenteLeitura)];
}

/** Realce de sintaxe por classes (as cores vêm do CSS do tema). */
const estiloDoCodigo: Extension = syntaxHighlighting(
  HighlightStyle.define([
    { tag: [tags.propertyName, tags.tagName, tags.attributeName], class: "cm-texto-tok-nome" },
    { tag: [tags.string, tags.attributeValue], class: "cm-texto-tok-texto" },
    { tag: [tags.number, tags.bool, tags.null, tags.atom], class: "cm-texto-tok-valor" },
    { tag: tags.comment, class: "cm-texto-tok-comentario" },
    { tag: [tags.angleBracket, tags.punctuation, tags.bracket, tags.separator], class: "cm-texto-tok-pontuacao" },
    { tag: [tags.keyword, tags.documentMeta], class: "cm-texto-tok-meta" },
  ]),
);

/** Extensões da linguagem do arquivo (texto puro não tem nenhuma). */
function extensoesDaLinguagem(linguagem: Linguagem): Extension[] {
  if (linguagem === "json") return [json()];
  if (linguagem === "html") return [html()];
  return [];
}

/** Dois dígitos, com zero à esquerda. */
function doisDigitos(n: number): string {
  return String(n).padStart(2, "0");
}

/** Caminho da cópia de conflito: "<nome> (cópia AAAA-MM-DD HHmm).<extensão>" na mesma pasta. */
function caminhoDaCopia(caminho: string, agora: Date): string {
  const corte = Math.max(caminho.lastIndexOf("/"), caminho.lastIndexOf("\\"));
  const pasta = caminho.slice(0, corte + 1);
  const nomeCompleto = caminho.slice(corte + 1);
  const ponto = nomeCompleto.lastIndexOf(".");
  const nome = ponto > 0 ? nomeCompleto.slice(0, ponto) : nomeCompleto;
  const extensao = ponto > 0 ? nomeCompleto.slice(ponto) : "";
  const data = `${agora.getFullYear()}-${doisDigitos(agora.getMonth() + 1)}-${doisDigitos(agora.getDate())}`;
  const hora = `${doisDigitos(agora.getHours())}${doisDigitos(agora.getMinutes())}`;
  return `${pasta}${nome} (cópia ${data} ${hora})${extensao}`;
}

/** Avisos da validação de JSON ou JSONL, já em texto. */
interface AvisosJson {
  linhas: string[];
  mais: boolean;
}

const SEM_AVISOS: AvisosJson = { linhas: [], mais: false };

/** Valida o texto conforme o arquivo; só arquivos json e jsonl têm avisos. */
function avisosDeValidacao(caminho: string, texto: string): AvisosJson {
  if (linguagemDoArquivo(caminho) !== "json") return SEM_AVISOS;
  if (ehJsonl(caminho)) {
    const r = validarJsonl(texto);
    if (r.problemas.length === 0) return SEM_AVISOS;
    return {
      linhas: r.problemas.map((p) => `JSONL inválido na linha ${p.linha}: ${p.mensagem}`),
      mais: r.mais,
    };
  }
  const r = validarJson(texto);
  if (r.ok) return SEM_AVISOS;
  return { linhas: [`JSON inválido na linha ${r.linha}, coluna ${r.coluna}: ${r.mensagem}`], mais: false };
}

/** Dados do arquivo vigente que o salvamento precisa. */
interface ArquivoVigente {
  caminho: string;
  fim_de_linha: FimDeLinha;
  bom: boolean;
  motivo_somente_leitura: string | null;
}

/** Envio em curso; o desmonte anota aqui o texto final para gravar depois. */
interface EnvioEmCurso {
  textoFinal: string | null;
}

type Carga =
  | { tipo: "carregando" }
  | { tipo: "erro"; mensagem: string }
  | { tipo: "pronta"; nota: NotaLida };

/** Vistas do csv. */
type VistaCsv = "grade" | "texto";

/** Ações do componente; sempre lidas da renderização mais recente. */
interface Acoes {
  aoAtualizar(update: ViewUpdate): void;
  salvarAgora(fechando: boolean): Promise<boolean>;
  conferirDisco(): Promise<void>;
}

export function EditorTexto({ caminho, ativo, aoAbrirArquivo, aoMudarSituacao }: PropsVisualizador) {
  const linguagem = linguagemDoArquivo(caminho);
  const csv = ehCsv(caminho);
  const [carga, setCarga] = useState<Carga>({ tipo: "carregando" });
  const [caminhoDaCarga, setCaminhoDaCarga] = useState(caminho);
  const [tentativa, setTentativa] = useState(0);
  const [visao, setVisao] = useState<EditorView | null>(null);
  const [, setContador] = useState(0);
  const [linhas, setLinhas] = useState(0);
  const [aviso, setAviso] = useState<string | null>(null);
  const [avisosJson, setAvisosJson] = useState<AvisosJson>(SEM_AVISOS);
  const [modoHtml, setModoHtmlEstado] = useState<ModoHtml>(() => lerModoHtml(localStorage.getItem(CHAVE_MODO_HTML)));
  /** Troca o modo do html e guarda a escolha para os próximos arquivos. */
  const setModoHtml = (modo: ModoHtml) => {
    setModoHtmlEstado(modo);
    try {
      localStorage.setItem(CHAVE_MODO_HTML, modo);
    } catch {
      // sem armazenamento disponível: a escolha vale só nesta aba
    }
  };
  const [textoDaPrevia, setTextoDaPrevia] = useState("");
  const [vistaCsv, setVistaCsv] = useState<VistaCsv>("grade");
  const [textoDaGrade, setTextoDaGrade] = useState("");
  const [tabela, setTabela] = useState<TabelaCsv | null>(null);
  const [erroGrade, setErroGrade] = useState<string | null>(null);

  const containerRef = useRef<HTMLDivElement | null>(null);
  const visaoRef = useRef<EditorView | null>(null);
  const arquivoRef = useRef<ArquivoVigente>({
    caminho,
    fim_de_linha: "lf",
    bom: false,
    motivo_somente_leitura: null,
  });
  const estadoRef = useRef<EstadoSalvamento>(estadoInicial("", "", false));
  const textoAtualRef = useRef("");
  const timerSalvarRef = useRef<number | null>(null);
  const timerValidacaoRef = useRef<number | null>(null);
  const timerPreviaRef = useRef<number | null>(null);
  const timerGradeRef = useRef<number | null>(null);
  const timerAvisoRef = useRef<number | null>(null);
  const promessaSalvarRef = useRef<Promise<boolean> | null>(null);
  const envioRef = useRef<EnvioEmCurso | null>(null);
  const conferindoRef = useRef(false);
  const aoMudarSituacaoRef = useRef(aoMudarSituacao);
  const acoes = useRef<Acoes | null>(null);

  // Trocar de arquivo zera a carga já nesta renderização: o editor do arquivo
  // anterior é desmontado (e salvo) antes de qualquer efeito do novo.
  if (caminhoDaCarga !== caminho) {
    setCaminhoDaCarga(caminho);
    setCarga({ tipo: "carregando" });
  }

  const notaCarregada = carga.tipo === "pronta" ? carga.nota : null;
  const estado = estadoRef.current;
  const situacao = estado.situacao;

  // ---- funções internas: só leem refs e setters, então qualquer versão serve ----

  /** Troca o estado do salvamento e força a renderização se mudou. */
  function definirEstado(novo: EstadoSalvamento) {
    if (novo === estadoRef.current) return;
    estadoRef.current = novo;
    setContador((c) => c + 1);
  }

  /** Situação vigente, lida na hora (útil depois de um await). */
  function situacaoAtual(): Situacao {
    return estadoRef.current.situacao;
  }

  function mostrarAviso(mensagem: string) {
    if (timerAvisoRef.current !== null) window.clearTimeout(timerAvisoRef.current);
    setAviso(mensagem);
    timerAvisoRef.current = window.setTimeout(() => {
      timerAvisoRef.current = null;
      setAviso(null);
    }, DURACAO_AVISO_MS);
  }

  function limparTimerSalvar() {
    if (timerSalvarRef.current !== null) {
      window.clearTimeout(timerSalvarRef.current);
      timerSalvarRef.current = null;
    }
  }

  function agendarSalvamento() {
    limparTimerSalvar();
    timerSalvarRef.current = window.setTimeout(() => {
      timerSalvarRef.current = null;
      void acoes.current?.salvarAgora(false);
    }, ATRASO_SALVAR_MS);
  }

  function agendarValidacao(texto: string) {
    if (linguagemDoArquivo(arquivoRef.current.caminho) !== "json") return;
    if (timerValidacaoRef.current !== null) window.clearTimeout(timerValidacaoRef.current);
    timerValidacaoRef.current = window.setTimeout(() => {
      timerValidacaoRef.current = null;
      setAvisosJson(avisosDeValidacao(arquivoRef.current.caminho, texto));
    }, ATRASO_VALIDACAO_MS);
  }

  function agendarPrevia(texto: string) {
    if (linguagemDoArquivo(arquivoRef.current.caminho) !== "html") return;
    if (timerPreviaRef.current !== null) window.clearTimeout(timerPreviaRef.current);
    timerPreviaRef.current = window.setTimeout(() => {
      timerPreviaRef.current = null;
      setTextoDaPrevia(texto);
    }, ATRASO_PREVIA_MS);
  }

  function agendarGrade(texto: string) {
    if (!ehCsv(arquivoRef.current.caminho)) return;
    if (timerGradeRef.current !== null) window.clearTimeout(timerGradeRef.current);
    timerGradeRef.current = window.setTimeout(() => {
      timerGradeRef.current = null;
      setTextoDaGrade(texto);
    }, ATRASO_GRADE_MS);
  }

  /** Reavalia o estado pelo texto atual e agenda o salvamento se houver o que salvar. */
  function reavaliar() {
    definirEstado(aposEdicao(estadoRef.current, textoAtualRef.current));
    if (podeSalvar(estadoRef.current, textoAtualRef.current)) agendarSalvamento();
  }

  function aoAtualizar(update: ViewUpdate) {
    if (update.view !== visaoRef.current) return;
    if (!update.docChanged) return;
    const texto = update.state.doc.toString();
    textoAtualRef.current = texto;
    setLinhas(update.state.doc.lines);
    definirEstado(aposEdicao(estadoRef.current, texto));
    if (podeSalvar(estadoRef.current, texto)) agendarSalvamento();
    agendarValidacao(texto);
    agendarPrevia(texto);
    agendarGrade(texto);
  }

  /** Uma rodada de envios ao disco; repete se o usuário digitou durante o envio. */
  async function rodarSalvamento(v: EditorView): Promise<boolean> {
    for (let rodada = 0; rodada < MAXIMO_RODADAS; rodada++) {
      const texto = textoAtualRef.current;
      const base = estadoRef.current;
      if (!podeSalvar(base, texto)) break;
      const arquivo = arquivoRef.current;
      const envio: EnvioEmCurso = { textoFinal: null };
      envioRef.current = envio;
      definirEstado(iniciarSalvamento(base));
      let r: ResultadoDoSalvamento;
      try {
        const res = await arquivoTextoSalvar(
          arquivo.caminho,
          texto,
          arquivo.fim_de_linha,
          arquivo.bom,
          base.versaoBase,
        );
        r =
          res.resultado === "gravado"
            ? { tipo: "gravado", versao: res.versao, textoEnviado: texto }
            : { tipo: "conflito", versaoDisco: res.versao_disco };
      } catch (erro) {
        r = { tipo: "erro", mensagem: mensagemDeErro(erro) };
      }
      if (envioRef.current === envio) envioRef.current = null;
      if (visaoRef.current !== v) {
        // O editor foi desmontado durante o envio: grava o texto final, se mudou.
        if (r.tipo === "gravado" && envio.textoFinal !== null && envio.textoFinal !== texto) {
          void arquivoTextoSalvar(arquivo.caminho, envio.textoFinal, arquivo.fim_de_linha, arquivo.bom, r.versao).catch(
            () => undefined,
          );
        }
        return r.tipo === "gravado";
      }
      definirEstado(aposSalvar(estadoRef.current, r, textoAtualRef.current));
      if (estadoRef.current.situacao !== "sujo") break;
    }
    if (estadoRef.current.situacao === "sujo") agendarSalvamento();
    return estadoRef.current.situacao === "limpo";
  }

  /** Salva já; devolve true se o arquivo ficou salvo ou se está fechando e foi apagado. */
  async function salvarAgora(fechando: boolean): Promise<boolean> {
    limparTimerSalvar();
    const v = visaoRef.current;
    if (!v) {
      const s = estadoRef.current.situacao;
      return s === "limpo" || s === "somente-leitura" || (fechando && s === "apagada");
    }
    while (estadoRef.current.situacao === "salvando" && promessaSalvarRef.current) {
      await promessaSalvarRef.current;
      if (visaoRef.current !== v) return false;
    }
    if (!podeSalvar(estadoRef.current, textoAtualRef.current)) {
      const s = estadoRef.current.situacao;
      return s === "limpo" || s === "somente-leitura" || (fechando && s === "apagada");
    }
    const promessa = rodarSalvamento(v);
    promessaSalvarRef.current = promessa;
    try {
      const ok = await promessa;
      if (ok) return true;
      return fechando && situacaoAtual() === "apagada";
    } finally {
      if (promessaSalvarRef.current === promessa) promessaSalvarRef.current = null;
    }
  }

  /** Troca o documento inteiro pelo texto do disco, fora do histórico. */
  function substituirDocumento(v: EditorView, nota: NotaLida) {
    arquivoRef.current = {
      caminho: arquivoRef.current.caminho,
      fim_de_linha: nota.fim_de_linha,
      bom: nota.bom,
      motivo_somente_leitura: nota.motivo_somente_leitura,
    };
    // O estado vem antes do dispatch para o listener ver o texto já salvo.
    estadoRef.current = aposRecarregar({
      versao: nota.versao,
      texto: nota.texto,
      somenteLeitura: nota.somente_leitura,
    });
    setContador((c) => c + 1);
    v.dispatch({
      changes: { from: 0, to: v.state.doc.length, insert: nota.texto },
      effects: compartimentoSomenteLeitura.reconfigure(extensaoSomenteLeitura(nota.somente_leitura)),
      annotations: Transaction.addToHistory.of(false),
    });
    textoAtualRef.current = v.state.doc.toString();
    reavaliar();
  }

  /**
   * Recarrega do disco. Com soSemEdicao, desiste se o usuário editou durante a
   * leitura (a próxima conferência vira conflito em vez de apagar o texto).
   */
  async function recarregarDoDisco(soSemEdicao: boolean): Promise<boolean> {
    const v = visaoRef.current;
    if (!v) return false;
    let nota: NotaLida;
    try {
      nota = await arquivoTextoLer(arquivoRef.current.caminho);
    } catch (erro) {
      mostrarAviso(mensagemDeErro(erro));
      return false;
    }
    if (visaoRef.current !== v) return false;
    const e = estadoRef.current;
    if (e.situacao === "salvando") return false;
    // Somente leitura: não há edição do usuário a proteger. (O texto de uma nota de fim de linha
    // misto vem com CR, que o editor normaliza, então a comparação nunca bateria.)
    if (soSemEdicao && e.situacao !== "somente-leitura" && textoAtualRef.current !== e.textoSalvo) return false;
    substituirDocumento(v, nota);
    return true;
  }

  async function conferirDisco() {
    const v = visaoRef.current;
    if (!v || conferindoRef.current) return;
    if (document.visibilityState !== "visible") return;
    if (estadoRef.current.situacao === "salvando") return;
    conferindoRef.current = true;
    try {
      let versao: string | null;
      try {
        versao = (await arquivoTextoVersao(arquivoRef.current.caminho))?.versao ?? null;
      } catch {
        return;
      }
      // Depois do await: o editor pode ter mudado ou um salvamento começado.
      // (Lido por função: o TypeScript manteria o estreitamento de antes do await.)
      if (visaoRef.current !== v || situacaoAtual() === "salvando") return;
      const r = aoVerVersaoDoDisco(estadoRef.current, versao, textoAtualRef.current);
      definirEstado(r.estado);
      if (r.acao === "recarregar") await recarregarDoDisco(true);
    } finally {
      conferindoRef.current = false;
    }
  }

  // ---- ações dos banners ----

  async function manterMinhaVersao() {
    definirEstado(resolverMantendoMinha(estadoRef.current));
    await salvarAgora(false);
  }

  async function salvarComoCopia() {
    const v = visaoRef.current;
    if (!v) return;
    const destino = caminhoDaCopia(arquivoRef.current.caminho, new Date());
    try {
      const copia = await arquivoTextoCriar(destino, textoAtualRef.current);
      await recarregarDoDisco(false);
      aoAbrirArquivo(copia.caminho);
    } catch (erro) {
      mostrarAviso(mensagemDeErro(erro));
    }
  }

  /** Volta à grade do csv já com o texto atual do editor. */
  function mostrarGrade() {
    setTextoDaGrade(textoAtualRef.current);
    setVistaCsv("grade");
  }

  // As extensões e os efeitos chamam sempre as ações da renderização mais recente.
  useLayoutEffect(() => {
    aoMudarSituacaoRef.current = aoMudarSituacao;
    acoes.current = { aoAtualizar, salvarAgora, conferirDisco };
  });

  // ---- efeitos ----

  // Carga do arquivo; respostas de um caminho anterior são descartadas.
  useEffect(() => {
    let vivo = true;
    setCarga({ tipo: "carregando" });
    estadoRef.current = estadoInicial("", "", false);
    arquivoTextoLer(caminho)
      .then((nota) => {
        if (vivo) setCarga({ tipo: "pronta", nota });
      })
      .catch((erro: unknown) => {
        if (vivo) setCarga({ tipo: "erro", mensagem: mensagemDeErro(erro) });
      });
    return () => {
      vivo = false;
    };
  }, [caminho, tentativa]);

  // Criação do CodeMirror quando o arquivo fica pronto.
  useEffect(() => {
    const container = containerRef.current;
    if (!notaCarregada || !container) return;
    const nota = notaCarregada;
    arquivoRef.current = {
      caminho,
      fim_de_linha: nota.fim_de_linha,
      bom: nota.bom,
      motivo_somente_leitura: nota.motivo_somente_leitura,
    };
    estadoRef.current = estadoInicial(nota.versao, nota.texto, nota.somente_leitura);
    textoAtualRef.current = nota.texto;
    setContador((c) => c + 1);
    setAviso(null);
    setAvisosJson(avisosDeValidacao(caminho, nota.texto));
    setTextoDaPrevia(nota.texto);
    setTextoDaGrade(nota.texto);

    const v = new EditorView({
      parent: container,
      state: EditorState.create({
        doc: nota.texto,
        extensions: [
          history(),
          lineNumbers(),
          highlightActiveLine(),
          EditorView.lineWrapping,
          keymap.of([
            {
              key: "Mod-f",
              run: () => {
                window.dispatchEvent(
                  new CustomEvent(EVENTO_ABRIR_BUSCA_ARQUIVO, { cancelable: true }),
                );
                return true;
              },
              preventDefault: true,
            },
            ...completionKeymap,
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          ...extensoesDaLinguagem(linguagemDoArquivo(caminho)),
          autocompletion({
            override: [fontePlaceholders(apiPlaceholdersReal)],
            activateOnTyping: true,
            icons: false,
            addToOptions: [opcaoIconeReferencia],
          }),
          extensaoDestaquePlaceholders(apiPlaceholdersReal),
          extensaoBuscaEditor(),
          estiloDoCodigo,
          compartimentoSomenteLeitura.of(extensaoSomenteLeitura(nota.somente_leitura)),
          EditorView.updateListener.of((update) => acoes.current?.aoAtualizar(update)),
          EditorView.domEventHandlers({
            blur: () => {
              void acoes.current?.salvarAgora(false);
              return false;
            },
          }),
          EditorView.contentAttributes.of({ "aria-label": "Texto do arquivo" }),
        ],
      }),
    });
    visaoRef.current = v;
    setVisao(v);
    setLinhas(v.state.doc.lines);

    const cancelarRegistro = registrarEditor(caminho, {
      salvarAgora: () => acoes.current?.salvarAgora(true) ?? Promise.resolve(true),
      situacao: () => estadoRef.current.situacao,
      focar: () => v.focus(),
      // Só a linha serve de destino: arquivos de texto não têm títulos nem blocos.
      irPara: (destino) => {
        if (!destino.linha || destino.linha < 1 || destino.linha > v.state.doc.lines) return false;
        const linha = v.state.doc.line(destino.linha);
        v.dispatch({
          selection: { anchor: linha.from },
          effects: EditorView.scrollIntoView(linha.from, { y: "start", yMargin: 48 }),
        });
        v.focus();
        return true;
      },
    });

    /** Salvamento de melhor esforço no desmonte, sem await: só refs. */
    function salvarNoDesmonte() {
      const e = estadoRef.current;
      const texto = textoAtualRef.current;
      const alvo = arquivoRef.current;
      if (e.situacao === "salvando") {
        // O envio em curso grava o texto final quando terminar.
        if (envioRef.current) envioRef.current.textoFinal = texto;
        return;
      }
      if (!podeSalvar(e, texto)) return;
      void arquivoTextoSalvar(alvo.caminho, texto, alvo.fim_de_linha, alvo.bom, e.versaoBase).catch(() => undefined);
    }

    function limparTimers() {
      for (const timer of [timerSalvarRef, timerValidacaoRef, timerPreviaRef, timerGradeRef]) {
        if (timer.current !== null) {
          window.clearTimeout(timer.current);
          timer.current = null;
        }
      }
    }

    return () => {
      cancelarRegistro();
      salvarNoDesmonte();
      limparTimers();
      visaoRef.current = null;
      setVisao(null);
      v.destroy();
    };
  }, [notaCarregada, caminho]);

  // Aba ativa: foca; aba inativa: salva já.
  useEffect(() => {
    if (!visao) return;
    if (ativo) {
      const quadro = requestAnimationFrame(() => visao.focus());
      return () => cancelAnimationFrame(quadro);
    }
    void acoes.current?.salvarAgora(false);
  }, [ativo, visao]);

  // Janela escondida: salva já.
  useEffect(() => {
    function aoMudarVisibilidade() {
      if (document.visibilityState === "hidden") void acoes.current?.salvarAgora(false);
    }
    document.addEventListener("visibilitychange", aoMudarVisibilidade);
    return () => document.removeEventListener("visibilitychange", aoMudarVisibilidade);
  }, []);

  // Conferência da versão em disco, só com a aba ativa.
  useEffect(() => {
    if (!ativo || !visao) return;
    const id = window.setInterval(() => {
      void acoes.current?.conferirDisco();
    }, INTERVALO_DISCO_MS);
    return () => window.clearInterval(id);
  }, [ativo, visao]);

  // Avisa a casca de cada mudança de situação.
  useEffect(() => {
    aoMudarSituacaoRef.current(caminho, situacao);
  }, [caminho, situacao]);

  // Grade do csv: refeita a cada texto novo enquanto a vista Grade está aberta.
  const cargaPronta = carga.tipo === "pronta";
  useEffect(() => {
    if (!csv || vistaCsv !== "grade" || !cargaPronta) return;
    let vivo = true;
    tabelaCsvTexto(textoDaGrade)
      .then((resultado) => {
        if (!vivo) return;
        setTabela(resultado);
        setErroGrade(null);
      })
      .catch((erro: unknown) => {
        if (vivo) setErroGrade(mensagemDeErro(erro));
      });
    return () => {
      vivo = false;
    };
  }, [csv, vistaCsv, cargaPronta, textoDaGrade]);

  // O editor escondido não mede o próprio tamanho: ao reaparecer, mede de novo.
  const editorOculto = (csv && vistaCsv === "grade") || (linguagem === "html" && modoHtml === "previa");
  useEffect(() => {
    if (!editorOculto) visao?.requestMeasure();
  }, [editorOculto, visao]);

  // Limpa o timer do aviso ao desmontar.
  useEffect(
    () => () => {
      if (timerAvisoRef.current !== null) window.clearTimeout(timerAvisoRef.current);
    },
    [],
  );

  // ---- renderização ----

  const cabecalho = (
    <header className="cabecalho-arquivo">
      {linguagem === "texto" ? <FileText aria-hidden /> : <FileCode aria-hidden />}
      <h2>{nomeDoArquivo(caminho)}</h2>
      <span className="legenda mono">{caminho}</span>
      {carga.tipo === "pronta" ? (
        <span
          className={
            situacao === "conflito" || situacao === "erro" || situacao === "apagada"
              ? "situacao-arquivo situacao-arquivo-alerta"
              : "situacao-arquivo"
          }
        >
          {rotuloDeSituacao(estado)}
        </span>
      ) : null}
    </header>
  );

  if (carga.tipo === "carregando") {
    return (
      <div className="visualizador-arquivo editor-texto" aria-busy="true">
        {cabecalho}
        <p className="legenda editor-texto-mensagem">Carregando o arquivo...</p>
      </div>
    );
  }

  if (carga.tipo === "erro") {
    return (
      <div className="visualizador-arquivo editor-texto">
        {cabecalho}
        <div className="editor-texto-mensagem erro-carga">
          <p className="erro" role="alert">
            {carga.mensagem}
          </p>
          <button type="button" className="botao" onClick={() => setTentativa((t) => t + 1)}>
            Tentar de novo
          </button>
        </div>
      </div>
    );
  }

  const somenteLeitura = situacao === "somente-leitura";
  const alerta = situacao === "conflito" || situacao === "erro" || situacao === "apagada";
  const ladoALado = linguagem === "html" && modoHtml === "lado";

  return (
    <div className="visualizador-arquivo editor-texto">
      {cabecalho}
      <div className="editor-texto-topo">
        {aviso !== null ? (
          <p className="banner-editor banner-editor-alerta" role="alert">
            <TriangleAlert aria-hidden />
            <span>{aviso}</span>
          </p>
        ) : null}
        {somenteLeitura ? (
          <div className="banner-editor" role="status">
            <Lock aria-hidden />
            <span>
              {arquivoRef.current.motivo_somente_leitura
                ? `Somente leitura: ${arquivoRef.current.motivo_somente_leitura}`
                : "Somente leitura."}
            </span>
          </div>
        ) : null}
        {situacao === "conflito" ? (
          <div className="banner-editor banner-editor-alerta" role="alert">
            <TriangleAlert aria-hidden />
            <span>O arquivo foi alterado fora do app.</span>
            <button type="button" className="botao" onClick={() => void recarregarDoDisco(false)}>
              Recarregar do disco
            </button>
            <button type="button" className="botao" onClick={() => void manterMinhaVersao()}>
              Manter a minha versão
            </button>
            <button type="button" className="botao" onClick={() => void salvarComoCopia()}>
              Salvar como cópia
            </button>
          </div>
        ) : null}
        {situacao === "erro" ? (
          <div className="banner-editor banner-editor-alerta" role="alert">
            <TriangleAlert aria-hidden />
            <span>{estado.mensagem ?? "Não foi possível salvar o arquivo."}</span>
            <button type="button" className="botao" onClick={() => void salvarAgora(false)}>
              Tentar de novo
            </button>
          </div>
        ) : null}
        {avisosJson.linhas.length > 0 ? (
          <div className="aviso editor-texto-validacao" role="status">
            {avisosJson.linhas.map((linha) => (
              <p key={linha}>{linha}</p>
            ))}
            {avisosJson.mais ? <p>e mais...</p> : null}
          </div>
        ) : null}
      </div>
      {linguagem === "html" ? (
        <div className="barra-visualizador">
          <div className="segmento" role="group" aria-label="Modo de exibição do HTML">
            <button type="button" aria-pressed={modoHtml === "codigo"} onClick={() => setModoHtml("codigo")}>
              Código
            </button>
            <button type="button" aria-pressed={modoHtml === "lado"} onClick={() => setModoHtml("lado")}>
              Lado a lado
            </button>
            <button type="button" aria-pressed={modoHtml === "previa"} onClick={() => setModoHtml("previa")}>
              Prévia
            </button>
          </div>
          <span className="legenda">A prévia não executa scripts.</span>
        </div>
      ) : null}
      {csv ? (
        <div className="barra-visualizador">
          <div className="segmento" role="group" aria-label="Vista do CSV">
            <button type="button" aria-pressed={vistaCsv === "grade"} onClick={mostrarGrade}>
              Grade
            </button>
            <button type="button" aria-pressed={vistaCsv === "texto"} onClick={() => setVistaCsv("texto")}>
              Texto
            </button>
          </div>
        </div>
      ) : null}
      <div className="editor-nota-palco">
        <div className={ladoALado ? "editor-texto-lado-a-lado" : "editor-texto-corpo"}>
          <div className="editor-texto-cm" ref={containerRef} hidden={editorOculto} />
          {linguagem === "html" ? (
            <div className="editor-texto-previa" hidden={modoHtml === "codigo"}>
              <iframe className="previa-html" sandbox="" title="Prévia do HTML" srcDoc={textoDaPrevia} />
            </div>
          ) : null}
          {csv ? (
            <div className="editor-texto-grade" hidden={vistaCsv === "texto"}>
              {erroGrade !== null ? (
                <p className="aviso" role="alert">
                  {erroGrade}
                </p>
              ) : null}
              {tabela === null && erroGrade === null ? <p className="legenda">Montando a grade...</p> : null}
              {tabela !== null ? (
                <>
                  <p className="legenda">{descricaoDelimitador(tabela.delimitador)}</p>
                  {tabela.truncada ? (
                    <p className="aviso">Mostrando só as primeiras 5.000 linhas e 200 colunas.</p>
                  ) : null}
                  <GradeTabela linhas={tabela.linhas} primeiraLinhaCabecalho />
                </>
              ) : null}
            </div>
          ) : null}
        </div>
        <BarraBuscaEditor visao={visao} ativo={ativo && !editorOculto} />
      </div>
      <div className="rodape-editor">
        <span>{linhas === 1 ? "1 linha" : `${linhas} linhas`}</span>
        <span className={alerta ? "rodape-editor-alerta" : undefined}>{rotuloDeSituacao(estado)}</span>
      </div>
    </div>
  );
}
