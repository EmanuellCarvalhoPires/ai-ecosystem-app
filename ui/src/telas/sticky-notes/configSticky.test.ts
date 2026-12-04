import { describe, expect, it } from "vitest";
import type { ConfigSticky } from "./apiSticky";
import { aplicarTextoNotificacao } from "./duracao";
import {
  DURACAO_DE_EXEMPLO_MIN,
  TAREFA_DE_EXEMPLO,
  TEXTO_NOTIFICACAO_PADRAO,
  VALORES_STICKY_INICIAIS,
  configDeSticky,
  inserirNoTexto,
  normalizarPastaSticky,
  validarCamposSticky,
  valoresDeSticky,
} from "./configSticky";

const CONFIG: ConfigSticky = {
  pasta: "Sticky Notes",
  fixar_padrao: true,
  protecao_padrao: false,
  restaurar_janelas: true,
  abrir_foco_ao_iniciar: false,
  duracao_padrao_min: 30,
  som_ao_zerar: true,
  notificacao_ao_zerar: true,
  texto_notificacao: "Acabou: {tarefa}",
};

describe("configuração do módulo", () => {
  it("converte para o formulário e de volta sem perder nada", () => {
    expect(configDeSticky(valoresDeSticky(CONFIG))).toEqual(CONFIG);
  });

  it("normaliza a pasta e o texto vazio da notificação", () => {
    expect(normalizarPastaSticky("  \\Sticky Notes\\ ")).toBe("Sticky Notes");
    expect(normalizarPastaSticky("A/B/")).toBe("A/B");
    const c = configDeSticky({ ...valoresDeSticky(CONFIG), pasta: "X/", textoNotificacao: "   " });
    expect(c.pasta).toBe("X");
    expect(c.texto_notificacao).toBe(TEXTO_NOTIFICACAO_PADRAO);
  });

  it("os valores iniciais são válidos", () => {
    expect(validarCamposSticky(VALORES_STICKY_INICIAIS)).toEqual({});
  });

  it("abrir o widget de Foco junto com o app vem ligado por padrão", () => {
    expect(VALORES_STICKY_INICIAIS.abrirFocoAoIniciar).toBe(true);
  });

  it("leva a opção de abrir o Foco ao iniciar do formulário para a config e de volta", () => {
    expect(valoresDeSticky(CONFIG).abrirFocoAoIniciar).toBe(false);
    expect(configDeSticky({ ...valoresDeSticky(CONFIG), abrirFocoAoIniciar: true }).abrir_foco_ao_iniciar).toBe(true);
    expect(configDeSticky({ ...valoresDeSticky(CONFIG), abrirFocoAoIniciar: false }).abrir_foco_ao_iniciar).toBe(false);
  });
});

describe("validação", () => {
  const base = valoresDeSticky(CONFIG);

  it("pasta vazia ou fora do cofre", () => {
    expect(validarCamposSticky({ ...base, pasta: " " }).pasta).toBeDefined();
    expect(validarCamposSticky({ ...base, pasta: "C:/Users/x" }).pasta).toBeDefined();
    expect(validarCamposSticky({ ...base, pasta: "../fora" }).pasta).toBeDefined();
    expect(validarCamposSticky({ ...base, pasta: "A//B" }).pasta).toBeDefined();
    expect(validarCamposSticky({ ...base, pasta: "A/B*" }).pasta).toBeDefined();
    expect(validarCamposSticky({ ...base, pasta: "Anotações/Rápidas" }).pasta).toBeUndefined();
  });

  it("texto da notificação só é exigido com a notificação ligada", () => {
    expect(validarCamposSticky({ ...base, textoNotificacao: "" }).textoNotificacao).toBeDefined();
    expect(validarCamposSticky({ ...base, notificacaoAoZerar: false, textoNotificacao: "" })).toEqual({});
  });
});

describe("variáveis do texto", () => {
  it("insere na posição do cursor ou no lugar da seleção", () => {
    expect(inserirNoTexto("Fim: ", 5, 5, "{tarefa}")).toEqual({ texto: "Fim: {tarefa}", cursor: 13 });
    expect(inserirNoTexto("abcdef", 2, 4, "X")).toEqual({ texto: "abXef", cursor: 3 });
    expect(inserirNoTexto("ab", 9, 9, "X")).toEqual({ texto: "abX", cursor: 3 });
  });

  it("a prévia usa a tarefa de exemplo", () => {
    expect(aplicarTextoNotificacao(TEXTO_NOTIFICACAO_PADRAO, TAREFA_DE_EXEMPLO, DURACAO_DE_EXEMPLO_MIN)).toBe(
      "Tempo esgotado: Revisar o PR do Clonador (DEVAT-52) (1h)",
    );
  });
});
