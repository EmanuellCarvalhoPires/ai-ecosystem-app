// Peças comuns dos visualizadores: cabeçalho do arquivo, ações externas/cópia,
// faixa de somente leitura, bloco de erro com orientação clara e estado de carregamento.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { AppWindow, Check, Copy, FolderOpen, Lock } from "lucide-react";
import {
  arquivoAbrirNoExplorer,
  arquivoAbrirNoSistema,
  executarAcaoExterna,
} from "../casca/menuAbrirNota";
import { cofreArvore } from "../navegacao/apiNavegacao";
import { formatarBytes } from "../formatos";
import { erroDeTamanho } from "./erroTamanho";
import { nomeDoArquivo } from "./grade";

/** Tempo em que o botão "Copiar caminho" confirma a cópia. */
const DURACAO_COPIADO_MS = 2000;

export interface PropsAcoesArquivo {
  caminho: string;
  /** Quando true, exibe o rótulo de texto junto do ícone (ex.: visualizador padrão). */
  mostrarRotulos?: boolean;
  /** Sobrescreve a abertura no app padrão (útil em testes). */
  aoAbrirNoAppPadrao?: (caminho: string) => void | Promise<void>;
  /** Sobrescreve a abertura na pasta do sistema (útil em testes). */
  aoMostrarNaPasta?: (caminho: string) => void | Promise<void>;
  /** Sobrescreve a cópia para a área de transferência (útil em testes). */
  aoCopiarCaminho?: (caminho: string) => void | Promise<void>;
}

/** Ações comuns de qualquer arquivo aberto: abrir no app padrão, mostrar na pasta e copiar caminho. */
export function AcoesArquivo({
  caminho,
  mostrarRotulos = false,
  aoAbrirNoAppPadrao,
  aoMostrarNaPasta,
  aoCopiarCaminho,
}: PropsAcoesArquivo) {
  const [copia, setCopia] = useState<"parado" | "copiado" | "falhou">("parado");
  const temporizadorRef = useRef<number | null>(null);

  useEffect(() => {
    setCopia("parado");
  }, [caminho]);

  useEffect(
    () => () => {
      if (temporizadorRef.current !== null) window.clearTimeout(temporizadorRef.current);
    },
    [],
  );

  function abrirFora() {
    const executar = aoAbrirNoAppPadrao ?? arquivoAbrirNoSistema;
    executarAcaoExterna(() => executar(caminho));
  }

  function mostrarNaPasta() {
    const executar = aoMostrarNaPasta ?? arquivoAbrirNoExplorer;
    executarAcaoExterna(() => executar(caminho));
  }

  async function copiarCaminho() {
    let novo: "copiado" | "falhou" = "copiado";
    try {
      if (aoCopiarCaminho) {
        await aoCopiarCaminho(caminho);
      } else {
        await navigator.clipboard.writeText(caminho);
      }
    } catch {
      novo = "falhou";
    }
    setCopia(novo);
    if (temporizadorRef.current !== null) window.clearTimeout(temporizadorRef.current);
    temporizadorRef.current = window.setTimeout(() => setCopia("parado"), DURACAO_COPIADO_MS);
  }

  const classeBotao = mostrarRotulos ? "botao cabecalho-arquivo-botao" : "botao botao-compacto cabecalho-arquivo-botao";
  const rotuloCopiar =
    copia === "copiado" ? "Caminho copiado" : copia === "falhou" ? "Não copiou o caminho" : "Copiar caminho";
  const textoCopiar =
    copia === "copiado" ? "Copiado" : copia === "falhou" ? "Não copiou" : "Copiar caminho";

  return (
    <div className="cabecalho-arquivo-acoes" role="group" aria-label="Ações do arquivo">
      <button
        type="button"
        className={classeBotao}
        aria-label="Abrir no app padrão"
        title="Abrir no app padrão"
        onClick={abrirFora}
      >
        <AppWindow aria-hidden className="icone-sm" strokeWidth={1.75} />
        {mostrarRotulos && <span>Abrir no app padrão</span>}
      </button>
      <button
        type="button"
        className={classeBotao}
        aria-label="Mostrar na pasta"
        title="Mostrar na pasta"
        onClick={mostrarNaPasta}
      >
        <FolderOpen aria-hidden className="icone-sm" strokeWidth={1.75} />
        {mostrarRotulos && <span>Mostrar na pasta</span>}
      </button>
      <button
        type="button"
        className={classeBotao}
        aria-label={rotuloCopiar}
        title={rotuloCopiar}
        data-copiado={copia === "copiado" ? "true" : undefined}
        onClick={() => void copiarCaminho()}
      >
        {copia === "copiado" ? (
          <Check aria-hidden className="icone-sm" strokeWidth={1.75} />
        ) : (
          <Copy aria-hidden className="icone-sm" strokeWidth={1.75} />
        )}
        {mostrarRotulos && <span>{textoCopiar}</span>}
      </button>
      <span className="visualmente-oculto" role="status">
        {copia === "copiado"
          ? "Caminho copiado."
          : copia === "falhou"
            ? "Não foi possível copiar o caminho."
            : ""}
      </span>
    </div>
  );
}

/** Cabeçalho comum: ícone, nome, caminho truncável, tamanho, somente leitura e ações do arquivo. */
export function CabecalhoArquivo({
  caminho,
  icone,
  somenteLeitura,
}: {
  caminho: string;
  icone: ReactNode;
  somenteLeitura?: boolean;
}) {
  const [tamanho, setTamanho] = useState<{ caminho: string; bytes: number } | null>(null);

  // O tamanho vem da árvore do cofre; sem resposta, fica omitido.
  useEffect(() => {
    let ativo = true;
    cofreArvore()
      .then((entradas) => {
        if (!ativo) return;
        const entrada = entradas.find((e) => e.caminho === caminho && !e.eh_pasta);
        setTamanho(entrada ? { caminho, bytes: entrada.tamanho } : null);
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
    };
  }, [caminho]);

  return (
    <header className="cabecalho-arquivo">
      {icone}
      <h2>{nomeDoArquivo(caminho)}</h2>
      <span className="legenda mono cabecalho-arquivo-caminho" title={caminho}>
        {caminho}
      </span>
      {tamanho !== null && tamanho.caminho === caminho && (
        <span className="legenda cabecalho-arquivo-meta">{formatarBytes(tamanho.bytes)}</span>
      )}
      {somenteLeitura && (
        <span className="legenda cabecalho-arquivo-leitura">
          <Lock aria-hidden className="icone-sm" strokeWidth={1.75} />
          Somente leitura
        </span>
      )}
      <AcoesArquivo caminho={caminho} />
    </header>
  );
}

/** Faixa discreta que avisa que o arquivo é aberto apenas para consulta. */
export function FaixaSomenteLeitura() {
  return (
    <div className="faixa-somente-leitura">
      <Lock aria-hidden className="icone-sm" />
      <span>Somente leitura no app.</span>
    </div>
  );
}

/** Explica erros técnicos comuns em português claro. */
function explicarErroArquivo(mensagem: string): { resumo: string; detalhe: string | null } {
  if (/DOCX inv[áa]lido/i.test(mensagem)) {
    return {
      resumo:
        "Não foi possível abrir este documento. O arquivo pode estar corrompido ou não ser um .docx válido.",
      detalhe: mensagem,
    };
  }
  if (/XLSX inv[áa]lido/i.test(mensagem)) {
    return {
      resumo:
        "Não foi possível abrir esta planilha. O arquivo pode estar corrompido ou não ser um .xlsx válido.",
      detalhe: mensagem,
    };
  }
  if (/PDF inv[áa]lido/i.test(mensagem)) {
    return {
      resumo:
        "Não foi possível extrair o texto deste PDF. O arquivo pode estar protegido ou corrompido.",
      detalhe: mensagem,
    };
  }
  return { resumo: mensagem, detalhe: null };
}

/** Erro de carga com explicação clara, limite de tamanho e botão para tentar de novo. */
export function ErroCarga({
  mensagem,
  aoTentarDeNovo,
}: {
  mensagem: string;
  aoTentarDeNovo: () => void;
}) {
  const { resumo, detalhe } = explicarErroArquivo(mensagem);
  return (
    <div className="erro-carga">
      <p className="erro" role="alert">
        {resumo}
      </p>
      {detalhe !== null && <p className="legenda">Detalhe técnico: {detalhe}</p>}
      {erroDeTamanho(mensagem) && (
        <p className="legenda">O limite de tamanho para abrir este tipo de arquivo é de 50 MB.</p>
      )}
      <button type="button" className="botao" onClick={aoTentarDeNovo}>
        Tentar de novo
      </button>
    </div>
  );
}

/** Texto de espera enquanto o arquivo carrega. */
export function Carregando() {
  return <p className="legenda">Carregando…</p>;
}
