import { describe, expect, it, vi } from "vitest";
import {
  abaAtivaProtegida,
  ESTADO_INICIAL,
  HISTORICO_ABAS_INICIAL,
  LIMITE_ABAS,
  LIMITE_ABAS_FECHADAS,
  LIMITE_RECENTES,
  abrir,
  abrirEmSegundoPlano,
  abrirOuSubstituir,
  alternarDireita,
  alternarEsquerda,
  alternarFoco,
  alternarTrabalho,
  anterior,
  ativar,
  ativarNotas,
  avancarAba,
  carregar,
  empilharAbaFechada,
  fechar,
  fecharAbaComFlush,
  abasParaFecharADireita,
  abasParaFecharOutras,
  moverAba,
  mostrarVisaoNoPainel,
  mudarVisaoEsquerda,
  painelDireitoVisivel,
  painelEsquerdoVisivel,
  podeAvancarAba,
  podeVoltarAba,
  proxima,
  reabrirUltimaAbaFechada,
  redimensionar,
  registrarRecente,
  registrarVisitaAba,
  removerCaminho,
  removerRecente,
  renomearCaminho,
  rotearAberturaNota,
  salvarTodasAntesDeSair,
  serializar,
  voltarAba,
  type EstadoCasca,
} from "./estadoCasca";
import {
  caminhoDaAba,
  caminhoDaNota,
  caminhoDoArquivo,
  caminhoDoQuadro,
  comandoDoModulo,
  definicaoDoModulo,
  ehIdAba,
  ehIdArquivo,
  ehIdModulo,
  ehIdNota,
  ehIdQuadro,
  idDaNota,
  idDoArquivo,
  idDoQuadro,
  MODULOS,
  nomeDoArquivo,
  rotuloDaAba,
  usaPainelDireitoDoModulo,
  usaPainelDoModulo,
} from "./modulos";
import { PACOTE_POR_ID } from "./pacotesInstalados";
import { itemDoMenu } from "./secoesConfiguracao";

/** Monta um estado congelado para detectar mutações. */
function congelado(parcial: Partial<EstadoCasca>): EstadoCasca {
  const estado = { ...ESTADO_INICIAL, ...parcial };
  estado.abas = Object.freeze([...estado.abas]) as EstadoCasca["abas"];
  return Object.freeze(estado);
}

const tres = congelado({ abas: ["status", "inspector", "segredos"], ativa: "inspector" });

describe("abrirEmSegundoPlano (AIE-57)", () => {
  it("acrescenta a aba da nota no fim sem trocar a aba ativa", () => {
    const novo = abrirEmSegundoPlano(tres, idDaNota("Pasta/Nota.md"));
    expect(novo.abas).toEqual(["status", "inspector", "segredos", "nota:Pasta/Nota.md"]);
    expect(novo.ativa).toBe("inspector");
  });

  it("não muda nada quando a aba já está aberta", () => {
    const comNota = congelado({ abas: ["status", "nota:A.md"], ativa: "status" });
    expect(abrirEmSegundoPlano(comNota, idDaNota("A.md"))).toBe(comNota);
  });

  it("mantém a casca sem aba ativa quando nenhuma estava ativa", () => {
    const vazio = congelado({ abas: [], ativa: null });
    const novo = abrirEmSegundoPlano(vazio, idDaNota("A.md"));
    expect(novo.abas).toEqual(["nota:A.md"]);
    expect(novo.ativa).toBeNull();
  });
});

describe("estadoCasca", () => {
  it("tem o estado inicial esperado", () => {
    expect(ESTADO_INICIAL).toEqual({
      abas: ["status"],
      ativa: "status",
      recentes: [],
      esquerdaAberta: true,
      direitaAberta: true,
      larguraEsquerda: 250,
      larguraDireita: 320,
      telaCheia: "nenhum",
      visaoEsquerda: "arquivos",
    });
  });

  it("abre uma aba nova no fim e a ativa", () => {
    const r = abrir(congelado({}), "segredos");
    expect(r.abas).toEqual(["status", "segredos"]);
    expect(r.ativa).toBe("segredos");
  });

  it("abre aba existente sem duplicar", () => {
    const r = abrir(tres, "status");
    expect(r.abas).toEqual(["status", "inspector", "segredos"]);
    expect(r.ativa).toBe("status");
  });

  it("fechar a ativa no meio ativa a da direita", () => {
    const r = fechar(tres, "inspector");
    expect(r.abas).toEqual(["status", "segredos"]);
    expect(r.ativa).toBe("segredos");
  });

  it("fechar a última da lista ativa a da esquerda", () => {
    const r = fechar(congelado({ abas: ["status", "inspector", "segredos"], ativa: "segredos" }), "segredos");
    expect(r.abas).toEqual(["status", "inspector"]);
    expect(r.ativa).toBe("inspector");
  });

  it("fechar a única aba deixa ativa nula", () => {
    const r = fechar(congelado({}), "status");
    expect(r.abas).toEqual([]);
    expect(r.ativa).toBeNull();
  });

  it("fechar aba não ativa mantém a ativa", () => {
    const r = fechar(tres, "status");
    expect(r.abas).toEqual(["inspector", "segredos"]);
    expect(r.ativa).toBe("inspector");
  });

  it("fechar aba inexistente devolve o mesmo estado", () => {
    expect(fechar(tres, "aparencia")).toEqual(tres);
  });

  it("ativar aba fechada não muda o estado", () => {
    expect(ativar(tres, "aparencia")).toEqual(tres);
    expect(ativar(tres, "segredos").ativa).toBe("segredos");
  });

  it("proxima e anterior giram em ciclo com 3 abas", () => {
    const a = congelado({ abas: ["status", "inspector", "segredos"], ativa: "segredos" });
    expect(proxima(a).ativa).toBe("status");
    expect(proxima(tres).ativa).toBe("segredos");
    const b = congelado({ abas: ["status", "inspector", "segredos"], ativa: "status" });
    expect(anterior(b).ativa).toBe("segredos");
    expect(anterior(tres).ativa).toBe("status");
  });

  it("proxima e anterior com 0 ou 1 aba devolvem igual", () => {
    const uma = congelado({});
    const zero = congelado({ abas: [], ativa: null });
    expect(proxima(uma)).toEqual(uma);
    expect(anterior(uma)).toEqual(uma);
    expect(proxima(zero)).toEqual(zero);
    expect(anterior(zero)).toEqual(zero);
  });

  it("alterna os painéis laterais", () => {
    expect(alternarEsquerda(tres).esquerdaAberta).toBe(false);
    // O painel direito (AIE-70) já nasce aberto: alternar fecha.
    expect(tres.direitaAberta).toBe(true);
    expect(alternarDireita(tres).direitaAberta).toBe(false);
  });

  it("alterna o modo foco e o modo trabalho, mutuamente exclusivos", () => {
    const a = congelado({});
    expect(alternarFoco(a).telaCheia).toBe("foco");
    expect(alternarFoco(alternarFoco(a)).telaCheia).toBe("nenhum");
    expect(alternarTrabalho(a).telaCheia).toBe("trabalho");
    expect(alternarTrabalho(alternarTrabalho(a)).telaCheia).toBe("nenhum");
    // A partir de um modo, o outro assume o lugar.
    expect(alternarFoco(alternarTrabalho(a)).telaCheia).toBe("foco");
    expect(alternarTrabalho(alternarFoco(a)).telaCheia).toBe("trabalho");
  });

  it("o modo trabalho esconde os painéis laterais, o foco não", () => {
    const aberto = congelado({ esquerdaAberta: true, direitaAberta: true });
    expect(painelEsquerdoVisivel(aberto)).toBe(true);
    expect(painelDireitoVisivel(aberto)).toBe(true);
    const trabalho = alternarTrabalho(aberto);
    expect(painelEsquerdoVisivel(trabalho)).toBe(false);
    expect(painelDireitoVisivel(trabalho)).toBe(false);
    // O modo foco usa tela cheia: não esconde os painéis pelo estado.
    expect(painelEsquerdoVisivel(alternarFoco(aberto))).toBe(true);
    expect(painelDireitoVisivel(alternarFoco(aberto))).toBe(true);
  });

  it("carregar nunca restaura a tela cheia", () => {
    expect(carregar(JSON.stringify({ ...ESTADO_INICIAL, telaCheia: "foco" })).telaCheia).toBe("nenhum");
    expect(carregar(JSON.stringify({ ...ESTADO_INICIAL, telaCheia: "trabalho" })).telaCheia).toBe("nenhum");
    expect(serializar({ ...ESTADO_INICIAL, telaCheia: "trabalho" })).not.toContain("telaCheia");
  });

  it("redimensiona limitando ao intervalo", () => {
    expect(redimensionar(tres, "esquerda", 900).larguraEsquerda).toBe(480);
    expect(redimensionar(tres, "direita", 10).larguraDireita).toBe(224);
    expect(redimensionar(tres, "esquerda", 300.6).larguraEsquerda).toBe(301);
  });

  it("serializar e carregar devolvem o mesmo estado", () => {
    expect(carregar(serializar(tres))).toEqual(tres);
  });

  it("carregar nulo ou lixo devolve o inicial", () => {
    expect(carregar(null)).toEqual(ESTADO_INICIAL);
    expect(carregar("lixo")).toEqual(ESTADO_INICIAL);
    expect(carregar("42")).toEqual(ESTADO_INICIAL);
  });

  it("carregar descarta abas desconhecidas e repetidas", () => {
    const r = carregar(JSON.stringify({ abas: ["editor", "status", "status", "segredos"], ativa: "segredos" }));
    expect(r.abas).toEqual(["status", "segredos"]);
    expect(r.ativa).toBe("segredos");
  });

  it("carregar com ativa fora das abas usa a primeira", () => {
    const r = carregar(JSON.stringify({ abas: ["inspector", "segredos"], ativa: "status" }));
    expect(r.ativa).toBe("inspector");
  });

  it("carregar limita larguras e ignora tipos errados", () => {
    const r = carregar(JSON.stringify({ larguraEsquerda: 9999, larguraDireita: "x", esquerdaAberta: "sim" }));
    expect(r.larguraEsquerda).toBe(480);
    expect(r.larguraDireita).toBe(320);
    expect(r.esquerdaAberta).toBe(true);
  });

  it("nenhuma função muta o estado de entrada", () => {
    const antes = JSON.stringify(tres);
    abrir(tres, "aparencia");
    fechar(tres, "inspector");
    ativar(tres, "status");
    proxima(tres);
    anterior(tres);
    alternarEsquerda(tres);
    alternarDireita(tres);
    alternarFoco(tres);
    alternarTrabalho(tres);
    painelEsquerdoVisivel(tres);
    painelDireitoVisivel(tres);
    redimensionar(tres, "esquerda", 999);
    expect(JSON.stringify(tres)).toBe(antes);
  });

  it("abre aba de nota e guarda nos recentes", () => {
    const inicio = congelado({ recentes: Object.freeze(["b.md"]) as string[] });
    const r = registrarRecente(abrir(inicio, idDaNota("pasta/a.md")), "pasta/a.md");
    expect(r.abas).toEqual(["status", "nota:pasta/a.md"]);
    expect(r.ativa).toBe("nota:pasta/a.md");
    expect(r.recentes).toEqual(["pasta/a.md", "b.md"]);
    expect(inicio.recentes).toEqual(["b.md"]);
  });

  it("abrir a mesma nota só ativa a aba", () => {
    const comNota = congelado({ abas: ["status", "nota:a.md", "inspector"], ativa: "inspector" });
    const r = abrir(comNota, idDaNota("a.md"));
    expect(r.abas).toEqual(["status", "nota:a.md", "inspector"]);
    expect(r.ativa).toBe("nota:a.md");
  });

  it("recentes não repetem e limitam em 12", () => {
    let estado = congelado({});
    for (let i = 0; i < 15; i++) estado = registrarRecente(estado, `n${i}.md`);
    estado = registrarRecente(estado, "n5.md");
    expect(estado.recentes).toHaveLength(LIMITE_RECENTES);
    expect(LIMITE_RECENTES).toBe(12);
    expect(estado.recentes[0]).toBe("n5.md");
    expect(estado.recentes.filter((c) => c === "n5.md")).toHaveLength(1);
    expect(estado.recentes).not.toContain("n0.md");
    expect(removerRecente(estado, "n5.md").recentes).not.toContain("n5.md");
  });

  it("carregar aceita aba de nota válida", () => {
    const r = carregar(
      JSON.stringify({
        abas: ["status", "nota:Projetos/Plano.md", "nota:Projetos/Plano.md"],
        ativa: "nota:Projetos/Plano.md",
        recentes: ["Projetos/Plano.md", "../fora.md", "Outra.MD"],
      }),
    );
    expect(r.abas).toEqual(["status", "nota:Projetos/Plano.md"]);
    expect(r.ativa).toBe("nota:Projetos/Plano.md");
    expect(r.recentes).toEqual(["Projetos/Plano.md", "Outra.MD"]);
  });

  it("carregar descarta aba de nota com caminho inválido", () => {
    const invalidos = [
      "nota:",
      "nota:/raiz.md",
      "nota:C:/x.md",
      "nota:a\\b.md",
      "nota:a/../b.md",
      "nota:a//b.md",
      "nota:sem-extensao",
      "nota:com\u0000controle.md",
      `nota:${"a".repeat(398)}.md`,
    ];
    const r = carregar(JSON.stringify({ abas: ["status", ...invalidos], ativa: "nota:/raiz.md" }));
    expect(r.abas).toEqual(["status"]);
    expect(r.ativa).toBe("status");
  });

  it("carregar limita o número de abas", () => {
    const abas = Array.from({ length: 60 }, (_, i) => `nota:n${i}.md`);
    const r = carregar(JSON.stringify({ abas, ativa: "nota:n50.md" }));
    expect(r.abas).toHaveLength(LIMITE_ABAS);
    expect(LIMITE_ABAS).toBe(40);
    expect(r.ativa).toBe("nota:n0.md");
  });

  it("carregar texto antigo sem recentes devolve recentes vazios", () => {
    const antigo = JSON.stringify({
      abas: ["status", "inspector"],
      ativa: "inspector",
      esquerdaAberta: true,
      direitaAberta: false,
      larguraEsquerda: 250,
      larguraDireita: 300,
    });
    const r = carregar(antigo);
    expect(r.recentes).toEqual([]);
    expect(r.abas).toEqual(["status", "inspector"]);
    expect(r.ativa).toBe("inspector");
  });

  it("fechar aba de nota ativa ativa a vizinha", () => {
    const comNotas = congelado({ abas: ["status", "nota:a.md", "nota:b.md"], ativa: "nota:a.md" });
    const r = fechar(comNotas, idDaNota("a.md"));
    expect(r.abas).toEqual(["status", "nota:b.md"]);
    expect(r.ativa).toBe("nota:b.md");
    const r2 = fechar(r, idDaNota("b.md"));
    expect(r2.ativa).toBe("status");
  });

  it("rótulo da aba de nota é o nome sem extensão", () => {
    expect(rotuloDaAba(idDaNota("Projetos/Plano de ação.md"))).toBe("Plano de ação");
    expect(rotuloDaAba(idDaNota("Raiz.MD"))).toBe("Raiz");
    expect(rotuloDaAba("configuracoes")).toBe("Configurações");
    expect(caminhoDaNota(idDaNota("a/b.md"))).toBe("a/b.md");
    expect(ehIdNota("nota:a/b.md")).toBe(true);
    expect(ehIdNota("status")).toBe(false);
  });

  it("aba de arquivo aceita caminho que não é nota", () => {
    expect(ehIdArquivo("arquivo:Anexos/foto.png")).toBe(true);
    expect(ehIdArquivo("arquivo:Quadro.canvas")).toBe(true);
    expect(ehIdArquivo("arquivo:sem-extensao")).toBe(true);
    expect(ehIdAba("arquivo:Anexos/foto.png")).toBe(true);
    expect(idDoArquivo("a/b.pdf")).toBe("arquivo:a/b.pdf");
    expect(caminhoDoArquivo(idDoArquivo("a/b.pdf"))).toBe("a/b.pdf");
    expect(caminhoDaAba(idDoArquivo("a/b.pdf"))).toBe("a/b.pdf");
    expect(caminhoDaAba(idDaNota("a/b.md"))).toBe("a/b.md");
    expect(caminhoDaAba("status")).toBeNull();
  });

  it("aba de arquivo recusa caminho de nota e caminho inválido", () => {
    const invalidos = [
      "arquivo:a/b.md",
      "arquivo:B.MD",
      "arquivo:",
      "arquivo:/raiz.png",
      "arquivo:C:/x.png",
      "arquivo:a\\b.png",
      "arquivo:a/../b.png",
      "arquivo:a//b.png",
      "arquivo:com\u0000controle.png",
      `arquivo:${"a".repeat(397)}.png`,
      "nota:a.png",
      42,
    ];
    for (const valor of invalidos) {
      expect(ehIdArquivo(valor)).toBe(false);
    }
    expect(ehIdAba("arquivo:a/b.md")).toBe(false);
  });

  it("rótulo da aba de arquivo tem a extensão", () => {
    expect(rotuloDaAba(idDoArquivo("Anexos/foto.png"))).toBe("foto.png");
    expect(rotuloDaAba(idDoArquivo("Quadro.canvas"))).toBe("Quadro.canvas");
    expect(nomeDoArquivo("a/b/c.pdf")).toBe("c.pdf");
  });

  it("carregar aceita aba de arquivo válida e descarta inválida", () => {
    const r = carregar(
      JSON.stringify({
        abas: ["status", "arquivo:Anexos/foto.png", "arquivo:a.md", "arquivo:../x.png", "arquivo:Anexos/foto.png"],
        ativa: "arquivo:Anexos/foto.png",
      }),
    );
    expect(r.abas).toEqual(["status", "arquivo:Anexos/foto.png"]);
    expect(r.ativa).toBe("arquivo:Anexos/foto.png");
    const r2 = carregar(JSON.stringify({ abas: ["status", "arquivo:a.md"], ativa: "arquivo:a.md" }));
    expect(r2.ativa).toBe("status");
  });

  it("carregar texto sem visão do painel usa arquivos", () => {
    expect(carregar(JSON.stringify({ abas: ["status"], ativa: "status" })).visaoEsquerda).toBe("arquivos");
    expect(carregar(JSON.stringify({ visaoEsquerda: "grafo" })).visaoEsquerda).toBe("arquivos");
    expect(carregar(JSON.stringify({ visaoEsquerda: 3 })).visaoEsquerda).toBe("arquivos");
    expect(carregar(JSON.stringify({ visaoEsquerda: "tags" })).visaoEsquerda).toBe("tags");
  });

  it("mudar a visão do painel", () => {
    const r = mudarVisaoEsquerda(tres, "favoritos");
    expect(r.visaoEsquerda).toBe("favoritos");
    expect(tres.visaoEsquerda).toBe("arquivos");
    expect(carregar(serializar(r)).visaoEsquerda).toBe("favoritos");
  });

  it("move aba para outra posição", () => {
    const r = moverAba(tres, "status", 2);
    expect(r.abas).toEqual(["inspector", "segredos", "status"]);
    expect(r.ativa).toBe("inspector");
    expect(moverAba(tres, "segredos", 0).abas).toEqual(["segredos", "status", "inspector"]);
    expect(moverAba(tres, "aparencia", 1).abas).toEqual(["status", "inspector", "segredos"]);
    expect(tres.abas).toEqual(["status", "inspector", "segredos"]);
  });

  it("mover aba limita o índice", () => {
    expect(moverAba(tres, "status", 99).abas).toEqual(["inspector", "segredos", "status"]);
    expect(moverAba(tres, "segredos", -5).abas).toEqual(["segredos", "status", "inspector"]);
  });

  it("abas para fechar as outras", () => {
    expect(abasParaFecharOutras(tres, "inspector")).toEqual(["status", "segredos"]);
    expect(abasParaFecharOutras(congelado({}), "status")).toEqual([]);
  });

  it("abas para fechar à direita", () => {
    expect(abasParaFecharADireita(tres, "status")).toEqual(["inspector", "segredos"]);
    expect(abasParaFecharADireita(tres, "segredos")).toEqual([]);
    expect(abasParaFecharADireita(tres, "aparencia")).toEqual([]);
  });

  it("renomear pasta troca abas, ativa e recentes", () => {
    const inicio = congelado({
      abas: ["status", "nota:Pasta/a.md", "arquivo:Pasta/sub/b.png", "nota:Pastas/c.md", "nota:Outra/d.md"],
      ativa: "arquivo:Pasta/sub/b.png",
      recentes: Object.freeze(["Pasta/a.md", "Pastas/c.md", "Nova/a.md"]) as string[],
    });
    const r = renomearCaminho(inicio, "Pasta", "Nova", true);
    expect(r.abas).toEqual(["status", "nota:Nova/a.md", "arquivo:Nova/sub/b.png", "nota:Pastas/c.md", "nota:Outra/d.md"]);
    expect(r.ativa).toBe("arquivo:Nova/sub/b.png");
    expect(r.recentes).toEqual(["Nova/a.md", "Pastas/c.md"]);
    expect(inicio.abas).toContain("nota:Pasta/a.md");
  });

  it("renomear arquivo troca a aba de nota", () => {
    const inicio = congelado({
      abas: ["status", "nota:a.md", "nota:a.md.bak/x.md"],
      ativa: "nota:a.md",
      recentes: ["a.md"],
    });
    const r = renomearCaminho(inicio, "a.md", "Pasta/b.md", false);
    expect(r.abas).toEqual(["status", "nota:Pasta/b.md", "nota:a.md.bak/x.md"]);
    expect(r.ativa).toBe("nota:Pasta/b.md");
    expect(r.recentes).toEqual(["Pasta/b.md"]);
    // Um arquivo que deixa de ser nota vira aba de arquivo.
    const r2 = renomearCaminho(inicio, "a.md", "a.txt", false);
    expect(r2.abas).toContain("arquivo:a.txt");
    expect(r2.ativa).toBe("arquivo:a.txt");
  });

  it("remover pasta fecha as abas de dentro", () => {
    const inicio = congelado({
      abas: ["status", "nota:Pasta/a.md", "arquivo:Pasta/b.png", "nota:Pastas/c.md"],
      ativa: "nota:Pasta/a.md",
      recentes: ["Pasta/a.md", "Pastas/c.md"],
    });
    const r = removerCaminho(inicio, "Pasta", true);
    expect(r.abas).toEqual(["status", "nota:Pastas/c.md"]);
    expect(r.ativa).toBe("nota:Pastas/c.md");
    expect(r.recentes).toEqual(["Pastas/c.md"]);
    const r2 = removerCaminho(inicio, "Pastas/c.md", false);
    expect(r2.abas).toEqual(["status", "nota:Pasta/a.md", "arquivo:Pasta/b.png"]);
    expect(r2.ativa).toBe("nota:Pasta/a.md");
  });

  it("abrirOuSubstituir substitui a aba de nota/arquivo ativa no mesmo lugar", () => {
    const inicio = congelado({ abas: ["status", "nota:a.md", "configuracoes"], ativa: "nota:a.md" });
    const r = abrirOuSubstituir(inicio, idDaNota("b.md"));
    expect(r.abas).toEqual(["status", "nota:b.md", "configuracoes"]);
    expect(r.ativa).toBe("nota:b.md");

    // Aba de arquivo também é substituída.
    const comArquivo = congelado({ abas: ["arquivo:foto.png", "status"], ativa: "arquivo:foto.png" });
    const rArq = abrirOuSubstituir(comArquivo, idDaNota("c.md"));
    expect(rArq.abas).toEqual(["nota:c.md", "status"]);
    expect(rArq.ativa).toBe("nota:c.md");
  });

  it("abrirOuSubstituir abre nova aba quando protegida, quando ativa é módulo ou quando novaAba=true", () => {
    const inicio = congelado({ abas: ["nota:a.md", "configuracoes"], ativa: "nota:a.md" });
    const protegida = abrirOuSubstituir(inicio, idDaNota("b.md"), { protegida: true });
    expect(protegida.abas).toEqual(["nota:a.md", "configuracoes", "nota:b.md"]);
    expect(protegida.ativa).toBe("nota:b.md");

    const explicita = abrirOuSubstituir(inicio, idDaNota("b.md"), { novaAba: true });
    expect(explicita.abas).toEqual(["nota:a.md", "configuracoes", "nota:b.md"]);

    const moduloAtivo = congelado({ abas: ["nota:a.md", "configuracoes"], ativa: "configuracoes" });
    const deModulo = abrirOuSubstituir(moduloAtivo, idDaNota("b.md"));
    expect(deModulo.abas).toEqual(["nota:a.md", "configuracoes", "nota:b.md"]);
    expect(deModulo.ativa).toBe("nota:b.md");

    // Se a nota já está aberta, só ativa sem duplicar nem remover a anterior.
    const jaAberta = congelado({ abas: ["nota:a.md", "nota:b.md"], ativa: "nota:a.md" });
    const ativou = abrirOuSubstituir(jaAberta, idDaNota("b.md"));
    expect(ativou.abas).toEqual(["nota:a.md", "nota:b.md"]);
    expect(ativou.ativa).toBe("nota:b.md");
  });

  it("ativarNotas volta para a árvore e ativa a última nota/arquivo ou null", () => {
    const emModulo = congelado({
      abas: ["nota:a.md", "arquivo:x.png", "configuracoes"],
      ativa: "configuracoes",
      esquerdaAberta: false,
      visaoEsquerda: "tags",
    });
    const r = ativarNotas(emModulo, ["nota:a.md", "arquivo:x.png", "configuracoes"]);
    expect(r.esquerdaAberta).toBe(true);
    expect(r.visaoEsquerda).toBe("arquivos");
    expect(r.ativa).toBe("arquivo:x.png");
    expect(r.abas).toEqual(["nota:a.md", "arquivo:x.png", "configuracoes"]);

    // Sem histórico, cai para recentes ou para a última aba de arquivo aberta.
    const semHist = ativarNotas(congelado({ abas: ["nota:a.md", "configuracoes"], ativa: "configuracoes" }));
    expect(semHist.ativa).toBe("nota:a.md");

    // Sem nenhuma nota/arquivo aberto, ativa fica null mantendo as abas de módulo.
    const soModulos = ativarNotas(congelado({ abas: ["status", "configuracoes"], ativa: "configuracoes" }));
    expect(soModulos.ativa).toBeNull();
    expect(soModulos.abas).toEqual(["status", "configuracoes"]);
    expect(soModulos.visaoEsquerda).toBe("arquivos");
  });

  it("usaPainelDoModulo identifica módulos com painel próprio e sessões usa mesmo ícone de Logs", () => {
    expect(usaPainelDoModulo(null)).toBe(false);
    expect(usaPainelDoModulo("status")).toBe(false);
    expect(usaPainelDoModulo("grafo")).toBe(false);
    expect(usaPainelDoModulo("configuracoes")).toBe(true);
    expect(usaPainelDoModulo("aparencia")).toBe(true);
    expect(usaPainelDoModulo("segredos")).toBe(true);
    expect(usaPainelDoModulo("sessoes")).toBe(true);
    const modSessoes = definicaoDoModulo("sessoes");
    expect(modSessoes.rotulo).toBe("Logs de Sessão");
    expect(modSessoes.icone).toBe(itemDoMenu("cfg-logs")?.icone);
  });

  it("aba de quadro tem id com prefixo e caminho", () => {
    const id = idDoQuadro("Projetos/Quadro.md");
    expect(id).toBe("quadro:Projetos/Quadro.md");
    expect(ehIdQuadro(id)).toBe(true);
    expect(ehIdAba(id)).toBe(true);
    expect(ehIdNota(id)).toBe(false);
    expect(ehIdModulo(id)).toBe(false);
    expect(caminhoDoQuadro(id)).toBe("Projetos/Quadro.md");
    expect(caminhoDaAba(id)).toBe("Projetos/Quadro.md");
    expect(rotuloDaAba(id)).toBe("Quadro");
    expect(rotuloDaAba(idDoQuadro("Board.MD"))).toBe("Board");
    expect(ehIdQuadro("quadro:")).toBe(false);
    expect(ehIdQuadro("quadro:/fora.md")).toBe(false);
    expect(ehIdQuadro("quadro:../fora.md")).toBe(false);
    expect(ehIdQuadro("quadro:sem-extensao")).toBe(false);
    expect(ehIdAba("quadro:sem-extensao")).toBe(false);
  });

  it("renomear mantém a aba de quadro", () => {
    const inicio = congelado({
      abas: ["status", "quadro:Pasta/Board.md", "nota:Pasta/Nota.md"],
      ativa: "quadro:Pasta/Board.md",
      recentes: ["Pasta/Board.md"],
    });
    const rPasta = renomearCaminho(inicio, "Pasta", "Nova", true);
    expect(rPasta.abas).toEqual(["status", "quadro:Nova/Board.md", "nota:Nova/Nota.md"]);
    expect(rPasta.ativa).toBe("quadro:Nova/Board.md");
    expect(rPasta.recentes).toEqual(["Nova/Board.md"]);

    const rArquivo = renomearCaminho(inicio, "Pasta/Board.md", "Pasta/Outro.MD", false);
    expect(rArquivo.abas).toEqual(["status", "quadro:Pasta/Outro.MD", "nota:Pasta/Nota.md"]);
    expect(rArquivo.ativa).toBe("quadro:Pasta/Outro.MD");

    const rTxt = renomearCaminho(inicio, "Pasta/Board.md", "Pasta/Board.txt", false);
    expect(rTxt.abas).toEqual(["status", "arquivo:Pasta/Board.txt", "nota:Pasta/Nota.md"]);
    expect(rTxt.ativa).toBe("arquivo:Pasta/Board.txt");
  });

  it("aba kanban antiga é descartada ao carregar", () => {
    expect(ehIdModulo("kanban")).toBe(false);
    expect(MODULOS.some((m) => (m.id as string) === "kanban")).toBe(false);
    const r = carregar(JSON.stringify({ abas: ["kanban", "status", "quadro:Projetos/Q.md"], ativa: "kanban" }));
    expect(r.abas).toEqual(["status", "quadro:Projetos/Q.md"]);
    expect(r.ativa).toBe("status");
  });
});

describe("mostrarVisaoNoPainel (AIE-72)", () => {
  it("abre o painel, sai dos modos foco e trabalho e escolhe a visão", () => {
    const base: EstadoCasca = { ...ESTADO_INICIAL, esquerdaAberta: false, telaCheia: "trabalho", visaoEsquerda: "tags" };
    const r = mostrarVisaoNoPainel(base, "arquivos");
    expect(r.esquerdaAberta).toBe(true);
    expect(r.telaCheia).toBe("nenhum");
    expect(r.visaoEsquerda).toBe("arquivos");
    // Não muda o estado de origem.
    expect(base.esquerdaAberta).toBe(false);
  });

  it("mantém a aba ativa quando o módulo ativo não troca o painel", () => {
    const base = abrir(ESTADO_INICIAL, "grafo");
    const r = mostrarVisaoNoPainel(base, "busca");
    expect(r.ativa).toBe("grafo");
    expect(r.visaoEsquerda).toBe("busca");
  });

  it("volta para a aba de notas quando o módulo ativo ocupa o painel (Configurações)", () => {
    let e = abrir(ESTADO_INICIAL, "nota:Pasta/Nota.md");
    e = abrir(e, "configuracoes");
    expect(e.ativa).toBe("configuracoes");
    const r = mostrarVisaoNoPainel(e, "arquivos");
    expect(r.ativa).toBe("nota:Pasta/Nota.md");
    expect(r.visaoEsquerda).toBe("arquivos");
    expect(r.esquerdaAberta).toBe(true);
  });
});

describe("histórico e reabertura de abas", () => {
  it("registra visitas, volta e avança pulando abas que já foram fechadas", () => {
    let estado = abrir(abrir(ESTADO_INICIAL, "grafo"), "segredos");
    let hist = registrarVisitaAba(HISTORICO_ABAS_INICIAL, "status");
    hist = registrarVisitaAba(hist, "grafo");
    hist = registrarVisitaAba(hist, "segredos");
    // Visitar a mesma aba não duplica nem altera o histórico.
    expect(registrarVisitaAba(hist, "segredos")).toBe(hist);

    // Fecha "grafo": voltar a partir de "segredos" deve pular direto para "status".
    estado = fechar(estado, "grafo");
    expect(podeVoltarAba(hist, estado.abas)).toBe(true);
    expect(podeAvancarAba(hist, estado.abas)).toBe(false);

    const voltou = voltarAba(estado, hist);
    expect(voltou.moveu).toBe(true);
    expect(voltou.estado.ativa).toBe("status");
    expect(podeAvancarAba(voltou.historico, voltou.estado.abas)).toBe(true);

    const avancou = avancarAba(voltou.estado, voltou.historico);
    expect(avancou.moveu).toBe(true);
    expect(avancou.estado.ativa).toBe("segredos");

    // Registrar nova visita no meio da pilha descarta o ramo "avançar".
    const ramificado = registrarVisitaAba(voltou.historico, "inspector");
    expect(ramificado.pilha).toEqual(["status", "inspector"]);
    expect(ramificado.indice).toBe(1);
  });

  it("empilha abas fechadas sem duplicar, respeita o limite e reabre a última fechada ausente", () => {
    let pilha = empilharAbaFechada([], "grafo");
    pilha = empilharAbaFechada(pilha, "inspector");
    pilha = empilharAbaFechada(pilha, "grafo");
    expect(pilha).toEqual(["inspector", "grafo"]);

    for (let i = 0; i < LIMITE_ABAS_FECHADAS + 5; i++) {
      pilha = empilharAbaFechada(pilha, idDaNota(`n${i}.md`));
    }
    expect(pilha).toHaveLength(LIMITE_ABAS_FECHADAS);

    // Se a última da pilha já está aberta, reabre a anterior ainda fechada.
    const estado = congelado({ abas: ["status", pilha[pilha.length - 1]], ativa: "status" });
    const reabriu = reabrirUltimaAbaFechada(estado, pilha);
    expect(reabriu.reaberta).toBe(pilha[pilha.length - 2]);
    expect(reabriu.estado.ativa).toBe(pilha[pilha.length - 2]);
    expect(reabriu.pilha).toHaveLength(LIMITE_ABAS_FECHADAS - 2);
  });

  it("abaAtivaProtegida detecta situações que impedem substituição da aba", () => {
    const comNota = congelado({ abas: ["nota:A.md"], ativa: "nota:A.md" });
    expect(abaAtivaProtegida(comNota, () => "sujo")).toBe(true);
    expect(abaAtivaProtegida(comNota, () => "limpo")).toBe(false);
    expect(abaAtivaProtegida(congelado({ ativa: "status" }), () => "sujo")).toBe(false);
  });
});

describe("rotearAberturaNota", () => {
  it("decide de forma síncrona para não-.md e acertos em cache", async () => {
    const rotas: string[] = [];
    await rotearAberturaNota("img/foto.png", { ehQuadroKanban: vi.fn() }, (r) => rotas.push(r));
    await rotearAberturaNota(
      "Quadro.md",
      { consultarEmCache: () => true, ehQuadroKanban: vi.fn() },
      (r) => rotas.push(r),
    );
    await rotearAberturaNota(
      "Nota.md",
      { consultarEmCache: () => false, ehQuadroKanban: vi.fn() },
      (r) => rotas.push(r),
    );
    expect(rotas).toEqual(["editor", "quadro", "editor"]);
  });

  it("consulta ehQuadroKanban quando não há cache e cai no editor em erro ou timeout", async () => {
    const quadro = await rotearAberturaNota(
      "Quadro.md",
      { consultarEmCache: () => null, ehQuadroKanban: async () => true },
      () => undefined,
    );
    expect(quadro).toBe("quadro");

    const erro = await rotearAberturaNota(
      "Falha.md",
      { ehQuadroKanban: async () => { throw new Error("falhou"); } },
      () => undefined,
    );
    expect(erro).toBe("editor");

    vi.useFakeTimers();
    try {
      const rotas: string[] = [];
      const promessa = rotearAberturaNota(
        "Lento.md",
        { ehQuadroKanban: () => new Promise(() => undefined), prazoMs: 50 },
        (r) => rotas.push(r),
      );
      await vi.advanceTimersByTimeAsync(50);
      expect(await promessa).toBe("editor");
      expect(rotas).toEqual(["editor"]);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("fecharAbaComFlush e salvarTodasAntesDeSair", () => {
  it("fecha e empilha a aba quando o salvamento sucede; mantém aberta e ativa quando falha", async () => {
    const inicio = congelado({ abas: ["status", "nota:A.md", "nota:B.md"], ativa: "nota:B.md" });

    const falhou = await fecharAbaComFlush(inicio, "nota:A.md", {
      pilhaFechadas: [],
      salvarAntesDeFechar: async () => false,
    });
    expect(falhou.fechou).toBe(false);
    expect(falhou.estado.ativa).toBe("nota:A.md");
    expect(falhou.pilhaFechadas).toEqual([]);

    const fechou = await fecharAbaComFlush(inicio, "nota:A.md", {
      pilhaFechadas: [],
      salvarAntesDeFechar: async () => true,
    });
    expect(fechou.fechou).toBe(true);
    expect(fechou.caminhoSalvo).toBe("A.md");
    expect(fechou.estado.abas).toEqual(["status", "nota:B.md"]);
    expect(fechou.pilhaFechadas).toEqual(["nota:A.md"]);
  });

  it("confirma saída quando tudo salva e cancela com mensagem quando falha", async () => {
    const sair = vi.fn(async () => undefined);
    const cancelar = vi.fn(async () => undefined);
    const ok = await salvarTodasAntesDeSair({
      salvarTodos: async () => true,
      decidirSaida: (salvou) => (salvou ? { acao: "sair" } : { acao: "avisar", mensagem: "erro" }),
      sairDoApp: sair,
      cancelarSaida: cancelar,
    });
    expect(ok).toEqual({ saiu: true, mensagemErro: null });
    expect(sair).toHaveBeenCalledTimes(1);
    expect(cancelar).not.toHaveBeenCalled();

    sair.mockClear();
    const falha = await salvarTodasAntesDeSair({
      salvarTodos: async () => false,
      decidirSaida: (salvou) => (salvou ? { acao: "sair" } : { acao: "avisar", mensagem: "há pendentes" }),
      sairDoApp: sair,
      cancelarSaida: cancelar,
    });
    expect(falha).toEqual({ saiu: false, mensagemErro: "há pendentes" });
    expect(cancelar).toHaveBeenCalledTimes(1);
    expect(sair).not.toHaveBeenCalled();
  });
});

describe("metadados declarativos de MODULOS", () => {
  it("expõe pacoteOpcional, painel direito e comando de forma consistente", () => {
    expect(usaPainelDireitoDoModulo("sessoes")).toBe(true);
    expect(usaPainelDireitoDoModulo("status")).toBe(false);
    expect(usaPainelDireitoDoModulo(null)).toBe(false);
    expect(comandoDoModulo(definicaoDoModulo("grafo"))).toEqual({ id: "abrir-grafo", rotulo: "Abrir o grafo" });
    expect(comandoDoModulo(definicaoDoModulo("status"))).toEqual({ id: "abrir-status", rotulo: "Abrir Status" });
    expect(PACOTE_POR_ID["grafo"]).toBe("grafo-codigo");
    expect(PACOTE_POR_ID["abrir-templates"]).toBe("moldes");
    expect(PACOTE_POR_ID["stickynotes"]).toBe("sticky-foco-ditado");
  });
});
