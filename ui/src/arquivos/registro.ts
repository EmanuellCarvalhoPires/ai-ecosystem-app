// Registro dos visualizadores de arquivo. Cada marco acrescenta aqui as chamadas
// de registrarVisualizador (M13: canvas e base; M14: documentos, planilhas, PDF,
// imagens e texto).
import { TelaCanvas } from "../canvas/TelaCanvas";
import { TelaBase } from "../consultas/TelaBase";
import { TelaGraphify } from "../telas/graphify/TelaGraphify";
import { EditorTexto } from "./EditorTexto";
import { VisualizadorDocx } from "./VisualizadorDocx";
import { VisualizadorImagem } from "./VisualizadorImagem";
import { VisualizadorPdf } from "./VisualizadorPdf";
import { VisualizadorPlanilha } from "./VisualizadorPlanilha";
import { registrarVisualizador } from "./visualizadores";

registrarVisualizador(["base"], TelaBase);
registrarVisualizador(["canvas"], TelaCanvas);
registrarVisualizador(["graphify"], TelaGraphify);
registrarVisualizador(["docx"], VisualizadorDocx);
registrarVisualizador(["xlsx"], VisualizadorPlanilha);
registrarVisualizador(["pdf"], VisualizadorPdf);
registrarVisualizador(["txt", "csv", "json", "jsonl", "html", "htm"], EditorTexto);
registrarVisualizador(["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"], VisualizadorImagem);
