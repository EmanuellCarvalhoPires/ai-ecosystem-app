import { describe, expect, it } from "vitest";
import {
  aoLocalizarMovida,
  aoVerVersaoDoDisco,
  aposEdicao,
  aposRecarregar,
  aposSalvar,
  contarPalavras,
  estadoInicial,
  iniciarSalvamento,
  podeSalvar,
  resolverMantendoMinha,
  rotuloDeSituacao,
  type EstadoSalvamento,
} from "./salvamento";

const BASE = "v1";
const TEXTO = "texto salvo";

function limpo(): EstadoSalvamento {
  return estadoInicial(BASE, TEXTO, false);
}

function sujo(texto = "texto editado"): EstadoSalvamento {
  return aposEdicao(limpo(), texto);
}

describe("salvamento", () => {
  it("estado inicial é limpo ou somente leitura", () => {
    expect(estadoInicial(BASE, TEXTO, false)).toEqual({
      situacao: "limpo",
      versaoBase: BASE,
      textoSalvo: TEXTO,
      versaoDisco: null,
      mensagem: null,
    });
    expect(estadoInicial(BASE, TEXTO, true).situacao).toBe("somente-leitura");
    expect(aposRecarregar({ versao: "v2", texto: "x", somenteLeitura: true })).toEqual(
      estadoInicial("v2", "x", true),
    );
  });

  it("edição deixa sujo e voltar ao texto salvo deixa limpo", () => {
    const e1 = aposEdicao(limpo(), "outro");
    expect(e1.situacao).toBe("sujo");
    expect(aposEdicao(e1, "mais outro").situacao).toBe("sujo");
    const e2 = aposEdicao(e1, TEXTO);
    expect(e2.situacao).toBe("limpo");
    expect(e2.mensagem).toBeNull();

    // Erro com o texto de volta ao salvo também fica limpo.
    const comErro = aposSalvar(iniciarSalvamento(e1), { tipo: "erro", mensagem: "falhou" }, "outro");
    expect(aposEdicao(comErro, "ainda outro").situacao).toBe("erro");
    const voltou = aposEdicao(comErro, TEXTO);
    expect(voltou.situacao).toBe("limpo");
    expect(voltou.mensagem).toBeNull();

    // Situações que não mudam por edição.
    const leitura = estadoInicial(BASE, TEXTO, true);
    expect(aposEdicao(leitura, "x")).toBe(leitura);
    const salvando = iniciarSalvamento(e1);
    expect(aposEdicao(salvando, "y").situacao).toBe("salvando");
  });

  it("salvar com sucesso volta a limpo", () => {
    const e = iniciarSalvamento(sujo("novo"));
    expect(e.situacao).toBe("salvando");
    const depois = aposSalvar(e, { tipo: "gravado", versao: "v2", textoEnviado: "novo" }, "novo");
    expect(depois).toEqual({
      situacao: "limpo",
      versaoBase: "v2",
      textoSalvo: "novo",
      versaoDisco: null,
      mensagem: null,
    });
  });

  it("salvar com sucesso mas o texto mudou durante o envio fica sujo", () => {
    const e = iniciarSalvamento(sujo("novo"));
    const depois = aposSalvar(e, { tipo: "gravado", versao: "v2", textoEnviado: "novo" }, "novo e mais");
    expect(depois.situacao).toBe("sujo");
    expect(depois.versaoBase).toBe("v2");
    expect(depois.textoSalvo).toBe("novo");
    expect(podeSalvar(depois, "novo e mais")).toBe(true);
  });

  it("conflito ao salvar guarda a versão do disco", () => {
    const e = iniciarSalvamento(sujo("novo"));
    const depois = aposSalvar(e, { tipo: "conflito", versaoDisco: "v9" }, "novo");
    expect(depois.situacao).toBe("conflito");
    expect(depois.versaoDisco).toBe("v9");
    expect(depois.versaoBase).toBe(BASE);
    expect(depois.textoSalvo).toBe(TEXTO);
  });

  it("arquivo sumido ao salvar vira apagada", () => {
    const e = iniciarSalvamento(sujo("novo"));
    const depois = aposSalvar(e, { tipo: "conflito", versaoDisco: null }, "novo");
    expect(depois.situacao).toBe("apagada");
    expect(depois.versaoDisco).toBeNull();
  });

  it("erro ao salvar mantém o texto e mostra a mensagem", () => {
    const e = iniciarSalvamento(sujo("novo"));
    const depois = aposSalvar(e, { tipo: "erro", mensagem: "Disco cheio" }, "novo");
    expect(depois.situacao).toBe("erro");
    expect(depois.mensagem).toBe("Disco cheio");
    expect(depois.versaoBase).toBe(BASE);
    expect(depois.textoSalvo).toBe(TEXTO);
    expect(podeSalvar(depois, "novo")).toBe(true);
    expect(rotuloDeSituacao(depois)).toBe("Erro ao salvar");
  });

  it("disco igual à base não faz nada", () => {
    const e = sujo();
    const r = aoVerVersaoDoDisco(e, BASE, "texto editado");
    expect(r.acao).toBe("nada");
    expect(r.estado).toEqual(e);

    // Conflito ou apagada voltam ao normal se o disco voltar à base.
    const conflito = aoVerVersaoDoDisco(e, "v9", "texto editado").estado;
    const volta = aoVerVersaoDoDisco(conflito, BASE, "texto editado");
    expect(volta.acao).toBe("nada");
    expect(volta.estado.situacao).toBe("sujo");
    expect(volta.estado.versaoDisco).toBeNull();
    const apagada = aoVerVersaoDoDisco(limpo(), null, TEXTO).estado;
    expect(aoVerVersaoDoDisco(apagada, BASE, TEXTO).estado.situacao).toBe("limpo");
  });

  it("disco diferente sem edição local manda recarregar", () => {
    const e = limpo();
    const r = aoVerVersaoDoDisco(e, "v2", TEXTO);
    expect(r.acao).toBe("recarregar");
    expect(r.estado).toEqual(e);

    // Somente leitura recarrega sempre que muda.
    const leitura = estadoInicial(BASE, TEXTO, true);
    expect(aoVerVersaoDoDisco(leitura, "v2", TEXTO).acao).toBe("recarregar");
    expect(aoVerVersaoDoDisco(leitura, BASE, TEXTO).acao).toBe("nada");
  });

  it("disco diferente com edição local vira conflito", () => {
    const r = aoVerVersaoDoDisco(sujo(), "v2", "texto editado");
    expect(r.acao).toBe("conflito");
    expect(r.estado.situacao).toBe("conflito");
    expect(r.estado.versaoDisco).toBe("v2");
    expect(r.estado.versaoBase).toBe(BASE);
  });

  it("disco sumido vira apagada", () => {
    const r = aoVerVersaoDoDisco(sujo(), null, "texto editado");
    expect(r.acao).toBe("apagada");
    expect(r.estado.situacao).toBe("apagada");
    const leitura = aoVerVersaoDoDisco(estadoInicial(BASE, TEXTO, true), null, TEXTO);
    expect(leitura.acao).toBe("apagada");
    expect(leitura.estado.situacao).toBe("apagada");
  });

  it("durante o salvamento a versão do disco é ignorada", () => {
    const e = iniciarSalvamento(sujo());
    expect(aoVerVersaoDoDisco(e, "v2", "texto editado")).toEqual({ estado: e, acao: "nada" });
    expect(aoVerVersaoDoDisco(e, null, "texto editado")).toEqual({ estado: e, acao: "nada" });
  });

  it("manter a minha versão adota a versão do disco como base", () => {
    const conflito = aoVerVersaoDoDisco(sujo(), "v2", "texto editado").estado;
    const resolvido = resolverMantendoMinha(conflito);
    expect(resolvido.situacao).toBe("sujo");
    expect(resolvido.versaoBase).toBe("v2");
    expect(resolvido.versaoDisco).toBeNull();
    expect(resolvido.mensagem).toBeNull();
    expect(podeSalvar(resolvido, "texto editado")).toBe(true);
    // Sem versão do disco guardada, a base fica a mesma.
    expect(resolverMantendoMinha(sujo()).versaoBase).toBe(BASE);
  });

  it("só pode salvar quando sujo ou com erro e texto diferente", () => {
    expect(podeSalvar(limpo(), TEXTO)).toBe(false);
    expect(podeSalvar(sujo(), "texto editado")).toBe(true);
    expect(podeSalvar(sujo(), TEXTO)).toBe(false);
    expect(podeSalvar(iniciarSalvamento(sujo()), "texto editado")).toBe(false);
    expect(podeSalvar(estadoInicial(BASE, TEXTO, true), "outro")).toBe(false);
    const conflito = aoVerVersaoDoDisco(sujo(), "v2", "texto editado").estado;
    expect(podeSalvar(conflito, "texto editado")).toBe(false);
    const apagada = aoVerVersaoDoDisco(sujo(), null, "texto editado").estado;
    expect(podeSalvar(apagada, "texto editado")).toBe(false);
  });

  it("rótulos de situação", () => {
    const com = (situacao: EstadoSalvamento["situacao"]) =>
      rotuloDeSituacao({ ...limpo(), situacao });
    expect(com("limpo")).toBe("Salvo");
    expect(com("sujo")).toBe("Alterações não salvas");
    expect(com("salvando")).toBe("Salvando...");
    expect(com("conflito")).toBe("Conflito: a nota mudou no disco");
    expect(com("erro")).toBe("Erro ao salvar");
    expect(com("somente-leitura")).toBe("Somente leitura");
    expect(com("apagada")).toBe("Nota apagada ou movida");
  });

  it("restaura de apagada para limpo ou sujo quando localizada em outro caminho", () => {
    const apagadaLimpa = aoVerVersaoDoDisco(limpo(), null, TEXTO).estado;
    expect(aoLocalizarMovida(apagadaLimpa, TEXTO).situacao).toBe("limpo");

    const apagadaSuja = aoVerVersaoDoDisco(sujo(), null, "texto editado").estado;
    expect(aoLocalizarMovida(apagadaSuja, "texto editado").situacao).toBe("sujo");

    const normal = sujo();
    expect(aoLocalizarMovida(normal, "texto editado")).toBe(normal);
  });

  it("conta palavras ignorando o frontmatter e a pontuação isolada", () => {
    expect(contarPalavras("")).toBe(0);
    expect(contarPalavras("---\ntitulo: muitas palavras aqui\ntags: [a, b]\n---\nOlá, mundo!")).toBe(2);
    expect(contarPalavras("Uma frase - com travessão — e 3 números.\n\n* item")).toBe(8);
    expect(contarPalavras("ação\tcoração  pé")).toBe(3);
    expect(contarPalavras("--- sem frontmatter")).toBe(2);
  });
});
