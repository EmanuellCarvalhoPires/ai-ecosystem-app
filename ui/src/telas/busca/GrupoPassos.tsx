import { useId, useState } from "react";
import { Check, ChevronRight, CircleAlert, ListChecks, LoaderCircle } from "lucide-react";
import type { PassoAgente } from "./apiBusca";
import { detalheGrupo, grupoAberto, montarEtapas, resumirEtapas, tituloGrupo } from "./passosBusca";
import { LinhaPassoAgente } from "./PassoAgente";
import { Recolhivel } from "./Recolhivel";

/**
 * Dropdown "Usou N tools" (AIE-61): recolhido por padrão; enquanto a busca roda fica aberto e se
 * atualiza ao vivo; a pessoa pode abrir e fechar quando quiser. Sem tools (fluxo guiado e CLIs),
 * mostra as etapas em texto, sem detalhe para abrir.
 */
export function GrupoPassos({
  passos,
  etapas,
  emAndamento,
}: {
  passos: readonly PassoAgente[];
  etapas: readonly string[];
  emAndamento: boolean;
}) {
  const [escolha, setEscolha] = useState<boolean | null>(null);
  const idCorpo = useId();
  const itens = montarEtapas(passos, etapas, emAndamento);
  if (itens.length === 0) return null;
  const resumo = resumirEtapas(itens);
  const aberto = grupoAberto(escolha, emAndamento);
  const detalhe = detalheGrupo(resumo);

  return (
    <section className="busca-grupo-passos" aria-label="Etapas da busca">
      <button
        type="button"
        className="busca-grupo-cabecalho"
        aria-expanded={aberto}
        aria-controls={idCorpo}
        onClick={() => setEscolha(!aberto)}
      >
        <ChevronRight className="icone-sm busca-seta" aria-hidden />
        {emAndamento ? (
          <LoaderCircle className="icone-sm busca-girando" aria-hidden />
        ) : (
          <ListChecks className="icone-sm" aria-hidden />
        )}
        <span className="busca-grupo-titulo">{tituloGrupo(resumo, emAndamento)}</span>
        {detalhe !== "" && <span className="busca-grupo-detalhe">{detalhe}</span>}
      </button>
      <Recolhivel id={idCorpo} aberto={aberto}>
        <ol className="busca-passos">
          {itens.map((item) =>
            item.tipo === "passo" ? (
              <LinhaPassoAgente key={item.id} passo={item.passo} />
            ) : (
              <li key={item.id} className={`busca-passo busca-passo-${item.estado}`}>
                <span className="busca-passo-cabecalho busca-passo-simples">
                  <span className="busca-passo-estado">
                    {item.estado === "executando" ? (
                      <LoaderCircle className="icone-sm busca-girando" aria-hidden />
                    ) : item.estado === "erro" ? (
                      <CircleAlert className="icone-sm" aria-hidden />
                    ) : (
                      <Check className="icone-sm" aria-hidden />
                    )}
                  </span>
                  <span className="busca-passo-nome">{item.texto}</span>
                </span>
              </li>
            ),
          )}
        </ol>
      </Recolhivel>
    </section>
  );
}
