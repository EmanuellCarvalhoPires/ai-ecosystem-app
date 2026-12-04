import { describe, expect, it } from "vitest";
import {
  contagensArtefatosGraphify,
  extrairResumoExtracaoRelatorio,
  filtrarArtefatosGraphify,
  lerVisaoResumida,
  prepararHtmlGrafoParaTema,
  resumirPerguntaGraphify,
  textoVisaoResumida,
  tooltipResumoGraphify,
  type ArtefatoGraphify,
} from "./apiGraphify";

const AMOSTRA: ArtefatoGraphify[] = [
  {
    caminho_relativo: "graph.json",
    nome: "graph.json",
    extensao: "json",
    tamanho: 1024,
    mtime_ms: 10,
    eh_pasta: false,
    situacao: "atualizado",
  },
  {
    caminho_relativo: "wiki/index.md",
    nome: "wiki/index.md",
    extensao: "md",
    tamanho: 512,
    mtime_ms: 11,
    eh_pasta: false,
    situacao: "novo",
  },
  {
    caminho_relativo: "manifest.json",
    nome: "manifest.json",
    extensao: "json",
    tamanho: 256,
    mtime_ms: 1,
    eh_pasta: false,
    situacao: "inalterado",
  },
];

describe("apiGraphify", () => {
  it("conta corretamente artefatos novos, atualizados e inalterados", () => {
    expect(contagensArtefatosGraphify(AMOSTRA)).toEqual({
      todos: 3,
      novo: 1,
      atualizado: 1,
      inalterado: 1,
    });
  });

  it("filtra artefatos por situação", () => {
    expect(filtrarArtefatosGraphify(AMOSTRA, "todos")).toHaveLength(3);
    expect(filtrarArtefatosGraphify(AMOSTRA, "novo").map((a) => a.nome)).toEqual(["wiki/index.md"]);
    expect(filtrarArtefatosGraphify(AMOSTRA, "atualizado").map((a) => a.nome)).toEqual(["graph.json"]);
  });

  it("gera tooltip acessível com situação e métricas", () => {
    const dica = tooltipResumoGraphify({
      caminho: "Projetos/AI Ecosystem - App/AI Ecosystem - App.graphify",
      projeto_caminho: "C:/repo",
      desatualizado: true,
      desconectado: false,
      nos: 342,
      arestas: 891,
      comunidades: 14,
      ultima_execucao: null,
    });
    expect(dica).toContain("Atualização pendente");
    expect(dica).toContain("342 nós");
    expect(dica).toContain("891 arestas");
  });

  it("reconhece a visão resumida do graph.html e explica o desenho", () => {
    const resumido =
      '<div id="stats">465 nodes &middot; 3595 edges &middot; 465 communities</div>' +
      '<script>const E = [{"confidence": "AGGREGATED"}];</script>';
    expect(lerVisaoResumida(resumido)).toEqual({ pontos: 465 });
    expect(lerVisaoResumida('[{"confidence": "AGGREGATED"}]')).toEqual({ pontos: null });

    // Desenho completo, mesmo com um rótulo de nó que cita a marca (aspas escapadas no JSON).
    const completo =
      '<div id="stats">4438 nodes &middot; 15832 edges &middot; 127 communities</div>' +
      '<script>const N = [{"label": "\\"confidence\\": \\"AGGREGATED\\"", "confidence": "EXTRACTED"}];</script>';
    expect(lerVisaoResumida(completo)).toBeNull();

    expect(textoVisaoResumida({ pontos: 465 }, 19478)).toContain(
      "São 465 pontos para os 19.478 nós do grafo.",
    );
    expect(textoVisaoResumida({ pontos: null }, 19478)).not.toContain("pontos para");
  });

  it("extrai cobertura, resume pergunta longa e aplica tema no graph.html", () => {
    const info = extrairResumoExtracaoRelatorio(
      "- Large corpus: 1581 files\n- Extraction: 94% EXTRACTED\n## Import Cycles\n- a\n- b\n## Hyperedges\n- h1\n",
    );
    expect(info).toEqual({
      arquivos: 1581,
      extraidoPct: "94% EXTRACTED",
      ciclos: 2,
      hiperarestas: 1,
    });

    const longa = `Why does \`react\` connect ${Array.from({ length: 20 }, (_, i) => `Modulo${i}`).join(", ")}?`;
    const r = resumirPerguntaGraphify(longa, 100);
    expect(r.expandivel).toBe(true);
    expect(r.resumo.endsWith("…?")).toBe(true);

    const html = `<head><script>var t = pref === 'light' ? 'light'\n : 'dark';</script></head>`;
    const adaptado = prepararHtmlGrafoParaTema(html, false, { bg: "#fbf8f3" });
    expect(adaptado).toContain("var t = 'light';");
    expect(adaptado).toContain('id="graphify-app-tema"');
  });
});
