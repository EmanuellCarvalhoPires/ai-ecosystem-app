import { useEffect, useId, useMemo, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import {
  Check,
  Download,
  FileText,
  ImageOff,
  ImagePlus,
  Loader2,
  Paperclip,
  Plus,
  Send,
  ShieldCheck,
  TriangleAlert,
  X,
} from "lucide-react";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import "../../estilos/relatorio.css";
import { mensagemDeErro } from "../../api";
import { ScreenHeader } from "../../componentes/ScreenHeader";
import { avisar } from "../comum/avisos";
import { confirmar, Modal } from "../comum/Modal";
import { extrairImagensColadas } from "../kanban/ticket/descricaoImagens";
import { relatorioBugArquivo, relatorioBugEnviar, type Bug } from "./apiRelatorio";
import {
  bugEnviado,
  carregarBugs,
  escolherBug,
  formatarDataHora,
  lerRascunho,
  mudarRascunho,
  RASCUNHO_VAZIO,
  useEstadoRelatorio,
} from "./estadoRelatorio";
import {
  formatarTamanho,
  inserirNoCursor,
  LIMITE_TITULO,
  montarPacote,
  nomePrint,
  nomeUnico,
  referenciaPrint,
  removerReferencia,
  validarRascunho,
  type ArquivoRascunho,
} from "./pacoteBug";
import { PainelExportar } from "./PainelExportar";
import { ComDitado } from "../../ditado/BotaoDitado";

type Envio = "parado" | "enviando" | "enviado";

let proximoId = 0;
function idLocal(): string {
  proximoId += 1;
  return `arq-${proximoId}`;
}

/** URLs de prévia das imagens do rascunho, liberadas quando somem. */
function usePrevias(arquivos: readonly ArquivoRascunho[]): Map<string, string> {
  const previas = useMemo(() => {
    const mapa = new Map<string, string>();
    for (const a of arquivos) {
      if (a.tipo === "print" || a.arquivo.type.startsWith("image/")) mapa.set(a.id, URL.createObjectURL(a.arquivo));
    }
    return mapa;
  }, [arquivos]);
  useEffect(() => () => previas.forEach((url) => URL.revokeObjectURL(url)), [previas]);
  return previas;
}

/** Formulário de bug novo: título, texto com prints colados e anexos. */
function FormularioBug() {
  const { rascunho } = useEstadoRelatorio();
  const idBase = useId();
  const textoRef = useRef<HTMLTextAreaElement>(null);
  const arquivoRef = useRef<HTMLInputElement>(null);
  const timerRef = useRef<number | undefined>(undefined);
  const [envio, setEnvio] = useState<Envio>("parado");
  const [erro, setErro] = useState<string | null>(null);
  const [erroTitulo, setErroTitulo] = useState<string | null>(null);
  const previas = usePrevias(rascunho.arquivos);

  useEffect(() => () => window.clearTimeout(timerRef.current), []);

  const prints = rascunho.arquivos.filter((a) => a.tipo === "print");
  const anexos = rascunho.arquivos.filter((a) => a.tipo === "anexo");
  const total = rascunho.arquivos.reduce((s, a) => s + a.arquivo.size, 0);
  const vazio = rascunho.titulo.trim() === "" && rascunho.texto.trim() === "" && rascunho.arquivos.length === 0;

  function aoColar(evento: ClipboardEvent<HTMLTextAreaElement>) {
    const imagens = extrairImagensColadas(evento.clipboardData);
    if (imagens.length === 0) return;
    evento.preventDefault();
    const atual = lerRascunho();
    const nomes = atual.arquivos.map((a) => a.nome);
    const novos: ArquivoRascunho[] = [];
    for (const imagem of imagens) {
      const nome = nomePrint(imagem.type, nomes);
      nomes.push(nome);
      novos.push({ id: idLocal(), nome, tipo: "print", arquivo: imagem });
    }
    const campo = evento.currentTarget;
    const { texto, cursor } = inserirNoCursor(
      atual.texto,
      campo.selectionStart ?? atual.texto.length,
      campo.selectionEnd ?? atual.texto.length,
      novos.map((n) => referenciaPrint(n.nome)).join("\n"),
    );
    mudarRascunho({ texto, arquivos: [...atual.arquivos, ...novos] });
    setErro(null);
    window.requestAnimationFrame(() => {
      textoRef.current?.focus();
      textoRef.current?.setSelectionRange(cursor, cursor);
    });
  }

  function anexar(lista: FileList | null) {
    if (!lista || lista.length === 0) return;
    const atual = lerRascunho();
    const nomes = atual.arquivos.map((a) => a.nome);
    const novos: ArquivoRascunho[] = Array.from(lista).map((arquivo) => {
      const nome = nomeUnico(arquivo.name, nomes);
      nomes.push(nome);
      return { id: idLocal(), nome, tipo: "anexo", arquivo };
    });
    mudarRascunho({ arquivos: [...atual.arquivos, ...novos] });
    setErro(null);
  }

  function remover(arquivo: ArquivoRascunho) {
    const atual = lerRascunho();
    mudarRascunho({
      arquivos: atual.arquivos.filter((a) => a.id !== arquivo.id),
      texto: arquivo.tipo === "print" ? removerReferencia(atual.texto, arquivo.nome) : atual.texto,
    });
  }

  async function limpar() {
    if (!vazio) {
      const ok = await confirmar({
        titulo: "Descartar o rascunho?",
        texto: "O título, o texto, os prints e os anexos deste bug serão apagados. Isso não pode ser desfeito.",
        rotuloConfirmar: "Descartar",
        rotuloCancelar: "Continuar editando",
        perigo: true,
      });
      if (!ok) return;
    }
    mudarRascunho(RASCUNHO_VAZIO);
    setErro(null);
    setErroTitulo(null);
  }

  async function enviar() {
    if (envio === "enviando") return;
    const atual = lerRascunho();
    const problema = validarRascunho(atual.titulo, atual.texto, atual.arquivos);
    if (problema) {
      if (atual.titulo.trim() === "") setErroTitulo(problema);
      else setErro(problema);
      return;
    }
    setErro(null);
    setErroTitulo(null);
    setEnvio("enviando");
    try {
      const pacote = await montarPacote(atual.titulo, atual.texto, atual.arquivos);
      const bug = await relatorioBugEnviar(pacote);
      bugEnviado(bug);
      setEnvio("enviado");
      avisar("Bug enviado. Ele fica neste computador até você exportar o relatório.", { tipo: "sucesso" });
      window.clearTimeout(timerRef.current);
      timerRef.current = window.setTimeout(() => setEnvio("parado"), 2400);
    } catch (e: unknown) {
      setEnvio("parado");
      setErro(`Não foi possível enviar o bug: ${mensagemDeErro(e)}. O rascunho continua aqui; tente de novo.`);
    }
  }

  function aoTeclarTexto(evento: KeyboardEvent<HTMLTextAreaElement>) {
    if ((evento.ctrlKey || evento.metaKey) && evento.key === "Enter") {
      evento.preventDefault();
      void enviar();
    }
  }

  return (
    <form
      className="relatorio-formulario"
      noValidate
      onSubmit={(e) => {
        e.preventDefault();
        void enviar();
      }}
    >
      <div className={erroTitulo ? "grupo-campo campo-com-erro" : "grupo-campo"}>
        <label className="rotulo" htmlFor={`${idBase}-titulo`}>
          Título
        </label>
        <input
          id={`${idBase}-titulo`}
          className="campo"
          maxLength={LIMITE_TITULO}
          placeholder="Ex.: O botão Salvar some ao trocar de aba"
          value={rascunho.titulo}
          aria-invalid={erroTitulo ? true : undefined}
          aria-describedby={erroTitulo ? `${idBase}-titulo-erro` : undefined}
          onChange={(e) => {
            mudarRascunho({ titulo: e.target.value });
            if (erroTitulo) setErroTitulo(null);
          }}
        />
        {erroTitulo && (
          <p className="erro-campo" id={`${idBase}-titulo-erro`}>
            {erroTitulo}
          </p>
        )}
      </div>

      <div className="grupo-campo">
        <label className="rotulo" htmlFor={`${idBase}-texto`}>
          O que aconteceu
        </label>
        <p className="legenda" id={`${idBase}-texto-ajuda`}>
          Conte o que você fez, o que esperava e o que apareceu. Cole prints com Ctrl+V; Ctrl+Enter envia.
        </p>
        <ComDitado>
          <textarea
            ref={textoRef}
            id={`${idBase}-texto`}
            className="campo relatorio-texto"
            rows={8}
            aria-describedby={`${idBase}-texto-ajuda`}
            value={rascunho.texto}
            onChange={(e) => mudarRascunho({ texto: e.target.value })}
            onPaste={aoColar}
            onKeyDown={aoTeclarTexto}
          />
        </ComDitado>
        {prints.length > 0 && (
          <ul className="relatorio-prints" aria-label="Prints colados">
            {prints.map((p) => (
              <li key={p.id} className="relatorio-print">
                {previas.get(p.id) ? (
                  <img src={previas.get(p.id)} alt={p.nome} />
                ) : (
                  <ImageOff className="icone-lg" strokeWidth={1.75} aria-hidden />
                )}
                <span className="relatorio-print-nome legenda">{p.nome}</span>
                <button
                  type="button"
                  className="botao-icone-modulo relatorio-print-remover"
                  aria-label={`Remover ${p.nome}`}
                  title={`Remover ${p.nome}`}
                  onClick={() => remover(p)}
                >
                  <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="grupo-campo">
        <span className="rotulo" id={`${idBase}-anexos`}>
          Anexos
        </span>
        {anexos.length > 0 && (
          <ul className="relatorio-anexos" aria-labelledby={`${idBase}-anexos`}>
            {anexos.map((a) => (
              <li key={a.id} className="relatorio-anexo">
                <Paperclip className="icone-sm" strokeWidth={1.75} aria-hidden />
                <span className="relatorio-anexo-nome">{a.nome}</span>
                <span className="legenda">{formatarTamanho(a.arquivo.size)}</span>
                <button
                  type="button"
                  className="botao-icone-modulo"
                  aria-label={`Remover ${a.nome}`}
                  title={`Remover ${a.nome}`}
                  onClick={() => remover(a)}
                >
                  <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                </button>
              </li>
            ))}
          </ul>
        )}
        <div className="linha-botoes">
          <button type="button" className="botao" onClick={() => arquivoRef.current?.click()}>
            <ImagePlus className="icone-sm" strokeWidth={1.75} aria-hidden />
            Anexar arquivos
          </button>
          <input
            ref={arquivoRef}
            type="file"
            multiple
            hidden
            onChange={(e) => {
              anexar(e.target.files);
              e.target.value = "";
            }}
          />
        </div>
        {rascunho.arquivos.length > 0 && (
          <p className="legenda">
            {rascunho.arquivos.length} {rascunho.arquivos.length === 1 ? "arquivo" : "arquivos"}, {formatarTamanho(total)} (até 50 MB cada e
            100 MB no total).
          </p>
        )}
      </div>

      <div className="relatorio-privacidade" role="note">
        <ShieldCheck className="icone-md" strokeWidth={1.75} aria-hidden />
        <p>
          O título e o texto passam pelo mascaramento de segredos, e-mails e URLs ao exportar.{" "}
          <strong>Prints e anexos vão no relatório como estão:</strong> confira se não mostram senhas, tokens ou dados de clientes.
        </p>
      </div>

      {erro && (
        <p className="relatorio-retorno relatorio-retorno-erro" role="alert">
          <TriangleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
          <span>{erro}</span>
        </p>
      )}

      <div className="linha-botoes relatorio-acoes">
        <button
          type="submit"
          className={envio === "enviado" ? "botao botao-primario relatorio-enviado" : "botao botao-primario"}
          disabled={envio === "enviando"}
          aria-busy={envio === "enviando"}
        >
          {envio === "enviando" ? (
            <Loader2 className="icone-sm sessoes-girando" strokeWidth={1.75} aria-hidden />
          ) : envio === "enviado" ? (
            <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
          ) : (
            <Send className="icone-sm" strokeWidth={1.75} aria-hidden />
          )}
          {envio === "enviando" ? "Enviando..." : envio === "enviado" ? "Enviado" : "Enviar"}
        </button>
        <button type="button" className="botao" disabled={vazio || envio === "enviando"} onClick={() => void limpar()}>
          Limpar
        </button>
      </div>
    </form>
  );
}

/** Imagem de um bug já enviado, lida da pasta do relatório. */
function ImagemBug({ id, src, alt }: { id: string; src?: string; alt?: string }) {
  const nome = decodeURI((src ?? "").replace(/^arquivos\//, ""));
  const [url, setUrl] = useState<string | null>(null);
  const [falhou, setFalhou] = useState(false);

  useEffect(() => {
    let ativo = true;
    let criada: string | null = null;
    setUrl(null);
    setFalhou(false);
    if (!src?.startsWith("arquivos/")) {
      setFalhou(true);
      return;
    }
    relatorioBugArquivo(id, nome)
      .then((bytes) => {
        if (!ativo) return;
        criada = URL.createObjectURL(new Blob([bytes]));
        setUrl(criada);
      })
      .catch(() => {
        if (ativo) setFalhou(true);
      });
    return () => {
      ativo = false;
      if (criada) URL.revokeObjectURL(criada);
    };
  }, [id, nome, src]);

  if (falhou) {
    return (
      <span className="relatorio-imagem-estado legenda">
        <ImageOff className="icone-sm" strokeWidth={1.75} aria-hidden />
        Imagem não encontrada: {alt || nome}
      </span>
    );
  }
  if (!url) {
    return (
      <span className="relatorio-imagem-estado legenda">
        <Loader2 className="icone-sm sessoes-girando" strokeWidth={1.75} aria-hidden />
        Carregando imagem...
      </span>
    );
  }
  return <img className="relatorio-imagem" src={url} alt={alt || nome} />;
}

/** Bug já enviado: texto com os prints e a lista de anexos, só para leitura. */
function DetalheBug({ bug }: { bug: Bug }) {
  const anexos = bug.arquivos.filter((a) => a.tipo === "anexo");
  return (
    <article className="relatorio-detalhe">
      <div className="cartao relatorio-detalhe-texto markdown-rendered">
        {bug.texto.trim() ? (
          <Markdown
            remarkPlugins={[remarkGfm]}
            components={{
              img: ({ src, alt }) => <ImagemBug id={bug.id} src={typeof src === "string" ? src : undefined} alt={alt} />,
              a: ({ children }) => <span className="relatorio-link-inerte">{children}</span>,
            }}
          >
            {bug.texto}
          </Markdown>
        ) : (
          <p className="legenda">Sem texto.</p>
        )}
      </div>
      {anexos.length > 0 && (
        <section className="grupo-campo">
          <h2 className="rotulo relatorio-subtitulo">Anexos</h2>
          <ul className="relatorio-anexos">
            {anexos.map((a) => (
              <li key={a.nome} className="relatorio-anexo">
                <FileText className="icone-sm" strokeWidth={1.75} aria-hidden />
                <span className="relatorio-anexo-nome">{a.nome}</span>
                <span className="legenda">{formatarTamanho(a.tamanho)}</span>
              </li>
            ))}
          </ul>
        </section>
      )}
      <p className="legenda">Este bug está guardado neste computador e entra no próximo relatório exportado.</p>
    </article>
  );
}

/** Tela "Reportar bug": formulário de bug novo ou um bug já enviado, e a exportação do relatório. */
export function TelaRelatorio() {
  const { bugs, idEscolhido } = useEstadoRelatorio();
  const [exportando, setExportando] = useState(false);

  useEffect(() => {
    if (bugs === null) carregarBugs();
  }, [bugs]);

  const escolhido = idEscolhido ? (bugs ?? []).find((b) => b.id === idEscolhido) ?? null : null;

  const acoes = (
    <>
      {escolhido && (
        <button type="button" className="botao" onClick={() => escolherBug(null)}>
          <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
          Novo bug
        </button>
      )}
      <button type="button" className="botao" onClick={() => setExportando(true)}>
        <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
        Exportar relatório
      </button>
    </>
  );

  return (
    <div className="tela-estrutura-fixa tela-relatorio">
      <ScreenHeader
        titulo={escolhido ? escolhido.titulo : "Reportar bug"}
        meta={
          escolhido
            ? `Enviado em ${formatarDataHora(escolhido.criado_em)}, versão ${escolhido.versao_app}`
            : "O bug fica só neste computador até você exportar o relatório."
        }
        acoes={acoes}
      />
      <div className="tela-estrutura-corpo-leitura">
        <div className="relatorio-corpo" key={escolhido?.id ?? "novo"}>
          {escolhido ? <DetalheBug bug={escolhido} /> : <FormularioBug />}
        </div>
      </div>
      {exportando && (
        <Modal titulo="Exportar relatório" largura={520} aoFechar={() => setExportando(false)}>
          <PainelExportar />
        </Modal>
      )}
    </div>
  );
}
