import { useEffect, useRef, useState } from "react";
import { Check, Copy, Eye, EyeOff, FileArchive, FolderOpen, X } from "lucide-react";
import { mensagemDeErro } from "../api";
import {
  abrirPastaDocumento,
  aoGerarDocumento,
  descartarEntregaDocumento,
  listarEntregasDocumentos,
  type EntregaDocumento,
} from "../editor/apiExportacao";

const MASCARA_SENHA = "••••••••••••";
const DURACAO_COPIADO_MS = 2000;

function nomeArquivo7z(entrega: EntregaDocumento): string {
  const partes = entrega.caminho_7z.split(/[\\/]/).filter((p) => p.length > 0);
  return partes[partes.length - 1] ?? `${entrega.nome_arquivo}.7z`;
}

async function copiarTexto(texto: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(texto);
    return true;
  } catch {
    const campo = document.createElement("textarea");
    campo.value = texto;
    campo.setAttribute("readonly", "");
    campo.style.position = "fixed";
    campo.style.opacity = "0";
    document.body.appendChild(campo);
    campo.select();
    try {
      return document.execCommand("copy");
    } catch {
      return false;
    } finally {
      campo.remove();
    }
  }
}

/**
 * Card flutuante discreto no canto inferior direito que exibe a senha temporária de documentos
 * `.7z` gerados com valores do cofre (via MCP `fill_document` ou tela Segredos).
 * Desaparece automaticamente ao travar o cofre.
 */
export function AvisoDocumentoGerado({ segredosDestravados }: { segredosDestravados: boolean }) {
  const [entregas, setEntregas] = useState<EntregaDocumento[]>([]);
  const [reveladas, setReveladas] = useState<Record<string, boolean>>({});
  const [copiadas, setCopiadas] = useState<Record<string, boolean>>({});
  const [erros, setErros] = useState<Record<string, string>>({});
  const timersRef = useRef<Map<string, number>>(new Map());

  useEffect(() => {
    const timers = timersRef.current;
    return () => {
      for (const t of timers.values()) window.clearTimeout(t);
      timers.clear();
    };
  }, []);

  useEffect(() => {
    if (!segredosDestravados) {
      setEntregas([]);
      setReveladas({});
      setCopiadas({});
      setErros({});
      for (const t of timersRef.current.values()) window.clearTimeout(t);
      timersRef.current.clear();
      return;
    }

    let ativo = true;
    let parar: (() => void) | null = null;

    listarEntregasDocumentos()
      .then((lista) => {
        if (!ativo) return;
        setEntregas(lista);
      })
      .catch(() => undefined);

    aoGerarDocumento((nova) => {
      if (!ativo) return;
      setEntregas((atual) => {
        if (atual.some((e) => e.id === nova.id)) return atual;
        return [...atual, nova];
      });
    })
      .then((unlisten) => {
        if (ativo) parar = unlisten;
        else unlisten();
      })
      .catch(() => undefined);

    return () => {
      ativo = false;
      parar?.();
    };
  }, [segredosDestravados]);

  if (!segredosDestravados || entregas.length === 0) return null;

  function alternarRevelar(id: string) {
    setReveladas((atual) => ({ ...atual, [id]: !atual[id] }));
  }

  async function aoCopiarSenha(entrega: EntregaDocumento) {
    const ok = await copiarTexto(entrega.senha);
    if (!ok) {
      setErros((atual) => ({ ...atual, [entrega.id]: "Não foi possível copiar a senha." }));
      return;
    }
    setErros((atual) => {
      if (!(entrega.id in atual)) return atual;
      const resto = { ...atual };
      delete resto[entrega.id];
      return resto;
    });
    setCopiadas((atual) => ({ ...atual, [entrega.id]: true }));
    const anterior = timersRef.current.get(entrega.id);
    if (anterior !== undefined) window.clearTimeout(anterior);
    const timer = window.setTimeout(() => {
      setCopiadas((atual) => ({ ...atual, [entrega.id]: false }));
      timersRef.current.delete(entrega.id);
    }, DURACAO_COPIADO_MS);
    timersRef.current.set(entrega.id, timer);
  }

  async function aoAbrirPasta(entrega: EntregaDocumento) {
    try {
      await abrirPastaDocumento(entrega.caminho_7z);
    } catch (e) {
      setErros((atual) => ({ ...atual, [entrega.id]: mensagemDeErro(e) }));
    }
  }

  async function aoDescartar(id: string) {
    try {
      await descartarEntregaDocumento(id);
    } catch {
      // Mesmo se o cofre já tiver sido fechado entre o clique e o retorno, remove da tela.
    }
    setEntregas((atual) => atual.filter((e) => e.id !== id));
    setReveladas((atual) => {
      const resto = { ...atual };
      delete resto[id];
      return resto;
    });
    setCopiadas((atual) => {
      const resto = { ...atual };
      delete resto[id];
      return resto;
    });
    setErros((atual) => {
      const resto = { ...atual };
      delete resto[id];
      return resto;
    });
  }

  return (
    <aside
      className="aviso-documento-doca"
      role="region"
      aria-label="Documentos protegidos gerados"
      aria-live="polite"
    >
      {entregas.map((entrega) => {
        const revelada = reveladas[entrega.id] === true;
        const copiada = copiadas[entrega.id] === true;
        const nome7z = nomeArquivo7z(entrega);
        const erro = erros[entrega.id];
        const resumoTrocadas =
          entrega.trocadas === 1 ? "1 variável trocada" : `${entrega.trocadas} variáveis trocadas`;

        return (
          <article key={entrega.id} className="aviso-documento-cartao">
            <div className="aviso-documento-cabecalho">
              <span className="aviso-documento-icone" aria-hidden>
                <FileArchive className="icone-md" strokeWidth={1.75} />
              </span>
              <div className="aviso-documento-titulo-bloco">
                <strong className="aviso-documento-nome" title={entrega.caminho_7z}>
                  {nome7z}
                </strong>
                <span className="aviso-documento-meta">
                  {resumoTrocadas} · {entrega.formato.toUpperCase()}
                </span>
              </div>
              <button
                type="button"
                className="botao botao-compacto aviso-documento-fechar"
                aria-label={`Descartar aviso de ${nome7z}`}
                title="Descartar"
                onClick={() => void aoDescartar(entrega.id)}
              >
                <X className="icone-sm" strokeWidth={1.75} aria-hidden />
              </button>
            </div>

            <div className="aviso-documento-senha-linha">
              <code
                className="mono aviso-documento-senha"
                aria-label={revelada ? "Senha do arquivo" : "Senha oculta"}
              >
                {revelada ? entrega.senha : MASCARA_SENHA}
              </code>
              <button
                type="button"
                className="botao botao-compacto"
                aria-label={revelada ? "Ocultar senha" : "Revelar senha"}
                aria-pressed={revelada}
                title={revelada ? "Ocultar senha" : "Revelar senha"}
                onClick={() => alternarRevelar(entrega.id)}
              >
                {revelada ? (
                  <EyeOff className="icone-sm" strokeWidth={1.75} aria-hidden />
                ) : (
                  <Eye className="icone-sm" strokeWidth={1.75} aria-hidden />
                )}
              </button>
            </div>

            {erro && (
              <p className="erro aviso-documento-erro" role="alert">
                {erro}
              </p>
            )}

            <div className="aviso-documento-acoes">
              <button
                type="button"
                className="botao botao-primario botao-compacto"
                onClick={() => void aoCopiarSenha(entrega)}
              >
                {copiada ? (
                  <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                ) : (
                  <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                )}
                {copiada ? "Copiada" : "Copiar senha"}
              </button>
              <button
                type="button"
                className="botao botao-compacto"
                onClick={() => void aoAbrirPasta(entrega)}
              >
                <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
                Abrir pasta
              </button>
              <button
                type="button"
                className="botao botao-compacto"
                onClick={() => void aoDescartar(entrega.id)}
              >
                Descartar
              </button>
            </div>
          </article>
        );
      })}
    </aside>
  );
}
