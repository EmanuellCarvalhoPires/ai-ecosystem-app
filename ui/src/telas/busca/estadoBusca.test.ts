import { describe, expect, it } from "vitest";
import type { EstadoBusca, MensagemHistorico } from "./apiBusca";
import {
  avisosDoEscopo,
  cortarHistorico,
  disponibilidadeMotor,
  dicaDeErro,
  dividirCitacoes,
  encurtarCaminho,
  ESCOPOS,
  estadoDoMotor,
  formatarBytes,
  formatarMemoria,
  instalacaoEmAndamento,
  marcarCitacoes,
  numeroDoLinkFonte,
  percentual,
  pertoDoFim,
  resumoHardware,
  rotuloTipoAcao,
  sugestoesDoEscopo,
  TAMANHO_MAX_INDICE_MB,
  tamanhoIndiceValido,
  textoMotor,
  validarApelidoChave,
  validarToken,
} from "./estadoBusca";

const GIB = 1024 ** 3;

function estadoBase(): EstadoBusca {
  return {
    config: {
      modelo_ativo: null,
      motor_padrao: "local",
      escopo_padrao: "app",
      chave_claude_ativa: null,
      indice_computador: { ativo: false, exclusoes: [], tamanho_max_mb: 10 },
      internet: { ligada: false, servico: "duckduckgo", segredo_chave: null },
      raciocinio: { tokens_por_pergunta: 0, medicao: null },
    },
    raciocinio: {
      limite: 0,
      limite_efetivo: 0,
      tem_gpu: false,
      gpu_nome: null,
      medicao: null,
      medindo: false,
      modelo_nome: null,
      niveis: [500, 1500, 3000, 6000],
      sugerido: 1500,
    },
    hardware: { ram_total_bytes: 64 * GIB, ram_livre_bytes: 32 * GIB, gpus: [], nucleos: 16 },
    catalogo: [
      {
        id: "qwen3.5-4b",
        nome: "Qwen3.5 4B",
        arquivo: "Qwen3.5-4B-Q4_K_M.gguf",
        tamanho_bytes: 2740937888,
        ram_recomendada_gb: 6,
        parametros: "4B",
        descricao: "",
        aviso: null,
        instalado: false,
        ativo: false,
        sugerido: true,
      },
    ],
    motor: {
      binario_instalado: false,
      versao_binario: "",
      variante: null,
      rodando: false,
      carregando: false,
      porta: null,
      modelo_carregado: null,
      erro: null,
    },
    instalacao: null,
    indice_pc: {
      ativo: false,
      rodando: false,
      pausado: false,
      arquivos: 0,
      com_texto: 0,
      pasta_atual: null,
      ultima_conclusao: null,
      erro: null,
    },
    claude: { instalado: true, caminho: "C:/claude.exe", versao: "2.0" },
    antigravity: { instalado: false, caminho: null, versao: null },
    chaves_claude: [],
    segredos_destravados: false,
    cofre_aberto: true,
    pasta_modelos: "C:/dados/busca/modelos",
  };
}

describe("formatação", () => {
  it("tamanho de download em unidades decimais e vírgula", () => {
    expect(formatarBytes(2740937888)).toBe("2,74 GB");
    expect(formatarBytes(1280835840)).toBe("1,28 GB");
    expect(formatarBytes(39346797)).toBe("39 MB");
    expect(formatarBytes(0)).toBe("0 B");
    expect(formatarBytes(512)).toBe("512 B");
  });

  it("memória em GB inteiros", () => {
    expect(formatarMemoria(64 * GIB)).toBe("64 GB");
    expect(formatarMemoria(16 * GIB)).toBe("16 GB");
    expect(formatarMemoria(GIB / 2)).toBe("0,5 GB");
  });

  it("percentual fica entre 0 e 100", () => {
    expect(percentual(50, 200)).toBe(25);
    expect(percentual(10, 0)).toBe(0);
    expect(percentual(300, 200)).toBe(100);
  });
});

describe("resumo do hardware", () => {
  it("mostra a placa de mais memória", () => {
    const hw = {
      ram_total_bytes: 64 * GIB,
      ram_livre_bytes: 0,
      nucleos: 16,
      gpus: [
        { nome: "Intel UHD", vram_bytes: GIB / 2 },
        { nome: "AMD Radeon RX 9070", vram_bytes: 16 * GIB },
      ],
    };
    expect(resumoHardware(hw)).toBe("Seu computador: 64 GB de RAM, placa AMD Radeon RX 9070 com 16 GB.");
  });

  it("sem placa dedicada", () => {
    expect(resumoHardware({ ram_total_bytes: 16 * GIB, ram_livre_bytes: 0, nucleos: 8, gpus: [] })).toBe(
      "Seu computador: 16 GB de RAM, sem placa de vídeo dedicada.",
    );
  });
});

describe("citações", () => {
  const validos = new Set([1, 2, 3]);

  it("divide o texto nas citações válidas", () => {
    expect(dividirCitacoes("Veja [1] e [2, 3].", validos)).toEqual([
      { tipo: "texto", texto: "Veja " },
      { tipo: "citacao", n: 1 },
      { tipo: "texto", texto: " e " },
      { tipo: "citacao", n: 2 },
      { tipo: "citacao", n: 3 },
      { tipo: "texto", texto: "." },
    ]);
  });

  it("citação inexistente e link Markdown continuam como texto", () => {
    expect(dividirCitacoes("Em [9] e [1](http://x).", validos)).toEqual([{ tipo: "texto", texto: "Em [9] e [1](http://x)." }]);
  });

  it("marca as citações como links sem mexer no código", () => {
    expect(marcarCitacoes("Fonte [1]. `lista[2]` e\n```\nx[3]\n```\nfim [3]", validos)).toBe(
      "Fonte [1](#fonte-1). `lista[2]` e\n```\nx[3]\n```\nfim [3](#fonte-3)",
    );
  });

  it("lê o número do link da fonte", () => {
    expect(numeroDoLinkFonte("#fonte-4")).toBe(4);
    expect(numeroDoLinkFonte("#fonte-x")).toBeNull();
    expect(numeroDoLinkFonte("https://exemplo.com")).toBeNull();
    expect(numeroDoLinkFonte(undefined)).toBeNull();
  });
});

describe("motores e escopos", () => {
  it("IA local sem modelo pede a instalação", () => {
    const d = disponibilidadeMotor("local", estadoBase());
    expect(d.disponivel).toBe(false);
    expect(d.motivo).toContain("Instale um modelo");
  });

  it("IA local com modelo ativo e instalado está disponível", () => {
    const e = estadoBase();
    e.catalogo = e.catalogo.map((m) => ({ ...m, instalado: true, ativo: true }));
    expect(disponibilidadeMotor("local", e).disponivel).toBe(true);
  });

  it("Antigravity ausente fica indisponível com o motivo", () => {
    const d = disponibilidadeMotor("antigravity", estadoBase());
    expect(d.disponivel).toBe(false);
    expect(d.motivo).toContain("não está instalado");
  });

  it("Claude com chave escolhida e segredos travados avisa, mas deixa usar", () => {
    const e = estadoBase();
    e.config.chave_claude_ativa = "CLAUDE_CODE_PESSOAL";
    const d = disponibilidadeMotor("claude", e);
    expect(d.disponivel).toBe(true);
    expect(d.aviso).toContain("Destrave os segredos");
  });

  it("escopos amplos sem índice avisam; internet desligada só no escopo tudo", () => {
    const e = estadoBase();
    expect(avisosDoEscopo("app", e)).toEqual({ indiceDesligado: false, internetDesligada: false });
    expect(avisosDoEscopo("computador", e)).toEqual({ indiceDesligado: true, internetDesligada: false });
    expect(avisosDoEscopo("tudo", e)).toEqual({ indiceDesligado: true, internetDesligada: true });
  });

  it("todo escopo tem rótulo, explicação, rótulo curto e de três a quatro sugestões", () => {
    expect(ESCOPOS.map((e) => e.id)).toEqual(["app", "indexadas", "computador", "tudo"]);
    for (const escopo of ESCOPOS) {
      expect(escopo.explicacao.length).toBeGreaterThan(10);
      expect(escopo.rotuloCurto.length).toBeGreaterThan(3);
      expect(escopo.rotuloCurto.length).toBeLessThanOrEqual(20);
      const sugestoes = sugestoesDoEscopo(escopo.id);
      expect(sugestoes.length).toBeGreaterThanOrEqual(3);
      expect(sugestoes.length).toBeLessThanOrEqual(4);
    }
  });

  it("texto do motor local", () => {
    const m = estadoBase().motor;
    expect(textoMotor(m)).toBe("Não instalada");
    expect(textoMotor({ ...m, binario_instalado: true })).toBe("Parada");
    expect(textoMotor({ ...m, binario_instalado: true, carregando: true })).toBe("Carregando o modelo");
    expect(textoMotor({ ...m, binario_instalado: true, rodando: true })).toBe("Pronta");
    expect(textoMotor({ ...m, erro: "falhou" })).toBe("Com erro");
  });

  it("instalação em andamento só nas etapas ativas", () => {
    const p = { etapa: "modelo" as const, modelo_id: "x", baixados: 1, total: 2, mensagem: "" };
    expect(instalacaoEmAndamento(p)).toBe(true);
    expect(instalacaoEmAndamento({ ...p, etapa: "concluido" })).toBe(false);
    expect(instalacaoEmAndamento(null)).toBe(false);
  });
});

describe("histórico e chaves", () => {
  it("manda só as últimas 6 mensagens", () => {
    const msgs: MensagemHistorico[] = Array.from({ length: 9 }, (_, i) => ({
      papel: i % 2 === 0 ? "usuario" : "assistente",
      texto: `m${i}`,
    }));
    expect(cortarHistorico(msgs).map((m) => m.texto)).toEqual(["m3", "m4", "m5", "m6", "m7", "m8"]);
    expect(cortarHistorico(msgs.slice(0, 2))).toHaveLength(2);
  });

  it("valida o apelido e o token da chave do Claude Code", () => {
    expect(validarApelidoChave("  ", [])).toContain("apelido");
    expect(validarApelidoChave("Pessoal", ["pessoal"])).toContain("Já existe");
    expect(validarApelidoChave("Trabalho", ["Pessoal"])).toBeNull();
    expect(validarToken("")).toContain("Cole o token");
    expect(validarToken("abc def ghi jkl mno pqr stu")).toContain("espaços");
    expect(validarToken("curto")).toContain("incompleto");
    expect(validarToken("x".repeat(40))).toBeNull();
  });
});

describe("cabeçalho do chat", () => {
  function comModelo() {
    const e = estadoBase();
    e.catalogo = e.catalogo.map((m) => ({ ...m, instalado: true, ativo: true }));
    return e;
  }

  it("IA local: ponto e texto seguem o estado do motor", () => {
    expect(estadoDoMotor("local", estadoBase(), false)).toEqual({ texto: "IA local · Sem modelo instalado", tom: "aviso" });
    const e = comModelo();
    e.motor = { ...e.motor, binario_instalado: true };
    expect(estadoDoMotor("local", e, false)).toEqual({ texto: "IA local · Parada", tom: "neutro" });
    expect(estadoDoMotor("local", e, true).texto).toBe("IA local · Ligando");
    e.motor = { ...e.motor, rodando: true };
    expect(estadoDoMotor("local", e, false)).toEqual({ texto: "IA local · Pronta", tom: "pronto" });
    e.motor = { ...e.motor, erro: "falhou" };
    expect(estadoDoMotor("local", e, false).tom).toBe("erro");
  });

  it("CLIs: instalado é pronto, ausente é erro e chave com segredo travado é aviso", () => {
    const e = estadoBase();
    expect(estadoDoMotor("claude", e, false)).toEqual({ texto: "Claude Code · Pronto", tom: "pronto" });
    expect(estadoDoMotor("antigravity", e, false)).toEqual({ texto: "Antigravity · Não instalado", tom: "erro" });
    e.config.chave_claude_ativa = "CLAUDE_CODE_PESSOAL";
    expect(estadoDoMotor("claude", e, false).tom).toBe("aviso");
  });

  it("encurta caminhos com reticências no meio, guardando o começo e o nome do arquivo", () => {
    const longo = ["C:", "Users", "Trabalho", "Documents", "Clonador de Projetos", "main", "docs", "README-bootstrap.md"].join(String.fromCharCode(92));
    const curto = encurtarCaminho(longo, 40);
    expect(curto.length).toBeLessThanOrEqual(40);
    expect(curto.startsWith("C:" + String.fromCharCode(92) + "Users")).toBe(true);
    expect(curto.endsWith("README-bootstrap.md")).toBe(true);
    expect(curto).toContain("…");
    expect(encurtarCaminho("Cofre/nota.md", 40)).toBe("Cofre/nota.md");
  });

  it("diz o que fazer depois de um erro", () => {
    expect(dicaDeErro("Não foi possível responder: O Claude Code (CLI claude) não está instalado.")).toContain("Instale");
    expect(dicaDeErro("Os segredos estão travados")).toContain("Destrave");
    expect(dicaDeErro("o modelo não respondeu")).toContain("IA local");
    expect(dicaDeErro("qualquer outra coisa")).toContain("Tente de novo");
  });

  it("acompanha as mensagens novas só perto do fim da rolagem", () => {
    expect(pertoDoFim(2000, 1180, 800)).toBe(true);
    expect(pertoDoFim(2000, 1000, 800)).toBe(false);
    expect(pertoDoFim(500, 0, 800)).toBe(true);
  });
});

describe("ações e limite do índice (AIE-214)", () => {
  it("mapeia abrir_programa com rótulo PT-BR", () => {
    expect(rotuloTipoAcao("abrir_programa")).toBe("Abrir programa");
  });

  it("alinha tamanho_max_mb do índice do PC ao limite de 200 MB", () => {
    expect(TAMANHO_MAX_INDICE_MB).toBe(200);
    expect(tamanhoIndiceValido(1)).toBe(true);
    expect(tamanhoIndiceValido(200)).toBe(true);
    expect(tamanhoIndiceValido(0)).toBe(false);
    expect(tamanhoIndiceValido(201)).toBe(false);
    expect(tamanhoIndiceValido(500)).toBe(false);
  });
});
