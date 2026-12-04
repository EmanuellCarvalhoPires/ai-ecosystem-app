import { useState, type FormEvent } from "react";
import { importarSegredosPlugin, mensagemDeErro } from "../../api";
import { CAMINHO_VAULT_PLUGIN, mensagemImportacaoPlugin } from "./importarPlugin";

export function PainelImportarPlugin({
  encontrado,
  onImportado,
}: {
  encontrado: boolean;
  onImportado: (texto: string) => void;
}) {
  const [senha, setSenha] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const [importando, setImportando] = useState(false);

  async function enviar(evento: FormEvent) {
    evento.preventDefault();
    setErro(null);
    setImportando(true);
    try {
      const relatorio = await importarSegredosPlugin(senha);
      setSenha("");
      onImportado(mensagemImportacaoPlugin(relatorio));
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setImportando(false);
    }
  }

  return (
    <section className="cartao cartao-agente env-importar" aria-labelledby="titulo-importar-plugin">
      <div className="env-form-cabecalho">
        <h3 id="titulo-importar-plugin">Importar do plugin</h3>
        <p className="legenda">
          Copia credenciais e values do <code className="env-referencia">vault.enc</code> do
          Environment Keys para este cofre. Nomes que já existem aqui são mantidos. O valor não
          aparece na tela.
        </p>
      </div>
      <p className="legenda">
        Arquivo esperado: <code className="env-referencia">{CAMINHO_VAULT_PLUGIN}</code>
      </p>
      {!encontrado && (
        <p className="aviso" role="status">
          Esse arquivo não está na pasta de notas. Coloque o <code className="env-referencia">vault.enc</code> nesse
          caminho e abra esta seção de novo.
        </p>
      )}
      {encontrado && (
        <form className="formulario env-form" onSubmit={(e) => void enviar(e)}>
          <label className="grupo-campo env-importar-campo">
            <span className="rotulo">Senha do vault.enc</span>
            <input
              className="campo"
              type="password"
              autoComplete="off"
              value={senha}
              disabled={importando}
              onChange={(e) => setSenha(e.target.value)}
            />
          </label>
          {erro && (
            <p className="erro env-importar-campo" role="alert">
              {erro}
            </p>
          )}
          <div className="linha-botoes">
            <button
              type="submit"
              className="botao botao-primario"
              disabled={importando || senha.length === 0}
            >
              {importando ? "Importando..." : "Importar credenciais"}
            </button>
          </div>
        </form>
      )}
    </section>
  );
}
