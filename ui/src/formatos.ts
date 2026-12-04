import type { AcaoPolitica, AlvoMcp } from "./api";

function dois(n: number): string {
  return String(n).padStart(2, "0");
}

export function formatarMomento(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return `${dois(d.getDate())}/${dois(d.getMonth() + 1)} ${dois(d.getHours())}:${dois(d.getMinutes())}:${dois(d.getSeconds())}`;
}

export function formatarDuracao(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  return `${(ms / 1000).toFixed(1).replace(".", ",")} s`;
}

export function formatarBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1048576) return `${(n / 1024).toFixed(1).replace(".", ",")} KB`;
  return `${(n / 1048576).toFixed(1).replace(".", ",")} MB`;
}

/** Número inteiro com separador de milhar (ponto), sem depender do idioma do sistema. */
export function formatarInteiro(n: number): string {
  const inteiro = Math.round(n);
  const sinal = inteiro < 0 ? "-" : "";
  return sinal + String(Math.abs(inteiro)).replace(/\B(?=(\d{3})+(?!\d))/g, ".");
}

/** Estimativa de tokens, sempre marcada como aproximada (~). */
export function formatarTokens(n: number): string {
  const inteiro = Math.round(n);
  return `~${formatarInteiro(inteiro)} ${inteiro === 1 ? "token" : "tokens"}`;
}

export function resumirSessao(sessao: string | null, tamanho = 8): string {
  if (sessao === null) return "-";
  return sessao.length > tamanho ? `${sessao.slice(0, tamanho)}…` : sessao;
}

const ROTULOS_DESTINO: Record<string, string> = {
  plugin: "Legado",
  servico: "Serviço",
  sombra: "Sombra",
  indisponivel: "Indisponível",
  politica: "Política",
  porteiro: "Porteiro",
};

export function rotuloDestino(destino: string): string {
  return ROTULOS_DESTINO[destino] ?? destino;
}

export function rotuloAcao(acao: AcaoPolitica): string {
  if (acao === "permitir") return "Permitir";
  if (acao === "aprovar") return "Pedir aprovação";
  return "Negar";
}

export function descricaoAlvo(alvo: AlvoMcp): string {
  if (alvo === "app") return "Conectado ao app";
  if (alvo === "obsidian") return "Registro legado";
  return "Outro servidor";
}
