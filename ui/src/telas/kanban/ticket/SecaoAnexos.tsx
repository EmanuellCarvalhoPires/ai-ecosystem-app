import { useEffect, useRef, useState } from "react";
import {
  File as IconeFilePadrao,
  FileArchive,
  FileAudio,
  FileCode,
  FileSpreadsheet,
  FileText,
  FileVideo,
  Image,
  Paperclip,
  Presentation,
  X,
} from "lucide-react";
import { mensagemDeErro } from "../../../api";
import { avisar, remover as removerAviso } from "../../comum/avisos";
import { confirmar } from "../../comum/Modal";
import {
  kanbanAbrirAnexo,
  kanbanLerAnexo,
  kanbanTicket,
  type Anexo,
  type Ticket,
} from "../apiKanban";
import { anexarComHistorico, removerAnexoComHistorico } from "../acoesKanban";
import { useKanban } from "../ContextoKanban";
import { ehImagem, mimeDeImagem, nomeArquivoParaAnexar } from "./vinculos";

/** Envia uma lista de arquivos para anexar ao ticket, com progresso e aviso por falha. */
export async function anexarArquivos(
  caminhoTicket: string,
  caminhoQuadro: string,
  arquivos: readonly File[],
): Promise<Ticket | null> {
  if (arquivos.length === 0) return null;
  const total = arquivos.length;
  const agora = new Date();
  const idProgresso =
    total > 1
      ? avisar(`Anexando 1 de ${total}…`, { tipo: "progresso", progresso: 0 })
      : undefined;

  let ok = 0;
  let ultimo: Ticket | null = null;
  // Anexos de antes de cada envio: é por eles que o histórico acha o arquivo criado (AIE-91).
  let anexosAntes: readonly Anexo[] =
    (await kanbanTicket(caminhoTicket, caminhoQuadro).catch(() => null))?.attachments ?? [];

  for (let i = 0; i < total; i++) {
    const original = arquivos[i];
    const nome = nomeArquivoParaAnexar(original.name, original.type, i, agora);
    const arquivo =
      nome === original.name
        ? original
        : new File([original], nome, { type: original.type || "image/png" });

    if (idProgresso) {
      avisar(`Anexando ${i + 1} de ${total}…`, {
        id: idProgresso,
        tipo: "progresso",
        progresso: Math.round(((i + 1) / total) * 100),
      });
    }

    try {
      ultimo = await anexarComHistorico(caminhoTicket, caminhoQuadro, arquivo, anexosAntes);
      anexosAntes = ultimo.attachments ?? [];
      ok++;
    } catch (err) {
      avisar(`Não foi possível anexar ${nome}: ${mensagemDeErro(err)}`, {
        tipo: "erro",
        duracaoMs: 8000,
      });
    }
  }

  if (idProgresso) {
    removerAviso(idProgresso);
  }

  if (ok > 0) {
    avisar(ok === 1 ? "Arquivo anexado." : `${ok} arquivos anexados.`, { tipo: "sucesso" });
  }

  return ultimo;
}

function IconeArquivo({ nome }: { nome: string }) {
  const ext = nome.split(".").pop()?.toLowerCase() ?? "";
  switch (ext) {
    case "pdf":
    case "doc":
    case "docx":
    case "txt":
    case "md":
      return <FileText size={20} strokeWidth={1.75} aria-hidden />;
    case "xls":
    case "xlsx":
    case "csv":
      return <FileSpreadsheet size={20} strokeWidth={1.75} aria-hidden />;
    case "ppt":
    case "pptx":
      return <Presentation size={20} strokeWidth={1.75} aria-hidden />;
    case "zip":
    case "rar":
    case "7z":
      return <FileArchive size={20} strokeWidth={1.75} aria-hidden />;
    case "mp3":
    case "wav":
      return <FileAudio size={20} strokeWidth={1.75} aria-hidden />;
    case "mp4":
    case "mov":
      return <FileVideo size={20} strokeWidth={1.75} aria-hidden />;
    case "json":
    case "js":
    case "ts":
    case "py":
    case "html":
    case "css":
      return <FileCode size={20} strokeWidth={1.75} aria-hidden />;
    default:
      return <IconeFilePadrao size={20} strokeWidth={1.75} aria-hidden />;
  }
}

export interface EstadoLightbox {
  src: string;
  nome: string;
  abridor: HTMLElement | null;
}

export interface PropsLightboxAnexo {
  estado: EstadoLightbox;
  aoFechar: () => void;
}

/** Visualizador ampliado de imagem dentro do modal do ticket (`z-index: 90`). */
export function LightboxAnexo({ estado, aoFechar }: PropsLightboxAnexo) {
  const imgRef = useRef<HTMLImageElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const aoFecharRef = useRef(aoFechar);
  aoFecharRef.current = aoFechar;

  useEffect(() => {
    closeRef.current?.focus();
    function aoTeclar(e: KeyboardEvent) {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      if (document.querySelector(".fundo-modal")) return;
      e.preventDefault();
      e.stopPropagation();
      aoFecharRef.current();
    }
    window.addEventListener("keydown", aoTeclar, true);
    return () => {
      window.removeEventListener("keydown", aoTeclar, true);
      if (estado.abridor && estado.abridor.isConnected) {
        estado.abridor.focus();
      }
    };
  }, [estado.abridor]);

  return (
    <div
      className="ai-kanban-lightbox"
      role="dialog"
      aria-modal="true"
      aria-label={estado.nome}
      onClick={(e) => {
        e.stopPropagation();
        if (e.target !== imgRef.current) aoFechar();
      }}
    >
      <img
        ref={imgRef}
        className="ai-kanban-lightbox-img"
        src={estado.src}
        alt={estado.nome}
      />
      <div className="ai-kanban-lightbox-caption">{estado.nome}</div>
      <button
        ref={closeRef}
        type="button"
        className="ai-kanban-modal-icon-btn ai-kanban-lightbox-close"
        aria-label="Fechar"
        title="Fechar"
        onClick={(e) => {
          e.stopPropagation();
          aoFechar();
        }}
      >
        <X size={17} strokeWidth={1.75} aria-hidden />
      </button>
    </div>
  );
}

export interface PropsSecaoAnexos {
  ticket: Ticket;
  caminhoQuadro: string;
  aoAdotarTicket: (ticket: Ticket) => void;
  aoAbrirLightbox: (estado: EstadoLightbox) => void;
}

/** Seção de anexos do ticket com miniaturas de imagem (Blob URL revogada), abrir e remover. */
export function SecaoAnexos({ ticket, caminhoQuadro, aoAdotarTicket, aoAbrirLightbox }: PropsSecaoAnexos) {
  const { editavel, recarregar } = useKanban();
  const [miniaturas, setMiniaturas] = useState<Record<string, string>>({});

  const anexos = ticket.attachments ?? [];
  const chaveAnexos = anexos.map((a) => `${a.path}:${a.name}`).join("|");

  useEffect(() => {
    let ativo = true;
    const criadas: string[] = [];
    const imagens = anexos.filter((att) => ehImagem(att.path) || ehImagem(att.name));

    if (imagens.length === 0) {
      setMiniaturas({});
      return;
    }

    setMiniaturas({});
    void Promise.all(
      imagens.map(async (att) => {
        try {
          const bytes = await kanbanLerAnexo(att.path);
          if (!ativo) return null;
          const blob = new Blob([bytes], { type: mimeDeImagem(att.name || att.path) });
          const url = URL.createObjectURL(blob);
          criadas.push(url);
          return [att.path, url] as const;
        } catch {
          return null;
        }
      }),
    ).then((pares) => {
      if (!ativo) return;
      const mapa: Record<string, string> = {};
      for (const par of pares) {
        if (par) mapa[par[0]] = par[1];
      }
      setMiniaturas(mapa);
    });

    return () => {
      ativo = false;
      for (const url of criadas) {
        URL.revokeObjectURL(url);
      }
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chaveAnexos]);

  async function abrirAnexo(caminhoAnexo: string) {
    try {
      await kanbanAbrirAnexo(caminhoAnexo);
    } catch (err) {
      avisar(`Não foi possível abrir o arquivo: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  async function removerAnexo(att: Anexo) {
    if (!editavel) return;
    const ok = await confirmar({
      titulo: "Confirmar exclusão",
      texto: `Remover o anexo "${att.name}"? O arquivo será apagado.`,
      rotuloConfirmar: "Remover",
      perigo: true,
    });
    if (!ok) return;

    try {
      const atualizado = await removerAnexoComHistorico(ticket.filePath, caminhoQuadro, att);
      aoAdotarTicket(atualizado);
      await recarregar();
    } catch (err) {
      avisar(`Não foi possível concluir: ${mensagemDeErro(err)}`, { tipo: "erro" });
    }
  }

  return (
    <div
      className={`ai-kanban-section ai-kanban-attachments-section${
        anexos.length === 0 ? " is-empty" : ""
      }`}
    >
      <div className="ai-kanban-section-header-row">
        <div className="ai-kanban-section-header">
          <span className="ai-kanban-section-icon" aria-hidden>
            <Paperclip size={18} strokeWidth={1.75} />
          </span>
          <span>Anexos</span>
        </div>
      </div>

      <div className="ai-kanban-section-body">
        <div className="ai-kanban-attachments">
          {anexos.map((att) => {
            const ehImg = ehImagem(att.path) || ehImagem(att.name);
            const src = ehImg ? miniaturas[att.path] : undefined;

            return (
              <div key={att.path} className="ai-kanban-attachment">
                {ehImg ? (
                  <button
                    type="button"
                    className="ai-kanban-attachment-thumb is-image"
                    aria-label={`Ampliar imagem: ${att.name}`}
                    title="Ampliar imagem"
                    disabled={!src}
                    onClick={(e) => {
                      if (src) {
                        aoAbrirLightbox({ src, nome: att.name, abridor: e.currentTarget });
                      }
                    }}
                  >
                    {src ? (
                      <img src={src} alt={att.name} loading="lazy" />
                    ) : (
                      <Image size={20} strokeWidth={1.75} aria-hidden />
                    )}
                  </button>
                ) : (
                  <div className="ai-kanban-attachment-thumb">
                    <IconeArquivo nome={att.name} />
                  </div>
                )}

                <div className="ai-kanban-attachment-info">
                  <div className="ai-kanban-attachment-name" title={att.name}>
                    {att.name}
                  </div>
                  <div className="ai-kanban-attachment-size" />
                </div>

                <div className="ai-kanban-attachment-actions">
                  <button
                    type="button"
                    className="ai-kanban-btn-secondary ai-kanban-btn-sm"
                    onClick={() => void abrirAnexo(att.path)}
                  >
                    Abrir
                  </button>
                  {editavel && (
                    <button
                      type="button"
                      className="ai-kanban-btn-secondary ai-kanban-btn-sm"
                      onClick={() => void removerAnexo(att)}
                    >
                      Remover
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>

        {anexos.length === 0 && (
          <div className="ai-kanban-empty-hint">Solte para anexar ao ticket</div>
        )}
      </div>
    </div>
  );
}
