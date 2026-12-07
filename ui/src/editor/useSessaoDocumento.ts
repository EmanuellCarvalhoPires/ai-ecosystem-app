// Hook fino de React que adapta `SessaoDocumento` (de `./salvamento`) ao ciclo
// de vida do componente: assina o estado com `useArmazem`, conecta `visibilitychange`,
// `ativo` e o registro do editor na casca.
import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { useArmazem } from "../estado/armazem";
import { registrarEditor, type ControleEditor } from "./registroEditores";
import {
  criarSessaoDocumento,
  estadoInicial,
  type AdaptadorArmazenamentoDocumento,
  type DocumentoLido,
  type EstadoSalvamento,
  type SessaoDocumento,
  type Situacao,
} from "./salvamento";

export interface DocumentoSessao extends DocumentoLido {
  caminho: string;
}

export type OrigemSalvamento = "manual" | "visibilidade" | "inativo" | "fechar";

export interface OpcoesUseSessaoDocumento {
  documento: DocumentoSessao | null;
  ativo: boolean;
  adaptador: AdaptadorArmazenamentoDocumento;
  obterTextoAtual: () => string;
  obterTextoAoEncerrar?: () => string | undefined;
  aoAplicarTextoDoDisco: (texto: string, somenteLeitura: boolean) => void;
  aoLocalizarMovida?: (novoCaminho: string, caminhoAntigo: string) => void;
  aoGravar?: (textoEnviado: string, novaVersao: string) => void;
  aoAvisar?: (mensagem: string) => void;
  aoMudarSituacao?: (caminho: string, situacao: Situacao) => void;
  podeSalvarAgora?: () => boolean;
  podeRecarregarAutomaticamente?: () => boolean;
  prepararSalvamento?: (origem: OrigemSalvamento) => boolean | void;
  registro?: {
    caminho: string;
    pronto: boolean;
    controle: () => Omit<ControleEditor, "salvarAgora" | "situacao">;
  };
}

export interface RetornoUseSessaoDocumento {
  estado: EstadoSalvamento;
  situacao: Situacao;
  sessao: SessaoDocumento;
  notificarEdicao: () => void;
  salvarAgora: (fechando?: boolean) => Promise<boolean>;
  conferirDisco: () => Promise<void>;
  recarregarDoDisco: (soSemEdicao?: boolean) => Promise<boolean>;
  manterMinhaVersao: () => Promise<boolean>;
  salvarComoCopia: () => Promise<string | null>;
}

const ESTADO_VAZIO = estadoInicial("", "", false);

const SESSAO_VAZIA: SessaoDocumento = {
  ler: () => ESTADO_VAZIO,
  definir: () => undefined,
  assinar: () => () => undefined,
  notificarEdicao: () => undefined,
  salvarAgora: () => Promise.resolve(true),
  conferirDisco: () => Promise.resolve(),
  recarregarDoDisco: () => Promise.resolve(false),
  manterMinhaVersao: () => Promise.resolve(false),
  salvarComoCopia: () => Promise.resolve(null),
  atualizarCaminho: () => undefined,
  iniciar: () => undefined,
  encerrar: () => Promise.resolve(),
};

/** Adapta uma `SessaoDocumento` ao ciclo de vida React e ao registro de editores. */
export function useSessaoDocumento(opcoes: OpcoesUseSessaoDocumento): RetornoUseSessaoDocumento {
  const refs = useRef(opcoes);
  useLayoutEffect(() => {
    refs.current = opcoes;
  });

  const caminhoDoc = opcoes.documento?.caminho ?? null;
  const versaoDoc = opcoes.documento?.versao ?? null;
  const textoDoc = opcoes.documento?.texto ?? null;
  const somenteLeituraDoc = opcoes.documento?.somenteLeitura ?? false;
  const temLocalizarMovida = Boolean(opcoes.adaptador.localizarMovida);

  const sessao = useMemo<SessaoDocumento>(() => {
    if (caminhoDoc === null || versaoDoc === null || textoDoc === null) {
      return SESSAO_VAZIA;
    }
    const adaptador: AdaptadorArmazenamentoDocumento = {
      ler: (c) => refs.current.adaptador.ler(c),
      salvar: (c, t, v) => refs.current.adaptador.salvar(c, t, v),
      versaoDisco: (c) => refs.current.adaptador.versaoDisco(c),
      criarCopia: (c, t) => refs.current.adaptador.criarCopia(c, t),
      ...(temLocalizarMovida
        ? {
            localizarMovida: (c: string, v: string, t: string) =>
              refs.current.adaptador.localizarMovida
                ? refs.current.adaptador.localizarMovida(c, v, t)
                : Promise.resolve(null),
          }
        : {}),
    };
    return criarSessaoDocumento({
      caminho: caminhoDoc,
      inicial: { versao: versaoDoc, texto: textoDoc, somenteLeitura: somenteLeituraDoc },
      adaptador,
      obterTextoAtual: () => refs.current.obterTextoAtual(),
      aoAplicarTextoDoDisco: (texto, somenteLeitura) =>
        refs.current.aoAplicarTextoDoDisco(texto, somenteLeitura),
      aoLocalizarMovida: (novo, antigo) => refs.current.aoLocalizarMovida?.(novo, antigo),
      aoGravar: (textoEnviado, novaVersao) => refs.current.aoGravar?.(textoEnviado, novaVersao),
      aoAvisar: (mensagem) => refs.current.aoAvisar?.(mensagem),
      podeSalvarAgora: () => refs.current.podeSalvarAgora?.() ?? true,
      podeRecarregarAutomaticamente: () =>
        refs.current.podeRecarregarAutomaticamente?.() ?? true,
      estaVisivel: () =>
        refs.current.ativo &&
        (typeof document === "undefined" || document.visibilityState === "visible"),
    });
  }, [caminhoDoc, versaoDoc, textoDoc, somenteLeituraDoc, temLocalizarMovida]);

  const estado = useArmazem(sessao);
  const situacao = estado.situacao;

  // Inicia o polling da sessão e garante flush de melhor esforço ao desmontar ou trocar de arquivo.
  useEffect(() => {
    if (sessao === SESSAO_VAZIA) return;
    sessao.iniciar();
    return () => {
      const textoFinal = refs.current.obterTextoAoEncerrar
        ? refs.current.obterTextoAoEncerrar()
        : undefined;
      void sessao.encerrar(textoFinal);
    };
  }, [sessao]);

  // Janela escondida: salva já.
  useEffect(() => {
    if (sessao === SESSAO_VAZIA) return;
    function aoMudarVisibilidade() {
      if (document.visibilityState !== "hidden") return;
      if (refs.current.prepararSalvamento?.("visibilidade") === false) return;
      void sessao.salvarAgora(false);
    }
    document.addEventListener("visibilitychange", aoMudarVisibilidade);
    return () => document.removeEventListener("visibilitychange", aoMudarVisibilidade);
  }, [sessao]);

  // Troca de aba: ao voltar para a aba, confere o disco; ao sair dela, salva já.
  const ativoAnteriorRef = useRef(opcoes.ativo);
  useEffect(() => {
    const anterior = ativoAnteriorRef.current;
    ativoAnteriorRef.current = opcoes.ativo;
    if (sessao === SESSAO_VAZIA) return;
    if (opcoes.ativo && !anterior) {
      void sessao.conferirDisco();
    } else if (!opcoes.ativo && anterior) {
      if (refs.current.prepararSalvamento?.("inativo") === false) return;
      void sessao.salvarAgora(false);
    }
  }, [opcoes.ativo, sessao]);

  // Registro na casca para salvar antes de fechar e navegar/inserir no editor.
  const caminhoRegistro = opcoes.registro?.caminho ?? null;
  const prontoRegistro = opcoes.registro?.pronto ?? false;
  useEffect(() => {
    if (sessao === SESSAO_VAZIA || caminhoRegistro === null || !prontoRegistro) return;
    const extras = refs.current.registro?.controle();
    if (!extras) return;
    return registrarEditor(caminhoRegistro, {
      ...extras,
      salvarAgora: async () => {
        if (refs.current.prepararSalvamento?.("fechar") === false) return false;
        return sessao.salvarAgora(true);
      },
      situacao: () => sessao.ler().situacao,
    });
  }, [sessao, caminhoRegistro, prontoRegistro]);

  // Avisa a casca de cada mudança de situação.
  const caminhoSituacao = opcoes.registro?.caminho ?? caminhoDoc;
  useEffect(() => {
    if (caminhoSituacao !== null) {
      refs.current.aoMudarSituacao?.(caminhoSituacao, situacao);
    }
  }, [caminhoSituacao, situacao]);

  return {
    estado,
    situacao,
    sessao,
    notificarEdicao: sessao.notificarEdicao,
    salvarAgora: sessao.salvarAgora,
    conferirDisco: sessao.conferirDisco,
    recarregarDoDisco: sessao.recarregarDoDisco,
    manterMinhaVersao: sessao.manterMinhaVersao,
    salvarComoCopia: sessao.salvarComoCopia,
  };
}
