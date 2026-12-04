import { useId, useState } from "react";
import { Check, Download, Loader2, TriangleAlert } from "lucide-react";
import { mensagemDeErro } from "../../api";
import { CampoOpcao } from "../../componentes/Campo";
import { avisar } from "../comum/avisos";
import { relatorioExportar, type ResultadoExportacao } from "./apiRelatorio";
import { formatarTamanho } from "./pacoteBug";

type Situacao =
  | { tipo: "parado" }
  | { tipo: "exportando" }
  | { tipo: "pronto"; resultado: ResultadoExportacao }
  | { tipo: "erro"; mensagem: string };

/**
 * Escolha de incluir o texto das conversas e o botão "Exportar relatório". O app pergunta onde
 * salvar pelo diálogo do sistema; nada é enviado pela rede. Usado na tela de bugs e nas
 * Configurações.
 */
export function PainelExportar({ primario = true }: { primario?: boolean }) {
  const id = useId();
  const [incluirConversas, setIncluirConversas] = useState(true);
  const [situacao, setSituacao] = useState<Situacao>({ tipo: "parado" });

  async function exportarAgora() {
    setSituacao({ tipo: "exportando" });
    try {
      const resultado = await relatorioExportar(incluirConversas);
      if (resultado === null) {
        setSituacao({ tipo: "parado" });
        return;
      }
      setSituacao({ tipo: "pronto", resultado });
      avisar("Relatório exportado.", { tipo: "sucesso" });
    } catch (e: unknown) {
      setSituacao({ tipo: "erro", mensagem: mensagemDeErro(e) });
    }
  }

  const exportando = situacao.tipo === "exportando";

  return (
    <div className="relatorio-exportar">
      <CampoOpcao
        id={`${id}-conversas`}
        rotulo="Incluir o texto das conversas"
        ajuda="Leva o texto dos seus pedidos e um trecho de cada resposta, com segredos, e-mails e URLs mascarados. Desmarcado, o zip leva só os números."
        marcado={incluirConversas}
        desabilitado={exportando}
        aoMudar={setIncluirConversas}
      />
      <div className="linha-botoes">
        <button
          type="button"
          className={primario ? "botao botao-primario" : "botao"}
          disabled={exportando}
          aria-busy={exportando}
          onClick={() => void exportarAgora()}
        >
          {exportando ? (
            <Loader2 className="icone-sm sessoes-girando" strokeWidth={1.75} aria-hidden />
          ) : (
            <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
          )}
          {exportando ? "Gerando o zip..." : "Exportar relatório"}
        </button>
      </div>
      <p className="legenda">O app pergunta onde salvar o arquivo .zip. Nada é enviado pela rede: você decide com quem compartilhar.</p>
      <div aria-live="polite">
        {situacao.tipo === "pronto" && (
          <p className="relatorio-retorno relatorio-retorno-sucesso">
            <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
            <span>
              Relatório salvo ({formatarTamanho(situacao.resultado.bytes)}, {situacao.resultado.pedidos}{" "}
              {situacao.resultado.pedidos === 1 ? "pedido" : "pedidos"} e {situacao.resultado.bugs}{" "}
              {situacao.resultado.bugs === 1 ? "bug" : "bugs"}) em <span className="mono">{situacao.resultado.caminho}</span>
            </span>
          </p>
        )}
        {situacao.tipo === "erro" && (
          <p className="relatorio-retorno relatorio-retorno-erro" role="alert">
            <TriangleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
            <span>Não foi possível exportar: {situacao.mensagem}. Escolha outra pasta e tente de novo.</span>
          </p>
        )}
      </div>
    </div>
  );
}
