import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ATRASO_SALVAR_MS,
  INTERVALO_DISCO_MS,
  MAXIMO_RODADAS,
  caminhoDaCopia,
  contarPalavras,
  criarSessaoDocumento,
  rotuloDeSituacao,
  type AdaptadorArmazenamentoDocumento,
  type DocumentoLido,
  type ResultadoDoSalvamento,
  type Situacao,
} from "./salvamento";

interface ArquivoMemoria {
  texto: string;
  versao: string;
  somenteLeitura: boolean;
}

interface EnvioPendente {
  caminho: string;
  texto: string;
  versaoBase: string;
  resolver: (r: ResultadoDoSalvamento) => void;
}

function criarArmazenamentoEmMemoria(
  caminhoInicial = "Notas/teste.md",
  conteudoInicial: ArquivoMemoria = { texto: "texto salvo", versao: "v1", somenteLeitura: false },
) {
  const arquivos = new Map<string, ArquivoMemoria>([[caminhoInicial, { ...conteudoInicial }]]);
  let contadorVersao = 1;
  let pausarSalvamentos = false;
  const pendentes: EnvioPendente[] = [];
  const salvamentos: Array<{ caminho: string; texto: string; versaoBase: string }> = [];
  const copias: Array<{ caminho: string; texto: string }> = [];
  let chamadasVersao = 0;
  let erroProximoSalvar: string | null = null;
  let localizarMovidaFn: AdaptadorArmazenamentoDocumento["localizarMovida"];

  function aplicarSalvar(caminho: string, texto: string, versaoBase: string): ResultadoDoSalvamento {
    if (erroProximoSalvar !== null) {
      const mensagem = erroProximoSalvar;
      erroProximoSalvar = null;
      return { tipo: "erro", mensagem };
    }
    const atual = arquivos.get(caminho);
    if (!atual) {
      return { tipo: "conflito", versaoDisco: null };
    }
    if (atual.versao !== versaoBase) {
      return { tipo: "conflito", versaoDisco: atual.versao };
    }
    contadorVersao++;
    const novaVersao = `v${contadorVersao}`;
    arquivos.set(caminho, { ...atual, texto, versao: novaVersao });
    return { tipo: "gravado", versao: novaVersao, textoEnviado: texto };
  }

  const adaptador: AdaptadorArmazenamentoDocumento = {
    async ler(caminho): Promise<DocumentoLido> {
      const arq = arquivos.get(caminho);
      if (!arq) throw new Error(`Arquivo não encontrado: ${caminho}`);
      return { ...arq };
    },
    async salvar(caminho, texto, versaoBase): Promise<ResultadoDoSalvamento> {
      salvamentos.push({ caminho, texto, versaoBase });
      if (pausarSalvamentos) {
        return new Promise<ResultadoDoSalvamento>((resolve) => {
          pendentes.push({ caminho, texto, versaoBase, resolver: resolve });
        });
      }
      return aplicarSalvar(caminho, texto, versaoBase);
    },
    async versaoDisco(caminho): Promise<string | null> {
      chamadasVersao++;
      return arquivos.get(caminho)?.versao ?? null;
    },
    async criarCopia(caminhoCopia, texto): Promise<void> {
      copias.push({ caminho: caminhoCopia, texto });
      arquivos.set(caminhoCopia, { texto, versao: "v1", somenteLeitura: false });
    },
    localizarMovida(caminho, versaoBase, textoAtual) {
      return localizarMovidaFn ? localizarMovidaFn(caminho, versaoBase, textoAtual) : Promise.resolve(null);
    },
  };

  return {
    arquivos,
    adaptador,
    salvamentos,
    copias,
    get chamadasVersao() {
      return chamadasVersao;
    },
    pausar() {
      pausarSalvamentos = true;
    },
    retomar() {
      pausarSalvamentos = false;
    },
    resolverProximoEnvio(resultado?: ResultadoDoSalvamento) {
      const item = pendentes.shift();
      if (!item) throw new Error("Nenhum salvamento pendente.");
      item.resolver(resultado ?? aplicarSalvar(item.caminho, item.texto, item.versaoBase));
    },
    pendentes() {
      return pendentes;
    },
    alterarExternamente(caminho: string, texto: string, novaVersao?: string) {
      const atual = arquivos.get(caminho);
      contadorVersao++;
      arquivos.set(caminho, {
        texto,
        versao: novaVersao ?? `v${contadorVersao}`,
        somenteLeitura: atual?.somenteLeitura ?? false,
      });
    },
    definirErroNoProximoSalvar(mensagem: string) {
      erroProximoSalvar = mensagem;
    },
    definirLocalizarMovida(fn: AdaptadorArmazenamentoDocumento["localizarMovida"]) {
      localizarMovidaFn = fn;
    },
  };
}

function criarHarness(opcoes?: {
  caminho?: string;
  inicial?: ArquivoMemoria;
  comLocalizarMovida?: boolean;
  estaVisivel?: () => boolean;
}) {
  const caminho = opcoes?.caminho ?? "Notas/teste.md";
  const inicial = opcoes?.inicial ?? { texto: "texto salvo", versao: "v1", somenteLeitura: false };
  const mem = criarArmazenamentoEmMemoria(caminho, inicial);
  let textoEditor = inicial.texto;
  const avisos: string[] = [];
  const mudancasCaminho: Array<{ de: string; para: string }> = [];
  const situacoesVistas: Situacao[] = [];

  const adaptador: AdaptadorArmazenamentoDocumento = opcoes?.comLocalizarMovida
    ? mem.adaptador
    : {
        ler: mem.adaptador.ler,
        salvar: mem.adaptador.salvar,
        versaoDisco: mem.adaptador.versaoDisco,
        criarCopia: mem.adaptador.criarCopia,
      };

  const sessao = criarSessaoDocumento({
    caminho,
    inicial: { versao: inicial.versao, texto: inicial.texto, somenteLeitura: inicial.somenteLeitura },
    adaptador,
    obterTextoAtual: () => textoEditor,
    aoAplicarTextoDoDisco: (texto) => {
      textoEditor = texto;
    },
    aoLocalizarMovida: (para, de) => {
      mudancasCaminho.push({ de, para });
    },
    aoAvisar: (msg) => {
      avisos.push(msg);
    },
    estaVisivel: opcoes?.estaVisivel,
  });

  sessao.assinar(() => {
    situacoesVistas.push(sessao.ler().situacao);
  });

  return {
    mem,
    sessao,
    avisos,
    mudancasCaminho,
    situacoesVistas,
    lerTexto: () => textoEditor,
    editar(novoTexto: string) {
      textoEditor = novoTexto;
      sessao.notificarEdicao();
    },
  };
}

describe("SessaoDocumento", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("salva com debounce de 1,5 s e percorre sujo -> salvando -> limpo", async () => {
    const h = criarHarness();
    h.mem.pausar();
    h.sessao.iniciar();

    expect(h.sessao.ler().situacao).toBe("limpo");

    h.editar("editado 1");
    expect(h.sessao.ler().situacao).toBe("sujo");

    // Antes de 1,5 s não envia; nova edição reinicia o debounce.
    await vi.advanceTimersByTimeAsync(1000);
    expect(h.mem.salvamentos).toHaveLength(0);

    h.editar("editado 2");
    await vi.advanceTimersByTimeAsync(ATRASO_SALVAR_MS - 100);
    expect(h.mem.salvamentos).toHaveLength(0);

    await vi.advanceTimersByTimeAsync(100);
    expect(h.mem.salvamentos).toHaveLength(1);
    expect(h.mem.salvamentos[0].texto).toBe("editado 2");
    expect(h.sessao.ler().situacao).toBe("salvando");

    h.mem.resolverProximoEnvio();
    await vi.advanceTimersByTimeAsync(0);

    expect(h.sessao.ler().situacao).toBe("limpo");
    expect(h.sessao.ler().textoSalvo).toBe("editado 2");
    expect(h.situacoesVistas).toEqual(["sujo", "salvando", "limpo"]);
    await h.sessao.encerrar();
  });

  it("desfazer de volta ao texto salvo limpa o estado e cancela o debounce", async () => {
    const h = criarHarness();
    h.sessao.iniciar();

    h.editar("alterado");
    expect(h.sessao.ler().situacao).toBe("sujo");

    h.editar("texto salvo");
    expect(h.sessao.ler().situacao).toBe("limpo");

    await vi.advanceTimersByTimeAsync(ATRASO_SALVAR_MS + 100);
    expect(h.mem.salvamentos).toHaveLength(0);
    await h.sessao.encerrar();
  });

  it("serializa edições que chegam durante um envio e respeita o limite de rodadas", async () => {
    const h = criarHarness();
    h.mem.pausar();
    h.sessao.iniciar();

    h.editar("r1");
    const promessa = h.sessao.salvarAgora();
    expect(h.mem.salvamentos).toHaveLength(1);
    expect(h.sessao.ler().situacao).toBe("salvando");

    // Usuário continua digitando enquanto cada envio está em curso (excede MAXIMO_RODADAS = 3).
    for (let i = 2; i <= MAXIMO_RODADAS + 1; i++) {
      h.editar(`r${i}`);
      h.mem.resolverProximoEnvio();
      await vi.advanceTimersByTimeAsync(0);
    }

    const ok = await promessa;
    expect(ok).toBe(false);
    expect(h.mem.salvamentos).toHaveLength(MAXIMO_RODADAS);
    expect(h.sessao.ler().situacao).toBe("sujo");

    // A quarta edição fica agendada para o próximo debounce.
    h.mem.retomar();
    await vi.advanceTimersByTimeAsync(ATRASO_SALVAR_MS);
    expect(h.mem.salvamentos).toHaveLength(MAXIMO_RODADAS + 1);
    expect(h.mem.salvamentos[MAXIMO_RODADAS].texto).toBe(`r${MAXIMO_RODADAS + 1}`);
    expect(h.sessao.ler().situacao).toBe("limpo");
    await h.sessao.encerrar();
  });

  it("encerrar(textoFinal) grava alterações pendentes inclusive quando já há envio em curso", async () => {
    // Caso 1: sujo sem envio em curso.
    const h1 = criarHarness();
    h1.editar("rascunho pendente");
    await h1.sessao.encerrar("texto final ao desmontar");
    expect(h1.mem.arquivos.get("Notas/teste.md")?.texto).toBe("texto final ao desmontar");

    // Caso 2: envio em curso + texto alterado antes de encerrar.
    const h2 = criarHarness();
    h2.mem.pausar();
    h2.editar("primeiro");
    void h2.sessao.salvarAgora();
    expect(h2.mem.salvamentos).toHaveLength(1);

    const encerrando = h2.sessao.encerrar("ultimo texto");
    h2.mem.resolverProximoEnvio();
    await vi.advanceTimersByTimeAsync(0);
    expect(h2.mem.salvamentos).toHaveLength(2);
    expect(h2.mem.salvamentos[1]).toMatchObject({ texto: "ultimo texto", versaoBase: "v2" });

    h2.mem.resolverProximoEnvio();
    await encerrando;
    expect(h2.mem.arquivos.get("Notas/teste.md")?.texto).toBe("ultimo texto");
  });

  it("polling de 2 s recarrega arquivo limpo, sinaliza conflito se sujo e pula quando salvando ou oculto", async () => {
    let visivel = true;
    const h = criarHarness({ estaVisivel: () => visivel });
    h.sessao.iniciar();

    // Oculto: pula a conferência.
    visivel = false;
    await vi.advanceTimersByTimeAsync(INTERVALO_DISCO_MS);
    expect(h.mem.chamadasVersao).toBe(0);

    // Visível e limpo com alteração externa: recarrega automaticamente.
    visivel = true;
    h.mem.alterarExternamente("Notas/teste.md", "texto externo");
    await vi.advanceTimersByTimeAsync(INTERVALO_DISCO_MS);
    expect(h.mem.chamadasVersao).toBe(1);
    expect(h.lerTexto()).toBe("texto externo");
    expect(h.sessao.ler().situacao).toBe("limpo");

    // Durante salvamento: pula a conferência.
    h.mem.pausar();
    h.editar("local em curso");
    const salvamento = h.sessao.salvarAgora();
    expect(h.sessao.ler().situacao).toBe("salvando");
    await vi.advanceTimersByTimeAsync(INTERVALO_DISCO_MS);
    expect(h.mem.chamadasVersao).toBe(1);
    h.mem.resolverProximoEnvio();
    await salvamento;
    h.mem.retomar();

    // Sujo + alteração externa: entra em conflito sem apagar o texto do editor.
    h.editar("edição local");
    h.mem.alterarExternamente("Notas/teste.md", "outra versão externa", "v99");
    await vi.advanceTimersByTimeAsync(INTERVALO_DISCO_MS);
    expect(h.sessao.ler().situacao).toBe("conflito");
    expect(h.sessao.ler().versaoDisco).toBe("v99");
    expect(h.lerTexto()).toBe("edição local");
    await h.sessao.encerrar();
  });

  it("resolve conflito mantendo minha versão, salvando como cópia ou recarregando do disco", async () => {
    // 1. manterMinhaVersao sobrescreve usando versaoDisco como base.
    const h1 = criarHarness();
    h1.editar("minha edição");
    h1.mem.alterarExternamente("Notas/teste.md", "disco externo", "v10");
    await h1.sessao.conferirDisco();
    expect(h1.sessao.ler().situacao).toBe("conflito");

    const mantida = await h1.sessao.manterMinhaVersao();
    expect(mantida).toBe(true);
    expect(h1.sessao.ler().situacao).toBe("limpo");
    expect(h1.mem.arquivos.get("Notas/teste.md")?.texto).toBe("minha edição");

    // 2. salvarComoCopia cria cópia datada e recarrega o arquivo original do disco.
    const h2 = criarHarness();
    h2.editar("minha versão para cópia");
    h2.mem.alterarExternamente("Notas/teste.md", "versão do disco", "v20");
    await h2.sessao.conferirDisco();
    const caminhoCopia = await h2.sessao.salvarComoCopia();
    expect(caminhoCopia).toMatch(/^Notas\/teste \(cópia \d{4}-\d{2}-\d{2} \d{4}\)\.md$/);
    expect(h2.mem.copias).toHaveLength(1);
    expect(h2.mem.copias[0].texto).toBe("minha versão para cópia");
    expect(h2.lerTexto()).toBe("versão do disco");
    expect(h2.sessao.ler().situacao).toBe("limpo");

    // 3. recarregarDoDisco descarta edição local e adota o disco.
    const h3 = criarHarness();
    h3.editar("descartável");
    h3.mem.alterarExternamente("Notas/teste.md", "disco limpo", "v30");
    await h3.sessao.conferirDisco();
    expect(await h3.sessao.recarregarDoDisco(false)).toBe(true);
    expect(h3.lerTexto()).toBe("disco limpo");
    expect(h3.sessao.ler().situacao).toBe("limpo");
  });

  it("recupera nota movida quando localizarMovida está configurado", async () => {
    const h = criarHarness({ comLocalizarMovida: true });
    h.mem.definirLocalizarMovida(async (caminhoAntigo) => {
      if (caminhoAntigo === "Notas/teste.md") return "Arquivo/teste.md";
      return null;
    });

    // Move o arquivo no armazenamento em memória.
    const dados = h.mem.arquivos.get("Notas/teste.md")!;
    h.mem.arquivos.delete("Notas/teste.md");
    h.mem.arquivos.set("Arquivo/teste.md", dados);

    h.editar("editada antes de mover");
    await h.sessao.conferirDisco();

    expect(h.mudancasCaminho).toEqual([{ de: "Notas/teste.md", para: "Arquivo/teste.md" }]);
    expect(h.sessao.ler().situacao).toBe("sujo");

    // Próximo salvamento grava já no novo caminho.
    expect(await h.sessao.salvarAgora()).toBe(true);
    expect(h.mem.arquivos.get("Arquivo/teste.md")?.texto).toBe("editada antes de mover");
  });

  it("arquivo somente leitura recarrega ao mudar no disco e vira apagada se for excluído", async () => {
    const h = criarHarness({
      inicial: { texto: "original", versao: "v1", somenteLeitura: true },
    });
    expect(h.sessao.ler().situacao).toBe("somente-leitura");

    h.mem.alterarExternamente("Notas/teste.md", "atualizado fora", "v2");
    await h.sessao.conferirDisco();
    expect(h.lerTexto()).toBe("atualizado fora");
    expect(h.sessao.ler().situacao).toBe("somente-leitura");

    h.mem.arquivos.delete("Notas/teste.md");
    await h.sessao.conferirDisco();
    expect(h.sessao.ler().situacao).toBe("apagada");
    expect(await h.sessao.salvarAgora(true)).toBe(true);
    expect(await h.sessao.salvarAgora(false)).toBe(false);
  });

  it("mantém erro ao falhar gravação e permite nova tentativa", async () => {
    const h = criarHarness();
    h.mem.definirErroNoProximoSalvar("Disco cheio");
    h.editar("novo conteúdo");
    expect(await h.sessao.salvarAgora()).toBe(false);

    expect(h.sessao.ler().situacao).toBe("erro");
    expect(h.sessao.ler().mensagem).toBe("Disco cheio");

    expect(await h.sessao.salvarAgora()).toBe(true);
    expect(h.sessao.ler().situacao).toBe("limpo");
    expect(h.mem.arquivos.get("Notas/teste.md")?.texto).toBe("novo conteúdo");
  });

  it("rotuloDeSituacao, contarPalavras e caminhoDaCopia", () => {
    const rotulos = (situacao: Situacao) =>
      rotuloDeSituacao({
        situacao,
        versaoBase: "v1",
        textoSalvo: "",
        versaoDisco: null,
        mensagem: null,
      });

    expect(rotulos("limpo")).toBe("Salvo");
    expect(rotulos("sujo")).toBe("Alterações não salvas");
    expect(rotulos("salvando")).toBe("Salvando...");
    expect(rotulos("conflito")).toBe("Conflito: a nota mudou no disco");
    expect(rotulos("erro")).toBe("Erro ao salvar");
    expect(rotulos("somente-leitura")).toBe("Somente leitura");
    expect(rotulos("apagada")).toBe("Nota apagada ou movida");

    expect(contarPalavras("")).toBe(0);
    expect(contarPalavras("---\ntitulo: muitas palavras aqui\ntags: [a, b]\n---\nOlá, mundo!")).toBe(2);
    expect(contarPalavras("Uma frase - com travessão — e 3 números.\n\n* item")).toBe(8);
    expect(contarPalavras("ação\tcoração  pé")).toBe(3);
    expect(contarPalavras("--- sem frontmatter")).toBe(2);

    const data = new Date(2026, 11, 5, 9, 4);
    expect(caminhoDaCopia("Notas/minha.md", data)).toBe("Notas/minha (cópia 2026-12-05 0904).md");
    expect(caminhoDaCopia("Pasta\\quadro.canvas", data)).toBe("Pasta\\quadro (cópia 2026-12-05 0904).canvas");
    expect(caminhoDaCopia("sem_extensao", data)).toBe("sem_extensao (cópia 2026-12-05 0904)");
    expect(caminhoDaCopia(".gitignore", data)).toBe(".gitignore (cópia 2026-12-05 0904)");
  });
});
