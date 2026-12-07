import { describe, expect, it } from "vitest";
import {
  deduplicarArquivosTurno,
  duracaoDosEventos,
  ehCaminhoAbsoluto,
  ehNotaDoCofre,
  formatarDuracao,
  formatarTamanho,
  formatarTokens,
  infoDaLista,
  montarTurnos,
  resumoDaIaLocal,
  resumoExterno,
  rotuloAcaoArquivo,
  seloDaLista,
  textoLimite,
  type LinhaChamadaModelo,
  type LinhaLog,
  type MetaLogIaLocal,
} from "./iaLocal";

function meta(parcial: Partial<MetaLogIaLocal> = {}): MetaLogIaLocal {
  return {
    id: "c1",
    titulo: "Resumir os arquivos",
    criado_ms: 0,
    atualizado_ms: 0,
    modelo_id: "qwen3.5-9b",
    modelo_nome: "Qwen3.5 9B",
    motor: "Vulkan, GPU Radeon RX 9070",
    escopo: "Pastas do app",
    raciocinio_limite: 1500,
    raciocinio_usado: 612,
    chamadas_modelo: 3,
    chamadas_com_raciocinio: 3,
    expoe_raciocinio: true,
    cota_esgotada: false,
    duracao_raciocinio_ms: 14_000,
    turnos: 1,
    ferramentas: 4,
    ferramentas_erro: 0,
    arquivos: [{ caminho: "Clientes/Resumo.md", acao: "criado", tamanho: 2400, momento: "2026-11-29T17:53:00Z" }],
    mascarados: 1,
    duracao_ms: 38_000,
    estado: "concluido",
    erro_gravacao: null,
    caminho_nota: "Knowledge/Logs/IA local.md",
    caminho_jsonl: "C:\\dados\\busca\\logs\\c1.jsonl",
    tamanho_jsonl: 214 * 1024,
    ...parcial,
  };
}

function chamada(indice: number, parcial: Partial<LinhaChamadaModelo> = {}, turno = 1): LinhaChamadaModelo {
  return {
    tipo: "chamada_modelo",
    momento: "2026-11-29T17:52:10Z",
    turno,
    indice,
    raciocinio: "pensei",
    tokens_raciocinio: 100,
    limite_chamada: 500,
    cota_esgotada: false,
    justificativa: null,
    duracao_ms: 1000,
    duracao_raciocinio_ms: 2000,
    cota_total: 1500,
    cota_usada: 100,
    ...parcial,
  };
}

function pergunta(turno: number, limite = 1500): LinhaLog {
  return { tipo: "pergunta", momento: "2026-11-29T17:52:00Z", turno, texto: `pergunta ${turno}`, modelo: "Qwen", raciocinio_limite: limite };
}

describe("montarTurnos", () => {
  it("agrupa as linhas por pergunta, na ordem", () => {
    const linhas: LinhaLog[] = [
      pergunta(1),
      chamada(1),
      {
        tipo: "ferramenta",
        momento: "2026-11-29T17:52:11Z",
        turno: 1,
        id: "p1",
        tool: "search",
        resumo: "Cliente",
        consulta: "{}",
        resposta: "ok",
        erro: false,
        duracao_ms: 400,
        externo: false,
        mascarados: 0,
      },
      { tipo: "arquivo", momento: "2026-11-29T17:52:12Z", turno: 1, caminho: "A.md", acao: "criado", tamanho: null },
      { tipo: "resposta", momento: "2026-11-29T17:52:13Z", turno: 1, texto: "feito", avisos: [], cancelada: false },
      pergunta(2),
      { tipo: "erro", momento: "2026-11-29T17:53:00Z", turno: 2, mensagem: "falhou" },
    ];
    const turnos = montarTurnos(linhas);
    expect(turnos.map((t) => t.turno)).toEqual([1, 2]);
    expect(turnos[0]?.chamadas).toHaveLength(1);
    expect(turnos[0]?.ferramentas[0]?.tool).toBe("search");
    expect(turnos[0]?.arquivos[0]?.caminho).toBe("A.md");
    expect(turnos[0]?.resposta?.texto).toBe("feito");
    expect(turnos[1]?.erro?.mensagem).toBe("falhou");
  });

  it("classifica o raciocinio do turno", () => {
    const normal = montarTurnos([pergunta(1), chamada(1), chamada(2, { tokens_raciocinio: 50 })])[0];
    expect(normal?.raciocinio).toMatchObject({ estado: "normal", usados: 150, limite: 1500, duracaoMs: 4000 });

    const desligado = montarTurnos([pergunta(1, 0), chamada(1, { raciocinio: null, tokens_raciocinio: 0 })])[0];
    expect(desligado?.raciocinio.estado).toBe("desligado");

    const semExposicao = montarTurnos([pergunta(1), chamada(1, { raciocinio: null, tokens_raciocinio: 0, justificativa: "vou buscar" })])[0];
    expect(semExposicao?.raciocinio.estado).toBe("sem_exposicao");

    const esgotada = montarTurnos([pergunta(1), chamada(1), chamada(2, { cota_esgotada: true, tokens_raciocinio: 400 })])[0];
    expect(esgotada?.raciocinio).toMatchObject({ estado: "cota_esgotada", chamadaEsgotou: 2 });
  });

  it("uma pergunta sem chamadas ainda nao e sem exposicao", () => {
    expect(montarTurnos([pergunta(1)])[0]?.raciocinio.estado).toBe("normal");
  });
});

describe("formatacao", () => {
  it("separa milhares e escreve o limite", () => {
    expect(formatarTokens(1500)).toBe("1.500");
    expect(formatarTokens(500)).toBe("500");
    expect(formatarTokens(6000)).toBe("6.000");
    expect(textoLimite(0)).toBe("Desligado");
    expect(textoLimite(3000)).toBe("3.000 tokens por pergunta");
  });

  it("escreve duracoes e tamanhos", () => {
    expect(formatarDuracao(400)).toBe("400 ms");
    expect(formatarDuracao(2400)).toBe("2,4 s");
    expect(formatarDuracao(38_000)).toBe("38 s");
    expect(formatarDuracao(125_000)).toBe("2 min 5 s");
    expect(formatarDuracao(42 * 60_000)).toBe("42 min");
    expect(formatarDuracao(62 * 60_000)).toBe("1 h 2 min");
    expect(formatarTamanho(900)).toBe("900 B");
    expect(formatarTamanho(214 * 1024)).toBe("214 KB");
    expect(formatarTamanho(1.8 * 1024 * 1024)).toBe("1,8 MB");
  });
});

describe("selos da lista", () => {
  const base = { raciocinio_limite: 1500, expoe_raciocinio: true, estado: "concluido" as const, falha_gravacao: false };
  it("escolhe o selo por situacao", () => {
    expect(seloDaLista(base)).toEqual({ tipo: "raciocinio", texto: "1.500" });
    expect(seloDaLista({ ...base, expoe_raciocinio: false })).toEqual({ tipo: "sem_raciocinio", texto: "sem raciocínio" });
    expect(seloDaLista({ ...base, raciocinio_limite: 0, expoe_raciocinio: null })).toBeNull();
    expect(seloDaLista({ ...base, falha_gravacao: true })).toEqual({ tipo: "sem_log", texto: "sem log" });
  });

  it("monta a informacao da lista a partir do resumo", () => {
    expect(infoDaLista(meta({ erro_gravacao: "disco cheio" })).falha_gravacao).toBe(true);
    expect(infoDaLista(meta()).falha_gravacao).toBe(false);
  });
});

describe("resumo da execucao: IA local", () => {
  it("com raciocinio", () => {
    const r = resumoDaIaLocal(meta(), 3);
    const campo = (rotulo: string) => r.linhas.find((l) => l.rotulo === rotulo)?.valor;
    expect(campo("Raciocínio")).toBe("1.500 tokens por pergunta");
    expect(campo("Raciocínio usado")).toBe("612 de 1.500 tokens (3 chamadas)");
    expect(campo("Ferramentas")).toBe("4 chamadas, 0 com erro");
    expect(campo("Arquivos gerados")).toBe("1 nota");
    expect(campo("Duração")).toBe("38 s, 14 s deles raciocinando");
    expect(campo("Valores protegidos")).toBe("1 mascarado");
    expect(r.guardado.map((g) => g.texto)).toEqual(["Nota no cofre (resumo)", "JSONL do app (detalhe, 214 KB)"]);
    expect(r.podeApagar && !r.apagarBloqueado).toBe(true);
    expect(r.aviso).toBeNull();
  });

  it("raciocinio desligado", () => {
    const r = resumoDaIaLocal(meta({ raciocinio_limite: 0, raciocinio_usado: 0, chamadas_com_raciocinio: 0, arquivos: [], mascarados: 0, duracao_raciocinio_ms: 0, duracao_ms: 6000 }), 0);
    const campo = (rotulo: string) => r.linhas.find((l) => l.rotulo === rotulo)?.valor;
    expect(campo("Raciocínio")).toBe("Desligado");
    expect(campo("Raciocínio usado")).toBe("Não se aplica");
    expect(campo("Arquivos gerados")).toBe("Nenhum");
    expect(campo("Duração")).toBe("6 s");
    expect(campo("Valores protegidos")).toBe("0 mascarados");
  });

  it("modelo sem exposicao", () => {
    const r = resumoDaIaLocal(meta({ expoe_raciocinio: false, raciocinio_usado: 0, chamadas_com_raciocinio: 0 }), 3);
    expect(r.linhas.find((l) => l.rotulo === "Raciocínio usado")?.valor).toBe("Não exposto pelo modelo");
    expect(r.aviso).toContain("não expõe raciocínio");
    expect(r.aviso).toContain("3 nesta pergunta");
  });

  it("ao vivo bloqueia o apagar", () => {
    const r = resumoDaIaLocal(meta({ estado: "ao_vivo", raciocinio_usado: 412, chamadas_com_raciocinio: 2, duracao_ms: 21_000, arquivos: [] }), 2);
    const campo = (rotulo: string) => r.linhas.find((l) => l.rotulo === rotulo)?.valor;
    expect(r.aoVivo && r.apagarBloqueado).toBe(true);
    expect(campo("Raciocínio usado")).toBe("412 de 1.500 tokens (2 chamadas até agora)");
    expect(campo("Arquivos gerados")).toBe("Nenhum ainda");
    expect(campo("Duração")).toBe("21 s e contando");
    expect(r.guardado[0]?.texto).toBe("Nota no cofre (sendo gravada)");
    expect(r.aviso).toContain("gravado a cada passo");
  });

  it("varias perguntas somam o raciocinio", () => {
    const r = resumoDaIaLocal(meta({ turnos: 3, raciocinio_usado: 2000, chamadas_com_raciocinio: 7 }), 0);
    expect(r.linhas.find((l) => l.rotulo === "Raciocínio usado")?.valor).toBe("2.000 tokens em 7 chamadas, em 3 perguntas");
  });
});

describe("resumo da execucao: Claude Code e Antigravity", () => {
  it("nao tem raciocinio nem apagar", () => {
    const r = resumoExterno({
      agente: "claude",
      modelo: "claude-opus-5-5",
      pasta: "ai-ecosystem-app",
      turnos: 12,
      derivadas: 3,
      comandos: 47,
      arquivos: 5,
      duracaoMs: 42 * 60_000,
      formato: "jsonl",
      tamanhoBytes: 1.8 * 1024 * 1024,
      temNota: true,
    });
    const campo = (rotulo: string) => r.linhas.find((l) => l.rotulo === rotulo)?.valor;
    expect(campo("Origem")).toBe("Claude Code (arquivo JSONL)");
    expect(campo("Turnos")).toBe("12 turnos, 3 sessões derivadas");
    expect(campo("Ferramentas")).toBe("47 comandos");
    expect(campo("Arquivos")).toBe("5 alterados");
    expect(campo("Duração")).toBe("42 min");
    expect(r.linhas.some((l) => l.rotulo.startsWith("Raciocínio") || l.rotulo === "Valores protegidos")).toBe(false);
    expect(r.aviso).toContain("não se aplicam a esta origem");
    expect(r.podeApagar).toBe(false);
    expect(r.guardado.map((g) => g.texto)).toEqual(["JSONL do Claude Code (somente leitura, 1,8 MB)", "Nota de log no cofre"]);
  });

  it("antigravity pelo banco", () => {
    const r = resumoExterno({
      agente: "antigravity",
      modelo: null,
      pasta: null,
      turnos: 1,
      derivadas: 0,
      comandos: 0,
      arquivos: 0,
      duracaoMs: null,
      formato: "db",
      tamanhoBytes: 640 * 1024,
      temNota: false,
    });
    const campo = (rotulo: string) => r.linhas.find((l) => l.rotulo === rotulo)?.valor;
    expect(campo("Origem")).toBe("Antigravity (banco .db)");
    expect(campo("Modelo")).toBe("Não informado pelo log");
    expect(campo("Turnos")).toBe("1 turno");
    expect(campo("Arquivos")).toBe("Nenhum alterado");
    expect(campo("Duração")).toBe("Não informada");
    expect(r.guardado).toEqual([{ tipo: "banco", texto: "Banco .db do Antigravity (somente leitura, 640 KB)" }]);
  });

  it("duracao entre o primeiro e o ultimo evento", () => {
    expect(duracaoDosEventos(["2026-11-29T10:00:00Z", "2026-11-29T10:42:00Z", "2026-11-29T10:10:00Z"])).toBe(42 * 60_000);
    expect(duracaoDosEventos(["2026-11-29T10:00:00Z"])).toBeNull();
    expect(duracaoDosEventos(["x", "y"])).toBeNull();
  });
});

describe("arquivos gerados (AIE-214)", () => {
  it("distingue caminhos absolutos, notas do cofre e rótulos de arquivos não-.md", () => {
    expect(ehCaminhoAbsoluto("C:\\Cofre\\Notas\\a.md")).toBe(true);
    expect(ehCaminhoAbsoluto("/home/user/a.md")).toBe(true);
    expect(ehCaminhoAbsoluto("Notas/a.md")).toBe(false);

    expect(ehNotaDoCofre("Notas/a.md")).toBe(true);
    expect(ehNotaDoCofre("C:\\Cofre\\Notas\\a.md")).toBe(false);
    expect(ehNotaDoCofre("scripts/rodar.py")).toBe(false);

    expect(rotuloAcaoArquivo("proposto", "Notas/a.md")).toBe("Proposto, esperando aprovação");
    expect(rotuloAcaoArquivo("criado", "Notas/a.md")).toBe("Nota criada");
    expect(rotuloAcaoArquivo("editado", "Notas/a.md")).toBe("Nota editada");
    expect(rotuloAcaoArquivo("criado", "scripts/rodar.py")).toBe("Arquivo criado");
    expect(rotuloAcaoArquivo("editado", "C:\\Temp\\dados.json")).toBe("Arquivo editado");
    expect(rotuloAcaoArquivo("criado", "C:\\Fora\\readme.md")).toBe("Arquivo criado");
  });

  it("deduplica proposto relativo com criado absoluto preservando o caminho relativo do cofre", () => {
    const lista = deduplicarArquivosTurno([
      { tipo: "arquivo", momento: "2026-12-06T10:00:00Z", turno: 1, caminho: "Notas\\Resumo.md", acao: "proposto", tamanho: null },
      { tipo: "arquivo", momento: "2026-12-06T10:01:00Z", turno: 1, caminho: "C:\\Cofre\\Notas\\Resumo.md", acao: "criado", tamanho: 320 },
    ]);
    expect(lista).toHaveLength(1);
    expect(lista[0]?.caminho).toBe("Notas/Resumo.md");
    expect(lista[0]?.acao).toBe("criado");
    expect(lista[0]?.tamanho).toBe(320);
  });
});
