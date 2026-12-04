import type { EstadoPastaIndexada, StatusPastaIndexada } from "../../api";

/** Intervalo, em ms, entre as leituras automáticas enquanto alguma pasta está indexando. */
export const INTERVALO_INDEXANDO_MS = 2000;

/** Pastas que nunca entram no índice de uma pasta indexada (as mesmas do núcleo). */
export const EXCLUSOES_FIXAS: readonly string[] = ["node_modules", ".git", "target", "dist", "build"];

const formatoNumero = new Intl.NumberFormat("pt-BR");

/** Rótulo e classe do selo de situação de uma pasta indexada. */
export function descreverStatusPasta(status: StatusPastaIndexada): { rotulo: string; classe: string } {
  switch (status) {
    case "pronto":
      return { rotulo: "Pronto", classe: "selo-situacao selo-situacao-ok" };
    case "indexando":
      return { rotulo: "Indexando", classe: "selo-situacao selo-situacao-alerta" };
    case "limite":
      return { rotulo: "Incompleto", classe: "selo-situacao selo-situacao-alerta" };
    case "erro":
      return { rotulo: "Erro", classe: "selo-situacao selo-acao-negar" };
    case "aguardando":
    default:
      return { rotulo: "Aguardando", classe: "selo-situacao" };
  }
}

/** Contagem de arquivos em linguagem simples ("1 arquivo", "1.234 arquivos"). */
export function textoArquivos(quantidade: number): string {
  return `${formatoNumero.format(quantidade)} ${quantidade === 1 ? "arquivo" : "arquivos"}`;
}

/** Alguma pasta ainda está na indexação inicial (a tela relê o estado sozinha). */
export function algumaIndexando(pastas: readonly EstadoPastaIndexada[]): boolean {
  return pastas.some((p) => p.status === "indexando");
}

/** Frase de apoio de uma pasta conforme a situação; null quando não há o que dizer. */
export function detalheDaPasta(pasta: EstadoPastaIndexada): string | null {
  if (pasta.erro) return pasta.erro;
  if (pasta.status === "aguardando") {
    return "O índice desta pasta abre quando o app é destravado e a busca roda no app (rota Serviço ou Sombra).";
  }
  if (pasta.status === "indexando") return "Lendo a lista de arquivos em segundo plano. A tela se atualiza sozinha.";
  return null;
}

/** Compara caminhos sem diferenciar barra no fim, separador nem maiúsculas (Windows). */
function chave(caminho: string): string {
  return caminho.trim().replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

/**
 * Confere, antes de chamar o núcleo, a pasta escolhida: vazia, relativa ou já na lista.
 * Devolve a mensagem de erro ou null. O núcleo confere de novo (pasta existe, fora do cofre).
 */
export function validarNovaPasta(caminho: string, existentes: readonly EstadoPastaIndexada[]): string | null {
  const texto = caminho.trim();
  if (texto === "") return "Escolha uma pasta.";
  const absoluto = /^[a-zA-Z]:[\\/]/.test(texto) || texto.startsWith("\\\\") || texto.startsWith("/");
  if (!absoluto) return "Use o caminho completo da pasta, por exemplo C:\\Projetos\\meu-app.";
  const alvo = chave(texto);
  const repetida = existentes.some((p) => {
    const atual = chave(p.caminho);
    return alvo === atual || alvo.startsWith(`${atual}/`);
  });
  if (repetida) return "Essa pasta já é indexada (ou fica dentro de uma pasta indexada).";
  return null;
}

/** Soma dos arquivos de todas as pastas indexadas. */
export function totalArquivos(pastas: readonly EstadoPastaIndexada[]): number {
  return pastas.reduce((soma, p) => soma + p.arquivos, 0);
}
