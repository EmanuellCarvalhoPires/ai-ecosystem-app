import { useCallback, useEffect, useId, useMemo, useRef, useState, type FormEvent } from "react";
import { mensagemDeErro } from "../api";
import { marcarAlteracoes } from "./alteracoesPendentes";
import {
  mensagemSalvo,
  primeiroCampoComErro,
  resumoDeErros,
  semErroDoCampo,
  valoresIguais,
  type ErrosCampos,
} from "./estadoFormulario";
import { useRetorno, type EstadoRetorno } from "./Retorno";

export interface OpcoesFormularioConfig<T extends object> {
  /** Valores antes de a configuração carregar do núcleo. */
  valoresIniciais: T;
  /** Campos na ordem em que aparecem na tela: o foco vai para o primeiro inválido. */
  ordemCampos: readonly (keyof T & string)[];
  /** Valida todos os campos; devolve só os que têm problema. */
  validar: (valores: T) => ErrosCampos<keyof T & string>;
  /**
   * Grava e devolve os valores como ficaram gravados (viram o novo ponto de comparação).
   * Devolver `null` quer dizer "não salvou" (ex.: o usuário desistiu na confirmação): nada muda.
   */
  salvar: (valores: T) => Promise<T | null>;
  /** O que mais o usuário precisa saber depois de salvar (ex.: quando passa a valer). */
  complementoSucesso?: string;
  /** Mensagem de sucesso própria, no lugar de "Alterações salvas às HH:MM." */
  mensagemSucesso?: string;
  /** Tela dona das alterações pendentes (padrão: "configuracoes"). */
  tela?: string;
}

/** Propriedades que o `Campo` precisa para ligar erro e foco a um campo do formulário. */
export interface LigacaoCampo {
  id: string;
  erro: string | undefined;
  aoSair: () => void;
}

export interface FormularioConfig<T extends object> {
  valores: T;
  /** A configuração já foi lida do núcleo? Antes disso o formulário fica travado. */
  carregado: boolean;
  /** Valor atual diferente do último valor carregado ou salvo. */
  sujo: boolean;
  salvando: boolean;
  erros: ErrosCampos<keyof T & string>;
  retorno: EstadoRetorno;
  /** Troca o valor de um campo (limpa o erro dele e a mensagem de sucesso). */
  definir: <K extends keyof T & string>(campo: K, valor: T[K]) => void;
  /** Define os valores lidos do núcleo e os toma como ponto de comparação. */
  carregar: (valores: T) => void;
  /** Volta aos últimos valores carregados ou salvos. */
  descartar: () => void;
  /** Valida e salva; usado como `onSubmit` do formulário (Enter salva). */
  enviar: (evento?: FormEvent) => Promise<void>;
  /** Liga um campo ao erro, ao foco e à validação ao sair dele. */
  campo: (nome: keyof T & string) => LigacaoCampo;
}

/**
 * Estado de um formulário de configuração: valores, estado sujo (valor atual x inicial),
 * erros por campo com foco no primeiro inválido, salvamento e mensagem padronizada.
 * Registra as alterações pendentes para o menu de seções avisar antes de sair.
 */
export function useFormularioConfig<T extends object>(opcoes: OpcoesFormularioConfig<T>): FormularioConfig<T> {
  const { tela = "configuracoes" } = opcoes;
  const prefixo = useId().replace(/[^A-Za-z0-9_-]/g, "");
  const [valores, setValores] = useState<T>(opcoes.valoresIniciais);
  const [base, setBase] = useState<T>(opcoes.valoresIniciais);
  const [carregado, setCarregado] = useState(false);
  const [salvando, setSalvando] = useState(false);
  const [erros, setErros] = useState<ErrosCampos<keyof T & string>>({});
  const [pedidoFoco, setPedidoFoco] = useState<{ campo: string; n: number } | null>(null);
  const retorno = useRetorno();
  const { limpar, mostrarErro, mostrarSucesso } = retorno;

  // Sempre a versão mais recente das opções e dos valores, para callbacks estáveis.
  const opcoesRef = useRef(opcoes);
  const valoresRef = useRef(valores);
  const salvandoRef = useRef(false);
  useEffect(() => {
    opcoesRef.current = opcoes;
    valoresRef.current = valores;
  });

  const sujo = carregado && !valoresIguais(valores, base);

  useEffect(() => {
    marcarAlteracoes(tela, sujo);
  }, [tela, sujo]);
  useEffect(() => () => marcarAlteracoes(tela, false), [tela]);

  useEffect(() => {
    if (pedidoFoco === null) return;
    document.getElementById(`${prefixo}-${pedidoFoco.campo}`)?.focus();
  }, [pedidoFoco, prefixo]);

  const definir = useCallback(
    <K extends keyof T & string>(campo: K, valor: T[K]) => {
      setValores((atual) => ({ ...atual, [campo]: valor }));
      setErros((atual) => semErroDoCampo(atual, campo));
      limpar();
    },
    [limpar],
  );

  const carregar = useCallback((novos: T) => {
    setValores(novos);
    setBase(novos);
    setErros({});
    setCarregado(true);
  }, []);

  const descartar = useCallback(() => {
    setValores(base);
    setErros({});
    limpar();
  }, [base, limpar]);

  const enviar = useCallback(
    async (evento?: FormEvent) => {
      evento?.preventDefault();
      if (salvandoRef.current) return;
      const atual = valoresRef.current;
      const { validar, ordemCampos, salvar, complementoSucesso, mensagemSucesso } = opcoesRef.current;
      const encontrados = validar(atual);
      const resumo = resumoDeErros(encontrados);
      if (resumo !== null) {
        setErros(encontrados);
        mostrarErro(resumo);
        const primeiro = primeiroCampoComErro(encontrados, ordemCampos);
        if (primeiro !== null) setPedidoFoco((p) => ({ campo: primeiro, n: (p?.n ?? 0) + 1 }));
        return;
      }
      setErros({});
      limpar();
      salvandoRef.current = true;
      setSalvando(true);
      try {
        const salvo = await salvar(atual);
        if (salvo === null) return;
        setValores(salvo);
        setBase(salvo);
        mostrarSucesso(mensagemSucesso ?? mensagemSalvo(new Date(), complementoSucesso));
      } catch (e) {
        mostrarErro(mensagemDeErro(e));
      } finally {
        salvandoRef.current = false;
        setSalvando(false);
      }
    },
    [limpar, mostrarErro, mostrarSucesso],
  );

  const campo = useCallback(
    (nome: keyof T & string): LigacaoCampo => ({
      id: `${prefixo}-${nome}`,
      erro: erros[nome],
      aoSair: () => {
        const encontrado = opcoesRef.current.validar(valoresRef.current)[nome];
        setErros((atual) => {
          if (encontrado) return { ...atual, [nome]: encontrado };
          return semErroDoCampo(atual, nome);
        });
      },
    }),
    [prefixo, erros],
  );

  return useMemo(
    () => ({ valores, carregado, sujo, salvando, erros, retorno, definir, carregar, descartar, enviar, campo }),
    [valores, carregado, sujo, salvando, erros, retorno, definir, carregar, descartar, enviar, campo],
  );
}
