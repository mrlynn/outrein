import { useRef, useState } from "react";
import { Box, Typography } from "@mui/material";
import type { LineageGraph as LineageGraphData, LineageLink, LineageNode, LineageRelation } from "../api";

const COL_W = 312;
const ROW_H = 96;
const NODE_W = 208;
const NODE_H = 64;
const PAD = 16;

interface PlacedNode {
  node: LineageNode;
  x: number;
  y: number;
  depth: number;
}

interface PlacedEdge {
  link: LineageLink;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export interface LineageLayout {
  width: number;
  height: number;
  nodes: PlacedNode[];
  edges: PlacedEdge[];
}

function relationLabel(relation: LineageRelation): string {
  switch (relation) {
    case "finetune":
      return "Fine-tune";
    case "quantized":
      return "Quantized";
    case "merge":
      return "Merge";
    case "adapter":
      return "Adapter";
    default: {
      const unexpected: never = relation;
      return unexpected;
    }
  }
}

function depthOf(id: string, links: LineageLink[], memo: Map<string, number>, trail: Set<string>): number {
  const known = memo.get(id);
  if (known != null) return known;
  if (trail.has(id)) return 0;
  trail.add(id);
  const parents = links.filter((link) => link.childId === id).map((link) => link.parentId);
  const depth = parents.length === 0 ? 0 : Math.max(...parents.map((parent) => depthOf(parent, links, memo, trail))) + 1;
  trail.delete(id);
  memo.set(id, depth);
  return depth;
}

/** Columns by generation. No layout library: a family is a few dozen nodes. */
export function layoutLineage(graph: LineageGraphData): LineageLayout {
  const linked = new Set<string>();
  for (const link of graph.links) {
    linked.add(link.childId);
    linked.add(link.parentId);
  }
  const memo = new Map<string, number>();
  const depths = graph.nodes.map((node) => {
    if (graph.links.length > 0 && !linked.has(node.id)) return -1;
    return depthOf(node.id, graph.links, memo, new Set());
  });
  const unlinkedNodes = graph.nodes.filter((_, index) => depths[index] < 0);
  const columns = new Map<number, LineageNode[]>();
  graph.nodes.forEach((node, index) => {
    if (depths[index] < 0) return;
    const column = columns.get(depths[index]) ?? [];
    column.push(node);
    columns.set(depths[index], column);
  });
  for (const column of columns.values()) {
    column.sort((a, b) => {
      if (a.installed !== b.installed) return a.installed ? -1 : 1;
      return (b.downloads ?? 0) - (a.downloads ?? 0) || a.label.localeCompare(b.label);
    });
  }
  const placed: PlacedNode[] = [];
  const byId = new Map<string, PlacedNode>();
  for (const [depth, column] of columns) {
    column.forEach((node, index) => {
      const item = { node, x: PAD + depth * COL_W, y: PAD + index * ROW_H, depth };
      placed.push(item);
      byId.set(node.id, item);
    });
  }
  const edges: PlacedEdge[] = [];
  for (const link of graph.links) {
    const parent = byId.get(link.parentId);
    const child = byId.get(link.childId);
    if (!parent || !child) continue;
    edges.push({
      link,
      x1: parent.x + NODE_W,
      y1: parent.y + NODE_H / 2,
      x2: child.x,
      y2: child.y + NODE_H / 2,
    });
  }
  const rows = Math.max(1, ...[...columns.values()].map((column) => column.length));
  const cols = Math.max(1, ...columns.keys()) + 1;
  const linkedHeight = PAD * 2 + rows * ROW_H;
  unlinkedNodes
    .sort((a, b) => a.label.localeCompare(b.label))
    .forEach((node, index) => {
      const item = {
        node,
        x: PAD + (index % Math.max(cols, 1)) * COL_W,
        y: linkedHeight + Math.floor(index / Math.max(cols, 1)) * ROW_H,
        depth: -1,
      };
      placed.push(item);
      byId.set(node.id, item);
    });
  const extraRows = Math.ceil(unlinkedNodes.length / Math.max(cols, 1));
  return {
    width: PAD * 2 + cols * COL_W,
    height: linkedHeight + extraRows * ROW_H,
    nodes: placed,
    edges,
  };
}

function downloads(value: number | null): string | null {
  if (value == null) return null;
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(value >= 10_000_000 ? 0 : 1)}M`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(value >= 10_000 ? 0 : 1)}k`;
  return String(value);
}

export function LineageGraph({
  graph,
  onOpen,
  heading = "Family",
}: {
  graph: LineageGraphData;
  onOpen: (id: string) => void;
  heading?: string;
}) {
  const layout = layoutLineage(graph);
  const [focused, setFocused] = useState(layout.nodes[0]?.node.id ?? "");
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const focusNode = (id: string) => {
    setFocused(id);
    buttons.current.get(id)?.focus();
  };
  const move = (id: string, key: string) => {
    const current = layout.nodes.find((item) => item.node.id === id);
    if (!current) return;
    if (key === "ArrowRight") {
      const child = layout.edges.find((edge) => edge.link.parentId === id);
      if (child) focusNode(child.link.childId);
    } else if (key === "ArrowLeft") {
      const parent = layout.edges.find((edge) => edge.link.childId === id);
      if (parent) focusNode(parent.link.parentId);
    } else if (key === "ArrowDown" || key === "ArrowUp") {
      const column = layout.nodes
        .filter((item) => item.depth === current.depth)
        .sort((a, b) => a.y - b.y);
      const index = column.findIndex((item) => item.node.id === id);
      const next = column[index + (key === "ArrowDown" ? 1 : -1)];
      if (next) focusNode(next.node.id);
    }
  };

  return (
    <Box data-testid="lineage-graph">
      <Typography component="h3" sx={{ fontSize: 15, fontWeight: 650, mb: 0.5 }}>
        {heading}
      </Typography>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.25, maxWidth: 680, lineHeight: 1.45 }}>
        A solid line is named on the model card or by Ollama. A dashed line is inferred. Installed models are highlighted.
      </Typography>
      {graph.note && (
        <Typography sx={{ fontSize: 15, color: "var(--oh-label)", mb: 1.25, maxWidth: 680, lineHeight: 1.45 }}>
          {graph.note}
        </Typography>
      )}
      {layout.nodes.length === 0 ? (
        <Typography sx={{ fontSize: 16, color: "var(--oh-label-2)" }}>Nothing to draw yet.</Typography>
      ) : (
        <Box sx={{ overflowX: "auto", pb: 1 }}>
          <Box role="group" aria-label={heading} sx={{ position: "relative", width: layout.width, height: layout.height }}>
            <Box component="svg" width={layout.width} height={layout.height} sx={{ position: "absolute", inset: 0 }} aria-hidden>
              {layout.edges.map((edge) => {
                const midX = (edge.x1 + edge.x2) / 2;
                const label = relationLabel(edge.link.relation);
                const width = Math.max(72, label.length * 7 + 16);
                const height = 18;
                const incoming = layout.edges.filter((item) => item.link.childId === edge.link.childId);
                const index = incoming.indexOf(edge);
                const labelY = edge.y2 - height / 2 + (index - (incoming.length - 1) / 2) * 20;
                const labelX = Math.max(4, edge.x2 - width - 10);
                return (
                  <g key={`${edge.link.parentId}-${edge.link.childId}-${edge.link.relation}`}>
                    <path
                      className="oh-lineage-edge"
                      data-inferred={edge.link.inferred ? "true" : "false"}
                      d={`M ${edge.x1} ${edge.y1} C ${midX} ${edge.y1}, ${midX} ${edge.y2}, ${edge.x2} ${edge.y2}`}
                      fill="none"
                    />
                    <rect className="oh-lineage-label-bg" x={labelX} y={labelY} width={width} height={height} rx={9} />
                    <text className="oh-lineage-label" x={midX} y={labelY + 13} textAnchor="middle">
                      {label}
                    </text>
                  </g>
                );
              })}
            </Box>
            {layout.nodes.map((item) => {
              const count = downloads(item.node.downloads);
              return (
                <Box
                  component="button"
                  type="button"
                  key={item.node.id}
                  ref={(node: HTMLButtonElement | null) => {
                    if (node) buttons.current.set(item.node.id, node);
                    else buttons.current.delete(item.node.id);
                  }}
                  className="oh-lineage-node"
                  data-installed={item.node.installed ? "true" : "false"}
                  aria-current={focused === item.node.id ? "true" : undefined}
                  tabIndex={focused === item.node.id || (!focused && item === layout.nodes[0]) ? 0 : -1}
                  onClick={() => onOpen(item.node.id)}
                  onFocus={() => setFocused(item.node.id)}
                  onKeyDown={(event) => {
                    if (event.key.startsWith("Arrow")) {
                      event.preventDefault();
                      move(item.node.id, event.key);
                    }
                  }}
                  sx={{
                    position: "absolute",
                    left: item.x,
                    top: item.y,
                    width: NODE_W,
                    height: NODE_H,
                    textAlign: "left",
                    cursor: "pointer",
                    font: "inherit",
                    color: "inherit",
                    px: 1.25,
                    py: 0.75,
                  }}
                >
                  <Typography sx={{ fontSize: 15, fontWeight: 600, lineHeight: 1.25, whiteSpace: "normal" }}>
                    {item.node.label.split("/").pop()}
                  </Typography>
                  <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: 0.25, whiteSpace: "normal" }}>
                    {[item.node.installed ? "Installed" : null, count ? `${count} downloads` : null, item.node.family]
                      .filter(Boolean)
                      .join(" · ") || "No extra facts"}
                  </Typography>
                </Box>
              );
            })}
          </Box>
        </Box>
      )}
      <LineageTable graph={graph} onOpen={onOpen} />
    </Box>
  );
}

function LineageTable({ graph, onOpen }: { graph: LineageGraphData; onOpen: (id: string) => void }) {
  const label = (id: string) => graph.nodes.find((node) => node.id === id)?.label ?? id;
  return (
    <Box sx={{ overflowX: "auto", mt: 1 }}>
      <Box component="table" sx={{ width: "100%", borderCollapse: "collapse", fontSize: 15 }}>
        <Box component="caption" sx={{ captionSide: "top", textAlign: "left", fontWeight: 650, fontSize: 15, mb: 0.5 }}>
          Links
        </Box>
        <Box component="thead">
          <Box component="tr">
            {["Parent", "Relation", "Child", "Source"].map((heading) => (
              <Box component="th" scope="col" key={heading} sx={{ textAlign: "left", fontWeight: 600, fontSize: 13, color: "var(--oh-label-2)", py: 0.4, pr: 1.5 }}>
                {heading}
              </Box>
            ))}
          </Box>
        </Box>
        <Box component="tbody">
          {graph.links.length === 0 && (
            <Box component="tr">
              <Box component="td" colSpan={4} sx={{ py: 0.6, color: "var(--oh-label-2)" }}>
                No links are recorded.
              </Box>
            </Box>
          )}
          {graph.links.map((link) => (
            <Box component="tr" key={`${link.parentId}-${link.childId}-${link.relation}`}>
              <Box component="td" sx={{ py: 0.45, pr: 1.5 }}>
                <LinkButton id={link.parentId} label={label(link.parentId)} onOpen={onOpen} />
              </Box>
              <Box component="td" sx={{ py: 0.45, pr: 1.5 }}>
                {relationLabel(link.relation)}
                {link.inferred ? " · inferred" : ""}
              </Box>
              <Box component="td" sx={{ py: 0.45, pr: 1.5 }}>
                <LinkButton id={link.childId} label={label(link.childId)} onOpen={onOpen} />
              </Box>
              <Box component="td" sx={{ py: 0.45, pr: 1.5, color: "var(--oh-label-2)", maxWidth: 360 }}>
                {link.citation}
              </Box>
            </Box>
          ))}
        </Box>
      </Box>
    </Box>
  );
}

function LinkButton({ id, label, onOpen }: { id: string; label: string; onOpen: (id: string) => void }) {
  return (
    <Box
      component="button"
      type="button"
      onClick={() => onOpen(id)}
      sx={{ border: 0, bgcolor: "transparent", color: "var(--oh-accent)", font: "inherit", fontSize: 15, cursor: "pointer", p: 0, textAlign: "left" }}
    >
      {label}
    </Box>
  );
}
