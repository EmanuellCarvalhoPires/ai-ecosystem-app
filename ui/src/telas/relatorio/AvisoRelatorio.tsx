import { useEffect, useId, useState } from "react";
import { ShieldCheck } from "lucide-react";
import "../../estilos/relatorio.css";
import { mensagemDeErro } from "../../api";
import { CampoOpcao } from "../../componentes/Campo";
import { Modal } from "../comum/Modal";
import { relatorioDefinir, relatorioEstado, type EstadoRelatorio } from "./apiRelatorio";

/**
 * Aviso da primeira abertura (AIE-64): diz o que o app guarda para o relatório de uso, onde fica e
 * que nada sai sozinho; pede o nome da pessoa (preenchido com o usuário do Windows) e deixa
 * desligar a coleta. Fechar sem continuar mostra o aviso de novo na próxima abertura.
 */
export function AvisoRelatorio() {
  const id = useId();
  const [estado, setEstado] = useState<EstadoRelatorio | null>(null);
  const [aberto, setAberto] = useState(false);
  const [nome, setNome] = useState("");
  const [coleta, setColeta] = useState(true);
  const [salvando, setSalvando] = useState(false);
  const [erro, setErro] = useState<string | null>(null);

  useEffect(() => {
    let ativo = true;
    relatorioEstado()
      .then((e) => {
        if (!ativo || e.config.aviso_visto) return;
        setEstado(e);
        setNome(e.config.nome_pessoa || e.usuario_sistema);
        setColeta(e.config.coleta_ligada);
        setAberto(true);
      })
      .catch(() => undefined);
    return () => {
      ativo = false;
    };
  }, []);

  if (!aberto || estado === null) return null;

  async function continuar() {
    setSalvando(true);
    setErro(null);
    try {
      await relatorioDefinir({ nomePessoa: nome, coletaLigada: coleta, avisoVisto: true });
      setAberto(false);
    } catch (e: unknown) {
      setErro(`Não foi possível salvar: ${mensagemDeErro(e)}`);
    } finally {
      setSalvando(false);
    }
  }

  return (
    <Modal
      titulo="Relatório de uso deste app"
      largura={560}
      aoFechar={() => setAberto(false)}
      rodape={
        <div className="linha-botoes linha-botoes-fim">
          <button type="button" className="botao botao-primario" disabled={salvando} onClick={() => void continuar()}>
            {salvando ? "Salvando..." : "Continuar"}
          </button>
        </div>
      }
    >
      <div className="relatorio-aviso">
        <div className="relatorio-aviso-topo">
          <span className="selo-icone" aria-hidden>
            <ShieldCheck className="icone-lg" strokeWidth={1.75} />
          </span>
          <p>
            Para medir o quanto o app ajuda no dia a dia, ele guarda <strong>só neste computador</strong>:
          </p>
        </div>
        <ul className="relatorio-aviso-lista">
          <li>o uso das tools e das telas do app (contagens, tempos e erros);</li>
          <li>
            seus pedidos às IAs e um trecho de cada resposta, com segredos, e-mails e URLs mascarados. Vale para{" "}
            <strong>todas</strong> as conversas do Claude Code e do Antigravity deste computador, de qualquer projeto, e não só as do
            cofre;
          </li>
          <li>o gasto de tokens que o Claude Code e o Antigravity informam;</li>
          <li>os bugs que você reportar pelo botão de bug, acima do sino.</li>
        </ul>
        <p>
          Nada sai do computador sozinho. Quando quiser, use <strong>Exportar relatório</strong> para gerar um zip e decida com quem
          compartilhar.
        </p>
        <p className="legenda">
          Guardado em <span className="mono">{estado.pasta}</span>
        </p>
        <div className="grupo-campo">
          <label className="rotulo" htmlFor={`${id}-nome`}>
            Seu nome
          </label>
          <p className="legenda" id={`${id}-nome-ajuda`}>
            Vai no nome do arquivo exportado, para identificar o relatório de cada pessoa.
          </p>
          <input
            id={`${id}-nome`}
            className="campo"
            maxLength={120}
            aria-describedby={`${id}-nome-ajuda`}
            value={nome}
            onChange={(e) => setNome(e.target.value)}
          />
        </div>
        <CampoOpcao
          id={`${id}-coleta`}
          rotulo="Coletar dados para o relatório"
          ajuda="Dá para mudar depois em Configurações, Relatório de uso. Desligado, nada novo é guardado."
          marcado={coleta}
          aoMudar={setColeta}
        />
        {erro && (
          <p className="erro" role="alert">
            {erro}
          </p>
        )}
      </div>
    </Modal>
  );
}
