// Edição de uma nota adesiva com salvamento automático (debounce), aviso de conflito com o disco
// e título separado do corpo. Reaproveitável na janela flutuante, junto com `EditorSticky`.
// O componente que usa deve ter `key={nota.id}`: o estado vale para uma nota só.
import { useCallback, useEffect, useRef, useState } from "react";
import { mensagemDeErro } from "../../api";
import { registrarEditor } from "../../editor/registroEditores";
import { ehConflito, stickyListar, stickySalvar, type NotaAdesiva } from "./apiSticky";
import { juntarTitulo, separarTitulo, type PartesCorpo } from "./notasLogica";
import {
  decidirMudancaExterna,
  ESPERA_SALVAR_MS,
  situacaoParaCasca,
  type SituacaoSalvamento,
} from "./salvamentoSticky";

export interface EdicaoNota {
  /** Título (primeira linha do arquivo), editado no cabeçalho. */
  titulo: string;
  /** Texto que o editor mostra (o corpo sem a linha do título) quando a `revisao` muda. */
  textoInicial: string;
  /** Aumenta quando o texto do editor precisa ser trocado de fora (recarregar, mudança do disco). */
  revisao: number;
  situacao: SituacaoSalvamento;
  /** Hora do último salvamento ou da leitura (versão do disco que conhecemos). */
  atualizadaEm: string;
  /** Mensagem do último erro de salvamento. */
  erro: string | null;
  /** Versão do disco que apareceu durante a edição; não nulo = mostrar o aviso de conflito. */
  conflitoDisco: NotaAdesiva | null;
  aoMudarTexto: (texto: string) => void;
  aoMudarTitulo: (titulo: string) => void;
  salvarAgora: () => Promise<boolean>;
  /** Descarta a edição e mostra a versão do disco. */
  recarregar: () => Promise<void>;
  /** Mantém a edição: substitui o arquivo no próximo salvamento. */
  manterMinha: () => Promise<void>;
}

export function useEdicaoNota(nota: NotaAdesiva): EdicaoNota {
  const [partes, setPartes] = useState<PartesCorpo>(() => separarTitulo(nota.corpo));
  const [revisao, setRevisao] = useState(0);
  const [situacao, setSituacao] = useState<SituacaoSalvamento>("salvo");
  const [atualizadaEm, setAtualizadaEm] = useState(nota.atualizada_em);
  const [erro, setErro] = useState<string | null>(null);
  const [conflitoDisco, setConflitoDisco] = useState<NotaAdesiva | null>(null);
  const [textoInicial, setTextoInicial] = useState(() => separarTitulo(nota.corpo).resto);

  // Espelhos para os callbacks assíncronos e o desmonte lerem sempre o valor mais novo.
  const partesRef = useRef(partes);
  const situacaoRef = useRef(situacao);
  const versaoRef = useRef(nota.atualizada_em);
  const corpoConhecidoRef = useRef(nota.corpo);
  const edicoesRef = useRef(0);
  const temporizador = useRef<number | undefined>(undefined);
  const salvandoRef = useRef<Promise<boolean> | null>(null);
  const idRef = useRef(nota.id);

  const mudarSituacao = useCallback((nova: SituacaoSalvamento) => {
    situacaoRef.current = nova;
    setSituacao(nova);
  }, []);

  const salvarAgora = useCallback(async (): Promise<boolean> => {
    window.clearTimeout(temporizador.current);
    if (salvandoRef.current !== null) {
      await salvandoRef.current;
    }
    const atual = situacaoRef.current;
    if (atual === "conflito") return false;
    if (atual === "salvo") return true;
    const corpo = juntarTitulo(partesRef.current);
    const edicoesAoEnviar = edicoesRef.current;
    mudarSituacao("salvando");
    const tentativa = (async () => {
      try {
        const salva = await stickySalvar(idRef.current, corpo, versaoRef.current);
        versaoRef.current = salva.atualizada_em;
        corpoConhecidoRef.current = corpo;
        setAtualizadaEm(salva.atualizada_em);
        setErro(null);
        if (edicoesRef.current === edicoesAoEnviar) {
          mudarSituacao("salvo");
        } else {
          mudarSituacao("sujo");
          temporizador.current = window.setTimeout(() => void salvarAgora(), ESPERA_SALVAR_MS);
        }
        return true;
      } catch (e) {
        setErro(mensagemDeErro(e));
        mudarSituacao(ehConflito(e) ? "conflito" : "erro");
        return false;
      }
    })();
    salvandoRef.current = tentativa;
    const ok = await tentativa;
    salvandoRef.current = null;
    return ok;
  }, [mudarSituacao]);

  const marcarEdicao = useCallback(() => {
    edicoesRef.current += 1;
    if (situacaoRef.current === "conflito") return;
    if (situacaoRef.current !== "salvando") mudarSituacao("sujo");
    window.clearTimeout(temporizador.current);
    temporizador.current = window.setTimeout(() => void salvarAgora(), ESPERA_SALVAR_MS);
  }, [mudarSituacao, salvarAgora]);

  const aoMudarTexto = useCallback(
    (texto: string) => {
      if (texto === partesRef.current.resto) return;
      partesRef.current = { ...partesRef.current, resto: texto };
      marcarEdicao();
    },
    [marcarEdicao],
  );

  const aoMudarTitulo = useCallback(
    (titulo: string) => {
      const proximas = { ...partesRef.current, titulo };
      partesRef.current = proximas;
      setPartes(proximas);
      marcarEdicao();
    },
    [marcarEdicao],
  );

  /** Troca o texto e o título pelos de uma nota do disco. */
  const aplicarDoDisco = useCallback(
    (doDisco: NotaAdesiva) => {
      const novas = separarTitulo(doDisco.corpo);
      partesRef.current = novas;
      setPartes(novas);
      setTextoInicial(novas.resto);
      setRevisao((r) => r + 1);
      versaoRef.current = doDisco.atualizada_em;
      corpoConhecidoRef.current = doDisco.corpo;
      setAtualizadaEm(doDisco.atualizada_em);
      setConflitoDisco(null);
      setErro(null);
      mudarSituacao("salvo");
    },
    [mudarSituacao],
  );

  // Chegou uma versão da nota (evento do backend ou recarga da lista): ignora, aplica ou avisa.
  useEffect(() => {
    const decisao = decidirMudancaExterna({
      situacao: situacaoRef.current,
      versaoConhecida: versaoRef.current,
      versaoDisco: nota.atualizada_em,
      corpoLocal: juntarTitulo(partesRef.current),
      corpoDisco: nota.corpo,
      corpoConhecido: corpoConhecidoRef.current,
    });
    if (decisao === "aplicar") {
      aplicarDoDisco(nota);
    } else if (decisao === "conflito") {
      window.clearTimeout(temporizador.current);
      setConflitoDisco(nota);
      mudarSituacao("conflito");
    } else if (nota.corpo === juntarTitulo(partesRef.current) || nota.corpo === corpoConhecidoRef.current) {
      // O disco tem o nosso texto ou só mudou cor/arquivada: acompanha a versão.
      versaoRef.current = nota.atualizada_em;
      corpoConhecidoRef.current = nota.corpo;
      setAtualizadaEm(nota.atualizada_em);
    }
  }, [nota, aplicarDoDisco, mudarSituacao]);

  /** Versão do disco: a que chegou durante a edição ou, se o salvamento falhou antes, uma leitura nova. */
  const obterDoDisco = useCallback(async (): Promise<NotaAdesiva | null> => {
    if (conflitoDisco !== null) return conflitoDisco;
    try {
      return (await stickyListar()).find((n) => n.id === idRef.current) ?? null;
    } catch (e) {
      setErro(mensagemDeErro(e));
      return null;
    }
  }, [conflitoDisco]);

  const recarregar = useCallback(async () => {
    const doDisco = await obterDoDisco();
    if (doDisco !== null) aplicarDoDisco(doDisco);
  }, [obterDoDisco, aplicarDoDisco]);

  const manterMinha = useCallback(async () => {
    const doDisco = await obterDoDisco();
    if (doDisco === null) return;
    versaoRef.current = doDisco.atualizada_em;
    corpoConhecidoRef.current = doDisco.corpo;
    setConflitoDisco(null);
    setErro(null);
    mudarSituacao("sujo");
    void salvarAgora();
  }, [obterDoDisco, mudarSituacao, salvarAgora]);

  // A casca salva as notas abertas ao fechar a aba ou sair do app.
  useEffect(() => {
    return registrarEditor(nota.caminho, {
      salvarAgora,
      situacao: () => situacaoParaCasca(situacaoRef.current),
      focar: () => undefined,
      irPara: () => false,
    });
  }, [nota.caminho, salvarAgora]);

  // Ao desmontar (voltar ao mural, trocar de nota), grava o que ficou pendente.
  useEffect(() => {
    const id = idRef.current;
    return () => {
      window.clearTimeout(temporizador.current);
      if (situacaoRef.current === "sujo" || situacaoRef.current === "erro") {
        void stickySalvar(id, juntarTitulo(partesRef.current), versaoRef.current).catch(() => undefined);
      }
    };
  }, []);

  return {
    titulo: partes.titulo,
    textoInicial,
    revisao,
    situacao,
    atualizadaEm,
    erro,
    conflitoDisco,
    aoMudarTexto,
    aoMudarTitulo,
    salvarAgora,
    recarregar,
    manterMinha,
  };
}
