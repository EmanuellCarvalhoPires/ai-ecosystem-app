/** Bloco de frontmatter YAML no começo de uma nota. */
export interface BlocoFrontmatter {
  /** Posição logo depois da quebra de linha do fechamento (ou o fim do texto). */
  fim: number;
  /** Texto YAML entre a abertura e o fechamento, sem a quebra antes do fechamento. */
  yaml: string;
}

/** Remove espaços e tabs do fim da linha. */
function semEspacosNoFim(linha: string): string {
  return linha.replace(/[ \t]+$/, "");
}

/**
 * Extrai o frontmatter (entre linhas "---") do começo do texto.
 * Devolve null se não houver abertura ou fechamento válidos.
 */
export function extrairFrontmatter(texto: string): BlocoFrontmatter | null {
  if (!texto.startsWith("---")) return null;

  // Linha de abertura: só "---" (espaços/tabs opcionais no fim).
  const fimAbertura = texto.indexOf("\n");
  if (fimAbertura === -1) return null;
  const abertura = texto.slice(0, fimAbertura).replace(/\r$/, "");
  if (semEspacosNoFim(abertura) !== "---") return null;
  const inicioYaml = fimAbertura + 1;

  let inicioLinha = inicioYaml;
  while (inicioLinha <= texto.length) {
    let fimLinha = texto.indexOf("\n", inicioLinha);
    const ultima = fimLinha === -1;
    if (ultima) fimLinha = texto.length;
    const conteudo = texto.slice(inicioLinha, fimLinha).replace(/\r$/, "");
    if (semEspacosNoFim(conteudo) === "---") {
      // O YAML termina antes da quebra (LF ou CRLF) que precede o fechamento.
      let fimYaml = inicioLinha;
      if (fimYaml > inicioYaml) {
        fimYaml -= 1;
        if (fimYaml > inicioYaml && texto[fimYaml - 1] === "\r") fimYaml -= 1;
      }
      return {
        fim: ultima ? texto.length : fimLinha + 1,
        yaml: texto.slice(inicioYaml, fimYaml),
      };
    }
    if (ultima) break;
    inicioLinha = fimLinha + 1;
  }
  return null;
}
