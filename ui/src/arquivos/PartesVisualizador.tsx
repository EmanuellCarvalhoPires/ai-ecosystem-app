// Peças comuns dos visualizadores: cabeçalho do arquivo, faixa de somente leitura,
// bloco de erro com orientação clara e estado de carregamento.
import { useEffect, useState, type ReactNode } from "react";
import { Lock } from "lucide-react";
import { cofreArvore } from "../navegacao/apiNavegacao";
import { formatarBytes } from "../formatos";
import { erroDeTamanho } from "./erroTamanho";
import { nomeDoArquivo } from "./grade";

/** Cabeçalho comum: ícone, nome, caminho truncável e, quando conhecido, o tamanho. */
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
          <Lock aria-hidden className="icone-sm" />
          Somente leitura
        </span>
      )}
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
