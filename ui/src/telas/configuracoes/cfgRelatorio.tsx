import { useCallback, useEffect, useId, useState } from "react";
import "../../estilos/relatorio.css";
import { mensagemDeErro } from "../../api";
import { CampoOpcao } from "../../componentes/Campo";
import { avisar } from "../comum/avisos";
import { relatorioDefinir, relatorioEstado, type EstadoRelatorio } from "../relatorio/apiRelatorio";
import { formatarDataHora } from "../relatorio/estadoRelatorio";
import { PainelExportar } from "../relatorio/PainelExportar";

/** Seção "Relatório de uso" das Configurações: interruptor da coleta, nome e exportação. */
export function SecaoRelatorio() {
  const id = useId();
  const [estado, setEstado] = useState<EstadoRelatorio | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [nome, setNome] = useState("");
  const [salvando, setSalvando] = useState(false);

  const aplicar = useCallback((e: EstadoRelatorio) => {
    setEstado(e);
    setNome(e.config.nome_pessoa || e.usuario_sistema);
  }, []);

  useEffect(() => {
    let ativo = true;
    relatorioEstado()
      .then((e) => {
        if (ativo) aplicar(e);
      })
      .catch((e: unknown) => {
        if (ativo) setErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, [aplicar]);

  async function mudarColeta(ligada: boolean) {
    setSalvando(true);
    try {
      aplicar(await relatorioDefinir({ coletaLigada: ligada }));
      avisar(ligada ? "Coleta ligada." : "Coleta desligada. Nada novo será guardado.", { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível mudar a coleta: ${mensagemDeErro(e)}`, { tipo: "erro" });
    } finally {
      setSalvando(false);
    }
  }

  async function salvarNome() {
    setSalvando(true);
    try {
      aplicar(await relatorioDefinir({ nomePessoa: nome }));
      avisar("Nome salvo.", { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível salvar o nome: ${mensagemDeErro(e)}`, { tipo: "erro" });
    } finally {
      setSalvando(false);
    }
  }

  if (erro) {
    return (
      <section className="secao-config" id="cfg-relatorio">
        <p className="erro" role="alert">
          Não foi possível ler o relatório: {erro}
        </p>
      </section>
    );
  }
  if (estado === null) {
    return (
      <section className="secao-config" id="cfg-relatorio">
        <p className="legenda" role="status">
          Carregando...
        </p>
      </section>
    );
  }

  const nomeMudou = nome.trim() !== (estado.config.nome_pessoa || "").trim();

  return (
    <section className="secao-config" id="cfg-relatorio">
      <div className="cartao cartao-agente">
        <h3>Coleta</h3>
        <CampoOpcao
          id={`${id}-coleta`}
          rotulo="Coletar dados para o relatório"
          ajuda="Guarda neste computador o uso das tools e do app, seus pedidos às IAs (mascarados), o gasto de tokens informado pelos agentes e os bugs reportados. Desligado, nada novo é guardado."
          marcado={estado.config.coleta_ligada}
          desabilitado={salvando}
          aoMudar={(m) => void mudarColeta(m)}
        />
        <dl className="relatorio-fatos">
          <dt>Guardado em</dt>
          <dd className="mono">{estado.pasta}</dd>
          <dt>Coletando desde</dt>
          <dd>{formatarDataHora(estado.config.coleta_desde) || "Ainda não começou"}</dd>
          <dt>Última leitura das conversas</dt>
          <dd>{formatarDataHora(estado.config.ultima_coleta) || "Ainda não houve; acontece alguns minutos depois de abrir o app"}</dd>
          <dt>Guardados</dt>
          <dd>
            {estado.pedidos} {estado.pedidos === 1 ? "pedido" : "pedidos"} e {estado.bugs} {estado.bugs === 1 ? "bug" : "bugs"}
          </dd>
        </dl>
      </div>

      <div className="cartao cartao-agente">
        <h3>Seu nome</h3>
        <div className="grupo-campo">
          <label className="rotulo" htmlFor={`${id}-nome`}>
            Nome no relatório
          </label>
          <p className="legenda" id={`${id}-nome-ajuda`}>
            Vai no nome do arquivo exportado e no manifesto, para identificar o relatório de cada pessoa.
          </p>
          <input
            id={`${id}-nome`}
            className="campo"
            maxLength={120}
            aria-describedby={`${id}-nome-ajuda`}
            value={nome}
            onChange={(e) => setNome(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && nomeMudou) void salvarNome();
            }}
          />
        </div>
        <div className="linha-botoes">
          <button type="button" className="botao" disabled={!nomeMudou || salvando} onClick={() => void salvarNome()}>
            Salvar nome
          </button>
        </div>
      </div>

      <div className="cartao cartao-agente">
        <h3>Exportar</h3>
        <PainelExportar />
      </div>
    </section>
  );
}
