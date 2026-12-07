import { describe, expect, it } from "vitest";
import type {
  ConfigAnimacoes,
  ConfigKanban,
  ConfigLogs,
  ConfigScripts,
  ConfigTemplates,
} from "../api";
import { valoresIguais } from "../componentes/estadoFormulario";
import { validarConfigKanban, validarConfigLogs, validarConfigScripts, validarConfigTemplates } from "../validacao";
import { PROMPTS_PADRAO } from "./kanban/agentesKanban";
import {
  VALORES_KANBAN_INICIAIS,
  VALORES_LOGS_INICIAIS,
  avisoRegraAmpla,
  classificarSituacaoDocumentacao,
  descreverSituacaoPastaProjeto,
  ehSemMarcadores,
  formatarDuracaoIndice,
  nomeDoCaminho,
  previaPastaDosCards,
  resumoDaGeracao,
  configDeKanban,
  configDeAnimacoes,
  contarCaracteres,
  validarCamposSenha,
  configDeLogs,
  configDeMoldes,
  configDeScripts,
  validarCamposKanban,
  validarCamposLogs,
  validarCamposMoldes,
  validarCamposPastas,
  validarCamposRegra,
  validarCamposScripts,
  validarCaminhoAbsoluto,
  validarInteiroNaFaixa,
  validarNomePasta,
  validarPastaRelativa,
  valoresDeAnimacoes,
  valoresDeKanban,
  valoresDeLogs,
  valoresDeMoldes,
  valoresDeScripts,
} from "./valoresConfig";

const logs: ConfigLogs = {
  modo: "ativo",
  observar_arquivos: true,
  debounce_segundos: 4,
  pastas_acompanhadas: ["C:\\Conversas"],
  raiz_projetos: "Projetos",
  pasta_logs_projeto: "Logs",
  pasta_claude: null,
  reconciliar_ultimos_dias: 7,
};

const scripts: ConfigScripts = {
  restricoes_ligadas: true,
  pastas_permitidas: ["scripts"],
  timeout_maximo_segundos: 300,
  interpretadores: { python: "C:\\Python\\python.exe" },
  skills_automaticas: true,
  perfil_ativo: true,
  perfil_pasta: "Sobre mim",
  perfil_moc: "MOC - Sobre mim",
  perfil_excluir: ["Logins"],
  perfil_limite_caracteres: 30000,
  debounce_segundos: 3,
  importou_do_plugin: true,
};

const templates: ConfigTemplates = {
  pasta_dos_moldes: null,
  regra_de_colisao: "incremental",
  pastas_de_imagem: null,
  limite_base64_mb: 2,
  links_markdown_classicos: false,
  formato_data_padrao: "DD/MM/YYYY",
  idioma_datas: null,
  ler_dados_do_plugin: true,
};

describe("validações reutilizáveis", () => {
  it("inteiro na faixa", () => {
    expect(validarInteiroNaFaixa("4", 0, 300, "x")).toBeNull();
    expect(validarInteiroNaFaixa("", 0, 300, "o tempo")).toBe("Informe o tempo.");
    expect(validarInteiroNaFaixa("4,5", 0, 300, "x")).toMatch(/só números inteiros/);
    expect(validarInteiroNaFaixa("301", 0, 300, "x")).toBe("Use um valor entre 0 e 300.");
    expect(validarInteiroNaFaixa("-1", 0, 300, "x")).toMatch(/só números inteiros/);
  });

  it("nome de pasta e caminhos", () => {
    expect(validarNomePasta("Logs", "A pasta")).toBeNull();
    expect(validarNomePasta("  ", "A pasta")).toBe("A pasta não pode ficar vazio.");
    expect(validarNomePasta("..\\x", "A pasta")).toMatch(/Não use/);
    expect(validarPastaRelativa("scripts/a")).toBeNull();
    expect(validarPastaRelativa("C:\\x")).toMatch(/relativo ao cofre/);
    expect(validarPastaRelativa("a/../b")).toMatch(/\.\./);
    expect(validarCaminhoAbsoluto("C:\\Projetos")).toBeNull();
    expect(validarCaminhoAbsoluto("\\\\srv\\pasta")).toBeNull();
    expect(validarCaminhoAbsoluto("projetos")).toMatch(/caminho completo/);
  });
});

describe("logs", () => {
  it("ida e volta mantém a configuração", () => {
    expect(configDeLogs(valoresDeLogs(logs))).toEqual(logs);
  });

  it("valores iguais ao carregado não estão sujos; editar um campo suja", () => {
    const carregado = valoresDeLogs(logs);
    expect(valoresIguais(carregado, valoresDeLogs(logs))).toBe(true);
    expect(valoresIguais(carregado, { ...carregado, debounce: "5" })).toBe(false);
  });

  it("aponta cada campo inválido, não só o primeiro", () => {
    const erros = validarCamposLogs({ ...VALORES_LOGS_INICIAIS, debounce: "999", dias: "abc", raizProjetos: "a:b" });
    expect(Object.keys(erros).sort()).toEqual(["debounce", "dias", "raizProjetos"]);
  });

  it("valores padrão passam, e o validador antigo concorda", () => {
    expect(validarCamposLogs(valoresDeLogs(logs))).toEqual({});
    expect(validarConfigLogs(configDeLogs(valoresDeLogs(logs)))).toBeNull();
  });
});

describe("scripts", () => {
  it("ida e volta mantém a configuração", () => {
    expect(configDeScripts(valoresDeScripts(scripts))).toEqual(scripts);
  });

  it("interpretador em branco não vai para a configuração", () => {
    const v = { ...valoresDeScripts(scripts), interpPython: "  " };
    expect(configDeScripts(v).interpretadores).toEqual({});
  });

  it("valida faixas, pasta do perfil, MOC e pastas permitidas", () => {
    const base = valoresDeScripts(scripts);
    expect(validarCamposScripts(base)).toEqual({});
    expect(validarConfigScripts(configDeScripts(base))).toBeNull();
    const erros = validarCamposScripts({
      ...base,
      timeout: "0",
      limite: "10",
      perfilMoc: " ",
      pastasPermitidas: ["C:\\fora"],
    });
    expect(Object.keys(erros).sort()).toEqual(["limite", "pastasPermitidas", "perfilMoc", "timeout"]);
  });
});

describe("kanban", () => {
  it("ida e volta; campo em branco vira padrão do plugin (null)", () => {
    const cfg: ConfigKanban = {
      pasta_dos_cards: "Kanban/Cards",
      usuario_ativo: null,
      ler_dados_do_plugin: true,
      prompt_agente_ticket: null,
      prompt_agente_coluna: null,
      prompt_agente_board: null,
    };
    expect(configDeKanban(valoresDeKanban(cfg))).toEqual(cfg);
    expect(configDeKanban({ ...VALORES_KANBAN_INICIAIS, lerDadosDoPlugin: false, pastaDosCards: "   " })).toEqual({
      pasta_dos_cards: null,
      usuario_ativo: null,
      ler_dados_do_plugin: false,
      prompt_agente_ticket: null,
      prompt_agente_coluna: null,
      prompt_agente_board: null,
    });
  });

  it("prompts do agente: mostra o padrão, guarda só o que foi personalizado", () => {
    const sem = valoresDeKanban({
      pasta_dos_cards: null,
      usuario_ativo: null,
      ler_dados_do_plugin: true,
      prompt_agente_ticket: null,
      prompt_agente_coluna: null,
      prompt_agente_board: null,
    });
    expect(sem.promptTicket).toBe(PROMPTS_PADRAO.ticket);
    expect(sem.promptColuna).toBe(PROMPTS_PADRAO.coluna);
    expect(sem.promptBoard).toBe(PROMPTS_PADRAO.board);
    expect(sem.promptColuna).toContain("grill-me");
    expect(sem.promptColuna).toContain("kanban_add_comment");
    expect(sem.promptBoard).toContain("grill-me");
    expect(sem.promptBoard).toContain("kanban_add_comment");
    expect(validarCamposKanban(VALORES_KANBAN_INICIAIS)).toEqual({});

    const editado = configDeKanban({
      ...sem,
      promptTicket: "  Faça o ticket {chave}.  ",
      promptColuna: `  ${PROMPTS_PADRAO.coluna}  `,
      promptBoard: "  Orquestre {board}.  ",
    });
    expect(editado.prompt_agente_ticket).toBe("Faça o ticket {chave}.");
    expect(editado.prompt_agente_coluna).toBeNull();
    expect(editado.prompt_agente_board).toBe("Orquestre {board}.");
    expect(valoresDeKanban(editado).promptTicket).toBe("Faça o ticket {chave}.");
    expect(valoresDeKanban(editado).promptColuna).toBe(PROMPTS_PADRAO.coluna);
    expect(valoresDeKanban(editado).promptBoard).toBe("Orquestre {board}.");
  });

  it("uma mensagem por causa e por campo", () => {
    const base = VALORES_KANBAN_INICIAIS;
    expect(validarCamposKanban({ ...base, pastaDosCards: "/raiz" }).pastaDosCards).toMatch(/sem barra/);
    expect(validarCamposKanban({ ...base, pastaDosCards: "a..b" }).pastaDosCards).toMatch(/Não use/);
    expect(validarCamposKanban({ ...base, usuarioAtivo: "a/b" }).usuarioAtivo).toBeDefined();
    expect(validarCamposKanban({ ...base, promptTicket: "  " }).promptTicket).toMatch(/vazio/);
    expect(validarCamposKanban({ ...base, promptBoard: "Veja {coluna}" }).promptBoard).toMatch(/\{coluna\}/);
    const ok = { ...base, pastaDosCards: "Kanban/Cards", usuarioAtivo: "Ana" };
    expect(validarCamposKanban(ok)).toEqual({});
    expect(validarConfigKanban(configDeKanban(ok))).toBeNull();
  });
});

describe("moldes", () => {
  it("ida e volta mantém a configuração", () => {
    expect(configDeMoldes(valoresDeMoldes(templates))).toEqual(templates);
    const comImagens: ConfigTemplates = { ...templates, pastas_de_imagem: ["{tmpdir}"], links_markdown_classicos: true };
    expect(configDeMoldes(valoresDeMoldes(comImagens))).toEqual(comImagens);
  });

  it("limite de base64 aceita vírgula e valida a faixa", () => {
    const base = valoresDeMoldes(templates);
    expect(validarCamposMoldes({ ...base, limiteBase64: "0,5" })).toEqual({});
    expect(configDeMoldes({ ...base, limiteBase64: "0,5" }).limite_base64_mb).toBe(0.5);
    expect(validarCamposMoldes({ ...base, limiteBase64: "99" }).limiteBase64).toMatch(/entre 0,1 e 50/);
    expect(validarCamposMoldes({ ...base, limiteBase64: "abc" }).limiteBase64).toMatch(/Digite um número/);
  });

  it("valida todos os campos de uma vez e o validador antigo concorda com o resultado limpo", () => {
    const base = valoresDeMoldes(templates);
    const erros = validarCamposMoldes({ ...base, pastaDosMoldes: "C:\\x", limiteBase64: "100", formatoDataPadrao: "  " });
    expect(Object.keys(erros).sort()).toEqual(["formatoDataPadrao", "limiteBase64", "pastaDosMoldes"]);
    expect(validarCamposMoldes(base)).toEqual({});
    expect(validarConfigTemplates(configDeMoldes(base))).toBeNull();
  });
});

describe("pastas de projeto", () => {
  it("automático não exige pastas", () => {
    expect(validarCamposPastas({ automatico: true, pastas: [] })).toEqual({});
  });

  it("manual exige ao menos uma pasta absoluta e sem repetição", () => {
    expect(validarCamposPastas({ automatico: false, pastas: [] }).pastas).toMatch(/ao menos uma pasta/);
    expect(validarCamposPastas({ automatico: false, pastas: ["projetos"] }).pastas).toMatch(/caminho completo/);
    expect(validarCamposPastas({ automatico: false, pastas: ["C:\\A", "c:\\a"] }).pastas).toMatch(/repetida/);
    expect(validarCamposPastas({ automatico: false, pastas: ["C:\\A", "C:\\B"] })).toEqual({});
  });

  it("descreve a situação inspecionada da pasta", () => {
    expect(descreverSituacaoPastaProjeto(undefined)).toBeNull();
    expect(descreverSituacaoPastaProjeto({ existe: false, eh_diretorio: false, tem_git: false })?.rotulo).toBe(
      "Pasta não encontrada",
    );
    expect(descreverSituacaoPastaProjeto({ existe: true, eh_diretorio: false, tem_git: false })?.rotulo).toBe(
      "Não é um diretório",
    );
    expect(descreverSituacaoPastaProjeto({ existe: true, eh_diretorio: true, tem_git: false })?.rotulo).toBe(
      "Pasta sem .git",
    );
    expect(descreverSituacaoPastaProjeto({ existe: true, eh_diretorio: true, tem_git: true })?.rotulo).toBe(
      "Repositório Git",
    );
  });
});

describe("políticas", () => {
  it("a tool é obrigatória", () => {
    expect(validarCamposRegra({ tool: " ", projeto: "", acao: "negar", descricao: "" }).tool).toBeDefined();
    expect(validarCamposRegra({ tool: "jira_*", projeto: "", acao: "negar", descricao: "" })).toEqual({});
  });

  it("avisa só no curinga com Negar", () => {
    expect(avisoRegraAmpla({ tool: "*", projeto: "", acao: "negar" })).toMatch(/todas as tools para todos os agentes/);
    expect(avisoRegraAmpla({ tool: "*", projeto: "Clonador", acao: "negar" })).toMatch(/Clonador/);
    expect(avisoRegraAmpla({ tool: "*", projeto: "", acao: "aprovar" })).toBeNull();
    expect(avisoRegraAmpla({ tool: "jira_*", projeto: "", acao: "negar" })).toBeNull();
  });
});

describe("documentação", () => {
  it("classifica a situação de cada arquivo", () => {
    expect(classificarSituacaoDocumentacao("atualizado")).toBe("atualizado");
    expect(classificarSituacaoDocumentacao("sem mudança")).toBe("sem-mudanca");
    expect(classificarSituacaoDocumentacao("arquivo não existe")).toBe("problema");
    expect(classificarSituacaoDocumentacao("sem marcadores: acrescente x")).toBe("problema");
    expect(classificarSituacaoDocumentacao("erro: permissão negada")).toBe("problema");
  });

  it("resume o resultado em linguagem comum", () => {
    expect(resumoDaGeracao([])).toMatch(/Nenhum arquivo de instruções/);
    expect(resumoDaGeracao([{ situacao: "arquivo não existe" }, { situacao: "sem marcadores" }])).toBe(
      "0 de 2 arquivos atualizados: todos tiveram problema.",
    );
    expect(resumoDaGeracao([{ situacao: "atualizado" }, { situacao: "sem mudança" }, { situacao: "arquivo não existe" }])).toBe(
      "1 de 3 arquivos atualizados, 1 já estava em dia, 1 com problema.",
    );
    expect(resumoDaGeracao([{ situacao: "atualizado" }, { situacao: "atualizado" }])).toBe("2 de 2 arquivos atualizados.");
    expect(resumoDaGeracao([{ situacao: "atualizado" }])).toBe("1 de 1 arquivo atualizado.");
  });

  it("identifica arquivos sem marcadores e formata duração do índice", () => {
    expect(ehSemMarcadores("sem marcadores: acrescente ...")).toBe(true);
    expect(ehSemMarcadores("atualizado")).toBe(false);
    expect(formatarDuracaoIndice(420)).toBe("420 ms");
    expect(formatarDuracaoIndice(1460)).toBe("1,5 s");
    expect(formatarDuracaoIndice(65_000)).toBe("1 min 5 s");
  });

  it("nome do arquivo vem do fim do caminho", () => {
    expect(nomeDoCaminho("C:\\Cofre\\CLAUDE.md")).toBe("CLAUDE.md");
    expect(nomeDoCaminho("/a/b/GEMINI.md")).toBe("GEMINI.md");
  });
});

describe("prévia da pasta dos cards", () => {
  it("troca a variável pelo nome de um quadro de exemplo", () => {
    expect(previaPastaDosCards("{{boardName}} - Cards")).toBe("Projetos - Cards");
    expect(previaPastaDosCards("Kanban/{{boardName}}/{{boardName}}")).toBe("Kanban/Projetos/Projetos");
  });

  it("sem variável ou vazio, não mostra prévia", () => {
    expect(previaPastaDosCards("Kanban/Cards")).toBeNull();
    expect(previaPastaDosCards("  ")).toBeNull();
  });
});

describe("senha", () => {
  it("cada campo tem a sua mensagem", () => {
    const erros = validarCamposSenha({ atual: "", nova: "curta", confirmacao: "outra" });
    expect(Object.keys(erros).sort()).toEqual(["atual", "confirmacao", "nova"]);
  });

  it("senha boa passa; confirmação diferente é recusada", () => {
    expect(validarCamposSenha({ atual: "x", nova: "senha-forte-1", confirmacao: "senha-forte-1" })).toEqual({});
    expect(validarCamposSenha({ atual: "x", nova: "senha-forte-1", confirmacao: "senha-forte-2" }).confirmacao).toBeDefined();
  });

  it("conta caracteres, não unidades de texto", () => {
    expect(contarCaracteres("ação")).toBe(4);
    expect(contarCaracteres("😀😀")).toBe(2);
    expect(validarCamposSenha({ atual: "x", nova: "😀😀😀😀😀😀😀😀", confirmacao: "😀😀😀😀😀😀😀😀" })).toEqual({});
  });
});

describe("animações", () => {
  it("ida e volta preserva o toggle global, do Kanban e de cada grupo MCP", () => {
    const cfg: ConfigAnimacoes = {
      global: true,
      kanban: false,
      busca: true,
      notas: false,
      tool_kanban: true,
      api: false,
      scripts: true,
      outras_tools: false,
    };
    expect(configDeAnimacoes(valoresDeAnimacoes(cfg))).toEqual(cfg);
  });
});
