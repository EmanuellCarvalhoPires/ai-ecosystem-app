// Ganchos de carga dos visualizadores: leitura assíncrona com "tentar de novo" e
// URL de Blob revogada ao desmontar ou trocar de arquivo.
import { useCallback, useEffect, useState } from "react";
import { mensagemDeErro } from "../api";
import { arquivoLerBinario } from "../consultas/apiConsultas";

/** Estado de uma carga: em andamento, com erro ou concluída. */
export type EstadoCarga<T> =
  | { situacao: "carregando" }
  | { situacao: "erro"; mensagem: string }
  | { situacao: "pronto"; valor: T };

interface Resultado<T> {
  chave: string;
  valor?: T;
  erro?: string;
}

/**
 * Executa `carregar` ao montar, ao trocar a chave ou ao pedir de novo. `carregar`
 * precisa ser estável (useCallback) e depender só do que identifica o arquivo.
 */
export function useCarga<T>(
  chaveArquivo: string,
  carregar: () => Promise<T>,
): { estado: EstadoCarga<T>; tentarDeNovo: () => void } {
  const [tentativa, setTentativa] = useState(0);
  const [resultado, setResultado] = useState<Resultado<T> | null>(null);
  const chave = `${chaveArquivo}#${tentativa}`;

  useEffect(() => {
    let ativo = true;
    carregar()
      .then((valor) => {
        if (ativo) setResultado({ chave, valor });
      })
      .catch((erro: unknown) => {
        if (ativo) setResultado({ chave, erro: mensagemDeErro(erro) });
      });
    return () => {
      ativo = false;
    };
  }, [chave, carregar]);

  const tentarDeNovo = useCallback(() => setTentativa((n) => n + 1), []);

  let estado: EstadoCarga<T> = { situacao: "carregando" };
  if (resultado !== null && resultado.chave === chave) {
    estado =
      resultado.erro !== undefined
        ? { situacao: "erro", mensagem: resultado.erro }
        : { situacao: "pronto", valor: resultado.valor as T };
  }
  return { estado, tentarDeNovo };
}

/** Lê os bytes do arquivo e entrega uma URL de Blob do tipo dado; revoga ao trocar ou desmontar. */
export function useUrlBlob(
  caminho: string,
  tipo: string | null,
): { estado: EstadoCarga<string>; tentarDeNovo: () => void } {
  const [tentativa, setTentativa] = useState(0);
  const [resultado, setResultado] = useState<Resultado<string> | null>(null);
  const chave = `${caminho}#${tentativa}`;

  useEffect(() => {
    if (tipo === null) return undefined;
    let ativo = true;
    let url: string | null = null;
    arquivoLerBinario(caminho)
      .then((bytes) => {
        if (!ativo) return;
        url = URL.createObjectURL(new Blob([bytes], { type: tipo }));
        setResultado({ chave, valor: url });
      })
      .catch((erro: unknown) => {
        if (ativo) setResultado({ chave, erro: mensagemDeErro(erro) });
      });
    return () => {
      ativo = false;
      if (url !== null) URL.revokeObjectURL(url);
    };
  }, [caminho, tipo, chave]);

  const tentarDeNovo = useCallback(() => setTentativa((n) => n + 1), []);

  let estado: EstadoCarga<string> = { situacao: "carregando" };
  if (tipo === null) {
    estado = { situacao: "erro", mensagem: "Tipo de arquivo não suportado." };
  } else if (resultado !== null && resultado.chave === chave) {
    estado =
      resultado.erro !== undefined
        ? { situacao: "erro", mensagem: resultado.erro }
        : { situacao: "pronto", valor: resultado.valor as string };
  }
  return { estado, tentarDeNovo };
}
