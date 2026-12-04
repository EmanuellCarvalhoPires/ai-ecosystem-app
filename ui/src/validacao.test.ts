import { describe, expect, it } from "vitest";

import {
  avisoPastaCofre,
  validarCaminhoRelativoCofre,
  validarCaminhosCofre,
  validarConfigKanban,
  validarConfigLogs,
  validarConfigScripts,
  validarConfigTemplates,
  validarHostPermitido,
  validarNomeSegredo,
  validarPastaCofre,
  validarPastasProjeto,
  validarPorta,
  validarSenha,
} from "./validacao";
import type { ConfigKanban, ConfigLogs, ConfigScripts, ConfigTemplates } from "./api";

describe("validarPastasProjeto", () => {
  it("recusa lista vazia", () => {
    expect(validarPastasProjeto([])).toBe("Informe ao menos uma pasta ou marque Automático.");
  });

  it("recusa caminho que não é absoluto", () => {
    expect(validarPastasProjeto(["C:\\Projetos", "projetos\\app"])).toBe("Use caminhos absolutos: projetos\\app");
  });

  it("recusa pasta repetida sem diferenciar maiúsculas", () => {
    expect(validarPastasProjeto(["C:\\Projetos", "c:\\projetos"])).toBe("Pasta repetida: c:\\projetos");
  });

  it("aceita caminhos de unidade e de rede", () => {
    expect(validarPastasProjeto(["C:\\Projetos", "\\\\servidor\\pasta"])).toBeNull();
  });
});

describe("validarSenha", () => {
  it("recusa senha com menos de 8 caracteres", () => {
    expect(validarSenha("1234567", "1234567")).toBe("A senha precisa ter pelo menos 8 caracteres.");
  });

  it("recusa confirmação diferente", () => {
    expect(validarSenha("senha-de-teste-1", "senha-de-teste-2")).toBe("As senhas não são iguais.");
  });

  it("aceita senhas iguais com 8 ou mais caracteres", () => {
    expect(validarSenha("senha-de-teste-1", "senha-de-teste-1")).toBeNull();
  });

  it("aceita acentos e conta caracteres, não bytes", () => {
    expect(validarSenha("áéíóúçãõ", "áéíóúçãõ")).toBeNull();
  });
});

describe("validarPorta", () => {
  it("recusa texto que não é número", () => {
    expect(validarPorta("abc")).toBe("Digite só números.");
  });

  it("recusa porta fora da faixa 1024 a 65535", () => {
    expect(validarPorta("80")).toBe("Use um número entre 1024 e 65535.");
    expect(validarPorta("70000")).toBe("Use um número entre 1024 e 65535.");
  });

  it("aceita a porta padrão com espaços nas pontas", () => {
    expect(validarPorta(" 28457 ")).toBeNull();
  });
});

describe("validarPastaCofre", () => {
  it("pede a pasta quando o caminho está vazio", () => {
    expect(validarPastaCofre("", null)).toBe("Escolha a pasta do cofre.");
  });

  it("recusa pasta que não existe", () => {
    expect(validarPastaCofre("C:\\Cofre", { existe: false, tem_obsidian: false })).toBe("Essa pasta não existe.");
  });

  it("aceita pasta que existe e tem .obsidian", () => {
    expect(validarPastaCofre("C:\\Cofre", { existe: true, tem_obsidian: true })).toBeNull();
  });
});

describe("avisoPastaCofre", () => {
  it("não avisa quando a pasta não tem .obsidian (app independente)", () => {
    expect(avisoPastaCofre({ existe: true, tem_obsidian: false })).toBeNull();
  });

  it("não avisa quando tem .obsidian", () => {
    expect(avisoPastaCofre({ existe: true, tem_obsidian: true })).toBeNull();
  });

  it("não avisa sem validação", () => {
    expect(avisoPastaCofre(null)).toBeNull();
  });
});

describe("validarCaminhosCofre (LANC-6)", () => {
  it("aceita caminhos relativos válidos e recusa .., vazio e absoluto", () => {
    expect(validarCaminhoRelativoCofre("Projetos", "Trabalho/Projetos")).toBeNull();
    expect(validarCaminhoRelativoCofre("Projetos", "")).not.toBeNull();
    expect(validarCaminhoRelativoCofre("Projetos", "../fora")).not.toBeNull();
    expect(validarCaminhoRelativoCofre("Projetos", "C:\\Absoluto")).not.toBeNull();
    expect(validarCaminhoRelativoCofre("Projetos", "/raiz")).not.toBeNull();
    expect(
      validarCaminhosCofre({
        projetos: "Projetos",
        logs: "Diario/Logs",
        anexos: "Anexos",
        perfil_pasta: "Perfil",
        perfil_moc: "MOC Perfil",
        prefixos_jira: "Jira/Prefixos.md",
      }),
    ).toBeNull();
  });
});

describe("validarNomeSegredo", () => {
  it("recusa nome começando com dígito", () => {
    expect(validarNomeSegredo("1A")).not.toBeNull();
  });

  it("aceita nome válido no formato JIRA_TOKEN", () => {
    expect(validarNomeSegredo("JIRA_TOKEN")).toBeNull();
  });

  it("aceita nome começando com sublinhado", () => {
    expect(validarNomeSegredo("_segredo_123")).toBeNull();
  });

  it("recusa nome vazio", () => {
    expect(validarNomeSegredo("")).not.toBeNull();
  });

  it("recusa nome com caracteres especiais ou hífen", () => {
    expect(validarNomeSegredo("meu-segredo")).not.toBeNull();
    expect(validarNomeSegredo("segredo com espaco")).not.toBeNull();
    expect(validarNomeSegredo("chave@token")).not.toBeNull();
  });

  it("recusa nome com mais de 64 caracteres", () => {
    const longo = "a".repeat(65);
    expect(validarNomeSegredo(longo)).not.toBeNull();
    const limite = "a".repeat(64);
    expect(validarNomeSegredo(limite)).toBeNull();
  });
});

describe("validarHostPermitido", () => {
  it("recusa host vazio ou só espaços", () => {
    expect(validarHostPermitido("")).toBe("O host não pode ser vazio.");
    expect(validarHostPermitido("   ")).toBe("O host não pode ser vazio.");
  });

  it("recusa host com espaços", () => {
    expect(validarHostPermitido("api exemplo.com")).toBe("O host não pode conter espaços.");
    expect(validarHostPermitido("api.exemplo.com ")).toBe("O host não pode conter espaços.");
  });

  it("recusa asterisco fora do começo", () => {
    expect(validarHostPermitido("api.*.com")).toBe("O asterisco só pode ser usado no início do host.");
    expect(validarHostPermitido("exemplo.*")).toBe("O asterisco só pode ser usado no início do host.");
  });

  it("aceita host sem curinga", () => {
    expect(validarHostPermitido("api.atlassian.com")).toBeNull();
    expect(validarHostPermitido("localhost")).toBeNull();
    expect(validarHostPermitido("127.0.0.1")).toBeNull();
  });

  it("aceita curinga no início", () => {
    expect(validarHostPermitido("*.atlassian.net")).toBeNull();
    expect(validarHostPermitido("*")).toBeNull();
  });
});

function configLogsPadrao(): ConfigLogs {
  return {
    modo: "ativo",
    observar_arquivos: true,
    debounce_segundos: 4,
    pastas_acompanhadas: [],
    raiz_projetos: "Projetos",
    pasta_logs_projeto: "Logs",
    pasta_claude: null,
    reconciliar_ultimos_dias: 7,
  };
}

describe("validarConfigLogs", () => {
  it("logs_config_valida_debounce", () => {
    expect(validarConfigLogs(configLogsPadrao())).toBeNull();
    expect(validarConfigLogs({ ...configLogsPadrao(), debounce_segundos: 0 })).toBeNull();
    expect(validarConfigLogs({ ...configLogsPadrao(), debounce_segundos: 300 })).toBeNull();

    expect(validarConfigLogs({ ...configLogsPadrao(), debounce_segundos: -1 })).not.toBeNull();
    expect(validarConfigLogs({ ...configLogsPadrao(), debounce_segundos: 301 })).not.toBeNull();
    expect(validarConfigLogs({ ...configLogsPadrao(), debounce_segundos: 500 })).not.toBeNull();
    expect(validarConfigLogs({ ...configLogsPadrao(), debounce_segundos: 2.5 })).not.toBeNull();
  });

  it("logs_config_valida_dias", () => {
    expect(validarConfigLogs({ ...configLogsPadrao(), reconciliar_ultimos_dias: 1 })).toBeNull();
    expect(validarConfigLogs({ ...configLogsPadrao(), reconciliar_ultimos_dias: 365 })).toBeNull();

    expect(validarConfigLogs({ ...configLogsPadrao(), reconciliar_ultimos_dias: 0 })).not.toBeNull();
    expect(validarConfigLogs({ ...configLogsPadrao(), reconciliar_ultimos_dias: -5 })).not.toBeNull();
    expect(validarConfigLogs({ ...configLogsPadrao(), reconciliar_ultimos_dias: 366 })).not.toBeNull();
    expect(validarConfigLogs({ ...configLogsPadrao(), reconciliar_ultimos_dias: 7.5 })).not.toBeNull();
  });

  it("logs_config_valida_nomes_de_pasta", () => {
    for (const invalido of ["", "   ", "../fora", "a\\b", "C:pasta"]) {
      expect(validarConfigLogs({ ...configLogsPadrao(), raiz_projetos: invalido })).not.toBeNull();
      expect(validarConfigLogs({ ...configLogsPadrao(), pasta_logs_projeto: invalido })).not.toBeNull();
    }
    expect(validarConfigLogs({ ...configLogsPadrao(), raiz_projetos: "Knowledge/Projetos" })).toBeNull();
  });
});

function configScriptsPadrao(): ConfigScripts {
  return {
    restricoes_ligadas: true,
    pastas_permitidas: ["scripts"],
    timeout_maximo_segundos: 300,
    interpretadores: {},
    skills_automaticas: true,
    perfil_ativo: true,
    perfil_pasta: "Sobre mim",
    perfil_moc: "MOC - Sobre mim",
    perfil_excluir: ["Logins e Senhas", "Contatos Telefônicos"],
    perfil_limite_caracteres: 30000,
    debounce_segundos: 3,
    importou_do_plugin: false,
  };
}

describe("validarConfigScripts", () => {
  it("scripts_config_valida_timeout", () => {
    expect(validarConfigScripts(configScriptsPadrao())).toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), timeout_maximo_segundos: 1 })).toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), timeout_maximo_segundos: 3600 })).toBeNull();

    expect(validarConfigScripts({ ...configScriptsPadrao(), timeout_maximo_segundos: 0 })).not.toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), timeout_maximo_segundos: -1 })).not.toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), timeout_maximo_segundos: 3601 })).not.toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), timeout_maximo_segundos: 10.5 })).not.toBeNull();
  });

  it("scripts_config_valida_debounce_e_limite_do_perfil", () => {
    expect(validarConfigScripts({ ...configScriptsPadrao(), debounce_segundos: 0 })).toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), debounce_segundos: 300 })).toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), debounce_segundos: -1 })).not.toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), debounce_segundos: 301 })).not.toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), debounce_segundos: 1.5 })).not.toBeNull();

    expect(validarConfigScripts({ ...configScriptsPadrao(), perfil_limite_caracteres: 1000 })).toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), perfil_limite_caracteres: 200000 })).toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), perfil_limite_caracteres: 999 })).not.toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), perfil_limite_caracteres: 200001 })).not.toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), perfil_limite_caracteres: 5000.5 })).not.toBeNull();
  });

  it("scripts_config_valida_pastas_permitidas", () => {
    expect(validarConfigScripts({ ...configScriptsPadrao(), pastas_permitidas: [] })).toBeNull();
    expect(
      validarConfigScripts({ ...configScriptsPadrao(), pastas_permitidas: ["scripts", "Knowledge/Scripts"] }),
    ).toBeNull();

    for (const invalida of ["", "   ", "../fora", "scripts/../fora", "C:\\Windows", "C:/Windows", "/etc", "\\rede\\a"]) {
      expect(
        validarConfigScripts({ ...configScriptsPadrao(), pastas_permitidas: [invalida] }),
      ).not.toBeNull();
    }
  });

  it("scripts_config_valida_nome_da_pasta_do_perfil", () => {
    for (const invalido of ["", "   ", "../fora", "a\\b", "C:pasta"]) {
      expect(validarConfigScripts({ ...configScriptsPadrao(), perfil_pasta: invalido })).not.toBeNull();
    }
    expect(validarConfigScripts({ ...configScriptsPadrao(), perfil_pasta: "Knowledge/Sobre mim" })).toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), perfil_moc: "   " })).not.toBeNull();
    expect(validarConfigScripts({ ...configScriptsPadrao(), perfil_excluir: ["Nota", "  "] })).not.toBeNull();
  });
});

function configKanbanPadrao(): ConfigKanban {
  return {
    pasta_dos_cards: null,
    usuario_ativo: null,
    ler_dados_do_plugin: true,
    prompt_agente_ticket: null,
    prompt_agente_coluna: null,
    prompt_agente_board: null,
  };
}

describe("validarConfigKanban", () => {
  it("validarConfigKanban_recusa_vazios", () => {
    expect(validarConfigKanban(configKanbanPadrao())).toBeNull();
    expect(
      validarConfigKanban({
        ...configKanbanPadrao(),
        pasta_dos_cards: "Cards/{{boardName}}",
        usuario_ativo: "João Silva",
        ler_dados_do_plugin: false,
      }),
    ).toBeNull();

    expect(validarConfigKanban({ ...configKanbanPadrao(), prompt_agente_ticket: "Faça {chave}." })).toBeNull();
    for (const invalido of ["", "   ", "Faça {inexistente}.", "x".repeat(4001)]) {
      expect(validarConfigKanban({ ...configKanbanPadrao(), prompt_agente_coluna: invalido })).not.toBeNull();
    }
    // {coluna} só existe no prompt da coluna.
    expect(validarConfigKanban({ ...configKanbanPadrao(), prompt_agente_board: "Veja {coluna}." })).not.toBeNull();

    for (const invalida of ["", "   ", "../fora", "/absoluta", "a\\b", "C:cards", "cards*?"]) {
      expect(validarConfigKanban({ ...configKanbanPadrao(), pasta_dos_cards: invalida })).not.toBeNull();
    }
    for (const invalido of ["", "   ", "../fora", "a/b", "a\\b", "C:nome", "nome:1"]) {
      expect(validarConfigKanban({ ...configKanbanPadrao(), usuario_ativo: invalido })).not.toBeNull();
    }
  });
});

function configTemplatesPadrao(): ConfigTemplates {
  return {
    pasta_dos_moldes: null,
    regra_de_colisao: null,
    pastas_de_imagem: null,
    limite_base64_mb: null,
    links_markdown_classicos: null,
    formato_data_padrao: null,
    idioma_datas: null,
    ler_dados_do_plugin: true,
  };
}

describe("validarConfigTemplates", () => {
  it("validarConfigTemplates_recusa_limite_e_regra", () => {
    expect(validarConfigTemplates(configTemplatesPadrao())).toBeNull();
    expect(
      validarConfigTemplates({
        pasta_dos_moldes: "Templates/AI",
        regra_de_colisao: "incremental",
        pastas_de_imagem: ["{tmpdir}", "{tmpdir}/claude"],
        limite_base64_mb: 2,
        links_markdown_classicos: false,
        formato_data_padrao: "DD/MM/YYYY",
        idioma_datas: "en",
        ler_dados_do_plugin: true,
      }),
    ).toBeNull();
    expect(validarConfigTemplates({ ...configTemplatesPadrao(), regra_de_colisao: "overwrite", limite_base64_mb: 0.1 })).toBeNull();
    expect(validarConfigTemplates({ ...configTemplatesPadrao(), regra_de_colisao: "error", limite_base64_mb: 50 })).toBeNull();

    for (const invalido of [0, -1, 0.05, 50.1, 51, Number.NaN, "texto" as unknown as number]) {
      expect(validarConfigTemplates({ ...configTemplatesPadrao(), limite_base64_mb: invalido })).not.toBeNull();
    }
    for (const regraInvalida of ["", "append", "invalida"]) {
      expect(validarConfigTemplates({ ...configTemplatesPadrao(), regra_de_colisao: regraInvalida })).not.toBeNull();
    }
    for (const pastaInvalida of ["", "   ", "../fora", "Moldes/../fora", "/Moldes", "\\Moldes", "C:\\Moldes"]) {
      expect(validarConfigTemplates({ ...configTemplatesPadrao(), pasta_dos_moldes: pastaInvalida })).not.toBeNull();
    }
    expect(validarConfigTemplates({ ...configTemplatesPadrao(), pastas_de_imagem: ["{tmpdir}", "  "] })).not.toBeNull();
  });

  it("validarConfigTemplates_formato_de_data_padrao", () => {
    for (const valido of ["YYYY-MM-DD", "DD/MM/YYYY [às] HH:mm", "dddd, D [de] MMMM [de] YYYY", "texto sem tokens"]) {
      expect(validarConfigTemplates({ ...configTemplatesPadrao(), formato_data_padrao: valido })).toBeNull();
    }
    for (const invalido of ["", "   ", "\t\n"]) {
      expect(validarConfigTemplates({ ...configTemplatesPadrao(), formato_data_padrao: invalido })).toBe(
        "O formato de data padrão não pode ficar vazio.",
      );
    }
  });

  it("validarConfigTemplates_idioma_das_datas", () => {
    for (const valido of ["pt-BR", "en"]) {
      expect(validarConfigTemplates({ ...configTemplatesPadrao(), idioma_datas: valido })).toBeNull();
    }
    for (const invalido of ["", "pt", "pt-br", "PT-BR", "es", "en-US", " en"]) {
      expect(validarConfigTemplates({ ...configTemplatesPadrao(), idioma_datas: invalido })).toBe(
        "O idioma das datas precisa ser pt-BR ou en.",
      );
    }
  });
});
