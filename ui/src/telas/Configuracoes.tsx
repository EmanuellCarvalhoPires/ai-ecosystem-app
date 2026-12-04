import { useEffect, useMemo, useRef } from "react";
import { ScreenHeader } from "../componentes/ScreenHeader";
import { SECOES_CONFIGURACAO } from "../casca/modulos";
import { pacoteVisivel, usePacotesInstalados } from "../casca/pacotesInstalados";
import { irParaSecaoConfiguracao } from "../casca/irParaSecao";
import {
  GRUPOS_CONFIGURACAO,
  ITENS_MENU_CONFIGURACAO,
  itemDoMenu,
} from "../casca/secoesConfiguracao";
import { useSecaoAtiva } from "../casca/secoesTela";
import { Atalhos } from "./Atalhos";
import { SecaoAgentes } from "./configuracoes/cfgAgentes";
import { SecaoCatalogoModulos } from "./configuracoes/cfgCatalogoModulos";
import { SecaoAnimacoes } from "./configuracoes/cfgAnimacoes";
import { SecaoAtualizacao } from "./configuracoes/cfgAtualizacao";
import { SecaoCaminhosCofre } from "./configuracoes/cfgCaminhosCofre";
import { SecaoDitado } from "./configuracoes/cfgDitado";
import { SecaoDocumentacao } from "./configuracoes/cfgDocumentacao";
import { SecaoIndice } from "./configuracoes/cfgIndice";
import { SecaoKanban } from "./configuracoes/cfgKanban";
import { SecaoLogs } from "./configuracoes/cfgLogs";
import { SecaoMoldes } from "./configuracoes/cfgMoldes";
import { SecaoPastasIndexadas } from "./configuracoes/cfgPastasIndexadas";
import { SecaoPastasProjeto } from "./configuracoes/cfgPastasProjeto";
import { SecaoPoliticas } from "./configuracoes/cfgPoliticas";
import { SecaoRelatorio } from "./configuracoes/cfgRelatorio";
import { SecaoScripts } from "./configuracoes/cfgScripts";
import { SecaoSticky } from "./configuracoes/cfgSticky";
import { SegurancaSenha } from "./SegurancaSenha";
import { SecaoConfigBusca } from "./busca/SecaoConfigBusca";

/**
 * Seletor de seção no cabeçalho: leva a outra seção quando o painel esquerdo está fechado
 * ou estreito. Com alterações não salvas, o app pergunta antes de trocar.
 */
function SeletorSecao({ secao }: { secao: string }) {
  const instalados = usePacotesInstalados();
  return (
    <label className="seletor-secao">
      <span className="rotulo">Ir para a seção</span>
      <select className="campo" value={secao} onChange={(e) => void irParaSecaoConfiguracao(e.target.value, secao)}>
        {GRUPOS_CONFIGURACAO.map((grupo) => {
          const itens = grupo.itens.filter((item) => !item.abreEmAba && pacoteVisivel(item.id, instalados));
          if (itens.length === 0) return null;
          return (
            <optgroup key={grupo.id} label={grupo.rotulo}>
              {itens.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.rotulo}
                </option>
              ))}
            </optgroup>
          );
        })}
      </select>
    </label>
  );
}

export function Configuracoes() {
  const ids = useMemo(() => SECOES_CONFIGURACAO.map((s) => s.id), []);
  const instalados = usePacotesInstalados();
  const secao = useSecaoAtiva("configuracoes", ids);
  const secaoMostrada = pacoteVisivel(secao, instalados) ? secao : "cfg-agentes";
  const corpoRef = useRef<HTMLDivElement>(null);
  const item = itemDoMenu(secaoMostrada) ?? ITENS_MENU_CONFIGURACAO[0];

  // Ao trocar de seção, a rolagem volta ao topo do corpo da tela.
  useEffect(() => {
    corpoRef.current?.scrollTo({ top: 0 });
  }, [secaoMostrada]);

  return (
    <div className="tela-estrutura-fixa">
      <ScreenHeader
        titulo={item.titulo}
        meta={item.descricao}
        acoes={<SeletorSecao secao={secaoMostrada} />}
      />
      <div className="tela-estrutura-corpo-leitura conteudo-config" ref={corpoRef}>
        {secaoMostrada === "cfg-agentes" && <SecaoAgentes />}
        {secaoMostrada === "cfg-busca" && <SecaoConfigBusca />}
        {secaoMostrada === "cfg-animacoes" && <SecaoAnimacoes />}
        {secaoMostrada === "cfg-logs" && <SecaoLogs />}
        {secaoMostrada === "cfg-scripts" && <SecaoScripts />}
        {secaoMostrada === "cfg-kanban" && <SecaoKanban />}
        {secaoMostrada === "cfg-moldes" && <SecaoMoldes />}
        {secaoMostrada === "cfg-sticky" && <SecaoSticky />}
        {secaoMostrada === "cfg-indice" && <SecaoIndice />}
        {secaoMostrada === "cfg-caminhos-cofre" && <SecaoCaminhosCofre />}
        {secaoMostrada === "cfg-pastas-indexadas" && <SecaoPastasIndexadas />}
        {secaoMostrada === "cfg-pastas-projeto" && <SecaoPastasProjeto />}
        {secaoMostrada === "cfg-politicas" && <SecaoPoliticas />}
        {secaoMostrada === "cfg-seguranca" && <SegurancaSenha />}
        {secaoMostrada === "cfg-atalhos" && <Atalhos />}
        {secaoMostrada === "cfg-ditado" && <SecaoDitado />}
        {secaoMostrada === "cfg-documentacao" && <SecaoDocumentacao />}
        {secaoMostrada === "cfg-catalogo-modulos" && <SecaoCatalogoModulos />}
        {secaoMostrada === "cfg-atualizacao" && <SecaoAtualizacao />}
        {secaoMostrada === "cfg-relatorio" && <SecaoRelatorio />}
      </div>
    </div>
  );
}
