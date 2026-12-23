// Exporting the graph on the canvas: as an image (SVG, PNG) or as its GraphData (JSON).

import type { Rect } from "@xyflow/react";
import { toPng, toSvg } from "html-to-image";
import type { GraphData } from "../types/graph";

export type ExportFormat = "svg" | "png" | "json";
export type ImageFormat = Exclude<ExportFormat, "json">;

/** What `save_export` writes: text as is, or base64-encoded bytes. */
export type ExportContents = { text: string } | { base64: string };

/** The image size, and the viewport transform that puts the nodes inside it. */
export interface ImageFrame {
  width: number;
  height: number;
  x: number;
  y: number;
  zoom: number;
}

/** Empty space around the nodes in an exported image, in pixels. */
const IMAGE_PADDING = 40;
/** The most of a name to put in a file name: test names and effect dependencies run long. */
const MAX_NAME = 80;
/** The longest side of an exported image; larger graphs are scaled down to fit. */
const MAX_IMAGE_SIDE = 8000;

/** `<project>-<root>.<ext>`, or `<project>-full-graph.<ext>` without a root. */
export function exportFileName(rootPath: string, rootLabel: string | null, format: ExportFormat): string {
  const project = rootPath.split(/[\\/]/).filter(Boolean).pop() ?? "graph";
  const root = rootLabel === null ? "full-graph" : safeName(rootLabel) || "workflow";
  return `${safeName(project)}-${root}.${format}`;
}

/** Characters a file name cannot hold (on Windows), spaces and the `›` of a qualified label become `-`. */
function safeName(name: string): string {
  return name
    .replace(/[<>:"/\\|?*›\s\p{Cc}]+/gu, "-")
    .slice(0, MAX_NAME)
    .replace(/^-+|-+$/g, "");
}

/** The graph data as indented JSON, as it came from the engine. */
export function graphJson(graph: GraphData): string {
  return `${JSON.stringify(graph, null, 2)}\n`;
}

/** Frames `bounds` at full size with `padding` around it, scaled down if a side would pass `maxSide`. */
export function imageFrame(bounds: Rect, padding: number, maxSide: number): ImageFrame {
  const longest = Math.max(bounds.width, bounds.height, 1);
  const zoom = Math.min(1, (maxSide - 2 * padding) / longest);
  return {
    width: Math.round(bounds.width * zoom + 2 * padding),
    height: Math.round(bounds.height * zoom + 2 * padding),
    x: padding - bounds.x * zoom,
    y: padding - bounds.y * zoom,
    zoom,
  };
}

/** The payload of an html-to-image data URL: base64 for PNG, decoded text for SVG. */
export function dataUrlContents(dataUrl: string): ExportContents {
  const comma = dataUrl.indexOf(",");
  const header = dataUrl.slice(0, comma);
  const payload = dataUrl.slice(comma + 1);
  return header.endsWith(";base64") ? { base64: payload } : { text: decodeURIComponent(payload) };
}

/**
 * Renders the React Flow viewport element (`.react-flow__viewport`) framed on
 * `bounds`, so the whole graph is in the image whatever is scrolled into view.
 */
export async function renderImage(
  viewport: HTMLElement,
  bounds: Rect,
  format: ImageFormat,
  backgroundColor: string,
): Promise<ExportContents> {
  const frame = imageFrame(bounds, IMAGE_PADDING, MAX_IMAGE_SIDE);
  const options = {
    backgroundColor,
    // One image pixel per CSS pixel, whatever the display, so the size cap holds.
    pixelRatio: 1,
    width: frame.width,
    height: frame.height,
    style: {
      width: `${frame.width}px`,
      height: `${frame.height}px`,
      transform: `translate(${frame.x}px, ${frame.y}px) scale(${frame.zoom})`,
    },
  };
  const dataUrl = format === "svg" ? await toSvg(viewport, options) : await toPng(viewport, options);
  return dataUrlContents(dataUrl);
}
