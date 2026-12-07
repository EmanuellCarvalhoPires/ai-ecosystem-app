// Visualizador usado quando nenhum outro foi registrado para a extensão:
// mostra o nome, o caminho e o tamanho do arquivo.
import { useEffect, useState } from "react";
import { File } from "lucide-react";
import { cofreArvore } from "../navegacao/apiNavegacao";
import { AcoesArquivo } from "./PartesVisualizador";
import type { PropsVisualizador } from "./visualizadores";

const KB = 1024;
const MB = 1024 * 1024;

/** Tamanho legível: bytes, KB ou MB com uma casa decimal. */
function formatarTamanho(bytes: number): string {
  const umaCasa = (valor: number) =>
    valor.toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  if (bytes < KB) return `${bytes} B`;
  if (bytes < MB) return `${umaCasa(bytes / KB)} KB`;
  return `${umaCasa(bytes / MB)} MB`;
}

/** Último segmento do caminho, com a extensão. */
function nomeDoCaminho(caminho: string): string {
  return caminho.slice(caminho.lastIndexOf("/") + 1);
}

/** Aba de um arquivo sem visualizador próprio. */
export function VisualizadorPadrao({ caminho }: PropsVisualizador) {
  const [tamanho, setTamanho] = useState<number | null>(null);

  // Busca o tamanho uma vez ao montar; sem resposta, o tamanho fica omitido.
  useEffect(() => {
    let ativo = true;
    cofreArvore()
      .then((entradas) => {
        if (!ativo) return;
        const entrada = entradas.find((e) => e.caminho === caminho && !e.eh_pasta);
        setTamanho(entrada ? entrada.tamanho : null);
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
    };
  }, [caminho]);

  return (
    <div className="visualizador-padrao">
      <File aria-hidden />
      <h2>{nomeDoCaminho(caminho)}</h2>
      <p className="legenda mono">{caminho}</p>
      {tamanho !== null && <p className="legenda">{formatarTamanho(tamanho)}</p>}
      <p className="descricao">O app não mostra este tipo de arquivo diretamente.</p>
      <AcoesArquivo caminho={caminho} mostrarRotulos />
    </div>
  );
}
