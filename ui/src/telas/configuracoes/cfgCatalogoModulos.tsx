import { useCallback, useEffect, useState } from "react";
import { Check, Download, Package, RefreshCw, Trash2 } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { mensagemDeErro } from "../../api";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { situacaoCatalogo } from "./catalogoModulos";
import { Carregando } from "./comum";

interface ModuloInstalado {
  id: string;
  nome: string;
  versao: string;
  descricao: string;
  tem_tools_ia: boolean;
  entrevista_pendente: boolean;
}

interface ItemCatalogo {
  id: string;
  nome: string;
  descricao: string;
  versao: string;
  tem_tools_ia: boolean;
  url_zip: string;
  tamanho_bytes: number;
  sha256: string;
}

const URL_CATALOGO_GITHUB =
  "https://raw.githubusercontent.com/EmanuellCarvalhoPires/ai-ecosystem-modulos/main/catalogo.json";

function listar(): Promise<ModuloInstalado[]> {
  return invoke<ModuloInstalado[]>("modulos_listar");
}

function instalarZip(caminho: string): Promise<ModuloInstalado> {
  return invoke<ModuloInstalado>("modulos_instalar_zip", { caminho, sha256: null, tamanho: null });
}

function desinstalar(id: string): Promise<void> {
  return invoke<void>("modulos_desinstalar", { id });
}

function consultar(url: string): Promise<ItemCatalogo[]> {
  return invoke<ItemCatalogo[]>("modulos_consultar_catalogo", { url });
}

function instalarUrl(item: ItemCatalogo): Promise<ModuloInstalado> {
  return invoke<ModuloInstalado>("modulos_instalar_url", {
    url: item.url_zip,
    sha256: item.sha256,
    tamanho: item.tamanho_bytes,
  });
}

export function SecaoCatalogoModulos() {
  const [instalados, setInstalados] = useState<ModuloInstalado[] | null>(null);
  const [url, setUrl] = useState(URL_CATALOGO_GITHUB);
  const [catalogo, setCatalogo] = useState<ItemCatalogo[] | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const retorno = useRetorno();
  const { mostrarErro, mostrarSucesso, limpar } = retorno;

  const carregar = useCallback(async () => {
    try {
      setInstalados(await listar());
    } catch (erro) {
      mostrarErro(mensagemDeErro(erro));
    }
  }, [mostrarErro]);

  useEffect(() => {
    void carregar();
  }, [carregar]);

  useEffect(() => {
    let ativo = true;
    consultar(URL_CATALOGO_GITHUB)
      .then((lista) => {
        if (ativo) setCatalogo(lista);
      })
      .catch((erro) => {
        if (ativo) mostrarErro(mensagemDeErro(erro));
      });
    return () => {
      ativo = false;
    };
  }, [mostrarErro]);

  async function instalarLocal() {
    limpar();
    try {
      const escolha = await open({
        multiple: false,
        directory: false,
        title: "Escolha o pacote do módulo (.zip)",
        filters: [{ name: "Pacote", extensions: ["zip"] }],
      });
      if (typeof escolha !== "string") return;
      setOcupado(true);
      const modulo = await instalarZip(escolha);
      mostrarSucesso(`${modulo.nome} instalado.`);
      await carregar();
    } catch (erro) {
      mostrarErro(mensagemDeErro(erro));
    } finally {
      setOcupado(false);
    }
  }

  async function verificar() {
    limpar();
    const endereco = url.trim();
    if (endereco === "") {
      mostrarErro("Informe o endereço https do catálogo.");
      return;
    }
    setOcupado(true);
    try {
      setCatalogo(await consultar(endereco));
    } catch (erro) {
      mostrarErro(mensagemDeErro(erro));
    } finally {
      setOcupado(false);
    }
  }

  async function instalarDoCatalogo(item: ItemCatalogo) {
    limpar();
    setOcupado(true);
    try {
      const modulo = await instalarUrl(item);
      mostrarSucesso(`${modulo.nome} instalado.`);
      await carregar();
    } catch (erro) {
      mostrarErro(mensagemDeErro(erro));
    } finally {
      setOcupado(false);
    }
  }

  async function remover(id: string, nome: string) {
    limpar();
    setOcupado(true);
    try {
      await desinstalar(id);
      mostrarSucesso(`${nome} desinstalado.`);
      await carregar();
    } catch (erro) {
      mostrarErro(mensagemDeErro(erro));
    } finally {
      setOcupado(false);
    }
  }

  if (instalados === null) {
    return (
      <section className="secao-config" id="cfg-catalogo-modulos">
        <Carregando />
        <Retorno retorno={retorno} />
      </section>
    );
  }

  return (
    <section className="secao-config" id="cfg-catalogo-modulos">
      <div className="cartao cartao-agente">
        <h3>Instalados</h3>
        {instalados.length === 0 ? (
          <p className="legenda">Nenhum módulo opcional instalado.</p>
        ) : (
          <ul className="lista-simples">
            {instalados.map((modulo) => (
              <li key={modulo.id}>
                <strong>{modulo.nome}</strong>
                <span className="legenda"> {modulo.versao}</span>
                {modulo.descricao !== "" && <p className="legenda">{modulo.descricao}</p>}
                {modulo.entrevista_pendente && (
                  <p className="aviso">A entrevista deste módulo ainda não foi feita.</p>
                )}
                <button
                  type="button"
                  className="botao botao-discreto"
                  disabled={ocupado}
                  onClick={() => void remover(modulo.id, modulo.nome)}
                >
                  <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Desinstalar
                </button>
              </li>
            ))}
          </ul>
        )}
        <div className="linha-botoes">
          <button type="button" className="botao" disabled={ocupado} onClick={() => void instalarLocal()}>
            <Package className="icone-sm" strokeWidth={1.75} aria-hidden />
            Instalar pacote local
          </button>
        </div>
      </div>

      <div className="cartao cartao-agente">
        <h3>Catálogo</h3>
        <p className="legenda">
          A lista vem do repositório dos módulos no GitHub quando esta seção abre. O pacote só é
          baixado ao clicar em Instalar, e só entra se o tamanho e o SHA-256 conferem.
        </p>
        <label>
          <span className="rotulo">Endereço do catálogo</span>
          <input
            className="campo"
            type="url"
            value={url}
            onChange={(evento) => setUrl(evento.target.value)}
            placeholder="https://"
            spellCheck={false}
          />
        </label>
        <div className="linha-botoes">
          <button type="button" className="botao" disabled={ocupado} onClick={() => void verificar()}>
            <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
            Verificar atualizações
          </button>
        </div>
        {catalogo !== null && catalogo.length === 0 && <p className="legenda">O catálogo não lista módulos.</p>}
        {catalogo !== null && catalogo.length > 0 && (
          <ul className="lista-simples">
            {catalogo.map((item) => {
              const situacao = situacaoCatalogo(item, instalados);
              return (
                <li key={item.id}>
                  <strong>{item.nome}</strong>
                  <span className="legenda"> {item.versao}</span>
                  <p className="legenda">{item.descricao}</p>
                  {situacao === "instalado" ? (
                    <span className="selo-situacao selo-situacao-ok">
                      <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                      Instalado
                    </span>
                  ) : (
                    <button
                      type="button"
                      className="botao"
                      disabled={ocupado}
                      onClick={() => void instalarDoCatalogo(item)}
                    >
                      <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
                      {situacao === "atualizar" ? "Atualizar" : "Instalar"}
                    </button>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>
      <Retorno retorno={retorno} />
    </section>
  );
}
