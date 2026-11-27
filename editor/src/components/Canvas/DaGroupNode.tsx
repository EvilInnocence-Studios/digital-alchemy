import type { Node, NodeProps } from "@xyflow/react";

export interface DaGroupData extends Record<string, unknown> {
  label: string;
  color?: string | null;
}

export type DaGroupFlowNode = Node<DaGroupData, "daGroup">;

export function DaGroupNode({ data }: NodeProps<DaGroupFlowNode>) {
  return (
    <div
      className="da-group-node"
      style={data.color ? { borderColor: data.color } : undefined}
    >
      {data.label}
    </div>
  );
}
