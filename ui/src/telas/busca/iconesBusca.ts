// Ícones Lucide (traço do tema) de cada origem de fonte e de cada tool do agente.
import { BookOpen, Crosshair, FileText, FilePen, FolderSearch, Globe, HardDrive, Layers, Wrench, type LucideIcon } from "lucide-react";
import type { OrigemFonte } from "./apiBusca";
import type { TipoTool } from "./passosBusca";

export const ICONES_ORIGEM: Record<OrigemFonte, LucideIcon> = {
  cofre: BookOpen,
  indexadas: FolderSearch,
  computador: HardDrive,
  atlassian: Layers,
  internet: Globe,
};

export const ICONES_TOOL: Record<TipoTool, LucideIcon> = {
  cofre: BookOpen,
  indexadas: FolderSearch,
  computador: HardDrive,
  atlassian: Layers,
  internet: Globe,
  ler: FileText,
  acao: FilePen,
  interface: Crosshair,
  outra: Wrench,
};
