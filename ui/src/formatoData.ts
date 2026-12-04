/**
 * Formatador de datas estilo moment.js para a prévia da configuração de moldes.
 * Espelha `formatar_data_com_idioma` de `crates/templates/src/filtros.rs`: mesmos tokens, mesmos idiomas
 * e a mesma leitura (da esquerda para a direita, maior token possível, sem reprocessar o que já saiu).
 */

export interface IdiomaData {
  codigo: string;
  rotulo: string;
  meses: string[];
  mesesAbreviados: string[];
  diasDaSemana: string[];
  diasAbreviados: string[];
  manha: string;
  tarde: string;
}

export const FORMATO_DATA_PADRAO = "YYYY-MM-DD";
export const IDIOMA_DATAS_PADRAO = "pt-BR";

export const IDIOMAS_DATA: IdiomaData[] = [
  {
    codigo: "pt-BR",
    rotulo: "Português (Brasil)",
    meses: [
      "janeiro",
      "fevereiro",
      "março",
      "abril",
      "maio",
      "junho",
      "julho",
      "agosto",
      "setembro",
      "outubro",
      "novembro",
      "dezembro",
    ],
    mesesAbreviados: ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"],
    diasDaSemana: [
      "domingo",
      "segunda-feira",
      "terça-feira",
      "quarta-feira",
      "quinta-feira",
      "sexta-feira",
      "sábado",
    ],
    diasAbreviados: ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"],
    manha: "AM",
    tarde: "PM",
  },
  {
    codigo: "en",
    rotulo: "English",
    meses: [
      "January",
      "February",
      "March",
      "April",
      "May",
      "June",
      "July",
      "August",
      "September",
      "October",
      "November",
      "December",
    ],
    mesesAbreviados: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    diasDaSemana: ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
    diasAbreviados: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    manha: "AM",
    tarde: "PM",
  },
];

/** Tokens do maior para o menor, para escolher sempre o maior token possível. */
const TOKENS = [
  "YYYY",
  "MMMM",
  "dddd",
  "MMM",
  "ddd",
  "YY",
  "MM",
  "DD",
  "HH",
  "hh",
  "mm",
  "ss",
  "M",
  "D",
  "H",
  "h",
  "m",
  "s",
  "A",
  "a",
] as const;

function doisDigitos(n: number): string {
  return String(n).padStart(2, "0");
}

function horaDe12(hora: number): number {
  return hora % 12 === 0 ? 12 : hora % 12;
}

function valorDoToken(token: string, data: Date, idioma: IdiomaData): string {
  const hora = data.getHours();
  const marcador = hora >= 12 ? idioma.tarde : idioma.manha;
  switch (token) {
    case "YYYY":
      return String(data.getFullYear()).padStart(4, "0");
    case "YY":
      return doisDigitos(((data.getFullYear() % 100) + 100) % 100);
    case "MMMM":
      return idioma.meses[data.getMonth()];
    case "MMM":
      return idioma.mesesAbreviados[data.getMonth()];
    case "MM":
      return doisDigitos(data.getMonth() + 1);
    case "M":
      return String(data.getMonth() + 1);
    case "DD":
      return doisDigitos(data.getDate());
    case "D":
      return String(data.getDate());
    case "dddd":
      return idioma.diasDaSemana[data.getDay()];
    case "ddd":
      return idioma.diasAbreviados[data.getDay()];
    case "HH":
      return doisDigitos(hora);
    case "H":
      return String(hora);
    case "hh":
      return doisDigitos(horaDe12(hora));
    case "h":
      return String(horaDe12(hora));
    case "mm":
      return doisDigitos(data.getMinutes());
    case "m":
      return String(data.getMinutes());
    case "ss":
      return doisDigitos(data.getSeconds());
    case "s":
      return String(data.getSeconds());
    case "A":
      return marcador;
    case "a":
      return marcador.toLowerCase();
    default:
      return token;
  }
}

/** Devolve o idioma de datas do código informado, ou `undefined` se for desconhecido. */
export function idiomaPorCodigo(codigo: string): IdiomaData | undefined {
  return IDIOMAS_DATA.find((idioma) => idioma.codigo === codigo);
}

/**
 * Formata `data` com tokens estilo moment.js (sensíveis a maiúsculas) no idioma informado.
 * Texto entre colchetes (`[texto]`) sai literal; um `[` sem fechamento também.
 */
export function formatarData(data: Date, formato: string, idioma: IdiomaData): string {
  let saida = "";
  let i = 0;
  while (i < formato.length) {
    if (formato[i] === "[") {
      const fim = formato.indexOf("]", i + 1);
      if (fim !== -1) {
        saida += formato.slice(i + 1, fim);
        i = fim + 1;
        continue;
      }
    }
    const token = TOKENS.find((t) => formato.startsWith(t, i));
    if (token) {
      saida += valorDoToken(token, data, idioma);
      i += token.length;
    } else {
      const ponto = formato.codePointAt(i) ?? 0;
      const caractere = String.fromCodePoint(ponto);
      saida += caractere;
      i += caractere.length;
    }
  }
  return saida;
}
