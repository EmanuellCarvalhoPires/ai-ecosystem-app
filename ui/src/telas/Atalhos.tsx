import { useMemo, useState } from "react";
import { Search } from "lucide-react";
import {
  agruparAtalhos,
  ATALHOS_EDITOR_NOTAS,
  filtrarAtalhos,
  listarTodosAtalhos,
  partesDoAtalho,
} from "../casca/atalhos";

/** Atalhos fixos do editor de notas, derivados do registro único compartilhado. */
export const ATALHOS_EDITOR: readonly { acao: string; atalho: string }[] = ATALHOS_EDITOR_NOTAS.map((a) => ({
  acao: a.acao,
  atalho: a.atalho,
}));

function TeclasAtalho({ atalho }: { atalho: string }) {
  const partes = partesDoAtalho(atalho);
  return (
    <span className="atalho-teclas" aria-label={atalho}>
      {partes.map((parte, indice) => (
        <kbd key={`${parte}-${indice}`}>{parte}</kbd>
      ))}
    </span>
  );
}

/** Seção de Configurações que lista todos os atalhos do app com busca e agrupamento. */
export function Atalhos() {
  const [busca, setBusca] = useState("");
  const todos = listarTodosAtalhos();
  const filtrados = useMemo(() => filtrarAtalhos(todos, busca), [todos, busca]);
  const grupos = useMemo(() => agruparAtalhos(filtrados), [filtrados]);

  return (
    <section className="secao-config" id="cfg-atalhos">
      <p className="legenda">
        Todos os atalhos do app (ainda não podem ser trocados). Pressione <kbd>Ctrl</kbd>+<kbd>P</kbd> para abrir a
        paleta de comandos com todas as ações.
      </p>

      <div className="filtros">
        <label className="filtro-menu filtro-atalhos">
          <Search className="icone-sm" strokeWidth={1.75} aria-hidden />
          <input
            type="search"
            aria-label="Buscar atalho"
            placeholder="Buscar por ação, tecla ou área (ex.: aba, Ctrl+P, F2)..."
            value={busca}
            onChange={(e) => setBusca(e.target.value)}
          />
        </label>
      </div>

      {grupos.length === 0 ? (
        <p className="legenda" role="status">
          Nenhum atalho encontrado para &ldquo;{busca.trim()}&rdquo;. Tente outra palavra ou limpe a busca.
        </p>
      ) : (
        grupos.map(({ grupo, itens }) => (
          <div className="cartao cartao-agente" key={grupo}>
            <h3>
              {grupo} ({itens.length})
            </h3>
            <div className="tabela-rolagem">
              <table className="tabela tabela-atalhos" aria-label={`Atalhos de ${grupo}`}>
                <thead>
                  <tr>
                    <th scope="col">Ação</th>
                    <th scope="col">Atalho</th>
                  </tr>
                </thead>
                <tbody>
                  {itens.map((item) => (
                    <tr key={item.id}>
                      <td>{item.acao}</td>
                      <td>
                        <TeclasAtalho atalho={item.atalho} />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        ))
      )}
    </section>
  );
}
