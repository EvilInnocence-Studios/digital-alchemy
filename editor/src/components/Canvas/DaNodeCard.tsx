import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import {
  type GeneratorManifest,
  type GraphNode,
  portColor,
} from "../../types/schema";

export interface DaNodeData extends Record<string, unknown> {
  graphNode: GraphNode;
  manifest?: GeneratorManifest;
  hasError: boolean;
}

export type DaFlowNode = Node<DaNodeData, "daNode">;

export function DaNodeCard({ data, selected }: NodeProps<DaFlowNode>) {
  const { graphNode, manifest, hasError } = data;
  const inputs = manifest?.inputs ?? [];
  const outputs = manifest?.outputs ?? [];

  return (
    <div
      className={`da-node-card${selected ? " selected" : ""}${hasError ? " has-error" : ""}`}
    >
      <div className="da-node-hdr">
        <div className="nid">{graphNode.id}</div>
        <div className="ngen">{manifest ? manifest.name : graphNode.generator}</div>
      </div>

      <div className="da-node-ports">
        <div className="da-port-col in">
          {inputs.map((inp) => (
            <div
              key={inp.name}
              className="da-port-row"
              title={`${inp.name} (${inp.type}${inp.cardinality === "many" ? ", multi" : ""})`}
            >
              <Handle
                type="target"
                position={Position.Left}
                id={`in:${inp.name}`}
                className="da-handle"
                style={{
                  background: portColor(inp.type),
                  left: -6,
                  top: "50%",
                }}
              />
              <span>{inp.name}</span>
            </div>
          ))}
        </div>

        <div className="da-port-col out">
          {outputs.map((outp) => (
            <div
              key={outp.name}
              className="da-port-row"
              title={`${outp.name} (${outp.type})`}
            >
              <span>{outp.name}</span>
              <Handle
                type="source"
                position={Position.Right}
                id={`out:${outp.name}`}
                className="da-handle"
                style={{
                  background: portColor(outp.type),
                  right: -6,
                  top: "50%",
                }}
              />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
