import { useCallback, useEffect, useId, useState } from "react";
import { CircleCheck, TriangleAlert } from "lucide-react";
import "../../estilos/ditado.css";
import { mensagemDeErro } from "../../api";
import { CampoOpcao } from "../../componentes/Campo";
import {
  ditadoAbrirHandy,
  ditadoDefinir,
  ditadoEscolherHandy,
  ditadoEstado,
  EVENTO_DITADO_MUDOU,
  type EstadoDitado,
} from "../../ditado/apiDitado";
import { avisar } from "../comum/avisos";

/** Seção "Ditado por voz" das Configurações (AIE-67, AIE-84, AIE-145): botão único de microfone em campos de texto longos, Handy e ditado do Windows. */
export function SecaoDitado() {
  const id = useId();
  const [estado, setEstado] = useState<EstadoDitado | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);

  useEffect(() => {
    let ativo = true;
    ditadoEstado()
      .then((e) => {
        if (ativo) setEstado(e);
      })
      .catch((e: unknown) => {
        if (ativo) setErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, []);

  const mudar = useCallback(async (mudanca: { botoesVisiveis?: boolean; handyCaminho?: string }, ok: string) => {
    setOcupado(true);
    try {
      setEstado(await ditadoDefinir(mudanca));
      window.dispatchEvent(new Event(EVENTO_DITADO_MUDOU));
      avisar(ok, { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível salvar: ${mensagemDeErro(e)}`, { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }, []);

  async function escolherHandy() {
    try {
      const caminho = await ditadoEscolherHandy();
      if (caminho) await mudar({ handyCaminho: caminho }, "Caminho do Handy salvo.");
    } catch (e: unknown) {
      avisar(`Não foi possível escolher o arquivo: ${mensagemDeErro(e)}`, { tipo: "erro" });
    }
  }

  async function abrirHandy() {
    try {
      await ditadoAbrirHandy();
    } catch (e: unknown) {
      avisar(mensagemDeErro(e), { tipo: "erro", duracaoMs: 8000 });
    }
  }

  if (erro) {
    return (
      <section className="secao-config" id="cfg-ditado">
        <p className="erro" role="alert">
          Não foi possível ler o ditado por voz: {erro}
        </p>
      </section>
    );
  }
  if (estado === null) {
    return (
      <section className="secao-config" id="cfg-ditado">
        <p className="legenda" role="status">
          Carregando...
        </p>
      </section>
    );
  }

  const achado = estado.handy_encontrado;

  return (
    <section className="secao-config" id="cfg-ditado">
      <div className="cartao cartao-agente">
        <h3>Microfone nos campos de texto longos</h3>
        <CampoOpcao
          id={`${id}-botoes`}
          rotulo="Mostrar o botão de microfone nos campos de texto longos"
          ajuda="Um único botão de microfone nos campos de texto longos ou livres (descrições e comentários de tickets, notas, notas adesivas, busca com IA e áreas equivalentes). Com o Handy encontrado no computador, o app transcreve automaticamente com ele; sem o Handy, usa o ditado padrão do Windows (Win+H)."
          marcado={estado.botoes_visiveis}
          desabilitado={ocupado}
          aoMudar={(m) => void mudar({ botoesVisiveis: m }, m ? "Microfones ligados." : "Microfones desligados.")}
        />
        <p className="legenda">Clique no microfone para começar e clique de novo para parar. Esc cancela a gravação em andamento.</p>
      </div>

      <div className="cartao cartao-agente">
        <h3>Com o Handy (IA local)</h3>
        <p className="legenda">
          O Handy é um app gratuito e de código aberto que transforma fala em texto com um modelo de IA (Whisper ou Parakeet)
          rodando neste computador. O AI Ecosystem só liga e desliga a gravação pelo comando do próprio Handy; o Handy escuta, transcreve
          e cola o texto no campo em foco. O áudio não passa pelo AI Ecosystem.
        </p>
        <div className={`ditado-estado-handy ${achado ? "is-ok" : "is-falta"}`} role="status">
          {achado ? <CircleCheck className="icone-md" strokeWidth={1.75} aria-hidden /> : <TriangleAlert className="icone-md" strokeWidth={1.75} aria-hidden />}
          <div>
            {achado ? (
              <>
                <strong>Handy encontrado.</strong>
                <div className="mono">{achado}</div>
              </>
            ) : (
              <>
                <strong>Handy não encontrado.</strong>
                <div>
                  Instale em handy.computer (ou com <span className="mono">winget install cjpais.Handy</span>) e abra o Handy uma vez para baixar um
                  modelo de voz e escolher o microfone. Se ele estiver em outra pasta, aponte o handy.exe abaixo.
                </div>
              </>
            )}
          </div>
        </div>
        <div className="linha-botoes">
          <button type="button" className="botao" disabled={ocupado} onClick={() => void escolherHandy()}>
            Escolher o handy.exe
          </button>
          {estado.handy_caminho_configurado ? (
            <button
              type="button"
              className="botao"
              disabled={ocupado}
              onClick={() => void mudar({ handyCaminho: "" }, "O app volta a procurar o Handy sozinho.")}
            >
              Procurar sozinho
            </button>
          ) : null}
          <button type="button" className="botao" disabled={!achado} onClick={() => void abrirHandy()}>
            Abrir o Handy
          </button>
        </div>
        <ul className="ditado-lista legenda">
          <li>Na primeira vez, o Handy pode demorar para carregar o modelo; o texto entra no campo quando a transcrição termina.</li>
          <li>O Handy não consegue colar em programas abertos como administrador.</li>
          <li>Em Configurações do Handy, escolha o idioma da fala (ou o modelo que detecta o idioma sozinho).</li>
        </ul>
      </div>

      <div className="cartao cartao-agente">
        <h3>Sem o Handy (ditado padrão do Windows)</h3>
        <p className="legenda">
          {estado.sistema_disponivel
            ? "Usa o ditado por voz do próprio Windows (o mesmo da tecla Windows + H). O AI Ecosystem não instala nenhum modelo: o microfone apenas aciona esse recurso, que escreve no campo em foco. Se for a primeira vez, o Windows pode pedir para ligar o reconhecimento de voz nas configurações de privacidade dele, e o processamento segue essas configurações do Windows."
            : "O ditado do sistema só está disponível no Windows."}
        </p>
      </div>
    </section>
  );
}
