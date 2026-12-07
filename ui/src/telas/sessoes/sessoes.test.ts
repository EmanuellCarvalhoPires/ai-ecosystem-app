import { describe, expect, it } from "vitest";
import type { EventoSessao, ImagemSessao, ResumoSessao } from "./apiSessoes";

async function lerSessoesCss(): Promise<string> {
  const moduloFs = "node:fs";
  const { readFileSync } = (await import(/* @vite-ignore */ moduloFs)) as {
    readFileSync: (caminho: URL, codificacao: "utf8") => string;
  };
  return readFileSync(new URL("./sessoes.css", import.meta.url), "utf8");
}
import {
  FILTRO_SESSOES_VAZIO,
  agruparEventos,
  agruparSessoes,
  agruparTurnosVisuais,
  contarPorOrigem,
  dataUrlDaImagemSessao,
  filtrarSessoes,
  juntarListas,
  legendaDaSessao,
  mimeImagemPorCaminho,
  montarArvoreSessoes,
  montarPromptLogSessao,
  prepararMarkdownComImagens,
  removerFrontmatterMarkdown,
  rotuloAgente,
  rotuloPapel,
  rotuloTipoFilha,
  separarRodapeControle,
  type BlocoConversa,
} from "./sessoes";

function sessao(
  id: string,
  mtime_ms: number,
  oculta = false,
  agente = "claude",
  titulo = id,
  extras?: Partial<ResumoSessao>,
): ResumoSessao {
  return { agente, id, titulo, cwd: null, mtime_ms, tamanho: 100, oculta, ...extras };
}

const MINUTO = 60_000;
const HORA = 60 * MINUTO;
const DIA = 24 * HORA;
// Meio-dia local, para "3 horas antes" ainda cair no mesmo dia.
const AGORA = new Date(2026, 10, 17, 12, 0, 0).getTime();

describe("sessões de IA", () => {
  it("agrupa em andamento, hoje, ontem, esta semana e anteriores", () => {
    const lista = [
      sessao("andamento", AGORA - 2 * MINUTO),
      sessao("hoje", AGORA - 3 * HORA),
      sessao("ontem", AGORA - DIA),
      sessao("semana", AGORA - 4 * DIA),
      sessao("antiga", AGORA - 20 * DIA),
    ];
    const grupos = agruparSessoes(lista, AGORA);
    expect(grupos.emAndamento.map((s) => s.id)).toEqual(["andamento"]);
    expect(grupos.hoje.map((s) => s.id)).toEqual(["hoje"]);
    expect(grupos.ontem.map((s) => s.id)).toEqual(["ontem"]);
    expect(grupos.estaSemana.map((s) => s.id)).toEqual(["semana"]);
    expect(grupos.anteriores.map((s) => s.id)).toEqual(["antiga"]);
  });

  it("filtro vazio esconde as automáticas; o filtro 'automáticas' mostra só elas", () => {
    const lista = [sessao("a", AGORA), sessao("auto", AGORA, true)];
    expect(filtrarSessoes(lista, FILTRO_SESSOES_VAZIO, AGORA).map((s) => s.id)).toEqual(["a"]);
    const so = filtrarSessoes(lista, { ...FILTRO_SESSOES_VAZIO, origem: "automaticas" }, AGORA);
    expect(so.map((s) => s.id)).toEqual(["auto"]);
  });

  it("filtra por origem, período e texto sem diferenciar acentos", () => {
    const lista = [
      sessao("c1", AGORA - HORA, false, "claude", "Revisão do código"),
      sessao("g1", AGORA - 3 * DIA, false, "antigravity", "Outra coisa"),
    ];
    const ids = (f: Partial<typeof FILTRO_SESSOES_VAZIO>) =>
      filtrarSessoes(lista, { ...FILTRO_SESSOES_VAZIO, ...f }, AGORA).map((s) => s.id);
    expect(ids({ origem: "antigravity" })).toEqual(["g1"]);
    expect(ids({ periodo: "hoje" })).toEqual(["c1"]);
    expect(ids({ periodo: "7dias" })).toEqual(["c1", "g1"]);
    expect(ids({ texto: "revisao CODIGO" })).toEqual(["c1"]);
  });

  it("conta por origem", () => {
    const lista = [sessao("a", AGORA), sessao("b", AGORA, false, "antigravity"), sessao("c", AGORA, true)];
    expect(contarPorOrigem(lista)).toEqual({ todas: 2, claude: 1, antigravity: 1, grok: 0, "ia-local": 0, automaticas: 1 });
  });

  it("o Grok Build tem filtro, contagem e rótulo próprios", () => {
    const lista = [sessao("a", AGORA), sessao("k1", AGORA, false, "grok"), sessao("k2", AGORA - MINUTO, false, "grok")];
    expect(contarPorOrigem(lista)).toMatchObject({ todas: 3, claude: 1, grok: 2 });
    const so = filtrarSessoes(lista, { ...FILTRO_SESSOES_VAZIO, origem: "grok" }, AGORA);
    expect(so.map((s) => s.id)).toEqual(["k1", "k2"]);
    expect(rotuloAgente("grok")).toBe("Grok Build");
  });

  it("a IA local tem filtro, contagem, rótulo e legenda próprios", () => {
    const lista = [sessao("a", AGORA), sessao("log-1", AGORA - MINUTO, false, "ia-local", "Resumir os arquivos"), sessao("log-2", AGORA, false, "ia-local")];
    expect(contarPorOrigem(lista)).toMatchObject({ todas: 3, claude: 1, "ia-local": 2 });
    const so = filtrarSessoes(lista, { ...FILTRO_SESSOES_VAZIO, origem: "ia-local" }, AGORA);
    expect(so.map((s) => s.id)).toEqual(["log-1", "log-2"]);
    expect(rotuloAgente("ia-local")).toBe("IA local");
    expect(rotuloPapel("assistente", "ia-local")).toBe("IA local");
    expect(legendaDaSessao(sessao("log-1", AGORA, false, "ia-local"), "11:08")).toBe("IA local · Busca com IA · 11:08");
  });

  it("junta os logs da IA local à lista, do mais novo ao mais antigo", () => {
    const claude = [sessao("c1", AGORA - 3 * HORA), sessao("c2", AGORA - DIA)];
    const ia = [sessao("l1", AGORA - HORA, false, "ia-local"), sessao("l2", AGORA - 2 * DIA, false, "ia-local")];
    expect(juntarListas(claude, ia).map((s) => s.id)).toEqual(["l1", "c1", "c2", "l2"]);
    expect(juntarListas(claude, [])).toBe(claude);
  });

  it("agrupa filhas sob a sessão principal sem duplicar nem deixar solta no topo", () => {
    const pai = sessao("pai", AGORA - HORA, false, "claude", "História DEVAT-43");
    const sub = sessao("pai::agent-1", AGORA - 30 * MINUTO, false, "claude", "Revisar testes", {
      pai_id: "pai",
      tipo_filha: "subagente",
    });
    const fork = sessao("fork-1", AGORA - 15 * MINUTO, false, "claude", "Exploração paralela", {
      pai_id: "pai",
      tipo_filha: "fork",
    });
    const outra = sessao("outra", AGORA - 2 * HORA, false, "antigravity", "Outra conversa");

    const arvore = montarArvoreSessoes([pai, sub, fork, outra], [pai, sub, fork, outra]);
    expect(arvore.map((n) => n.sessao.id)).toEqual(["pai", "outra"]);
    expect(arvore[0]?.filhas.map((f) => f.id)).toEqual(["pai::agent-1", "fork-1"]);

    // Quando a busca encontra só a filha, o pai envolve apenas a filha que casou.
    const soFilha = montarArvoreSessoes([pai, sub, fork, outra], [sub], false);
    expect(soFilha.map((n) => n.sessao.id)).toEqual(["pai"]);
    expect(soFilha[0]?.filhaCorrespondeu).toBe(true);
    expect(soFilha[0]?.filhas.map((f) => f.id)).toEqual(["pai::agent-1"]);
  });

  it("separa rodapé de controle de log e remove frontmatter Markdown", () => {
    const res = separarRodapeControle("Tudo pronto.\n\n---\nLog da conversa criado em [Nota](Logs/nota.md).");
    expect(res.corpo).toBe("Tudo pronto.");
    expect(res.rodape).toContain("Log da conversa criado");

    const sem = separarRodapeControle("Resposta normal sem rodapé.");
    expect(sem.corpo).toBe("Resposta normal sem rodapé.");
    expect(sem.rodape).toBeNull();

    expect(removerFrontmatterMarkdown("---\ntags:\n  - log\n---\n\n# Título")).toBe("# Título");
  });

  it("rótulo do agente, tipo de filha e papel na linha do tempo", () => {
    expect(rotuloAgente("claude")).toBe("Claude Code");
    expect(rotuloAgente("antigravity")).toBe("Antigravity");
    expect(rotuloAgente("outro")).toBe("outro");
    expect(rotuloTipoFilha("subagente")).toBe("Subagente");
    expect(rotuloTipoFilha("fork")).toBe("Fork");
    expect(rotuloTipoFilha("lateral")).toBe("Conversa lateral");
    expect(rotuloPapel("usuario", "claude")).toBe("Você");
    expect(rotuloPapel("assistente", "claude")).toBe("Claude");
    expect(rotuloPapel("assistente", "antigravity")).toBe("Antigravity");
    expect(rotuloPapel("comando", "claude")).toBe("Comando");
    expect(rotuloPapel("arquivo", "claude")).toBe("Arquivo alterado");
  });

  it("agrupa eventos preservando imagens de usuário e assistente", () => {
    const imgUser: ImagemSessao = { nome: "print.png", mime: "image/png", dados_base64: "AAAA" };
    const imgAgent: ImagemSessao = { nome: "resp.jpg", mime: "image/jpeg", dados_base64: "BBBB" };
    const eventos: EventoSessao[] = [
      { tipo: "usuario", momento: "2026-11-25T10:00:00Z", texto: "Veja", imagens: [imgUser] },
      { tipo: "comando", momento: "2026-11-25T10:00:01Z", texto: "ls" },
      { tipo: "assistente", momento: "2026-11-25T10:00:02Z", texto: "Ok", imagens: [imgAgent] },
    ];
    const blocos = agruparEventos(eventos);
    expect(blocos).toHaveLength(3);
    expect(blocos[0]?.tipo === "usuario" ? blocos[0].imagens : undefined).toEqual([imgUser]);
    expect(blocos[2]?.tipo === "assistente" ? blocos[2].imagens : undefined).toEqual([imgAgent]);
  });

  it("converte embeds ![[...]] de imagem no Markdown preservando código e notas", () => {
    const entrada = [
      "Texto ![[Anexos/Logs/sess-1/abc123.png]] normal.",
      "Com legenda: ![[foto.JPG|Tela inicial]] e largura ![[diagrama.webp|320]].",
      "Nota embutida: ![[Outra Nota]] continua igual.",
      "Inline ``![[ignorar.png]]`` e `![[tambem.png]]`.",
      "```markdown",
      "![[bloco_codigo.png]]",
      "```",
    ].join("\n");

    const saida = prepararMarkdownComImagens(entrada);
    expect(saida).toContain("![abc123.png](aie-cofre://Anexos%2FLogs%2Fsess-1%2Fabc123.png)");
    expect(saida).toContain("![Tela inicial](aie-cofre://foto.JPG)");
    expect(saida).toContain("![diagrama.webp](aie-cofre://diagrama.webp#w=320)");
    expect(saida).toContain("![[Outra Nota]]");
    expect(saida).toContain("``![[ignorar.png]]``");
    expect(saida).toContain("`![[tambem.png]]`");
    expect(saida).toContain("```markdown\n![[bloco_codigo.png]]\n```");
  });

  it("valida MIME e data URL de imagens da sessão", () => {
    expect(mimeImagemPorCaminho("Anexos/Logs/s1/a.PNG")).toBe("image/png");
    expect(mimeImagemPorCaminho("foto.jpeg#w=200")).toBe("image/jpeg");
    expect(mimeImagemPorCaminho("nota.md")).toBeNull();

    expect(
      dataUrlDaImagemSessao({ nome: "a.png", mime: "image/png", dados_base64: "AQID" }),
    ).toBe("data:image/png;base64,AQID");
    expect(
      dataUrlDaImagemSessao({ nome: "a.html", mime: "text/html", dados_base64: "PGh0bWw+" }),
    ).toBeNull();
  });
});

describe("prompt do botão Agents de um log", () => {
  it("traz o caminho absoluto do log e pede para ler por completo e continuar de onde parou", () => {
    const caminho = String.raw`C:\Users\x\.claude\projects\p\abc.jsonl`;
    const texto = montarPromptLogSessao("Corrige o login", caminho);
    expect(texto).toContain('"Corrige o login"');
    expect(texto).toContain(caminho);
    expect(texto).toContain("Leia por completo");
    expect(texto).toContain("continue a demanda de onde ela parou");
    expect(texto).not.toContain("nota desse log");
  });

  it("cita a nota de log do cofre quando existe e tolera título vazio", () => {
    const texto = montarPromptLogSessao("  ", "/h/abc.jsonl", "/cofre/Knowledge/Logs/abc.md");
    expect(texto).toContain("/cofre/Knowledge/Logs/abc.md");
    expect(texto).toContain("log da sessão abaixo");
  });
});

describe("agruparTurnosVisuais", () => {
  it("devolve lista vazia quando não há blocos", () => {
    expect(agruparTurnosVisuais([])).toEqual([]);
  });

  it("transforma atividades órfãs antes do usuário e no fim em cartões de assistente", () => {
    const ativAntes: BlocoConversa = {
      tipo: "atividade",
      momento: "2026-12-06T10:00:00Z",
      comandos: ["git status"],
      arquivos: [],
    };
    const ativDepois: BlocoConversa = {
      tipo: "atividade",
      momento: "2026-12-06T10:02:00Z",
      comandos: [],
      arquivos: ["src/a.ts"],
    };
    const usuario: BlocoConversa = {
      tipo: "usuario",
      momento: "2026-12-06T10:01:00Z",
      texto: "Olá",
    };

    expect(agruparTurnosVisuais([ativAntes, usuario, ativDepois])).toEqual([
      { tipo: "assistente", momento: "2026-12-06T10:00:00Z", texto: "", atividades: [ativAntes] },
      { tipo: "usuario", momento: "2026-12-06T10:01:00Z", texto: "Olá", imagens: undefined },
      { tipo: "assistente", momento: "2026-12-06T10:02:00Z", texto: "", atividades: [ativDepois] },
    ]);
  });

  it("agrupa múltiplos turnos intercalando falas, atividades e imagens", () => {
    const img: ImagemSessao = { nome: "tela.png", mime: "image/png", dados_base64: "AQID" };
    const a1: BlocoConversa = { tipo: "atividade", momento: "10:01", comandos: ["npm test"], arquivos: [] };
    const a2: BlocoConversa = { tipo: "atividade", momento: "10:02", comandos: [], arquivos: ["a.ts"] };
    const blocos: BlocoConversa[] = [
      { tipo: "usuario", momento: "10:00", texto: "Rode os testes", imagens: [img] },
      a1,
      a2,
      { tipo: "assistente", momento: "10:03", texto: "Passaram.", imagens: [img] },
      { tipo: "usuario", momento: "10:04", texto: "Valeu" },
      { tipo: "assistente", momento: "10:05", texto: "De nada." },
    ];

    expect(agruparTurnosVisuais(blocos)).toEqual([
      { tipo: "usuario", momento: "10:00", texto: "Rode os testes", imagens: [img] },
      { tipo: "assistente", momento: "10:03", texto: "Passaram.", imagens: [img], atividades: [a1, a2] },
      { tipo: "usuario", momento: "10:04", texto: "Valeu", imagens: undefined },
      { tipo: "assistente", momento: "10:05", texto: "De nada.", imagens: undefined, atividades: [] },
    ]);
  });

  it("não mantém espaçamentos literais em px em sessoes.css", async () => {
    const sessoesCss = await lerSessoesCss();
    expect(sessoesCss.length).toBeGreaterThan(0);
    const linhasComLiteral = sessoesCss
      .split(/\r?\n/)
      .filter((linha) => /^\s*(?:padding|margin|gap|row-gap|column-gap)[a-z-]*:\s*[^;]*\b[1-9]\d*px\b/.test(linha));
    expect(linhasComLiteral).toEqual([]);
  });
});
