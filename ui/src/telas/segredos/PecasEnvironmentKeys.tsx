import { Braces, Globe, KeyRound } from "lucide-react";

/** Blocos cinza no formato dos cartões da Visão geral, enquanto o estado carrega. */
export function EsqueletoCartoes({ quantidade = 6 }: { quantidade?: number }) {
  return (
    <div className="env-esqueleto" role="status">
      <span className="so-leitor">Carregando</span>
      <div className="env-resumo-grade" aria-hidden>
        {Array.from({ length: quantidade }, (_, i) => (
          <span key={i} className="env-esqueleto-bloco env-esqueleto-resumo" />
        ))}
      </div>
    </div>
  );
}

/** Linhas cinza no lugar de uma tabela que ainda não chegou. */
export function EsqueletoLinhas({ linhas = 5 }: { linhas?: number }) {
  return (
    <div className="env-esqueleto" role="status">
      <span className="so-leitor">Carregando</span>
      <div className="env-esqueleto-tabela" aria-hidden>
        {Array.from({ length: linhas }, (_, i) => (
          <div key={i} className="env-esqueleto-linha">
            <span className="env-esqueleto-bloco env-esqueleto-texto-largo" />
            <span className="env-esqueleto-bloco env-esqueleto-texto" />
            <span className="env-esqueleto-bloco env-esqueleto-texto-curto" />
          </div>
        ))}
      </div>
    </div>
  );
}

function ConteudoIntroValues() {
  return (
    <div className="env-intro-corpo">
      <ul className="env-intro-pontos">
        <li>
          <span className="env-intro-icone" aria-hidden>
            <Braces className="icone-sm" strokeWidth={1.75} />
          </span>
          <div>
            <strong>Um dado que se repete, guardado uma vez</strong>
            <p className="legenda">
              URL base de um serviço, e-mail de contato, ID de projeto ou um JSON de configuração.
              Você muda num lugar só e todas as chamadas passam a usar o novo conteúdo.
            </p>
          </div>
        </li>
        <li>
          <span className="env-intro-icone" aria-hidden>
            <Globe className="icone-sm" strokeWidth={1.75} />
          </span>
          <div>
            <strong>Usado pelo placeholder, nunca pelo conteúdo</strong>
            <p className="legenda">
              Agentes e notas escrevem <code className="env-referencia">{"{{value:NOME}}"}</code>. O
              app troca o placeholder pelo conteúdo só na hora de enviar a requisição; para um host
              fora da lista do value, ele pede sua aprovação antes. Nas respostas, o conteúdo volta
              mascarado.
            </p>
          </div>
        </li>
        <li>
          <span className="env-intro-icone" aria-hidden>
            <KeyRound className="icone-sm" strokeWidth={1.75} />
          </span>
          <div>
            <strong>Value não é credencial</strong>
            <p className="legenda">
              Credenciais autenticam (tokens, senhas, chaves de API) e têm regras de envio e
              aprovação. Values são dados de configuração; se o conteúdo também for sensível,
              escolha o tipo senha.
            </p>
          </div>
        </li>
      </ul>
      <figure className="env-intro-exemplo">
        <figcaption className="rotulo">Exemplo de uso numa requisição</figcaption>
        <pre className="mono">
          {"GET {{value:JIRA_URL}}/rest/api/3/myself\nAuthorization: {{bearer:JIRA_TOKEN}}"}
        </pre>
        <p className="legenda">
          <code className="env-referencia">JIRA_URL</code> é um value do tipo url;{" "}
          <code className="env-referencia">JIRA_TOKEN</code> é uma credencial.
        </p>
      </figure>
    </div>
  );
}

/**
 * Explica o que é um value (AIE-52). Sem values cadastrados aparece aberta; com values, vira um
 * bloco recolhível para não empurrar a tabela para baixo.
 */
export function IntroValues({ recolhida }: { recolhida: boolean }) {
  if (recolhida) {
    return (
      <details className="env-intro env-intro-recolhivel">
        <summary>Como funcionam os Values</summary>
        <ConteudoIntroValues />
      </details>
    );
  }
  return (
    <div className="env-intro">
      <ConteudoIntroValues />
    </div>
  );
}
